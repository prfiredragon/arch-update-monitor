use std::process::Command;
use std::time::Duration;

use notify_rust::{Hint, Notification, Timeout};

use crate::config::AppConfig;
use crate::i18n::tr;
use crate::managers;
use crate::models::Source;

/// Ejecuta un escaneo único y, si hay actualizaciones no bloqueadas,
/// envía una notificación en Wayland (D-Bus) que abre la GUI al hacer clic.
pub async fn run_check_once(wait_for_click: bool) {
    let config = AppConfig::load();
    let result = managers::scan_all().await;

    let actionable: Vec<_> = result
        .updates
        .into_iter()
        .filter(|u| !config.is_blocked(u.install_target()) && !config.is_blocked(&u.name))
        .collect();

    if actionable.is_empty() {
        return;
    }

    let pacman_count = actionable
        .iter()
        .filter(|u| u.source == Source::Pacman)
        .count();
    let aur_count = actionable
        .iter()
        .filter(|u| u.source == Source::Aur)
        .count();
    let flatpak_count = actionable
        .iter()
        .filter(|u| u.source == Source::Flatpak)
        .count();
    let warnings_count = actionable.iter().filter(|u| !u.warnings.is_empty()).count();

    let mut parts = Vec::new();
    if pacman_count > 0 {
        parts.push(format!("Pacman: {pacman_count}"));
    }
    if aur_count > 0 {
        parts.push(format!("AUR: {aur_count}"));
    }
    if flatpak_count > 0 {
        parts.push(format!("Flatpak: {flatpak_count}"));
    }

    let mut body = parts.join(" • ");
    if warnings_count > 0 {
        body.push_str(&format!(
            "\n⚠ {warnings_count} {}",
            tr("paquete(s) con advertencias", "package(s) with warnings")
        ));
    }
    body.push_str(&format!(
        "\n{}",
        tr(
            "Haz clic para abrir Arch Update Monitor.",
            "Click to open Arch Update Monitor."
        )
    ));

    let summary = format!(
        "{} ({})",
        tr("Actualizaciones disponibles", "Updates available"),
        actionable.len()
    );

    let task = tokio::task::spawn_blocking(move || {
        let Ok(handle) = Notification::new()
            .appname("Arch Update Monitor")
            .summary(&summary)
            .body(&body)
            .icon("system-software-update")
            .hint(Hint::DesktopEntry("arch-update-monitor".to_string()))
            .action(
                "default",
                tr("Abrir Arch Update Monitor", "Open Arch Update Monitor"),
            )
            .action("open", tr("Abrir", "Open"))
            .timeout(Timeout::Never)
            .show()
        else {
            return;
        };

        handle.wait_for_action(|action| {
            if (action == "default" || action == "open")
                && let Ok(exe) = std::env::current_exe()
            {
                let _ = Command::new(exe).spawn();
            }
        });
    });

    if wait_for_click {
        let _ = task.await;
    }
}

/// Modo daemon para `systemd --user`: revisa actualizaciones cada `interval_mins` minutos.
pub async fn run_daemon(interval_mins: u64) {
    let interval = Duration::from_secs(interval_mins.max(1) * 60);
    loop {
        run_check_once(false).await;
        tokio::time::sleep(interval).await;
    }
}
