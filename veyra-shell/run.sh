#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

export CAELESTIA_LIB_DIR="${SCRIPT_DIR}/build/lib"
export VEYRA_LIB_DIR="${SCRIPT_DIR}/build/lib"
if [[ -z "${VEYRA_SETTINGS_BIN:-}" && -x "${SCRIPT_DIR}/../veyra-settings/build/veyra-settings" ]]; then
    export VEYRA_SETTINGS_BIN="${SCRIPT_DIR}/../veyra-settings/build/veyra-settings"
fi
export QML2_IMPORT_PATH="${SCRIPT_DIR}/build/qml:${QML2_IMPORT_PATH:-}"
export QML_IMPORT_PATH="${SCRIPT_DIR}/build/qml:${QML_IMPORT_PATH:-}"

if [[ -f "${SCRIPT_DIR}/../veyra-apps/scripts/veyra-apps-env.sh" ]]; then
    # shellcheck disable=SC1091
    source "${SCRIPT_DIR}/../veyra-apps/scripts/veyra-apps-env.sh"
fi

exec /usr/bin/qs -p "${SCRIPT_DIR}/shell.qml" "$@"
