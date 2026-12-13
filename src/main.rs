mod managers;
mod models;
mod planner;
mod ui;

use relm4::RelmApp;

fn main() {
    let app = RelmApp::new("dev.robert.UpdateMonitor");
    app.run::<ui::App>(());
}
