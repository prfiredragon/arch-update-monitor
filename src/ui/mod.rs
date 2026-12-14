pub mod failed_row;
pub mod package_row;

use relm4::adw;
use relm4::adw::prelude::*;
use relm4::factory::FactoryVecDeque;
use relm4::prelude::*;

use crate::config::AppConfig;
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
}

pub struct App {
    mode: ViewMode,
    scanning: bool,
    config: AppConfig,
    status: ManagerStatus,
    errors: Vec<String>,
    packages: FactoryVecDeque<PackageRow>,
    failed_packages: FactoryVecDeque<FailedRow>,
    phase_title: String,
    progress_fraction: f64,
    log_buffer: gtk::TextBuffer,
    log_view: gtk::TextView,
    log_scrolled: gtk::ScrolledWindow,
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
    SelectAll,
    DeselectAll,
    UpdateSelected,
    SubmitPassword,
    CancelAuth,
    BackToList,
    CloseApp,
    RetryFailed(DynamicIndex),
    BlockFailed(DynamicIndex),
    UninstallFailed(DynamicIndex),
    SelfUpdate,
}

#[derive(Debug)]
pub enum AppCmd {
    ScanCompleted(ScanResult),
    ReleaseChecked(Option<ReleaseInfo>),
    AuthChecked {
        password: String,
        result: Result<(), String>,
    },
    Runner(RunnerEvent),
    SingleActionDone {
        pkg_name: String,
        action: &'static str,
        result: Result<(), String>,
    },
}

impl App {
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
                "Pacman (checkupdates)"
            } else {
                "Pacman (-Qu)"
            });
        }
        if self.status.yay {
            items.push("AUR (yay)");
        }
        if self.status.flatpak {
            items.push("Flatpak");
        }
        if items.is_empty() {
            "Ningún gestor detectado".to_string()
        } else {
            format!("Detectados: {}", items.join(" • "))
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

    fn remove_failed_by_name(&mut self, name: &str) {
        let mut guard = self.failed_packages.guard();
        let pos = guard.iter().position(|r| r.failed.package.name == name);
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
        self.phase_title = format!("Preparando {} fase(s)...", phases.len());

        self.append_log(&format!("Plan generado con {} fase(s):", phases.len()));
        for (i, p) in phases.iter().enumerate() {
            let names = p
                .packages
                .iter()
                .map(|pkg| pkg.name.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            self.append_log(&format!("  {}. {} -> [{}]", i + 1, p.title, names));
        }

        let sudo_password = self.sudo_password.clone();
        sender.command(move |out, _shutdown| async move {
            planner::execute_plan(phases, sudo_password, move |event| {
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
            set_title: Some("Update Monitor"),
            set_default_width: 820,
            set_default_height: 640,

            gtk::Box {
                set_orientation: gtk::Orientation::Vertical,
                set_spacing: 0,

                adw::HeaderBar {
                    pack_start = &gtk::Button {
                        set_icon_name: "view-refresh-symbolic",
                        set_tooltip_text: Some("Buscar actualizaciones"),
                        #[watch]
                        set_visible: model.mode == ViewMode::List,
                        #[watch]
                        set_sensitive: !model.scanning,
                        connect_clicked => AppMsg::Refresh,
                    },

                    pack_start = &gtk::Button {
                        set_label: "Volver y refrescar",
                        #[watch]
                        set_visible: model.mode == ViewMode::Finished,
                        connect_clicked => AppMsg::BackToList,
                    },

                    pack_end = &gtk::Button {
                        set_label: "Cerrar",
                        add_css_class: "suggested-action",
                        #[watch]
                        set_visible: model.mode == ViewMode::Finished,
                        connect_clicked => AppMsg::CloseApp,
                    },

                    pack_end = &gtk::Button {
                        #[watch]
                        set_visible: model.mode == ViewMode::List,
                        #[watch]
                        set_label: &format!("Actualizar ({})", model.selected_count()),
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

                    gtk::Box {
                        #[watch]
                        set_visible: model.new_release.is_some(),
                        set_orientation: gtk::Orientation::Horizontal,
                        set_spacing: 12,
                        set_margin_start: 16,
                        set_margin_end: 16,
                        set_margin_top: 8,

                        gtk::Label {
                            #[watch]
                            set_label: &model
                                .new_release
                                .as_ref()
                                .map(|r| format!("⬆ Nueva versión de Update Monitor disponible: v{}", r.version))
                                .unwrap_or_default(),
                            set_wrap: true,
                            set_hexpand: true,
                            set_halign: gtk::Align::Start,
                            add_css_class: "accent",
                            add_css_class: "caption",
                        },

                        gtk::Button {
                            set_label: "Actualizar app",
                            add_css_class: "suggested-action",
                            connect_clicked => AppMsg::SelfUpdate,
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
                            set_label: "Todos",
                            add_css_class: "flat",
                            #[watch]
                            set_sensitive: !model.scanning && !model.packages.is_empty(),
                            connect_clicked => AppMsg::SelectAll,
                        },

                        gtk::Button {
                            set_label: "Ninguno",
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
                            set_label: "Buscando actualizaciones en Pacman, AUR y Flatpak...",
                            add_css_class: "dim-label",
                        },
                    },

                    adw::StatusPage {
                        #[watch]
                        set_visible: !model.scanning && model.packages.is_empty(),
                        set_vexpand: true,
                        set_icon_name: Some("emblem-ok-symbolic"),
                        set_title: "Tu sistema está al día",
                        set_description: Some("No se encontraron actualizaciones pendientes."),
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
                        set_label: "Se requieren permisos de administrador (sudo)",
                        add_css_class: "title-3",
                    },

                    gtk::Label {
                        set_label: "Ingresa tu contraseña para actualizar paquetes de Pacman / AUR.",
                        add_css_class: "dim-label",
                        set_wrap: true,
                    },

                    #[local_ref]
                    password_entry -> gtk::PasswordEntry {
                        set_show_peek_icon: true,
                        set_placeholder_text: Some("Contraseña de sudo"),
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
                            set_label: "Cancelar",
                            #[watch]
                            set_sensitive: !model.auth_checking,
                            connect_clicked => AppMsg::CancelAuth,
                        },

                        gtk::Button {
                            set_label: "Continuar",
                            add_css_class: "suggested-action",
                            #[watch]
                            set_sensitive: !model.auth_checking,
                            connect_clicked => AppMsg::SubmitPassword,
                        },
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

                    // Panel interactivo de paquetes fallidos (Reintentar / Bloquear / Desinstalar)
                    gtk::Box {
                        #[watch]
                        set_visible: model.mode == ViewMode::Finished && !model.failed_packages.is_empty(),
                        set_orientation: gtk::Orientation::Vertical,
                        set_spacing: 8,

                        gtk::Label {
                            set_label: "Paquetes que fallaron — elige una acción:",
                            set_halign: gtk::Align::Start,
                            add_css_class: "heading",
                            add_css_class: "error",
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
            status: managers::detect_managers(),
            errors: Vec::new(),
            packages,
            failed_packages,
            phase_title: String::new(),
            progress_fraction: 0.0,
            log_buffer,
            log_view,
            log_scrolled,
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
                    self.auth_error = Some("Ingresa tu contraseña.".to_string());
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
                self.mode = ViewMode::List;
                sender.input(AppMsg::Refresh);
            }
            AppMsg::CloseApp => {
                root.close();
            }
            AppMsg::RetryFailed(idx) => {
                let Some(pkg) = self
                    .failed_packages
                    .get(idx.current_index())
                    .map(|r| r.failed.package.clone())
                else {
                    return;
                };
                self.mode = ViewMode::Updating;
                self.phase_title = format!("Reintentando {}...", pkg.name);
                let sudo_password = self.sudo_password.clone();
                sender.command(move |out, _shutdown| async move {
                    let out_clone = out.clone();
                    let res =
                        planner::retry_single_package(&pkg, sudo_password.as_deref(), &move |ev| {
                            let _ = out_clone.send(AppCmd::Runner(ev));
                        })
                        .await;
                    let _ = out.send(AppCmd::SingleActionDone {
                        pkg_name: pkg.name,
                        action: "Reintento",
                        result: res,
                    });
                });
            }
            AppMsg::BlockFailed(idx) => {
                let Some(name) = self
                    .failed_packages
                    .get(idx.current_index())
                    .map(|r| r.failed.package.name.clone())
                else {
                    return;
                };
                match self.config.block(&name) {
                    Ok(()) => {
                        self.append_log(&format!(
                            "🚫 Paquete '{name}' bloqueado en configuración (no se seleccionará automáticamente)."
                        ));
                        self.remove_failed_by_name(&name);
                    }
                    Err(e) => {
                        self.append_log(&format!("⚠ Error guardando bloqueo para '{name}': {e}"));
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
                self.mode = ViewMode::Updating;
                self.phase_title = format!("Desinstalando {}...", pkg.name);
                let sudo_password = self.sudo_password.clone();
                sender.command(move |out, _shutdown| async move {
                    let out_clone = out.clone();
                    let res =
                        planner::uninstall_package(&pkg, sudo_password.as_deref(), &move |ev| {
                            let _ = out_clone.send(AppCmd::Runner(ev));
                        })
                        .await;
                    let _ = out.send(AppCmd::SingleActionDone {
                        pkg_name: pkg.name,
                        action: "Desinstalación",
                        result: res,
                    });
                });
            }
            AppMsg::SelfUpdate => {
                self.mode = ViewMode::Updating;
                self.progress_fraction = 0.5;
                self.failed_packages.guard().clear();
                self.log_buffer.set_text("");
                self.phase_title = "Actualizando Arch Update Monitor...".to_string();

                sender.command(move |out, _shutdown| async move {
                    let out_clone = out.clone();
                    let res = self_update::run_self_update(&move |ev| {
                        let _ = out_clone.send(AppCmd::Runner(ev));
                    })
                    .await;
                    let _ = out.send(AppCmd::SingleActionDone {
                        pkg_name: "Arch Update Monitor".to_string(),
                        action: "Auto-actualización",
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
                    if self.config.is_blocked(&update.name) {
                        update.selected = false;
                        update.warnings.push(WarningKind::Notice(
                            "Bloqueado por el usuario".to_string(),
                        ));
                    }
                    guard.push_back(update);
                }
            }
            AppCmd::ReleaseChecked(release) => {
                self.new_release = release;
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
                    self.phase_title = format!("Fase {index}/{total}: {title}");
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
                        "Completado: {} exitosos, {} fallidos",
                        summary.succeeded.len(),
                        summary.failed.len()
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
                        self.append_log(&format!("✔ {action} de '{pkg_name}' completado."));
                        self.remove_failed_by_name(&pkg_name);
                        self.phase_title = format!("{action} completado: {pkg_name}");
                    }
                    Err(err) => {
                        self.append_log(&format!("✖ Falló {action} de '{pkg_name}': {err}"));
                        self.phase_title = format!("Error en {action}: {pkg_name}");
                    }
                }
            }
        }
    }
}
