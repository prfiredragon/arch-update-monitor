use std::process::Stdio;
use std::time::Duration;

use serde::Deserialize;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

use crate::planner::RunnerEvent;

const REPO_API_URL: &str =
    "https://api.github.com/repos/prfiredragon/arch-update-monitor/releases/latest";
const INSTALL_SCRIPT_URL: &str =
    "https://raw.githubusercontent.com/prfiredragon/arch-update-monitor/main/install.sh";

#[derive(Debug, Clone)]
pub struct ReleaseInfo {
    pub version: String,
    pub html_url: String,
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    html_url: String,
}

/// Consulta el último release en GitHub y devuelve `Some(ReleaseInfo)` si existe
/// una versión distinta/superior a la actual (`CARGO_PKG_VERSION`).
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
        Some(ReleaseInfo {
            version: latest,
            html_url: release.html_url,
        })
    } else {
        None
    }
}

fn is_newer(latest: &str, current: &str) -> bool {
    let parse = |v: &str| -> Vec<u32> {
        v.split('.')
            .filter_map(|p| p.parse::<u32>().ok())
            .collect()
    };
    parse(latest) > parse(current)
}

/// Descarga y ejecuta `install.sh` desde GitHub para compilar e instalar la última versión.
pub async fn run_self_update<F>(emit: &F) -> Result<(), String>
where
    F: Fn(RunnerEvent) + Send + Sync,
{
    emit(RunnerEvent::LogLine(format!(
        "=== Actualizando Arch Update Monitor desde {INSTALL_SCRIPT_URL} ==="
    )));

    let cmd = format!("curl -fsSL {INSTALL_SCRIPT_URL} | bash");
    let mut child = Command::new("bash")
        .args(["-c", &cmd])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("No se pudo lanzar la auto-actualización: {e}"))?;

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let mut last_err = String::new();

    if let Some(out) = stdout {
        let mut reader = BufReader::new(out).lines();
        while let Ok(Some(line)) = reader.next_line().await {
            emit(RunnerEvent::LogLine(line));
        }
    }

    if let Some(err) = stderr {
        let mut reader = BufReader::new(err).lines();
        while let Ok(Some(line)) = reader.next_line().await {
            last_err = line.clone();
            emit(RunnerEvent::LogLine(format!("[stderr] {line}")));
        }
    }

    let status = child
        .wait()
        .await
        .map_err(|e| format!("Error esperando la actualización: {e}"))?;

    if status.success() {
        emit(RunnerEvent::LogLine(
            "\n✔ Actualización instalada. Cierra y vuelve a abrir Update Monitor para usar la nueva versión.".to_string(),
        ));
        Ok(())
    } else {
        let code = status.code().unwrap_or(-1);
        if last_err.is_empty() {
            Err(format!("Falló con código {code}"))
        } else {
            Err(format!("Código {code}: {last_err}"))
        }
    }
}
