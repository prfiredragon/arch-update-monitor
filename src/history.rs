use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub timestamp: u64,
    pub succeeded: Vec<String>,
    pub failed: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpdateHistory {
    #[serde(default)]
    pub entries: Vec<HistoryEntry>,
}

impl UpdateHistory {
    pub fn history_path() -> Result<PathBuf> {
        let dirs = ProjectDirs::from("dev", "prfiredragon", "arch-update-monitor")
            .context("No se pudo resolver el directorio XDG")?;
        Ok(dirs.data_local_dir().join("history.json"))
    }

    pub fn load() -> Self {
        let Ok(path) = Self::history_path() else {
            return Self::default();
        };
        let Ok(content) = fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&content).unwrap_or_default()
    }

    pub fn save(&self) -> Result<()> {
        let path = Self::history_path()?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let content = serde_json::to_string_pretty(self)?;
        fs::write(path, content)?;
        Ok(())
    }

    pub fn record(&mut self, succeeded: Vec<String>, failed: Vec<String>) -> Result<()> {
        if succeeded.is_empty() && failed.is_empty() {
            return Ok(());
        }
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        self.entries.insert(
            0,
            HistoryEntry {
                timestamp,
                succeeded,
                failed,
            },
        );
        // Mantener un máximo razonable de 100 entradas
        self.entries.truncate(100);
        self.save()
    }

    pub fn clear(&mut self) -> Result<()> {
        self.entries.clear();
        self.save()
    }

    pub fn format_text(&self) -> String {
        if self.entries.is_empty() {
            return crate::i18n::tr(
                "No hay actualizaciones registradas en el historial.",
                "No updates recorded in history yet.",
            )
            .to_string();
        }

        let mut out = String::new();
        for (i, entry) in self.entries.iter().enumerate() {
            out.push_str(&format!(
                "#{}  (epoch {})\n",
                self.entries.len() - i,
                entry.timestamp
            ));
            if !entry.succeeded.is_empty() {
                out.push_str(&format!(
                    "  ✔ {}: {}\n",
                    crate::i18n::tr("Actualizados", "Updated"),
                    entry.succeeded.join(", ")
                ));
            }
            if !entry.failed.is_empty() {
                out.push_str(&format!(
                    "  ✖ {}: {}\n",
                    crate::i18n::tr("Fallidos", "Failed"),
                    entry.failed.join(", ")
                ));
            }
            out.push('\n');
        }
        out
    }
}
