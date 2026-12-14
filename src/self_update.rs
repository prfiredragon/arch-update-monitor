use std::process::Stdio;
use std::time::Duration;

use serde::Deserialize;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

use crate::i18n::tr;
use crate::planner::RunnerEvent;

const REPO_API_URL: &str =
    "https://api.github.com/repos/prfiredragon/arch-update-monitor/releases/latest";
const INSTALL_SCRIPT_URL: &str =
    "https://raw.githubusercontent.com/prfiredragon/arch-update-monitor/main/install.sh";

#[derive(Debug, Clone)]
pub struct ReleaseInfo {
    pub version: String,
    pub binary_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

/// Consulta el último release en GitHub y devuelve `Some(ReleaseInfo)` si existe
/// una versión superior a la actual (`CARGO_PKG_VERSION`).
pub async fn check_latest_release() -> Option<ReleaseInfo> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(6))
        .user_agent(format!("arch-update-monitor/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .ok()?;

    let resp = client.get(REPO_API_URL).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }

    let release = resp.json::<GitHubRelease>().await.ok()?;
    let latest = release.tag_name.trim_start_matches('v').to_string();
    let current = env!("CARGO_PKG_VERSION");

    if is_newer(&latest, current) {
        let binary_url = release
            .assets
            .into_iter()
            .find(|a| a.name.ends_with(".tar.gz"))
            .map(|a| a.browser_download_url);

        Some(ReleaseInfo {
            version: latest,
            binary_url,
        })
    } else {
        None
    }
}

fn is_newer(latest: &str, current: &str) -> bool {
    let parse =
        |v: &str| -> Vec<u32> { v.split('.').filter_map(|p| p.parse::<u32>().ok()).collect() };
    parse(latest) > parse(current)
}

/// Descarga e instala el binario precompilado (`.tar.gz`) desde GitHub Releases.
pub async fn run_binary_update<F>(binary_url: &str, emit: &F) -> Result<(), String>
where
    F: Fn(RunnerEvent) + Send + Sync,
{
    emit(RunnerEvent::LogLine(format!(
        "=== Actualizando desde binario precompilado: {binary_url} ==="
    )));

    let script = format!(
        r#"set -euo pipefail
INSTALL_DIR="${{HOME}}/.local/share/arch-update-monitor"
BIN_DIR="${{HOME}}/.local/bin"
TMP_DIR="$(mktemp -d)"
trap 'rm -rf "${{TMP_DIR}}"' EXIT
echo "==> Descargando binario..."
curl -fsSL "{binary_url}" -o "${{TMP_DIR}}/release.tar.gz"
echo "==> Extrayendo..."
tar -xzf "${{TMP_DIR}}/release.tar.gz" -C "${{TMP_DIR}}"
mkdir -p "${{INSTALL_DIR}}" "${{BIN_DIR}}"
install -m 755 "${{TMP_DIR}}/arch-update-monitor" "${{INSTALL_DIR}}/arch-update-monitor"
ln -sf "${{INSTALL_DIR}}/arch-update-monitor" "${{BIN_DIR}}/arch-update-monitor"
echo "==> Reiniciando servicio systemd --user..."
systemctl --user restart arch-update-monitor.service 2>/dev/null || true
echo "✔ Binario actualizado correctamente."
"#
    );

    run_bash_streaming(&script, emit).await
}

/// Descarga y ejecuta `install.sh` desde GitHub para compilar e instalar desde código fuente.
pub async fn run_source_update<F>(emit: &F) -> Result<(), String>
where
    F: Fn(RunnerEvent) + Send + Sync,
{
    emit(RunnerEvent::LogLine(format!(
        "=== Compilando y actualizando desde código ({INSTALL_SCRIPT_URL}) ==="
    )));

    let script = format!("(curl -fsSL {INSTALL_SCRIPT_URL} | bash) 2>&1");
    run_bash_streaming(&script, emit).await
}

async fn run_bash_streaming<F>(script: &str, emit: &F) -> Result<(), String>
where
    F: Fn(RunnerEvent) + Send + Sync,
{
    let wrapped = format!("({script}) 2>&1");
    let mut child = Command::new("bash")
        .args(["-c", &wrapped])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("No se pudo lanzar la auto-actualización: {e}"))?;

    let stdout = child.stdout.take();
    let mut last_line = String::new();

    if let Some(out) = stdout {
        let mut reader = BufReader::new(out).lines();
        while let Ok(Some(line)) = reader.next_line().await {
            last_line = line.clone();
            emit(RunnerEvent::LogLine(line));
        }
    }

    let status = child
        .wait()
        .await
        .map_err(|e| format!("Error esperando la actualización: {e}"))?;

    if status.success() {
        emit(RunnerEvent::LogLine(format!(
            "\n✔ {}",
            tr(
                "Actualización instalada. Cierra y vuelve a abrir Arch Update Monitor para usar la nueva versión.",
                "Update installed. Close and reopen Arch Update Monitor to use the new version.",
            )
        )));
        Ok(())
    } else {
        let code = status.code().unwrap_or(-1);
        if last_line.is_empty() {
            Err(format!(
                "{} {code}",
                tr("Falló con código", "Failed with code")
            ))
        } else {
            Err(format!("{} {code}: {last_line}", tr("Código", "Code")))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::is_newer;

    #[test]
    fn compares_semver_properly() {
        assert!(is_newer("0.2.1", "0.2.0"));
        assert!(is_newer("0.10.0", "0.2.9"));
        assert!(!is_newer("0.2.0", "0.2.0"));
        assert!(!is_newer("0.1.9", "0.2.0"));
    }
}
