use std::collections::HashMap;
use std::time::Duration;

use serde::Deserialize;

use crate::models::{PackageUpdate, Source, WarningKind};

#[derive(Debug, Deserialize)]
struct SecurityGroup {
    name: String,
    packages: Vec<String>,
    status: String,
    severity: String,
    #[serde(rename = "type")]
    kind: String,
}

/// Consulta los Arch Security Advisories activos y añade advertencias a los paquetes afectados.
/// Si no hay conexión o falla el endpoint, falla silenciosamente para no bloquear el escaneo.
pub async fn enrich_with_security_advisories(updates: &mut [PackageUpdate]) {
    let has_arch_pkgs = updates
        .iter()
        .any(|u| matches!(u.source, Source::Pacman | Source::Aur));
    if !has_arch_pkgs {
        return;
    }

    let Ok(client) = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .build()
    else {
        return;
    };

    let Ok(resp) = client
        .get("https://security.archlinux.org/all.json")
        .send()
        .await
    else {
        return;
    };

    let Ok(groups) = resp.json::<Vec<SecurityGroup>>().await else {
        return;
    };

    let mut by_pkg: HashMap<String, Vec<WarningKind>> = HashMap::new();
    for g in groups {
        if g.status.eq_ignore_ascii_case("Vulnerable") || g.status.eq_ignore_ascii_case("Testing") {
            let warning = WarningKind::SecurityAdvisory {
                id: g.name.clone(),
                severity: g.severity.clone(),
                kind: g.kind.clone(),
            };
            for pkg in g.packages {
                by_pkg.entry(pkg).or_default().push(warning.clone());
            }
        }
    }

    for update in updates.iter_mut() {
        if let Some(warns) = by_pkg.get(&update.name) {
            update.warnings.extend(warns.iter().cloned());
        }
    }
}
