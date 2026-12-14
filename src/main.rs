mod config;
mod history;
mod i18n;
mod managers;
mod models;
mod notify;
mod planner;
mod self_update;
mod ui;

use relm4::RelmApp;

fn main() {
    let args: Vec<String> = std::env::args().collect();

    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!(
            "Update Monitor v{}\n\
             Uso:\n\
               update_monitor                  Abre la interfaz gráfica\n\
               update_monitor --check          Revisa actualizaciones y muestra notificación Wayland\n\
               update_monitor --daemon         Ejecuta en segundo plano (para systemd --user)\n\
               update_monitor --interval MIN   Intervalo en minutos para --daemon (por defecto: 60)",
            env!("CARGO_PKG_VERSION")
        );
        return;
    }

    if args.iter().any(|a| a == "--check") {
        let rt = tokio::runtime::Runtime::new().expect("No se pudo iniciar Tokio");
        rt.block_on(notify::run_check_once());
        return;
    }

    if args.iter().any(|a| a == "--daemon") {
        let interval = args
            .windows(2)
            .find(|w| w[0] == "--interval")
            .and_then(|w| w[1].parse::<u64>().ok())
            .unwrap_or(60);

        let rt = tokio::runtime::Runtime::new().expect("No se pudo iniciar Tokio");
        rt.block_on(notify::run_daemon(interval));
        return;
    }

    let app = RelmApp::new("dev.prfiredragon.ArchUpdateMonitor");
    app.run::<ui::App>(());
}
