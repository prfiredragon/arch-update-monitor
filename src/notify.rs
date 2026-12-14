use std::process::Command;
use std::time::Duration;

use notify_rust::{Hint, Notification, Timeout};

use crate::config::AppConfig;
use crate::managers;
use crate::models::Source;

/// Ejecuta un escaneo único y, si hay actualizaciones no bloqueadas,
/// envía una notificación en Wayland (D-Bus) que abre la GUI al hacer clic.
pub async fn run_check_once() {
    let config = AppConfig::load();
    let result = managers::scan_all().await;

    let actionable: Vec<_> = result
        .updates
        .into_iter()
        .filter(|u| !config.is_blocked(&u.name))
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
    let warnings_count = actionable
        .iter()
        .filter(|u| !u.warnings.is_empty())
        .count();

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
        body.push_str(&format!("\n⚠ {warnings_count} paquete(s) con advertencias"));
    }
    body.push_str("\nHaz clic para abrir Update Monitor.");

    let summary = format!("Actualizaciones disponibles ({})", actionable.len());

    // notify-rust bloquea esperando el clic en la notificación, así que lo ejecutamos
    // en un hilo bloqueante de tokio para no congelar el runtime.
    let _ = tokio::task::spawn_blocking(move || {
        let Ok(handle) = Notification::new()
            .appname("Arch Update Monitor")
            .summary(&summary)
            .body(&body)
            .icon("system-software-update")
            .hint(Hint::DesktopEntry("arch-update-monitor".to_string()))
            .action("default", "Abrir Update Monitor")
            .action("open", "Abrir")
            .timeout(Timeout::Never)
            .show()
        else {
            return;
        };

        handle.wait_for_action(|action| {
            if action == "default" || action == "open" {
                if let Ok(exe) = std::env::current_exe() {
                    let _ = Command::new(exe).spawn();
                }
            }
        });
    })
    .await;
}

/// Modo daemon para `systemd --user`: revisa actualizaciones cada `interval_mins` minutos.
pub async fn run_daemon(interval_mins: u64) {
    let interval = Duration::from_secs(interval_mins.max(1) * 60);
    loop {
        run_check_once().await;
        tokio::time::sleep(interval).await;
    }
}
