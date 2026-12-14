#!/usr/bin/env bash
set -euo pipefail

APP_NAME="arch-update-monitor"
INSTALL_DIR="${HOME}/.local/share/${APP_NAME}"
BIN_DIR="${HOME}/.local/bin"
SYSTEMD_DIR="${HOME}/.config/systemd/user"
DESKTOP_DIR="${HOME}/.local/share/applications"

echo "==> Compilando ${APP_NAME} en modo release..."
cargo build --release

echo "==> Instalando binario en ${INSTALL_DIR}..."
mkdir -p "${INSTALL_DIR}" "${BIN_DIR}" "${SYSTEMD_DIR}" "${DESKTOP_DIR}"
install -m 755 "target/release/update_monitor" "${INSTALL_DIR}/${APP_NAME}"
ln -sf "${INSTALL_DIR}/${APP_NAME}" "${BIN_DIR}/${APP_NAME}"

echo "==> Creando lanzador de escritorio (${DESKTOP_DIR}/${APP_NAME}.desktop)..."
cat > "${DESKTOP_DIR}/${APP_NAME}.desktop" <<EOF
[Desktop Entry]
Name=Arch Update Monitor
Comment=Monitor de actualizaciones para Pacman, AUR (yay) y Flatpak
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
echo "✔ Instalación completada."
echo "  - Binario:  ${INSTALL_DIR}/${APP_NAME}"
echo "  - Enlace:   ${BIN_DIR}/${APP_NAME}"
echo "  - Servicio: systemctl --user status ${APP_NAME}.service"
