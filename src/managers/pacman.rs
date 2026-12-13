use anyhow::{Context, Result};
use tokio::process::Command;

use crate::models::{PackageUpdate, Source};

/// Consulta actualizaciones pendientes de pacman.
/// Prefiere `checkupdates` (seguro, sin root y sin romper la DB local).
/// Si no está instalado, usa `pacman -Qu` como fallback.
pub async fn check_updates(has_checkupdates: bool) -> Result<Vec<PackageUpdate>> {
    let output = if has_checkupdates {
        Command::new("checkupdates")
            .output()
            .await
            .context("No se pudo ejecutar checkupdates")?
    } else {
        Command::new("pacman")
            .args(["-Qu"])
            .output()
            .await
            .context("No se pudo ejecutar pacman -Qu")?
    };

    // checkupdates retorna 2 cuando no hay actualizaciones; pacman -Qu retorna 1.
    let code = output.status.code().unwrap_or(-1);
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        if (has_checkupdates && code == 2) || (!has_checkupdates && code == 1 && stderr.is_empty()) {
            return Ok(Vec::new());
        }
        anyhow::bail!("Error consultando pacman (código {code}): {stderr}");
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    Ok(parse_pacman_output(&stdout))
}

pub fn parse_pacman_output(stdout: &str) -> Vec<PackageUpdate> {
    stdout
        .lines()
        .filter_map(|line| {
            // Formato típico: "linux 6.12.1-1 -> 6.12.2-1"
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 4 && parts[2] == "->" {
                Some(PackageUpdate {
                    name: parts[0].to_string(),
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
