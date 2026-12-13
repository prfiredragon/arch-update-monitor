use anyhow::{Context, Result};
use tokio::process::Command;

use crate::models::{PackageUpdate, Source};

/// Consulta actualizaciones pendientes de Flatpak.
pub async fn check_updates() -> Result<Vec<PackageUpdate>> {
    let output = Command::new("flatpak")
        .args([
            "remote-ls",
            "--updates",
            "--columns=application,version,branch,origin",
        ])
        .output()
        .await
        .context("No se pudo ejecutar flatpak remote-ls --updates")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        anyhow::bail!("Error consultando flatpak: {stderr}");
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    Ok(parse_flatpak_output(&stdout))
}

fn parse_flatpak_output(stdout: &str) -> Vec<PackageUpdate> {
    stdout
        .lines()
        .filter(|line| !line.trim().is_empty())
        .filter_map(|line| {
            let cols: Vec<&str> = line.split('\t').collect();
            let app_id = cols.first()?.trim();
            if app_id.is_empty() {
                return None;
            }
            let version = cols
                .get(1)
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .unwrap_or("nueva");
            let branch = cols.get(2).map(|s| s.trim()).unwrap_or("");
            let origin = cols.get(3).map(|s| s.trim()).unwrap_or("");

            let new_version = if !branch.is_empty() && !origin.is_empty() {
                format!("{version} ({branch}, {origin})")
            } else {
                version.to_string()
            };

            Some(PackageUpdate {
                name: app_id.to_string(),
                current_version: "instalado".to_string(),
                new_version,
                source: Source::Flatpak,
                selected: true,
                warnings: Vec::new(),
                depends: Vec::new(),
                make_depends: Vec::new(),
            })
        })
        .collect()
}
