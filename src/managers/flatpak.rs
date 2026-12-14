use anyhow::{Context, Result};
use tokio::process::Command;

use crate::i18n::tr;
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
        .context("Failed to execute flatpak remote-ls --updates")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        anyhow::bail!(
            "{}: {stderr}",
            tr("Error consultando flatpak", "Error querying flatpak")
        );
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
                .unwrap_or_else(|| tr("nueva", "new"));
            let branch = cols.get(2).map(|s| s.trim()).unwrap_or("");
            let origin = cols.get(3).map(|s| s.trim()).unwrap_or("");

            let new_version = if !branch.is_empty() && !origin.is_empty() {
                format!("{version} ({branch}, {origin})")
            } else {
                version.to_string()
            };

            // Especificar `app_id//branch` evita ambigüedad cuando existen múltiples ramas
            // del mismo runtime instaladas (ej. 26.08 y 26.08-extra).
            let target_ref = if !branch.is_empty() {
                Some(format!("{app_id}//{branch}"))
            } else {
                None
            };

            Some(PackageUpdate {
                name: app_id.to_string(),
                target_ref,
                current_version: tr("instalado", "installed").to_string(),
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

#[cfg(test)]
mod tests {
    use super::parse_flatpak_output;

    #[test]
    fn disambiguates_multi_branch_flatpak_runtimes() {
        let sample = "org.freedesktop.Platform.GL.default\t26.2.8\t26.08\tflathub\n\
                      org.freedesktop.Platform.GL.default\t26.2.8\t26.08-extra\tflathub\n";
        let list = parse_flatpak_output(sample);
        assert_eq!(list.len(), 2);
        assert_eq!(
            list[0].install_target(),
            "org.freedesktop.Platform.GL.default//26.08"
        );
        assert_eq!(
            list[1].install_target(),
            "org.freedesktop.Platform.GL.default//26.08-extra"
        );
    }
}
