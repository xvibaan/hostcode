#!/usr/bin/env bash
set -euo pipefail

BIN_DIR="${HOME}/.local/bin"
APP_DIR="${HOME}/.local/share/applications"

mkdir -p "${BIN_DIR}" "${APP_DIR}"
install -m 0755 hostcode "${BIN_DIR}/hostcode"
install -m 0755 hostcode-gui "${BIN_DIR}/hostcode-gui"
install -m 0644 com.hostcode.HostCode.desktop "${APP_DIR}/com.hostcode.HostCode.desktop"

echo "Installed hostcode and hostcode-gui to ${BIN_DIR}."
echo "Desktop entry installed to ${APP_DIR}/com.hostcode.HostCode.desktop."
echo "Ensure ${BIN_DIR} is in your PATH."
