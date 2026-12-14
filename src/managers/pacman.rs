use anyhow::{Context, Result};
use tokio::process::Command;

use crate::i18n::tr;
use crate::models::{PackageUpdate, Source};

/// Consulta actualizaciones pendientes de pacman.
/// Prefiere `checkupdates` (seguro, sin root y sin romper la DB local).
/// Si `checkupdates` falla (ej. "Cannot fetch updates" por lock/mirror/red temporal),
/// hace fallback automático a `pacman -Qu` para no bloquear al usuario.
pub async fn check_updates(has_checkupdates: bool) -> Result<Vec<PackageUpdate>> {
    if has_checkupdates && let Ok(output) = Command::new("checkupdates").output().await {
        let code = output.status.code().unwrap_or(-1);
        if output.status.success() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            return Ok(parse_pacman_output(&stdout));
        }
        if code == 2 {
            return Ok(Vec::new());
        }
        // Si checkupdates falló (ej. código 1: "Cannot fetch updates"), hacemos fallback a pacman -Qu
    }

    let output = Command::new("pacman")
        .args(["-Qu"])
        .output()
        .await
        .context("Failed to execute pacman -Qu")?;

    let code = output.status.code().unwrap_or(-1);
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        if code == 1 && stderr.is_empty() {
            return Ok(Vec::new());
        }
        anyhow::bail!(
            "{} ({code}): {stderr}",
            tr("Error consultando pacman", "Error querying pacman")
        );
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    Ok(parse_pacman_output(&stdout))
}

pub fn parse_pacman_output(stdout: &str) -> Vec<PackageUpdate> {
    stdout
        .lines()
        .filter_map(|line| {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 4 && parts[2] == "->" {
                Some(PackageUpdate {
                    name: parts[0].to_string(),
                    target_ref: None,
                    current_version: parts[1].to_string(),
                    new_version: parts[3].to_string(),
                    source: Source::Pacman,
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
