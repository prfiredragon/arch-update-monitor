use std::collections::HashMap;
use std::time::Duration;

use anyhow::{Context, Result};
use serde::Deserialize;
use tokio::process::Command;

use crate::models::{PackageUpdate, Source, WarningKind};

#[derive(Debug, Deserialize)]
struct AurRpcResponse {
    results: Vec<AurPackageInfo>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct AurPackageInfo {
    name: String,
    maintainer: Option<String>,
    out_of_date: Option<u64>,
    #[serde(default)]
    depends: Vec<String>,
    #[serde(default)]
    make_depends: Vec<String>,
}

/// Consulta actualizaciones estrictamente de AUR usando `<helper> -Qua` (`yay` o `paru`)
/// y enriquece con AUR RPC v5.
pub async fn check_updates(helper_bin: &str) -> Result<Vec<PackageUpdate>> {
    let output = Command::new(helper_bin)
        .args(["-Qua"])
        .output()
        .await
        .with_context(|| format!("No se pudo ejecutar {helper_bin} -Qua"))?;

    let code = output.status.code().unwrap_or(-1);
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        if code == 1 && stderr.is_empty() {
            return Ok(Vec::new());
        }
        anyhow::bail!("Error consultando {helper_bin} (código {code}): {stderr}");
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut updates = parse_yay_output(&stdout);

    if !updates.is_empty() {
        if let Ok(info_map) = fetch_aur_metadata(&updates).await {
            for pkg in &mut updates {
                if let Some(info) = info_map.get(&pkg.name) {
                    if info.out_of_date.is_some() {
                        pkg.warnings.push(WarningKind::OutOfDate);
                    }
                    if info.maintainer.is_none() {
                        pkg.warnings.push(WarningKind::Orphaned);
                    }
                    pkg.depends = info.depends.clone();
                    pkg.make_depends = info.make_depends.clone();
                }
            }
        }
    }

    Ok(updates)
}

fn parse_yay_output(stdout: &str) -> Vec<PackageUpdate> {
    stdout
        .lines()
        .filter_map(|line| {
            // Formato: "paquete-aur 1.0-1 -> 1.1-1"
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 4 && parts[2] == "->" {
                Some(PackageUpdate {
                    name: parts[0].to_string(),
                    current_version: parts[1].to_string(),
                    new_version: parts[3].to_string(),
                    source: Source::Aur,
                    selected: true,
                    warnings: Vec::new(),
                    depends: Vec::new(),
                    make_depends: Vec::new(),
                })
            } else {
                None
            }
        })
        .collect()
}

async fn fetch_aur_metadata(updates: &[PackageUpdate]) -> Result<HashMap<String, AurPackageInfo>> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()?;

    let mut query: Vec<(&str, &str)> = Vec::with_capacity(updates.len());
    for pkg in updates {
        query.push(("arg[]", &pkg.name));
    }

    let resp: AurRpcResponse = client
        .get("https://aur.archlinux.org/rpc/v5/info")
        .query(&query)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    Ok(resp
        .results
        .into_iter()
        .map(|info| (info.name.clone(), info))
        .collect())
}

/// Descarga el `PKGBUILD` de un paquete desde AUR para que el usuario pueda revisarlo.
pub async fn fetch_pkgbuild(pkg_name: &str) -> Result<String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()?;

    let url = format!("https://aur.archlinux.org/cgit/aur.git/plain/PKGBUILD?h={pkg_name}");
    let text = client
        .get(&url)
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;

    Ok(text)
}
