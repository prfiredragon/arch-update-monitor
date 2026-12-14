use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use anyhow::{Context, Result};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default)]
    pub blocked_packages: BTreeSet<String>,
}

impl AppConfig {
    pub fn config_path() -> Result<PathBuf> {
        let dirs = ProjectDirs::from("dev", "prfiredragon", "arch-update-monitor")
            .context("No se pudo resolver el directorio XDG de configuración")?;
        Ok(dirs.config_dir().join("config.toml"))
    }

    pub fn load() -> Self {
        let Ok(path) = Self::config_path() else {
            return Self::default();
        };
        let Ok(content) = fs::read_to_string(path) else {
            return Self::default();
        };
        toml::from_str(&content).unwrap_or_default()
    }

    pub fn save(&self) -> Result<()> {
        let path = Self::config_path()?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let content = toml::to_string_pretty(self)?;
        fs::write(path, content)?;
        Ok(())
    }

    pub fn is_blocked(&self, name: &str) -> bool {
        self.blocked_packages.contains(name)
    }

    pub fn block(&mut self, name: &str) -> Result<()> {
        self.blocked_packages.insert(name.to_string());
        self.save()
    }
}
