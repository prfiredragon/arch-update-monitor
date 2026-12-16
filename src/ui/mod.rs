pub mod failed_row;
pub mod package_row;

use relm4::adw;
use relm4::adw::prelude::*;
use relm4::factory::FactoryVecDeque;
use relm4::prelude::*;

use crate::config::AppConfig;
use crate::history::UpdateHistory;
use crate::i18n::tr;
use crate::managers;
use crate::models::{ManagerStatus, PackageUpdate, ScanResult, Source, WarningKind};
use crate::planner::{self, ExecutionSummary, RunnerEvent};
use crate::self_update::{self, ReleaseInfo};
use crate::ui::failed_row::{FailedRow, FailedRowOutput};
use crate::ui::package_row::{PackageRow, PackageRowInput, PackageRowOutput};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ViewMode {
    List,
    Auth,
    Updating,
    Finished,
    History,
    Pkgbuild,
}

pub struct App {
    mode: ViewMode,
    scanning: bool,
    config: AppConfig,
    history: UpdateHistory,
    status: ManagerStatus,
    errors: Vec<String>,
    packages: FactoryVecDeque<PackageRow>,
    failed_packages: FactoryVecDeque<FailedRow>,
    phase_title: String,
    progress_fraction: f64,
    log_buffer: gtk::TextBuffer,
    log_view: gtk::TextView,
    log_scrolled: gtk::ScrolledWindow,
    history_buffer: gtk::TextBuffer,
    pkgbuild_title: String,
    pkgbuild_buffer: gtk::TextBuffer,
    summary: ExecutionSummary,
    new_release: Option<ReleaseInfo>,
    password_entry: gtk::PasswordEntry,
    auth_error: Option<String>,
    auth_checking: bool,
    sudo_password: Option<String>,
}

#[derive(Debug)]
pub enum AppMsg {
    Refresh,
    TogglePackage(DynamicIndex, bool),
    ViewPkgbuild(String),
    SelectAll,
    DeselectAll,
    UpdateSelected,
    SubmitPassword,
    CancelAuth,
    BackToList,
    OpenHistory,
    ClearHistory,
    CloseApp,
    RetryAllFailed,
    RetryFailed(DynamicIndex),
    BlockFailed(DynamicIndex),
    UninstallFailed(DynamicIndex),
    SelfUpdateBinary,
    SelfUpdateSource,
}

#[derive(Debug)]
pub enum AppCmd {
    ScanCompleted(ScanResult),
    ReleaseChecked(Option<ReleaseInfo>),
    PkgbuildLoaded {
        pkg_name: String,
        content: Result<String, String>,
    },
    AuthChecked {
        password: String,
        result: Result<(), String>,
    },
    Runner(RunnerEvent),
    SingleActionDone {
        pkg_name: String,
        action: String,
        result: Result<(), String>,
    },
}

impl App {
    fn aur_helper_bin(&self) -> String {
        self.status
            .aur_helper
            .map(|h| h.bin().to_string())
            .unwrap_or_else(|| "yay".to_string())
    }

    fn selected_packages(&self) -> Vec<PackageUpdate> {
        self.packages
            .iter()
            .filter(|row| row.update.selected)
            .map(|row| row.update.clone())
            .collect()
    }

    fn selected_count(&self) -> usize {
        self.packages
            .iter()
            .filter(|row| row.update.selected)
            .count()
    }

    fn managers_summary(&self) -> String {
        let mut items = Vec::new();
        if self.status.pacman {
            items.push(if self.status.checkupdates {
                "Pacman (checkupdates)".to_string()
            } else {
                "Pacman (-Qu)".to_string()
            });
        }
        if let Some(helper) = self.status.aur_helper {
            items.push(format!("AUR ({})", helper.bin()));
        }
        if self.status.flatpak {
            items.push("Flatpak".to_string());
        }
        if items.is_empty() {
            tr("Ningún gestor detectado", "No package manager detected").to_string()
        } else {
            format!("{}: {}", tr("Detectados", "Detected"), items.join(" • "))
        }
    }

    fn append_log(&self, line: &str) {
        let mut end = self.log_buffer.end_iter();
        self.log_buffer.insert(&mut end, line);
        self.log_buffer.insert(&mut end, "\n");

        let vadj = self.log_scrolled.vadjustment();
        gtk::glib::idle_add_local_once(move || {
            let bottom = (vadj.upper() - vadj.page_size()).max(0.0);
            vadj.set_value(bottom);
        });
    }

    fn remove_failed_by_target(&mut self, target: &str) {
        let mut guard = self.failed_packages.guard();
        let pos = guard
            .iter()
            .position(|r| r.failed.package.install_target() == target);
        if let Some(pos) = pos {
            guard.remove(pos);
        }
    }

    fn start_update_execution(&mut self, sender: ComponentSender<Self>) {
        let selected = self.selected_packages();
        if selected.is_empty() {
            self.mode = ViewMode::List;
            return;
        }

        let phases = planner::build_plan(selected);
        self.mode = ViewMode::Updating;
        self.progress_fraction = 0.0;
        self.summary = ExecutionSummary::default();
        self.failed_packages.guard().clear();
        self.log_buffer.set_text("");
        self.phase_title = format!(
            "{} {}...",
            tr("Preparando fases:", "Preparing phases:"),
            phases.len()
        );

        self.append_log(&format!(
            "{} ({}):",
            tr("Plan generado", "Generated plan"),
            phases.len()
        ));
        for (i, p) in phases.iter().enumerate() {
            let names = p
                .packages
                .iter()
                .map(|pkg| pkg.install_target())
                .collect::<Vec<_>>()
                .join(", ");
            self.append_log(&format!("  {}. {} -> [{}]", i + 1, p.title, names));
        }

        let sudo_password = self.sudo_password.clone();
        let aur_helper = self.aur_helper_bin();
        sender.command(move |out, _shutdown| async move {
            planner::execute_plan(phases, &aur_helper, sudo_password, move |event| {
                let _ = out.send(AppCmd::Runner(event));
            })
            .await;
        });
    }
}

#[relm4::component(pub)]
impl Component for App {
    type Init = ();
    type Input = AppMsg;
    type Output = ();
    type CommandOutput = AppCmd;

    view! {
        adw::ApplicationWindow {
            set_title: Some("Arch Update Monitor"),
            set_default_width: 840,
            set_default_height: 650,

            gtk::Box {
                set_orientation: gtk::Orientation::Vertical,
                set_spacing: 0,

                adw::HeaderBar {
                    pack_start = &gtk::Button {
                        set_icon_name: "view-refresh-symbolic",
                        set_tooltip_text: Some(tr("Buscar actualizaciones", "Check for updates")),
                        #[watch]
                        set_visible: model.mode == ViewMode::List,
                        #[watch]
                        set_sensitive: !model.scanning,
                        connect_clicked => AppMsg::Refresh,
                    },

                    pack_start = &gtk::Button {
                        set_label: tr("Historial", "History"),
                        #[watch]
                        set_visible: model.mode == ViewMode::List,
                        connect_clicked => AppMsg::OpenHistory,
                    },

                    pack_start = &gtk::Button {
                        set_label: tr("Volver", "Back"),
                        #[watch]
                        set_visible: matches!(model.mode, ViewMode::Finished | ViewMode::History | ViewMode::Pkgbuild),
                        connect_clicked => AppMsg::BackToList,
                    },

                    pack_end = &gtk::Button {
                        set_label: tr("Borrar historial", "Clear history"),
                        add_css_class: "destructive-action",
                        #[watch]
                        set_visible: model.mode == ViewMode::History && !model.history.entries.is_empty(),
                        connect_clicked => AppMsg::ClearHistory,
                    },

                    pack_end = &gtk::Button {
                        set_label: tr("Cerrar", "Close"),
                        add_css_class: "suggested-action",
                        #[watch]
                        set_visible: model.mode == ViewMode::Finished,
                        connect_clicked => AppMsg::CloseApp,
                    },

                    pack_end = &gtk::Button {
                        #[watch]
                        set_visible: model.mode == ViewMode::List,
                        #[watch]
                        set_label: &format!("{} ({})", tr("Actualizar", "Update"), model.selected_count()),
                        add_css_class: "suggested-action",
                        #[watch]
                        set_sensitive: !model.scanning && model.selected_count() > 0,
                        connect_clicked => AppMsg::UpdateSelected,
                    },
                },

                // ==================== VISTA: LISTA DE PAQUETES ====================
                gtk::Box {
                    #[watch]
                    set_visible: model.mode == ViewMode::List,
                    set_orientation: gtk::Orientation::Vertical,
                    set_vexpand: true,

                    // Banner de nueva versión en GitHub con 2 botones (Binario / Código)
                    gtk::Box {
                        #[watch]
                        set_visible: model.new_release.is_some(),
                        set_orientation: gtk::Orientation::Horizontal,
                        set_spacing: 8,
                        set_margin_start: 16,
                        set_margin_end: 16,
                        set_margin_top: 8,

                        gtk::Label {
                            #[watch]
                            set_label: &model
                                .new_release
                                .as_ref()
                                .map(|r| format!(
                                    "⬆ {}: v{}",
                                    tr("Nueva versión disponible", "New version available"),
                                    r.version
                                ))
                                .unwrap_or_default(),
                            set_wrap: true,
                            set_hexpand: true,
                            set_halign: gtk::Align::Start,
                            add_css_class: "accent",
                            add_css_class: "caption",
                        },

                        gtk::Button {
                            set_label: tr("Actualizar de binario", "Update from binary"),
                            add_css_class: "suggested-action",
                            #[watch]
                            set_visible: model
                                .new_release
                                .as_ref()
                                .and_then(|r| r.binary_url.as_ref())
                                .is_some(),
                            connect_clicked => AppMsg::SelfUpdateBinary,
                        },

                        gtk::Button {
                            set_label: tr("Actualizar de código", "Update from source"),
                            connect_clicked => AppMsg::SelfUpdateSource,
                        },
                    },

                    gtk::Box {
                        #[watch]
                        set_visible: !model.errors.is_empty(),
                        set_margin_start: 16,
                        set_margin_end: 16,
                        set_margin_top: 8,

                        gtk::Label {
                            #[watch]
                            set_label: &format!("⚠ {}", model.errors.join(" | ")),
                            set_wrap: true,
                            set_halign: gtk::Align::Start,
                            add_css_class: "error",
                        },
                    },

                    gtk::Box {
                        set_orientation: gtk::Orientation::Horizontal,
                        set_spacing: 8,
                        set_margin_start: 16,
                        set_margin_end: 16,
                        set_margin_top: 10,
                        set_margin_bottom: 10,

                        gtk::Label {
                            #[watch]
                            set_label: &model.managers_summary(),
                            set_halign: gtk::Align::Start,
                            set_hexpand: true,
                            add_css_class: "dim-label",
                            add_css_class: "caption",
                        },

                        gtk::Button {
                            set_label: tr("Todos", "All"),
                            add_css_class: "flat",
                            #[watch]
                            set_sensitive: !model.scanning && !model.packages.is_empty(),
                            connect_clicked => AppMsg::SelectAll,
                        },

                        gtk::Button {
                            set_label: tr("Ninguno", "None"),
                            add_css_class: "flat",
                            #[watch]
                            set_sensitive: !model.scanning && !model.packages.is_empty(),
                            connect_clicked => AppMsg::DeselectAll,
                        },
                    },

                    gtk::Separator {
                        set_orientation: gtk::Orientation::Horizontal,
                    },

                    gtk::Box {
                        #[watch]
                        set_visible: model.scanning,
                        set_orientation: gtk::Orientation::Vertical,
                        set_valign: gtk::Align::Center,
                        set_vexpand: true,
                        set_spacing: 12,

                        gtk::Spinner {
                            set_spinning: true,
                            set_width_request: 36,
                            set_height_request: 36,
                        },

                        gtk::Label {
                            set_label: tr(
                                "Buscando actualizaciones en Pacman, AUR y Flatpak...",
                                "Checking for updates in Pacman, AUR and Flatpak...",
                            ),
                            add_css_class: "dim-label",
                        },
                    },

                    adw::StatusPage {
                        #[watch]
                        set_visible: !model.scanning && model.packages.is_empty(),
                        set_vexpand: true,
                        set_icon_name: Some("emblem-ok-symbolic"),
                        set_title: tr("Tu sistema está al día", "Your system is up to date"),
                        set_description: Some(tr(
                            "No se encontraron actualizaciones pendientes.",
                            "No pending updates were found.",
                        )),
                    },

                    gtk::ScrolledWindow {
                        #[watch]
                        set_visible: !model.scanning && !model.packages.is_empty(),
                        set_vexpand: true,
                        set_hscrollbar_policy: gtk::PolicyType::Never,

                        #[local_ref]
                        package_list -> gtk::ListBox {
                            set_selection_mode: gtk::SelectionMode::None,
                            add_css_class: "boxed-list",
                            set_margin_all: 16,
                        }
                    },
                },

                // ==================== VISTA: AUTENTICACIÓN SUDO ====================
                gtk::Box {
                    #[watch]
                    set_visible: model.mode == ViewMode::Auth,
                    set_orientation: gtk::Orientation::Vertical,
                    set_valign: gtk::Align::Center,
                    set_halign: gtk::Align::Center,
                    set_vexpand: true,
                    set_spacing: 14,
                    set_width_request: 380,

                    gtk::Label {
                        set_label: tr(
                            "Se requieren permisos de administrador (sudo)",
                            "Administrator privileges required (sudo)",
                        ),
                        add_css_class: "title-3",
                    },

                    gtk::Label {
                        set_label: tr(
                            "Ingresa tu contraseña para actualizar paquetes de Pacman / AUR.",
                            "Enter your password to update Pacman / AUR packages.",
                        ),
                        add_css_class: "dim-label",
                        set_wrap: true,
                    },

                    #[local_ref]
                    password_entry -> gtk::PasswordEntry {
                        set_show_peek_icon: true,
                        set_placeholder_text: Some(tr("Contraseña de sudo", "Sudo password")),
                        #[watch]
                        set_sensitive: !model.auth_checking,
                        connect_activate => AppMsg::SubmitPassword,
                    },

                    gtk::Label {
                        #[watch]
                        set_visible: model.auth_error.is_some(),
                        #[watch]
                        set_label: model.auth_error.as_deref().unwrap_or(""),
                        add_css_class: "error",
                        add_css_class: "caption",
                    },

                    gtk::Box {
                        set_orientation: gtk::Orientation::Horizontal,
                        set_spacing: 10,
                        set_halign: gtk::Align::End,

                        gtk::Button {
                            set_label: tr("Cancelar", "Cancel"),
                            #[watch]
                            set_sensitive: !model.auth_checking,
                            connect_clicked => AppMsg::CancelAuth,
                        },

                        gtk::Button {
                            set_label: tr("Continuar", "Continue"),
                            add_css_class: "suggested-action",
                            #[watch]
                            set_sensitive: !model.auth_checking,
                            connect_clicked => AppMsg::SubmitPassword,
                        },
                    },
                },

                // ==================== VISTA: HISTORIAL ====================
                gtk::Box {
                    #[watch]
                    set_visible: model.mode == ViewMode::History,
                    set_orientation: gtk::Orientation::Vertical,
                    set_vexpand: true,
                    set_spacing: 12,
                    set_margin_all: 16,

                    gtk::Label {
                        set_label: tr("Historial de actualizaciones", "Update History"),
                        set_halign: gtk::Align::Start,
                        add_css_class: "title-3",
                    },

                    gtk::ScrolledWindow {
                        set_vexpand: true,
                        set_hexpand: true,

                        gtk::TextView {
                            set_buffer: Some(&model.history_buffer),
                            set_editable: false,
                            set_cursor_visible: false,
                            set_monospace: true,
                            set_wrap_mode: gtk::WrapMode::WordChar,
                            set_top_margin: 8,
                            set_bottom_margin: 8,
                            set_left_margin: 8,
                            set_right_margin: 8,
                        }
                    },
                },

                // ==================== VISTA: VISOR DE PKGBUILD ====================
                gtk::Box {
                    #[watch]
                    set_visible: model.mode == ViewMode::Pkgbuild,
                    set_orientation: gtk::Orientation::Vertical,
                    set_vexpand: true,
                    set_spacing: 12,
                    set_margin_all: 16,

                    gtk::Label {
                        #[watch]
                        set_label: &model.pkgbuild_title,
                        set_halign: gtk::Align::Start,
                        add_css_class: "title-3",
                    },

                    gtk::ScrolledWindow {
                        set_vexpand: true,
                        set_hexpand: true,

                        gtk::TextView {
                            set_buffer: Some(&model.pkgbuild_buffer),
                            set_editable: false,
                            set_cursor_visible: false,
                            set_monospace: true,
                            set_wrap_mode: gtk::WrapMode::None,
                            set_top_margin: 8,
                            set_bottom_margin: 8,
                            set_left_margin: 8,
                            set_right_margin: 8,
                        }
                    },
                },

                // ==================== VISTA: PROGRESO, LOGS Y FALLOS ====================
                gtk::Box {
                    #[watch]
                    set_visible: model.mode == ViewMode::Updating || model.mode == ViewMode::Finished,
                    set_orientation: gtk::Orientation::Vertical,
                    set_vexpand: true,
                    set_spacing: 12,
                    set_margin_all: 16,

                    gtk::Label {
                        #[watch]
                        set_label: &model.phase_title,
                        set_halign: gtk::Align::Start,
                        add_css_class: "title-3",
                    },

                    gtk::ProgressBar {
                        #[watch]
                        set_fraction: model.progress_fraction,
                        set_show_text: true,
                    },

                    gtk::Box {
                        #[watch]
                        set_visible: model.mode == ViewMode::Finished && !model.failed_packages.is_empty(),
                        set_orientation: gtk::Orientation::Vertical,
                        set_spacing: 8,

                        gtk::Box {
                            set_orientation: gtk::Orientation::Horizontal,
                            set_spacing: 8,

                            gtk::Label {
                                set_label: tr(
                                    "Paquetes que fallaron — elige una acción:",
                                    "Failed packages — choose an action:",
                                ),
                                set_halign: gtk::Align::Start,
                                set_hexpand: true,
                                add_css_class: "heading",
                                add_css_class: "error",
                            },

                            gtk::Button {
                                set_label: tr("Reintentar todos", "Retry all"),
                                add_css_class: "suggested-action",
                                connect_clicked => AppMsg::RetryAllFailed,
                            },
                        },

                        #[local_ref]
                        failed_list -> gtk::ListBox {
                            set_selection_mode: gtk::SelectionMode::None,
                            add_css_class: "boxed-list",
                        },
                    },

                    #[local_ref]
                    log_scrolled -> gtk::ScrolledWindow {
                        set_vexpand: true,
                        set_hexpand: true,

                        #[local_ref]
                        log_view -> gtk::TextView {
                            set_editable: false,
                            set_cursor_visible: false,
                            set_monospace: true,
                            set_wrap_mode: gtk::WrapMode::WordChar,
                            set_top_margin: 8,
                            set_bottom_margin: 8,
                            set_left_margin: 8,
                            set_right_margin: 8,
                        }
                    },
                },
            }
        }
    }

    fn init(
        _init: Self::Init,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let packages = FactoryVecDeque::builder()
            .launch(gtk::ListBox::default())
            .forward(sender.input_sender(), |output| match output {
                PackageRowOutput::Toggled(idx, active) => AppMsg::TogglePackage(idx, active),
                PackageRowOutput::ViewPkgbuild(name) => AppMsg::ViewPkgbuild(name),
            });

        let failed_packages = FactoryVecDeque::builder()
            .launch(gtk::ListBox::default())
            .forward(sender.input_sender(), |output| match output {
                FailedRowOutput::Retry(idx) => AppMsg::RetryFailed(idx),
                FailedRowOutput::Block(idx) => AppMsg::BlockFailed(idx),
                FailedRowOutput::Uninstall(idx) => AppMsg::UninstallFailed(idx),
            });

        let log_buffer = gtk::TextBuffer::new(None);
        let log_view = gtk::TextView::with_buffer(&log_buffer);
        let log_scrolled = gtk::ScrolledWindow::new();
        log_scrolled.vadjustment().connect_changed(|adj| {
            let bottom = (adj.upper() - adj.page_size()).max(0.0);
            adj.set_value(bottom);
        });
        let password_entry = gtk::PasswordEntry::new();

        let model = App {
            mode: ViewMode::List,
            scanning: false,
            config: AppConfig::load(),
            history: UpdateHistory::load(),
            status: managers::detect_managers(),
            errors: Vec::new(),
            packages,
            failed_packages,
            phase_title: String::new(),
            progress_fraction: 0.0,
            log_buffer,
            log_view,
            log_scrolled,
            history_buffer: gtk::TextBuffer::new(None),
            pkgbuild_title: String::new(),
            pkgbuild_buffer: gtk::TextBuffer::new(None),
            summary: ExecutionSummary::default(),
            new_release: None,
            password_entry,
            auth_error: None,
            auth_checking: false,
            sudo_password: None,
        };

        let package_list = model.packages.widget();
        let failed_list = model.failed_packages.widget();
        let log_view = &model.log_view;
        let log_scrolled = &model.log_scrolled;
        let password_entry = &model.password_entry;
        let widgets = view_output!();

        sender.input(AppMsg::Refresh);
        sender.oneshot_command(async {
            AppCmd::ReleaseChecked(self_update::check_latest_release().await)
        });

        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, sender: ComponentSender<Self>, root: &Self::Root) {
        match msg {
            AppMsg::Refresh => {
                self.scanning = true;
                self.errors.clear();
                self.config = AppConfig::load();
                sender.oneshot_command(async {
                    let result = managers::scan_all().await;
                    AppCmd::ScanCompleted(result)
                });
            }
            AppMsg::TogglePackage(idx, active) => {
                if let Some(row) = self.packages.guard().get_mut(idx.current_index()) {
                    row.update.selected = active;
                }
            }
            AppMsg::ViewPkgbuild(pkg_name) => {
                self.pkgbuild_title = format!("PKGBUILD — {pkg_name}");
                self.pkgbuild_buffer.set_text(tr(
                    "Descargando PKGBUILD desde AUR...",
                    "Fetching PKGBUILD from AUR...",
                ));
                self.mode = ViewMode::Pkgbuild;
                sender.oneshot_command(async move {
                    let content = managers::yay::fetch_pkgbuild(&pkg_name)
                        .await
                        .map_err(|e| e.to_string());
                    AppCmd::PkgbuildLoaded { pkg_name, content }
                });
            }
            AppMsg::SelectAll => {
                self.packages.broadcast(PackageRowInput::SetSelected(true));
            }
            AppMsg::DeselectAll => {
                self.packages.broadcast(PackageRowInput::SetSelected(false));
            }
            AppMsg::UpdateSelected => {
                let selected = self.selected_packages();
                if selected.is_empty() {
                    return;
                }

                let needs_sudo = selected
                    .iter()
                    .any(|p| matches!(p.source, Source::Pacman | Source::Aur));

                if needs_sudo && self.sudo_password.is_none() {
                    self.auth_error = None;
                    self.auth_checking = false;
                    self.password_entry.set_text("");
                    self.mode = ViewMode::Auth;
                    self.password_entry.grab_focus();
                } else {
                    self.start_update_execution(sender);
                }
            }
            AppMsg::SubmitPassword => {
                let password = self.password_entry.text().to_string();
                if password.is_empty() {
                    self.auth_error = Some(
                        tr("Ingresa tu contraseña.", "Please enter your password.").to_string(),
                    );
                    return;
                }
                self.auth_checking = true;
                self.auth_error = None;
                sender.oneshot_command(async move {
                    let result = planner::validate_sudo(&password).await;
                    AppCmd::AuthChecked { password, result }
                });
            }
            AppMsg::CancelAuth => {
                self.password_entry.set_text("");
                self.auth_error = None;
                self.mode = ViewMode::List;
            }
            AppMsg::BackToList => {
                let should_refresh = self.mode == ViewMode::Finished;
                self.mode = ViewMode::List;
                if should_refresh {
                    sender.input(AppMsg::Refresh);
                }
            }
            AppMsg::OpenHistory => {
                self.history = UpdateHistory::load();
                self.history_buffer.set_text(&self.history.format_text());
                self.mode = ViewMode::History;
            }
            AppMsg::ClearHistory => {
                let _ = self.history.clear();
                self.history_buffer.set_text(&self.history.format_text());
            }
            AppMsg::CloseApp => {
                root.close();
            }
            AppMsg::RetryAllFailed => {
                let failed: Vec<PackageUpdate> = self
                    .failed_packages
                    .iter()
                    .map(|r| r.failed.package.clone())
                    .collect();
                if failed.is_empty() {
                    return;
                }

                let phases = planner::build_plan(failed);
                self.mode = ViewMode::Updating;
                self.progress_fraction = 0.0;
                self.summary = ExecutionSummary::default();
                self.failed_packages.guard().clear();
                self.phase_title = format!(
                    "{} ({})...",
                    tr("Reintentando todos", "Retrying all"),
                    phases.len()
                );

                let sudo_password = self.sudo_password.clone();
                let aur_helper = self.aur_helper_bin();
                sender.command(move |out, _shutdown| async move {
                    planner::execute_plan(phases, &aur_helper, sudo_password, move |event| {
                        let _ = out.send(AppCmd::Runner(event));
                    })
                    .await;
                });
            }
            AppMsg::RetryFailed(idx) => {
                let Some(pkg) = self
                    .failed_packages
                    .get(idx.current_index())
                    .map(|r| r.failed.package.clone())
                else {
                    return;
                };
                let target = pkg.install_target().to_string();
                self.mode = ViewMode::Updating;
                self.phase_title = format!("{} {target}...", tr("Reintentando", "Retrying"));
                let sudo_password = self.sudo_password.clone();
                let aur_helper = self.aur_helper_bin();
                sender.command(move |out, _shutdown| async move {
                    let out_clone = out.clone();
                    let res = planner::retry_single_package(
                        &pkg,
                        &aur_helper,
                        sudo_password.as_deref(),
                        &move |ev| {
                            let _ = out_clone.send(AppCmd::Runner(ev));
                        },
                    )
                    .await;
                    let _ = out.send(AppCmd::SingleActionDone {
                        pkg_name: target,
                        action: tr("Reintento", "Retry").to_string(),
                        result: res,
                    });
                });
            }
            AppMsg::BlockFailed(idx) => {
                let Some(target) = self
                    .failed_packages
                    .get(idx.current_index())
                    .map(|r| r.failed.package.install_target().to_string())
                else {
                    return;
                };
                match self.config.block(&target) {
                    Ok(()) => {
                        self.append_log(&format!(
                            "🚫 '{target}' {}.",
                            tr("bloqueado en configuración", "blocked in config")
                        ));
                        self.remove_failed_by_target(&target);
                    }
                    Err(e) => {
                        self.append_log(&format!("⚠ Error: {e}"));
                    }
                }
            }
            AppMsg::UninstallFailed(idx) => {
                let Some(pkg) = self
                    .failed_packages
                    .get(idx.current_index())
                    .map(|r| r.failed.package.clone())
                else {
                    return;
                };
                let target = pkg.install_target().to_string();
                self.mode = ViewMode::Updating;
                self.phase_title = format!("{} {target}...", tr("Desinstalando", "Uninstalling"));
                let sudo_password = self.sudo_password.clone();
                sender.command(move |out, _shutdown| async move {
                    let out_clone = out.clone();
                    let res =
                        planner::uninstall_package(&pkg, sudo_password.as_deref(), &move |ev| {
                            let _ = out_clone.send(AppCmd::Runner(ev));
                        })
                        .await;
                    let _ = out.send(AppCmd::SingleActionDone {
                        pkg_name: target,
                        action: tr("Desinstalación", "Uninstall").to_string(),
                        result: res,
                    });
                });
            }
            AppMsg::SelfUpdateBinary => {
                let Some(url) = self.new_release.as_ref().and_then(|r| r.binary_url.clone()) else {
                    return;
                };
                self.mode = ViewMode::Updating;
                self.progress_fraction = 0.5;
                self.failed_packages.guard().clear();
                self.log_buffer.set_text("");
                self.phase_title = tr(
                    "Actualizando desde binario...",
                    "Updating from prebuilt binary...",
                )
                .to_string();

                sender.command(move |out, _shutdown| async move {
                    let out_clone = out.clone();
                    let res = self_update::run_binary_update(&url, &move |ev| {
                        let _ = out_clone.send(AppCmd::Runner(ev));
                    })
                    .await;
                    let _ = out.send(AppCmd::SingleActionDone {
                        pkg_name: "Arch Update Monitor".to_string(),
                        action: tr("Actualización de binario", "Binary update").to_string(),
                        result: res,
                    });
                });
            }
            AppMsg::SelfUpdateSource => {
                self.mode = ViewMode::Updating;
                self.progress_fraction = 0.5;
                self.failed_packages.guard().clear();
                self.log_buffer.set_text("");
                self.phase_title = tr(
                    "Compilando actualización desde código...",
                    "Building update from source...",
                )
                .to_string();

                sender.command(move |out, _shutdown| async move {
                    let out_clone = out.clone();
                    let res = self_update::run_source_update(&move |ev| {
                        let _ = out_clone.send(AppCmd::Runner(ev));
                    })
                    .await;
                    let _ = out.send(AppCmd::SingleActionDone {
                        pkg_name: "Arch Update Monitor".to_string(),
                        action: tr("Actualización de código", "Source update").to_string(),
                        result: res,
                    });
                });
            }
        }
    }

    fn update_cmd(
        &mut self,
        msg: Self::CommandOutput,
        sender: ComponentSender<Self>,
        _root: &Self::Root,
    ) {
        match msg {
            AppCmd::ScanCompleted(result) => {
                self.scanning = false;
                self.status = result.status;
                self.errors = result.errors;

                let mut guard = self.packages.guard();
                guard.clear();
                for mut update in result.updates {
                    if self.config.is_blocked(update.install_target())
                        || self.config.is_blocked(&update.name)
                    {
                        update.selected = false;
                        update.warnings.push(WarningKind::Notice(
                            tr("Bloqueado por el usuario", "Blocked by user").to_string(),
                        ));
                    }
                    guard.push_back(update);
                }
            }
            AppCmd::ReleaseChecked(release) => {
                self.new_release = release;
            }
            AppCmd::PkgbuildLoaded { pkg_name, content } => {
                self.pkgbuild_title = format!("PKGBUILD — {pkg_name}");
                match content {
                    Ok(text) => self.pkgbuild_buffer.set_text(&text),
                    Err(err) => self.pkgbuild_buffer.set_text(&format!("Error: {err}")),
                }
            }
            AppCmd::AuthChecked { password, result } => {
                self.auth_checking = false;
                match result {
                    Ok(()) => {
                        self.password_entry.set_text("");
                        self.sudo_password = Some(password);
                        self.start_update_execution(sender);
                    }
                    Err(err) => {
                        self.auth_error = Some(err);
                        self.password_entry.set_text("");
                        self.password_entry.grab_focus();
                    }
                }
            }
            AppCmd::Runner(event) => match event {
                RunnerEvent::PhaseStarted {
                    index,
                    total,
                    title,
                } => {
                    self.phase_title = format!("{} {index}/{total}: {title}", tr("Fase", "Phase"));
                    if total > 0 {
                        self.progress_fraction = (index.saturating_sub(1) as f64) / (total as f64);
                    }
                }
                RunnerEvent::LogLine(line) => {
                    self.append_log(&line);
                }
                RunnerEvent::Finished(summary) => {
                    self.progress_fraction = 1.0;
                    self.phase_title = format!(
                        "{}: {} {}, {} {}",
                        tr("Completado", "Completed"),
                        summary.succeeded.len(),
                        tr("exitosos", "succeeded"),
                        summary.failed.len(),
                        tr("fallidos", "failed"),
                    );
                    let _ = self.history.record(
                        summary
                            .succeeded
                            .iter()
                            .map(|p| p.install_target().to_string())
                            .collect(),
                        summary
                            .failed
                            .iter()
                            .map(|f| f.package.install_target().to_string())
                            .collect(),
                    );
                    {
                        let mut guard = self.failed_packages.guard();
                        guard.clear();
                        for failed in &summary.failed {
                            guard.push_back(failed.clone());
                        }
                    }
                    self.summary = summary;
                    self.mode = ViewMode::Finished;
                }
            },
            AppCmd::SingleActionDone {
                pkg_name,
                action,
                result,
            } => {
                self.progress_fraction = 1.0;
                self.mode = ViewMode::Finished;
                match result {
                    Ok(()) => {
                        self.append_log(&format!("✔ {action} ({pkg_name}) OK."));
                        self.remove_failed_by_target(&pkg_name);
                        self.phase_title = format!("{action}: {pkg_name}");
                    }
                    Err(err) => {
                        self.append_log(&format!("✖ {action} ({pkg_name}): {err}"));
                        self.phase_title = format!("Error — {action}: {pkg_name}");
                    }
                }
            }
        }
    }
}
