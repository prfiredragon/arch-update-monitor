use std::collections::{HashMap, HashSet};
use std::process::Stdio;

use petgraph::algo::toposort;
use petgraph::graph::DiGraph;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

use crate::i18n::tr;
use crate::models::{PackageUpdate, Source};

#[derive(Debug, Clone)]
pub struct UpdatePhase {
    pub title: String,
    pub source: Source,
    pub packages: Vec<PackageUpdate>,
}

#[derive(Debug, Clone)]
pub struct FailedPackage {
    pub package: PackageUpdate,
    pub reason: String,
}

#[derive(Debug, Clone, Default)]
pub struct ExecutionSummary {
    pub succeeded: Vec<PackageUpdate>,
    pub failed: Vec<FailedPackage>,
}

#[derive(Debug, Clone)]
pub enum RunnerEvent {
    PhaseStarted {
        index: usize,
        total: usize,
        title: String,
    },
    LogLine(String),
    Finished(ExecutionSummary),
}

/// Normaliza el nombre de una dependencia de Arch/AUR quitando restricciones de versión.
/// Ejemplo: "libfoo>=1.2.3" -> "libfoo", "bar: descripción" -> "bar".
fn strip_dep_constraint(dep: &str) -> &str {
    dep.split(&['>', '<', '=', ':'][..])
        .next()
        .unwrap_or(dep)
        .trim()
}

/// Construye un plan ordenado por fases para evitar fallos por dependencias:
/// 1. Keyrings de Pacman (si existen)
/// 2. Repositorios oficiales (Pacman)
/// 3. Paquetes de AUR ordenados topológicamente por capas (DAG con petgraph)
/// 4. Aplicaciones Flatpak
pub fn build_plan(selected: Vec<PackageUpdate>) -> Vec<UpdatePhase> {
    let mut keyrings = Vec::new();
    let mut pacman_pkgs = Vec::new();
    let mut aur_pkgs = Vec::new();
    let mut flatpak_pkgs = Vec::new();

    for pkg in selected {
        match pkg.source {
            Source::Pacman => {
                if pkg.name.ends_with("-keyring") {
                    keyrings.push(pkg);
                } else {
                    pacman_pkgs.push(pkg);
                }
            }
            Source::Aur => aur_pkgs.push(pkg),
            Source::Flatpak => flatpak_pkgs.push(pkg),
        }
    }

    let mut phases = Vec::new();

    if !keyrings.is_empty() {
        phases.push(UpdatePhase {
            title: tr("Fase Crítica: Keyrings", "Critical Phase: Keyrings").to_string(),
            source: Source::Pacman,
            packages: keyrings,
        });
    }

    if !pacman_pkgs.is_empty() {
        phases.push(UpdatePhase {
            title: format!(
                "{} — Pacman ({})",
                tr("Repositorios Oficiales", "Official Repositories"),
                pacman_pkgs.len()
            ),
            source: Source::Pacman,
            packages: pacman_pkgs,
        });
    }

    if !aur_pkgs.is_empty() {
        let layers = build_aur_layers(aur_pkgs);
        let total_layers = layers.len();
        for (i, layer) in layers.into_iter().enumerate() {
            let title = if total_layers == 1 {
                format!("AUR ({})", layer.len())
            } else {
                format!(
                    "AUR — {} {}/{} ({})",
                    tr("Capa", "Layer"),
                    i + 1,
                    total_layers,
                    layer.len()
                )
            };
            phases.push(UpdatePhase {
                title,
                source: Source::Aur,
                packages: layer,
            });
        }
    }

    if !flatpak_pkgs.is_empty() {
        phases.push(UpdatePhase {
            title: format!("Flatpak ({})", flatpak_pkgs.len()),
            source: Source::Flatpak,
            packages: flatpak_pkgs,
        });
    }

    phases
}

/// Agrupa paquetes de AUR en capas topológicas usando `petgraph`.
/// Si B depende de A (y ambos están seleccionados), A irá en una capa anterior a B.
fn build_aur_layers(aur_pkgs: Vec<PackageUpdate>) -> Vec<Vec<PackageUpdate>> {
    let mut graph = DiGraph::<usize, ()>::new();
    let mut name_to_node = HashMap::new();
    let mut node_to_idx = HashMap::new();

    for (idx, pkg) in aur_pkgs.iter().enumerate() {
        let node = graph.add_node(idx);
        name_to_node.insert(pkg.name.clone(), node);
        node_to_idx.insert(node, idx);
    }

    // Arista: dependencia -> dependiente (la dependencia se instala primero)
    for pkg in &aur_pkgs {
        let pkg_node = name_to_node[&pkg.name];
        let mut seen = HashSet::new();
        for raw_dep in pkg.depends.iter().chain(pkg.make_depends.iter()) {
            let dep_name = strip_dep_constraint(raw_dep);
            if dep_name != pkg.name
                && seen.insert(dep_name.to_string())
                && let Some(&dep_node) = name_to_node.get(dep_name)
            {
                graph.add_edge(dep_node, pkg_node, ());
            }
        }
    }

    let Ok(sorted_nodes) = toposort(&graph, None) else {
        // Si existe un ciclo de dependencias, devolvemos una sola capa como fallback
        return vec![aur_pkgs];
    };

    // Calculamos la profundidad (capa) de cada nodo en el DAG
    let mut depth: HashMap<petgraph::graph::NodeIndex, usize> = HashMap::new();
    for &node in &sorted_nodes {
        let max_parent = graph
            .neighbors_directed(node, petgraph::Direction::Incoming)
            .filter_map(|parent| depth.get(&parent).copied())
            .max();
        let d = match max_parent {
            Some(p) => p + 1,
            None => 0,
        };
        depth.insert(node, d);
    }

    let max_depth = depth.values().copied().max().unwrap_or(0);
    let mut layers: Vec<Vec<PackageUpdate>> = vec![Vec::new(); max_depth + 1];

    // Mantenemos el orden topológico dentro de cada capa
    let mut slots: Vec<Option<PackageUpdate>> = aur_pkgs.into_iter().map(Some).collect();
    for node in sorted_nodes {
        let idx = node_to_idx[&node];
        let d = depth[&node];
        if let Some(pkg) = slots[idx].take() {
            layers[d].push(pkg);
        }
    }

    layers.into_iter().filter(|l| !l.is_empty()).collect()
}

/// Valida la contraseña de sudo y refresca el timestamp de sudo para que `yay`/`paru` y `pacman`
/// no pidan contraseña interactiva en TTY.
pub async fn validate_sudo(password: &str) -> Result<(), String> {
    let mut child = Command::new("sudo")
        .args(["-S", "-v"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            format!(
                "{}: {e}",
                tr("No se pudo ejecutar sudo", "Failed to run sudo")
            )
        })?;

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(format!("{password}\n").as_bytes()).await;
        let _ = stdin.flush().await;
    }

    let output = child.wait_with_output().await.map_err(|e| {
        format!(
            "{}: {e}",
            tr("Error verificando sudo", "Error verifying sudo")
        )
    })?;

    if output.status.success() {
        Ok(())
    } else {
        Err(tr(
            "Contraseña de sudo incorrecta o usuario sin permisos.",
            "Incorrect sudo password or insufficient privileges.",
        )
        .to_string())
    }
}

/// Ejecuta todas las fases en orden, streameando logs en vivo.
/// Los paquetes que fallen se difieren al final y se reintentan una vez automáticamente.
pub async fn execute_plan<F>(
    phases: Vec<UpdatePhase>,
    aur_helper: &str,
    sudo_password: Option<String>,
    emit: F,
) where
    F: Fn(RunnerEvent) + Send + Sync,
{
    let total_phases = phases.len();
    let mut summary = ExecutionSummary::default();
    let mut deferred: Vec<PackageUpdate> = Vec::new();
    let pwd = sudo_password.as_deref();

    for (idx, phase) in phases.into_iter().enumerate() {
        emit(RunnerEvent::PhaseStarted {
            index: idx + 1,
            total: total_phases,
            title: phase.title.clone(),
        });
        emit(RunnerEvent::LogLine(format!(
            "\n=== [{}/{}] {} ===",
            idx + 1,
            total_phases,
            phase.title
        )));

        match phase.source {
            Source::Pacman => {
                let names: Vec<String> = phase.packages.iter().map(|p| p.name.clone()).collect();
                let mut args = vec![
                    "-S".to_string(),
                    "pacman".to_string(),
                    "-Sy".to_string(),
                    "--needed".to_string(),
                    "--noconfirm".to_string(),
                ];
                args.extend(names);

                match run_streaming("sudo", &args, pwd, &emit).await {
                    Ok(()) => summary.succeeded.extend(phase.packages),
                    Err(err) => {
                        emit(RunnerEvent::LogLine(format!(
                            "⚠ {} ({err}).",
                            tr(
                                "Falló el lote de Pacman; se reintentará al final",
                                "Pacman batch failed; deferring to final retry"
                            )
                        )));
                        deferred.extend(phase.packages);
                    }
                }
            }
            Source::Aur => {
                for pkg in phase.packages {
                    emit(RunnerEvent::LogLine(format!(
                        "\n→ AUR ({aur_helper}): {}",
                        pkg.name
                    )));
                    let mut args = vec![
                        "-S".to_string(),
                        "--needed".to_string(),
                        "--noconfirm".to_string(),
                    ];
                    if pwd.is_some() {
                        args.push("--sudoflags".to_string());
                        args.push("-A".to_string());
                    }
                    args.push(pkg.name.clone());
                    match run_streaming_with_askpass(aur_helper, &args, pwd, &emit).await {
                        Ok(()) => summary.succeeded.push(pkg),
                        Err(err) => {
                            emit(RunnerEvent::LogLine(format!(
                                "⚠ '{}' ({err}) — {}",
                                pkg.name,
                                tr("diferido al final", "deferred to end")
                            )));
                            deferred.push(pkg);
                        }
                    }
                }
            }
            Source::Flatpak => {
                for pkg in phase.packages {
                    let target = pkg.install_target().to_string();
                    emit(RunnerEvent::LogLine(format!("\n→ Flatpak: {target}")));
                    let args = vec!["update".to_string(), "-y".to_string(), target.clone()];
                    match run_streaming("flatpak", &args, None, &emit).await {
                        Ok(()) => summary.succeeded.push(pkg),
                        Err(err) => {
                            emit(RunnerEvent::LogLine(format!(
                                "⚠ Flatpak '{target}' ({err}) — {}",
                                tr("diferido al final", "deferred to end")
                            )));
                            deferred.push(pkg);
                        }
                    }
                }
            }
        }
    }

    // Reintento automático de paquetes diferidos al final
    if !deferred.is_empty() {
        emit(RunnerEvent::PhaseStarted {
            index: total_phases,
            total: total_phases,
            title: format!(
                "{} ({})",
                tr(
                    "Reintentando paquetes diferidos",
                    "Retrying deferred packages"
                ),
                deferred.len()
            ),
        });
        emit(RunnerEvent::LogLine(format!(
            "\n=== {} ({}) ===",
            tr(
                "Reintento final de diferidos",
                "Final retry of deferred packages"
            ),
            deferred.len()
        )));

        for pkg in deferred {
            let target = pkg.install_target().to_string();
            emit(RunnerEvent::LogLine(format!(
                "\n↻ {} {target} ({})...",
                tr("Reintentando", "Retrying"),
                pkg.source
            )));

            let res = match pkg.source {
                Source::Pacman => {
                    let args = vec![
                        "-S".to_string(),
                        "pacman".to_string(),
                        "-Sy".to_string(),
                        "--needed".to_string(),
                        "--noconfirm".to_string(),
                        pkg.name.clone(),
                    ];
                    run_streaming("sudo", &args, pwd, &emit).await
                }
                Source::Aur => {
                    let mut args = vec![
                        "-S".to_string(),
                        "--needed".to_string(),
                        "--noconfirm".to_string(),
                    ];
                    if pwd.is_some() {
                        args.push("--sudoflags".to_string());
                        args.push("-A".to_string());
                    }
                    args.push(pkg.name.clone());
                    run_streaming_with_askpass(aur_helper, &args, pwd, &emit).await
                }
                Source::Flatpak => {
                    let args = vec!["update".to_string(), "-y".to_string(), target.clone()];
                    run_streaming("flatpak", &args, None, &emit).await
                }
            };

            match res {
                Ok(()) => summary.succeeded.push(pkg),
                Err(reason) => {
                    emit(RunnerEvent::LogLine(format!("✖ '{target}': {reason}")));
                    summary.failed.push(FailedPackage {
                        package: pkg,
                        reason,
                    });
                }
            }
        }
    }

    emit(RunnerEvent::LogLine(format!(
        "\n=== {}: {} {}, {} {} ===",
        tr("Proceso finalizado", "Process finished"),
        summary.succeeded.len(),
        tr("exitosos", "succeeded"),
        summary.failed.len(),
        tr("fallidos", "failed")
    )));
    emit(RunnerEvent::Finished(summary));
}

/// Reintenta un único paquete fallido (en AUR usa `--rebuild` para limpiar caché de compilación).
pub async fn retry_single_package<F>(
    pkg: &PackageUpdate,
    aur_helper: &str,
    sudo_password: Option<&str>,
    emit: &F,
) -> Result<(), String>
where
    F: Fn(RunnerEvent) + Send + Sync,
{
    let target = pkg.install_target().to_string();
    emit(RunnerEvent::LogLine(format!(
        "\n↻ {} '{target}' ({})...",
        tr("Reintentando", "Retrying"),
        pkg.source
    )));
    match pkg.source {
        Source::Pacman => {
            let args = vec![
                "-S".to_string(),
                "pacman".to_string(),
                "-Sy".to_string(),
                "--needed".to_string(),
                "--noconfirm".to_string(),
                pkg.name.clone(),
            ];
            run_streaming("sudo", &args, sudo_password, emit).await
        }
        Source::Aur => {
            let mut args = vec![
                "-S".to_string(),
                "--rebuild".to_string(),
                "--noconfirm".to_string(),
            ];
            if sudo_password.is_some() {
                args.push("--sudoflags".to_string());
                args.push("-A".to_string());
            }
            args.push(pkg.name.clone());
            run_streaming_with_askpass(aur_helper, &args, sudo_password, emit).await
        }
        Source::Flatpak => {
            let args = vec!["update".to_string(), "-y".to_string(), target];
            run_streaming("flatpak", &args, None, emit).await
        }
    }
}

/// Desinstala un paquete del sistema (`pacman -Rns` para Pacman/AUR o `flatpak uninstall` para Flatpak).
pub async fn uninstall_package<F>(
    pkg: &PackageUpdate,
    sudo_password: Option<&str>,
    emit: &F,
) -> Result<(), String>
where
    F: Fn(RunnerEvent) + Send + Sync,
{
    let target = pkg.install_target().to_string();
    emit(RunnerEvent::LogLine(format!(
        "\n🗑 {} '{target}' ({})...",
        tr("Desinstalando", "Uninstalling"),
        pkg.source
    )));
    match pkg.source {
        Source::Pacman | Source::Aur => {
            let args = vec![
                "-S".to_string(),
                "pacman".to_string(),
                "-Rns".to_string(),
                "--noconfirm".to_string(),
                pkg.name.clone(),
            ];
            run_streaming("sudo", &args, sudo_password, emit).await
        }
        Source::Flatpak => {
            let args = vec!["uninstall".to_string(), "-y".to_string(), target];
            run_streaming("flatpak", &args, None, emit).await
        }
    }
}

/// Ejecuta un helper de AUR (`yay`/`paru`) configurando `SUDO_ASKPASS` temporalmente
/// para que `sudo -A` reciba la contraseña sin necesitar TTY, sin importar cuánto tarde la compilación.
async fn run_streaming_with_askpass<F>(
    program: &str,
    args: &[String],
    sudo_password: Option<&str>,
    emit: &F,
) -> Result<(), String>
where
    F: Fn(RunnerEvent) + Send + Sync,
{
    use std::os::unix::fs::PermissionsExt;

    let mut askpass_path: Option<std::path::PathBuf> = None;
    let mut extra_env: Vec<(&str, String)> = Vec::new();

    if let Some(pwd) = sudo_password {
        let path = std::env::temp_dir().join(format!("aum_askpass_{}.sh", std::process::id()));
        let script = "#!/bin/sh\nprintf '%s\\n' \"$AUM_SUDO_PW\"\n";
        if std::fs::write(&path, script).is_ok()
            && std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).is_ok()
        {
            extra_env.push(("SUDO_ASKPASS", path.to_string_lossy().to_string()));
            extra_env.push(("AUM_SUDO_PW", pwd.to_string()));
            askpass_path = Some(path);
        }
    }

    let res = run_streaming_inner(program, args, None, &extra_env, emit).await;

    if let Some(path) = askpass_path {
        let _ = std::fs::remove_file(path);
    }

    res
}

async fn run_streaming<F>(
    program: &str,
    args: &[String],
    stdin_password: Option<&str>,
    emit: &F,
) -> Result<(), String>
where
    F: Fn(RunnerEvent) + Send + Sync,
{
    run_streaming_inner(program, args, stdin_password, &[], emit).await
}

/// Ejecuta un proceso leyendo `stdout` y `stderr` de forma concurrente para evitar deadlocks
/// por llenado de pipe y mostrar la salida en tiempo real.
async fn run_streaming_inner<F>(
    program: &str,
    args: &[String],
    stdin_password: Option<&str>,
    extra_env: &[(&str, String)],
    emit: &F,
) -> Result<(), String>
where
    F: Fn(RunnerEvent) + Send + Sync,
{
    emit(RunnerEvent::LogLine(format!(
        "$ {program} {}",
        args.join(" ")
    )));

    let mut cmd = Command::new(program);
    cmd.args(args).stdout(Stdio::piped()).stderr(Stdio::piped());
    for (k, v) in extra_env {
        cmd.env(k, v);
    }
    if stdin_password.is_some() {
        cmd.stdin(Stdio::piped());
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to spawn '{program}': {e}"))?;

    if let Some(pwd) = stdin_password
        && let Some(mut stdin) = child.stdin.take()
    {
        let _ = stdin.write_all(format!("{pwd}\n").as_bytes()).await;
        let _ = stdin.flush().await;
    }

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let out_fut = async {
        if let Some(out) = stdout {
            let mut reader = BufReader::new(out).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                emit(RunnerEvent::LogLine(line));
            }
        }
    };

    let err_fut = async {
        let mut last_error = String::new();
        if let Some(err) = stderr {
            let mut reader = BufReader::new(err).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                if !line.trim().starts_with("[sudo]") {
                    last_error = line.clone();
                    emit(RunnerEvent::LogLine(line));
                }
            }
        }
        last_error
    };

    let ((), last_error) = tokio::join!(out_fut, err_fut);

    let status = child
        .wait()
        .await
        .map_err(|e| format!("Error waiting for '{program}': {e}"))?;

    if status.success() {
        Ok(())
    } else {
        let code = status.code().unwrap_or(-1);
        if last_error.is_empty() {
            Err(format!("{} {code}", tr("Código de salida", "Exit code")))
        } else {
            Err(format!("{} {code}: {last_error}", tr("Código", "Code")))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dummy_pkg(name: &str, source: Source, depends: Vec<&str>) -> PackageUpdate {
        PackageUpdate {
            name: name.to_string(),
            target_ref: None,
            current_version: "1.0".to_string(),
            new_version: "2.0".to_string(),
            source,
            selected: true,
            warnings: Vec::new(),
            depends: depends.into_iter().map(String::from).collect(),
            make_depends: Vec::new(),
        }
    }

    #[test]
    fn orders_keyrings_pacman_aur_layers_and_flatpak() {
        let selected = vec![
            dummy_pkg("org.mozilla.firefox", Source::Flatpak, vec![]),
            dummy_pkg("app-b", Source::Aur, vec!["lib-a>=2.0"]),
            dummy_pkg("lib-a", Source::Aur, vec![]),
            dummy_pkg("linux", Source::Pacman, vec![]),
            dummy_pkg("archlinux-keyring", Source::Pacman, vec![]),
        ];

        let phases = build_plan(selected);
        assert_eq!(phases.len(), 5);
        assert_eq!(phases[0].packages[0].name, "archlinux-keyring");
        assert_eq!(phases[1].packages[0].name, "linux");
        assert_eq!(phases[2].packages[0].name, "lib-a");
        assert_eq!(phases[3].packages[0].name, "app-b");
        assert_eq!(phases[4].packages[0].name, "org.mozilla.firefox");
    }
}
