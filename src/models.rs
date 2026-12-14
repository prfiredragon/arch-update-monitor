use std::fmt;

use crate::i18n::tr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Source {
    Pacman,
    Aur,
    Flatpak,
}

impl fmt::Display for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Source::Pacman => write!(f, "Pacman"),
            Source::Aur => write!(f, "AUR"),
            Source::Flatpak => write!(f, "Flatpak"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WarningKind {
    OutOfDate,
    Orphaned,
    SecurityAdvisory {
        id: String,
        severity: String,
        kind: String,
    },
    Notice(String),
}

impl WarningKind {
    pub fn label(&self) -> String {
        match self {
            WarningKind::OutOfDate => tr("Obsoleto en AUR", "Out-of-date in AUR").to_string(),
            WarningKind::Orphaned => tr("Huérfano en AUR", "Orphaned in AUR").to_string(),
            WarningKind::SecurityAdvisory { id, severity, kind } => {
                format!("{} [{severity}] {id}: {kind}", tr("Seguridad", "Security"))
            }
            WarningKind::Notice(msg) => msg.clone(),
        }
    }

    pub fn is_critical(&self) -> bool {
        matches!(self, WarningKind::SecurityAdvisory { .. })
    }
}

#[derive(Debug, Clone)]
pub struct PackageUpdate {
    pub name: String,
    /// Identificador exacto para comandos (ej. `app.id//branch` en Flatpak cuando hay varias ramas).
    pub target_ref: Option<String>,
    pub current_version: String,
    pub new_version: String,
    pub source: Source,
    pub selected: bool,
    pub warnings: Vec<WarningKind>,
    pub depends: Vec<String>,
    pub make_depends: Vec<String>,
}

impl PackageUpdate {
    /// Identificador único para instalación/desinstalación y bloqueo.
    pub fn install_target(&self) -> &str {
        self.target_ref.as_deref().unwrap_or(&self.name)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AurHelper {
    Yay,
    Paru,
}

impl AurHelper {
    pub fn bin(&self) -> &'static str {
        match self {
            AurHelper::Yay => "yay",
            AurHelper::Paru => "paru",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ManagerStatus {
    pub pacman: bool,
    pub checkupdates: bool,
    pub aur_helper: Option<AurHelper>,
    pub flatpak: bool,
}

#[derive(Debug, Clone, Default)]
pub struct ScanResult {
    pub status: ManagerStatus,
    pub updates: Vec<PackageUpdate>,
    pub errors: Vec<String>,
}
