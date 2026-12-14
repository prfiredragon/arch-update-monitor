#!/usr/bin/env bash
set -euo pipefail

APP_NAME="arch-update-monitor"
INSTALL_DIR="${HOME}/.local/share/${APP_NAME}"
BIN_LINK="${HOME}/.local/bin/${APP_NAME}"
SERVICE_FILE="${HOME}/.config/systemd/user/${APP_NAME}.service"
DESKTOP_FILE="${HOME}/.local/share/applications/${APP_NAME}.desktop"
CONFIG_DIR="${HOME}/.config/${APP_NAME}"

echo "==> Deteniendo y deshabilitando servicio systemd --user..."
systemctl --user disable --now "${APP_NAME}.service" 2>/dev/null || true
rm -f "${SERVICE_FILE}"
systemctl --user daemon-reload 2>/dev/null || true

echo "==> Eliminando binario, enlace y lanzador..."
rm -rf "${INSTALL_DIR}"
rm -f "${BIN_LINK}" "${DESKTOP_FILE}"

if [[ "${1:-}" == "--purge" ]]; then
    echo "==> Eliminando configuración e historial (${CONFIG_DIR})..."
    rm -rf "${CONFIG_DIR}"
else
    echo "Nota: Se conservó tu configuración en ${CONFIG_DIR} (usa --purge para borrarla también)."
fi

echo "✔ ${APP_NAME} desinstalado correctamente."
