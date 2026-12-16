#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
VEYRA_SESSION_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
VEYRA_ROOT="$(cd "${VEYRA_SESSION_DIR}/.." && pwd)"

TEST_ROOT="${VEYRA_TEST_HOME:-/tmp/veyra-tty3}"

if [[ "${1:-}" == "--reset" ]]; then
    if command -v fusermount3 >/dev/null 2>&1; then
        fusermount3 -uz "${TEST_ROOT}/runtime/gvfs" 2>/dev/null || true
        fusermount3 -uz "${TEST_ROOT}/runtime/doc" 2>/dev/null || true
    fi
    rm -rf "${TEST_ROOT}"
    shift
fi

ORIG_XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"

mkdir -p \
    "${TEST_ROOT}/config" \
    "${TEST_ROOT}/state" \
    "${TEST_ROOT}/cache" \
    "${TEST_ROOT}/data" \
    "${TEST_ROOT}/runtime"
chmod 700 "${TEST_ROOT}/runtime"

# Seed isolated Veyra config/state once without mutating host files.
if [[ -d "${HOME}/.config/veyra" && ! -e "${TEST_ROOT}/config/veyra" ]]; then
    cp -a "${HOME}/.config/veyra" "${TEST_ROOT}/config/veyra"
fi
if [[ -d "${HOME}/.local/state/veyra" && ! -e "${TEST_ROOT}/state/veyra" ]]; then
    cp -a "${HOME}/.local/state/veyra" "${TEST_ROOT}/state/veyra"
fi

# Preserve host PipeWire / PulseAudio sockets while isolating XDG_RUNTIME_DIR.
export PIPEWIRE_RUNTIME_DIR="${ORIG_XDG_RUNTIME_DIR}"
export PULSE_RUNTIME_PATH="${ORIG_XDG_RUNTIME_DIR}/pulse"
if [[ -S "${ORIG_XDG_RUNTIME_DIR}/pulse/native" ]]; then
    export PULSE_SERVER="unix:${ORIG_XDG_RUNTIME_DIR}/pulse/native"
fi

export XDG_CONFIG_HOME="${TEST_ROOT}/config"
export XDG_STATE_HOME="${TEST_ROOT}/state"
export XDG_CACHE_HOME="${TEST_ROOT}/cache"
export XDG_DATA_HOME="${TEST_ROOT}/data"
export XDG_RUNTIME_DIR="${TEST_ROOT}/runtime"

if [[ -f "${VEYRA_ROOT}/veyra-apps/scripts/veyra-apps-env.sh" ]]; then
    # shellcheck disable=SC1091
    source "${VEYRA_ROOT}/veyra-apps/scripts/veyra-apps-env.sh"
fi

unset WAYLAND_DISPLAY DISPLAY HYPRLAND_INSTANCE_SIGNATURE HYPRLAND_CMD DBUS_SESSION_BUS_ADDRESS

export GIO_USE_VFS=local
export GVFS_DISABLE_FUSE=1
export NO_AT_BRIDGE=1
export RUST_LOG="${RUST_LOG:-veyra_session=info,veyra_services=info,veyra_compositor=info,smithay=warn}"

SESSION_BIN="${VEYRA_SESSION_BIN:-${VEYRA_SESSION_DIR}/target/release/veyra-session}"
if [[ ! -x "${SESSION_BIN}" ]]; then
    echo "Error: executable veyra-session binary not found at: ${SESSION_BIN}" >&2
    echo "Build it first with:" >&2
    echo "  cd ${VEYRA_SESSION_DIR} && cargo build --release --offline" >&2
    exit 1
fi

if ! command -v dbus-run-session >/dev/null 2>&1; then
    echo "Error: dbus-run-session is required to isolate the TTY3 D-Bus session." >&2
    exit 1
fi

EXTRA_FLAGS=()
if [[ -n "${VEYRA_SCALE:-}" ]]; then
    EXTRA_FLAGS+=(--scale "${VEYRA_SCALE}")
fi
if [[ -n "${VEYRA_PRISM_MODE:-}" ]]; then
    EXTRA_FLAGS+=(--prism-mode "${VEYRA_PRISM_MODE}")
fi

exec dbus-run-session -- "${SESSION_BIN}" \
    --backend "${VEYRA_BACKEND:-drm}" \
    --socket-name "${VEYRA_SOCKET_NAME:-wayland-veyra}" \
    --no-autostart \
    "${EXTRA_FLAGS[@]}" \
    "$@"
