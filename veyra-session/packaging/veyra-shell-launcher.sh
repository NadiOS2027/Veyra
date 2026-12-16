#!/usr/bin/env bash
set -euo pipefail

VEYRA_PREFIX="${VEYRA_PREFIX:-/usr}"
VEYRA_SHELL_DIR="${VEYRA_SHELL_DIR:-/etc/xdg/quickshell/caelestia}"
QML_SYS_DIR="${VEYRA_PREFIX}/lib/qt6/qml"

export CAELESTIA_LIB_DIR="${CAELESTIA_LIB_DIR:-${VEYRA_PREFIX}/lib/caelestia}"
export VEYRA_LIB_DIR="${VEYRA_LIB_DIR:-${CAELESTIA_LIB_DIR}}"
export QML2_IMPORT_PATH="${QML_SYS_DIR}${QML2_IMPORT_PATH:+:${QML2_IMPORT_PATH}}"
export QML_IMPORT_PATH="${QML_SYS_DIR}${QML_IMPORT_PATH:+:${QML_IMPORT_PATH}}"

QS_BIN="$(command -v qs || echo /usr/bin/qs)"
SHELL_ENTRY="${VEYRA_SHELL_DIR}"
if [[ -f "${VEYRA_SHELL_DIR}/shell.qml" ]]; then
    SHELL_ENTRY="${VEYRA_SHELL_DIR}/shell.qml"
fi

exec "${QS_BIN}" -p "${SHELL_ENTRY}" "$@"
