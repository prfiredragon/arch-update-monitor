# Arch Update Monitor

Aplicación de escritorio en **Rust** (GTK4 + Libadwaita con **Relm4**) para gestionar actualizaciones de **Pacman**, **AUR (`yay`)** y **Flatpak** en Arch Linux con soporte nativo para notificaciones interactivas en **Wayland**.

![Arch Update Monitor](assets/screenshot.jpg)

## Características

- **Detección automática de gestores:** Verifica si `pacman` (`checkupdates` / `pacman -Qu`), `yay` (`yay -Qua`, solo AUR sin duplicar pacman) y `flatpak` están instalados.
- **Selección granular:** Permite elegir qué paquetes actualizar y cuáles omitir.
- **Advertencias de seguridad y AUR:**
  - Consulta la **AUR RPC v5** para marcar paquetes **obsoletos** (*Out-of-Date*) o **huérfanos**.
  - Cruza paquetes con los **Arch Security Advisories** para alertar vulnerabilidades activas.
- **Instalación ordenada por fases (DAG):**
  1. Keyrings críticos (`*-keyring`).
  2. Repositorios oficiales (`pacman`).
  3. Paquetes de AUR ordenados topológicamente con `petgraph` según `depends` y `make_depends`.
  4. Aplicaciones Flatpak.
- **Manejo de fallos y recuperación:**
  - Los paquetes que fallan se difieren automáticamente al final para un reintento.
  - Si persiste el fallo, ofrece acciones directas: **Reintentar** (`--rebuild` en AUR), **Bloquear** (guardado en `~/.config/arch-update-monitor/config.toml`) o **Desinstalar**.
- **Notificaciones interactivas en Wayland:** Envía notificaciones por D-Bus (`org.freedesktop.Notifications`) que abren la aplicación al hacer clic.
- **Verificación de nuevos releases:** Comprueba automáticamente si existe una versión más reciente en GitHub.

## Requisitos

- Arch Linux (o derivados) con **Rust / Cargo**
- `gtk4` y `libadwaita`
- Opcionales según lo que uses: `pacman-contrib` (recomendado para `checkupdates`), `yay`, `flatpak`, `polkit` (`pkexec`)

```bash
sudo pacman -S gtk4 libadwaita pacman-contrib
```

## Instalación

### Instalación rápida desde binario precompilado (recomendada, sin compilar)

Descarga el binario ya compilado del último release en GitHub, instala solo las dependencias de ejecución (`gtk4`, `libadwaita`, `pacman-contrib`) y activa el servicio `systemd --user`:

```bash
curl -fsSL https://raw.githubusercontent.com/prfiredragon/arch-update-monitor/main/install-bin.sh | bash
```

### Instalación compilando desde código con `curl`

Instala automáticamente en `~/.local/share/arch-update-monitor`, crea el lanzador `.desktop` y activa el servicio `systemd --user`:

```bash
curl -fsSL https://raw.githubusercontent.com/prfiredragon/arch-update-monitor/main/install.sh | bash
```

### Instalación manual desde el repositorio

```bash
git clone git@github.com:prfiredragon/arch-update-monitor.git
cd arch-update-monitor
./install.sh
```

Para revisar el estado del daemon en segundo plano:

```bash
systemctl --user status arch-update-monitor.service
```

## Uso

```bash
# Abrir la interfaz gráfica
arch-update-monitor

# Ejecutar una comprobación puntual y mostrar notificación en Wayland
arch-update-monitor --check

# Ejecutar en modo daemon (cada 60 minutos por defecto)
arch-update-monitor --daemon --interval 60
```

## Desinstalación

```bash
curl -fsSL https://raw.githubusercontent.com/prfiredragon/arch-update-monitor/main/uninstall.sh | bash
```

Para borrar también la configuración e historial (`--purge`):

```bash
curl -fsSL https://raw.githubusercontent.com/prfiredragon/arch-update-monitor/main/uninstall.sh | bash -s -- --purge
```

## Configuración

Los paquetes bloqueados se guardan en:

```text
~/.config/arch-update-monitor/config.toml
```
