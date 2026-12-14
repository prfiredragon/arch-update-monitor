use std::time::Duration;

use serde::Deserialize;

const REPO_API_URL: &str =
    "https://api.github.com/repos/prfiredragon/arch-update-monitor/releases/latest";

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
