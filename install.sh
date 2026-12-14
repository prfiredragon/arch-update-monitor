#!/usr/bin/env bash
set -euo pipefail

APP_NAME="arch-update-monitor"
REPO_URL="https://github.com/prfiredragon/arch-update-monitor.git"
INSTALL_DIR="${HOME}/.local/share/${APP_NAME}"
BIN_DIR="${HOME}/.local/bin"
SYSTEMD_DIR="${HOME}/.config/systemd/user"
DESKTOP_DIR="${HOME}/.local/share/applications"

install_missing_deps() {
    if ! command -v pacman >/dev/null 2>&1; then
        return
    fi

    local missing=()
    for pkg in git pkgconf gtk4 libadwaita pacman-contrib; do
        if ! pacman -Qi "${pkg}" >/dev/null 2>&1; then
            missing+=("${pkg}")
        fi
    done

    # Solo pedir el paquete `rust` si `cargo` no está disponible (evita conflicto con rustup)
    if ! command -v cargo >/dev/null 2>&1; then
        missing+=("rust")
    fi

    if (( ${#missing[@]} > 0 )); then
        echo "==> Instalando requisitos faltantes: ${missing[*]}"
        sudo pacman -S --needed --noconfirm "${missing[@]}"
    fi
}

install_missing_deps

TMP_DIR=""
cleanup() {
    if [[ -n "${TMP_DIR}" && -d "${TMP_DIR}" ]]; then
        rm -rf "${TMP_DIR}"
    fi
}
trap cleanup EXIT

if [[ -f "Cargo.toml" && -d "src" ]]; then
    SRC_DIR="$(pwd)"
else
    echo "==> Clonando ${REPO_URL}..."
    TMP_DIR="$(mktemp -d)"
    git clone --depth 1 "${REPO_URL}" "${TMP_DIR}"
    SRC_DIR="${TMP_DIR}"
fi

echo "==> Compilando ${APP_NAME} en modo release..."
(cd "${SRC_DIR}" && cargo build --release)

echo "==> Instalando binario en ${INSTALL_DIR}..."
mkdir -p "${INSTALL_DIR}" "${BIN_DIR}" "${SYSTEMD_DIR}" "${DESKTOP_DIR}"
install -m 755 "${SRC_DIR}/target/release/update_monitor" "${INSTALL_DIR}/${APP_NAME}"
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
