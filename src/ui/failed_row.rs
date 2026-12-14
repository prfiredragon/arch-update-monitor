use relm4::adw::prelude::*;
use relm4::prelude::*;

use crate::planner::FailedPackage;

#[derive(Debug)]
pub struct FailedRow {
    pub failed: FailedPackage,
}

#[derive(Debug)]
pub enum FailedRowOutput {
    Retry(DynamicIndex),
    Block(DynamicIndex),
    Uninstall(DynamicIndex),
}

#[relm4::factory(pub)]
impl FactoryComponent for FailedRow {
    type Init = FailedPackage;
    type Input = ();
    type Output = FailedRowOutput;
    type CommandOutput = ();
    type ParentWidget = gtk::ListBox;

    view! {
        #[root]
        gtk::ListBoxRow {
            set_activatable: false,

            gtk::Box {
                set_orientation: gtk::Orientation::Horizontal,
                set_spacing: 12,
                set_margin_all: 10,

                gtk::Box {
                    set_orientation: gtk::Orientation::Vertical,
                    set_spacing: 4,
                    set_hexpand: true,

                    gtk::Box {
                        set_orientation: gtk::Orientation::Horizontal,
                        set_spacing: 8,

                        gtk::Label {
                            set_label: &self.failed.package.name,
                            set_halign: gtk::Align::Start,
                            add_css_class: "heading",
                        },

                        gtk::Label {
                            set_label: &self.failed.package.source.to_string(),
                            add_css_class: "caption",
                            add_css_class: "dim-label",
                        },
                    },

                    gtk::Label {
                        set_label: &self.failed.reason,
                        set_halign: gtk::Align::Start,
                        set_wrap: true,
                        add_css_class: "error",
                        add_css_class: "caption",
                    },
                },

                gtk::Box {
                    set_orientation: gtk::Orientation::Horizontal,
                    set_spacing: 6,
                    set_valign: gtk::Align::Center,

                    gtk::Button {
                        set_label: "Reintentar",
                        set_tooltip_text: Some("Reintentar instalación (con --rebuild en AUR)"),
                        connect_clicked[sender, index] => move |_| {
                            sender.output(FailedRowOutput::Retry(index.clone())).ok();
                        }
                    },

                    gtk::Button {
                        set_label: "Bloquear",
                        set_tooltip_text: Some("Ignorar este paquete en futuras actualizaciones"),
                        connect_clicked[sender, index] => move |_| {
                            sender.output(FailedRowOutput::Block(index.clone())).ok();
                        }
                    },

                    gtk::Button {
                        set_label: "Desinstalar",
                        add_css_class: "destructive-action",
                        set_tooltip_text: Some("Desinstalar el paquete del sistema"),
                        connect_clicked[sender, index] => move |_| {
                            sender.output(FailedRowOutput::Uninstall(index.clone())).ok();
                        }
                    },
                },
            }
        }
    }

    fn init_model(init: Self::Init, _index: &DynamicIndex, _sender: FactorySender<Self>) -> Self {
        Self { failed: init }
    }
}
