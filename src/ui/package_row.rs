use relm4::adw::prelude::*;
use relm4::prelude::*;

use crate::models::{PackageUpdate, Source};

#[derive(Debug)]
pub struct PackageRow {
    pub update: PackageUpdate,
}

#[derive(Debug, Clone)]
pub enum PackageRowInput {
    SetSelected(bool),
}

#[derive(Debug)]
pub enum PackageRowOutput {
    Toggled(DynamicIndex, bool),
    ViewPkgbuild(String),
}

#[relm4::factory(pub)]
impl FactoryComponent for PackageRow {
    type Init = PackageUpdate;
    type Input = PackageRowInput;
    type Output = PackageRowOutput;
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

                gtk::CheckButton {
                    #[watch]
                    set_active: self.update.selected,
                    connect_toggled[sender, index] => move |btn| {
                        sender.output(PackageRowOutput::Toggled(index.clone(), btn.is_active())).ok();
                    }
                },

                gtk::Box {
                    set_orientation: gtk::Orientation::Vertical,
                    set_spacing: 4,
                    set_hexpand: true,

                    gtk::Box {
                        set_orientation: gtk::Orientation::Horizontal,
                        set_spacing: 8,

                        gtk::Label {
                            set_label: &self.update.name,
                            set_halign: gtk::Align::Start,
                            add_css_class: "heading",
                        },

                        gtk::Label {
                            set_label: &self.update.source.to_string(),
                            add_css_class: "caption",
                            add_css_class: match self.update.source {
                                Source::Pacman => "accent",
                                Source::Aur => "warning",
                                Source::Flatpak => "success",
                            },
                        },
                    },

                    gtk::Label {
                        set_label: &format!("{} → {}", self.update.current_version, self.update.new_version),
                        set_halign: gtk::Align::Start,
                        add_css_class: "dim-label",
                        add_css_class: "caption",
                    },

                    gtk::Label {
                        set_visible: !self.update.warnings.is_empty(),
                        set_label: &self.update.warnings
                            .iter()
                            .map(|w| format!("⚠ {}", w.label()))
                            .collect::<Vec<_>>()
                            .join("  •  "),
                        set_halign: gtk::Align::Start,
                        set_wrap: true,
                        add_css_class: if self.update.warnings.iter().any(|w| w.is_critical()) {
                            "error"
                        } else {
                            "warning"
                        },
                        add_css_class: "caption",
                    },
                },

                gtk::Button {
                    set_visible: self.update.source == Source::Aur,
                    set_label: "PKGBUILD",
                    set_valign: gtk::Align::Center,
                    add_css_class: "flat",
                    connect_clicked[sender, name = self.update.name.clone()] => move |_| {
                        sender.output(PackageRowOutput::ViewPkgbuild(name.clone())).ok();
                    }
                },
            }
        }
    }

    fn init_model(init: Self::Init, _index: &DynamicIndex, _sender: FactorySender<Self>) -> Self {
        Self { update: init }
    }

    fn update(&mut self, msg: Self::Input, _sender: FactorySender<Self>) {
        match msg {
            PackageRowInput::SetSelected(selected) => {
                self.update.selected = selected;
            }
        }
    }
}
