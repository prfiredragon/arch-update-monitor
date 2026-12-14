#!/usr/bin/env bash
set -euo pipefail

APP_NAME="arch-update-monitor"
DOWNLOAD_URL="https://github.com/prfiredragon/arch-update-monitor/releases/latest/download/arch-update-monitor-linux-x86_64.tar.gz"
INSTALL_DIR="${HOME}/.local/share/${APP_NAME}"
BIN_DIR="${HOME}/.local/bin"
SYSTEMD_DIR="${HOME}/.config/systemd/user"
DESKTOP_DIR="${HOME}/.local/share/applications"

install_runtime_deps() {
    if ! command -v pacman >/dev/null 2>&1; then
        return
    fi

    local missing=()
    for pkg in gtk4 libadwaita pacman-contrib curl tar; do
        if ! pacman -Qi "${pkg}" >/dev/null 2>&1; then
            missing+=("${pkg}")
        fi
    done

    if (( ${#missing[@]} > 0 )); then
        echo "==> Instalando dependencias de ejecución: ${missing[*]}"
        sudo pacman -S --needed --noconfirm "${missing[@]}"
    fi
}

install_runtime_deps

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "${TMP_DIR}"' EXIT

echo "==> Descargando binario precompilado desde GitHub Releases..."
curl -fsSL "${DOWNLOAD_URL}" -o "${TMP_DIR}/release.tar.gz"

echo "==> Extrayendo binario..."
tar -xzf "${TMP_DIR}/release.tar.gz" -C "${TMP_DIR}"

echo "==> Instalando en ${INSTALL_DIR}..."
mkdir -p "${INSTALL_DIR}" "${BIN_DIR}" "${SYSTEMD_DIR}" "${DESKTOP_DIR}"
install -m 755 "${TMP_DIR}/${APP_NAME}" "${INSTALL_DIR}/${APP_NAME}"
ln -sf "${INSTALL_DIR}/${APP_NAME}" "${BIN_DIR}/${APP_NAME}"

echo "==> Creando lanzador de escritorio (${DESKTOP_DIR}/${APP_NAME}.desktop)..."
cat > "${DESKTOP_DIR}/${APP_NAME}.desktop" <<EOF
[Desktop Entry]
Name=Arch Update Monitor
Comment=Monitor de actualizaciones para Pacman, AUR (yay/paru) y Flatpak
Exec=${INSTALL_DIR}/${APP_NAME}
Icon=system-software-update
Terminal=false
Type=Application
Categories=System;PackageManager;
EOF

echo "==> Creando servicio systemd --user (${SYSTEMD_DIR}/${APP_NAME}.service)..."
cat > "${SYSTEMD_DIR}/${APP_NAME}.service" <<EOF
[Unit]
Description=Arch Update Monitor Daemon (Wayland Notifications)
After=graphical-session.target
PartOf=graphical-session.target

[Service]
Type=simple
ExecStart=${INSTALL_DIR}/${APP_NAME} --daemon --interval 60
Restart=on-failure
RestartSec=15

[Install]
WantedBy=graphical-session.target
EOF

echo "==> Activando y arrancando servicio systemd --user..."
systemctl --user daemon-reload
systemctl --user enable --now "${APP_NAME}.service"

echo ""
echo "✔ Instalación rápida desde binario completada."
echo "  - Binario:  ${INSTALL_DIR}/${APP_NAME}"
echo "  - Enlace:   ${BIN_DIR}/${APP_NAME}"
echo "  - Servicio: systemctl --user status ${APP_NAME}.service"
