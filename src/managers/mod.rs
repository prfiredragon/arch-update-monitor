pub mod flatpak;
pub mod pacman;
pub mod security;
pub mod yay;

use crate::models::{AurHelper, ManagerStatus, ScanResult};

/// Detecta qué gestores de paquetes están instalados en el sistema.
pub fn detect_managers() -> ManagerStatus {
    let aur_helper = if which::which("yay").is_ok() {
        Some(AurHelper::Yay)
    } else if which::which("paru").is_ok() {
        Some(AurHelper::Paru)
    } else {
        None
    };

    ManagerStatus {
        pacman: which::which("pacman").is_ok(),
        checkupdates: which::which("checkupdates").is_ok(),
        aur_helper,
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

    let aur_fut = async {
        if let Some(helper) = status.aur_helper {
            Some((helper, yay::check_updates(helper.bin()).await))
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

    let (pacman_res, aur_res, flatpak_res) = tokio::join!(pacman_fut, aur_fut, flatpak_fut);

    if let Some(res) = pacman_res {
        match res {
            Ok(list) => result.updates.extend(list),
            Err(e) => result.errors.push(format!("Pacman: {e}")),
        }
    }

    if let Some((helper, res)) = aur_res {
        match res {
            Ok(list) => result.updates.extend(list),
            Err(e) => result.errors.push(format!("AUR ({}): {e}", helper.bin())),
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
