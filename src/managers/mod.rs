pub mod flatpak;
pub mod pacman;
pub mod security;
pub mod yay;

use crate::models::{ManagerStatus, ScanResult};

/// Detecta qué gestores de paquetes están instalados en el sistema.
pub fn detect_managers() -> ManagerStatus {
    ManagerStatus {
        pacman: which::which("pacman").is_ok(),
        checkupdates: which::which("checkupdates").is_ok(),
        yay: which::which("yay").is_ok(),
        flatpak: which::which("flatpak").is_ok(),
    }
}

/// Escanea todos los gestores instalados en paralelo y enriquece con avisos de seguridad.
pub async fn scan_all() -> ScanResult {
    let status = detect_managers();
    let mut result = ScanResult {
        status: status.clone(),
        updates: Vec::new(),
        errors: Vec::new(),
    };

    let pacman_fut = async {
        if status.pacman {
            Some(pacman::check_updates(status.checkupdates).await)
        } else {
            None
        }
    };

    let yay_fut = async {
        if status.yay {
            Some(yay::check_updates().await)
        } else {
            None
        }
    };

    let flatpak_fut = async {
        if status.flatpak {
            Some(flatpak::check_updates().await)
        } else {
            None
        }
    };

    let (pacman_res, yay_res, flatpak_res) = tokio::join!(pacman_fut, yay_fut, flatpak_fut);

    if let Some(res) = pacman_res {
        match res {
            Ok(list) => result.updates.extend(list),
            Err(e) => result.errors.push(format!("Pacman: {e}")),
        }
    }

    if let Some(res) = yay_res {
        match res {
            Ok(list) => result.updates.extend(list),
            Err(e) => result.errors.push(format!("AUR (yay): {e}")),
        }
    }

    if let Some(res) = flatpak_res {
        match res {
            Ok(list) => result.updates.extend(list),
            Err(e) => result.errors.push(format!("Flatpak: {e}")),
        }
    }

    security::enrich_with_security_advisories(&mut result.updates).await;

    result
}
