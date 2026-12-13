pub mod package_row;

use relm4::adw;
use relm4::adw::prelude::*;
use relm4::factory::FactoryVecDeque;
use relm4::prelude::*;

use crate::managers;
use crate::models::{ManagerStatus, PackageUpdate, ScanResult};
use crate::planner::{self, ExecutionSummary, RunnerEvent};
use crate::ui::package_row::{PackageRow, PackageRowInput, PackageRowOutput};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ViewMode {
    List,
    Updating,
    Finished,
}

pub struct App {
    mode: ViewMode,
    scanning: bool,
    status: ManagerStatus,
    errors: Vec<String>,
    packages: FactoryVecDeque<PackageRow>,
    phase_title: String,
    progress_fraction: f64,
    log_buffer: gtk::TextBuffer,
    summary: ExecutionSummary,
}

#[derive(Debug)]
pub enum AppMsg {
    Refresh,
    TogglePackage(DynamicIndex, bool),
    SelectAll,
    DeselectAll,
    UpdateSelected,
    BackToList,
}

#[derive(Debug)]
pub enum AppCmd {
    ScanCompleted(ScanResult),
    Runner(RunnerEvent),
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
            set_default_width: 800,
            set_default_height: 620,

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

                    // Banner de errores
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

                    // Barra superior con gestores detectados y selección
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

                    // Estado: cargando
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

                    // Estado: sin actualizaciones
                    adw::StatusPage {
                        #[watch]
                        set_visible: !model.scanning && model.packages.is_empty(),
                        set_vexpand: true,
                        set_icon_name: Some("emblem-ok-symbolic"),
                        set_title: "Tu sistema está al día",
                        set_description: Some("No se encontraron actualizaciones pendientes."),
                    },

                    // Estado: lista de paquetes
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

                // ==================== VISTA: PROGRESO Y LOGS EN VIVO ====================
                gtk::Box {
                    #[watch]
                    set_visible: model.mode != ViewMode::List,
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

                    // Resumen de fallos al finalizar (en el Paso 3 añadiremos botones de acción aquí)
                    gtk::Label {
                        #[watch]
                        set_visible: model.mode == ViewMode::Finished && !model.summary.failed.is_empty(),
                        #[watch]
                        set_label: &format!(
                            "⚠ {} paquete(s) fallaron tras el reintento final: {}",
                            model.summary.failed.len(),
                            model.summary.failed
                                .iter()
                                .map(|f| f.package.name.as_str())
                                .collect::<Vec<_>>()
                                .join(", ")
                        ),
                        set_halign: gtk::Align::Start,
                        set_wrap: true,
                        add_css_class: "error",
                    },

                    gtk::ScrolledWindow {
                        set_vexpand: true,
                        set_hexpand: true,

                        gtk::TextView {
                            set_buffer: Some(&model.log_buffer),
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

        let model = App {
            mode: ViewMode::List,
            scanning: false,
            status: managers::detect_managers(),
            errors: Vec::new(),
            packages,
            phase_title: String::new(),
            progress_fraction: 0.0,
            log_buffer: gtk::TextBuffer::new(None),
            summary: ExecutionSummary::default(),
        };

        let package_list = model.packages.widget();
        let widgets = view_output!();

        sender.input(AppMsg::Refresh);

        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, sender: ComponentSender<Self>, _root: &Self::Root) {
        match msg {
            AppMsg::Refresh => {
                self.scanning = true;
                self.errors.clear();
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

                let phases = planner::build_plan(selected);
                self.mode = ViewMode::Updating;
                self.progress_fraction = 0.0;
                self.summary = ExecutionSummary::default();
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

                sender.command(|out, _shutdown| async move {
                    planner::execute_plan(phases, move |event| {
                        let _ = out.send(AppCmd::Runner(event));
                    })
                    .await;
                });
            }
            AppMsg::BackToList => {
                self.mode = ViewMode::List;
                sender.input(AppMsg::Refresh);
            }
        }
    }

    fn update_cmd(
        &mut self,
        msg: Self::CommandOutput,
        _sender: ComponentSender<Self>,
        _root: &Self::Root,
    ) {
        match msg {
            AppCmd::ScanCompleted(result) => {
                self.scanning = false;
                self.status = result.status;
                self.errors = result.errors;

                let mut guard = self.packages.guard();
                guard.clear();
                for update in result.updates {
                    guard.push_back(update);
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
                    self.summary = summary;
                    self.mode = ViewMode::Finished;
                }
            },
        }
    }
}
