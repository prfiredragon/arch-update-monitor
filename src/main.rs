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
            "Arch Update Monitor v{}\n{}",
            env!("CARGO_PKG_VERSION"),
            i18n::tr(
                "Uso:\n\
                 \x20 arch-update-monitor                  Abre la interfaz gráfica\n\
                 \x20 arch-update-monitor --check          Revisa actualizaciones y muestra notificación Wayland\n\
                 \x20 arch-update-monitor --daemon         Ejecuta en segundo plano (para systemd --user)\n\
                 \x20 arch-update-monitor --interval MIN   Intervalo en minutos para --daemon (por defecto: 60)",
                "Usage:\n\
                 \x20 arch-update-monitor                  Open the graphical interface\n\
                 \x20 arch-update-monitor --check          Check for updates and show Wayland notification\n\
                 \x20 arch-update-monitor --daemon         Run in background (for systemd --user)\n\
                 \x20 arch-update-monitor --interval MIN   Interval in minutes for --daemon (default: 60)",
            )
        );
        return;
    }

    if args.iter().any(|a| a == "--check") {
        let rt = tokio::runtime::Runtime::new().expect("No se pudo iniciar Tokio");
        rt.block_on(notify::run_check_once(true));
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
