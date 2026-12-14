# Arch Update Monitor

[Español](#español) | [English](#english)

![Arch Update Monitor](assets/screenshot.jpg)

---

## Español

Aplicación de escritorio en **Rust** (GTK4 + Libadwaita con **Relm4**) para gestionar actualizaciones de **Pacman**, **AUR (`yay` / `paru`)** y **Flatpak** en Arch Linux con soporte nativo para notificaciones interactivas en **Wayland**.

### Características

- **Detección automática de gestores:** Verifica si `pacman` (`checkupdates` con fallback automático a `pacman -Qu`), `yay` o `paru` (`-Qua`, solo AUR sin duplicar pacman) y `flatpak` están instalados.
- **Selección granular:** Permite elegir qué paquetes actualizar y cuáles omitir.
- **Advertencias de seguridad y AUR:**
  - Consulta la **AUR RPC v5** para marcar paquetes **obsoletos** (*Out-of-Date*) o **huérfanos**.
  - Cruza paquetes con los **Arch Security Advisories** para alertar vulnerabilidades activas.
  - Incluye visor integrado de **`PKGBUILD`** para revisar paquetes de AUR antes de instalar.
- **Instalación ordenada por fases (DAG):**
  1. Keyrings críticos (`*-keyring`).
  2. Repositorios oficiales (`pacman`).
  3. Paquetes de AUR ordenados topológicamente con `petgraph` según `depends` y `make_depends`.
  4. Aplicaciones Flatpak.
- **Manejo de fallos y recuperación:**
  - Los paquetes que fallan se difieren automáticamente al final para un reintento.
  - Si persiste el fallo, ofrece acciones directas: **Reintentar** (`--rebuild` en AUR), **Bloquear** (guardado en `~/.config/arch-update-monitor/config.toml`) o **Desinstalar**.
- **Historial de actualizaciones:** Registro persistente con opción para borrarlo desde la interfaz.
- **Notificaciones interactivas en Wayland:** Envía notificaciones por D-Bus (`org.freedesktop.Notifications`) que abren la aplicación al hacer clic.
- **Auto-actualización desde GitHub Releases:** Permite actualizar desde **binario precompilado** o compilando desde **código fuente**.
- **Idioma automático:** Español / Inglés según `LANG` / `LC_ALL` del sistema.

### Instalación rápida desde binario precompilado (recomendada, sin compilar)

Descarga el binario ya compilado del último release en GitHub, instala solo las dependencias de ejecución (`gtk4`, `libadwaita`, `pacman-contrib`) y activa el servicio `systemd --user`:

```bash
curl -fsSL https://raw.githubusercontent.com/prfiredragon/arch-update-monitor/main/install-bin.sh | bash
```

### Instalación compilando desde código

```bash
curl -fsSL https://raw.githubusercontent.com/prfiredragon/arch-update-monitor/main/install.sh | bash
```

### Uso

```bash
# Abrir la interfaz gráfica
arch-update-monitor

# Ejecutar una comprobación puntual y mostrar notificación en Wayland
arch-update-monitor --check

# Ejecutar en modo daemon (cada 60 minutos por defecto)
arch-update-monitor --daemon --interval 60

# Revisar el estado del servicio systemd --user
systemctl --user status arch-update-monitor.service
```

### Desinstalación

```bash
curl -fsSL https://raw.githubusercontent.com/prfiredragon/arch-update-monitor/main/uninstall.sh | bash
```

Para borrar también la configuración e historial (`--purge`):

```bash
curl -fsSL https://raw.githubusercontent.com/prfiredragon/arch-update-monitor/main/uninstall.sh | bash -s -- --purge
```

### Configuración

Los paquetes bloqueados se guardan en `~/.config/arch-update-monitor/config.toml`.

---

## English

Desktop application written in **Rust** (GTK4 + Libadwaita with **Relm4**) to manage **Pacman**, **AUR (`yay` / `paru`)**, and **Flatpak** updates on Arch Linux with native interactive **Wayland** notifications.

### Features

- **Automatic package manager detection:** Checks whether `pacman` (`checkupdates` with automatic fallback to `pacman -Qu`), `yay` or `paru` (`-Qua`, AUR-only without duplicating pacman), and `flatpak` are installed.
- **Granular selection:** Choose which packages to update and which to skip.
- **AUR & Security warnings:**
  - Queries **AUR RPC v5** to flag **Out-of-Date** and **Orphaned** packages.
  - Cross-references **Arch Security Advisories** for active vulnerabilities.
  - Built-in **`PKGBUILD`** viewer to inspect AUR packages before updating.
- **Phased dependency-aware installation (DAG):**
  1. Critical keyrings (`*-keyring`).
  2. Official repositories (`pacman`).
  3. AUR packages topologically ordered with `petgraph` using `depends` and `make_depends`.
  4. Flatpak applications.
- **Failure handling & recovery:**
  - Failed packages are automatically deferred to the end for a retry.
  - Persistent failures offer direct actions: **Retry** (`--rebuild` on AUR), **Block** (saved to `~/.config/arch-update-monitor/config.toml`), or **Uninstall**.
- **Update history:** Persistent history log with a built-in **Clear history** button.
- **Interactive Wayland notifications:** Sends D-Bus (`org.freedesktop.Notifications`) alerts that launch the app when clicked.
- **Self-update from GitHub Releases:** Update from a **prebuilt binary** (fast) or compile from **source**.
- **Automatic language detection:** Spanish / English based on system `LANG` / `LC_ALL`.

### Quick Install from Prebuilt Binary (Recommended, No Compilation)

Downloads the prebuilt binary from the latest GitHub Release, installs only runtime dependencies (`gtk4`, `libadwaita`, `pacman-contrib`), and enables the `systemd --user` service:

```bash
curl -fsSL https://raw.githubusercontent.com/prfiredragon/arch-update-monitor/main/install-bin.sh | bash
```

### Install from Source

```bash
curl -fsSL https://raw.githubusercontent.com/prfiredragon/arch-update-monitor/main/install.sh | bash
```

### Usage

```bash
# Open the GUI
arch-update-monitor

# Run a one-shot check and show a Wayland notification
arch-update-monitor --check

# Run in daemon mode (every 60 minutes by default)
arch-update-monitor --daemon --interval 60

# Check systemd --user service status
systemctl --user status arch-update-monitor.service
```

### Uninstall

```bash
curl -fsSL https://raw.githubusercontent.com/prfiredragon/arch-update-monitor/main/uninstall.sh | bash
```

To also remove configuration and history (`--purge`):

```bash
curl -fsSL https://raw.githubusercontent.com/prfiredragon/arch-update-monitor/main/uninstall.sh | bash -s -- --purge
```

### Configuration

Blocked packages are stored in `~/.config/arch-update-monitor/config.toml`.
