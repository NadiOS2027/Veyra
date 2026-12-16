#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd -- "${SCRIPT_DIR}/../.." && pwd)"

DESTDIR=""
PREFIX="/usr"
SKIP_BUILD=0
SKIP_TESTS=0

usage() {
    cat <<'EOF'
Usage: stage-release.sh --destdir <path> [--prefix <path>] [--skip-build] [--skip-tests]

Builds all 9 Veyra modules (unless --skip-build) and stages a complete FHS
release tree under --destdir without mutating host /usr or /etc.
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --destdir)
            DESTDIR="${2:-}"
            shift 2
            ;;
        --prefix)
            PREFIX="${2:-}"
            shift 2
            ;;
        --skip-build)
            SKIP_BUILD=1
            shift
            ;;
        --skip-tests)
            SKIP_TESTS=1
            shift
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            echo "Unknown argument: $1" >&2
            usage >&2
            exit 2
            ;;
    esac
done

if [[ -z "${DESTDIR}" || "${DESTDIR}" == "/" ]]; then
    echo "Refusing empty or '/' --destdir" >&2
    exit 2
fi
mkdir -p "${DESTDIR}"
DESTDIR="$(cd -- "${DESTDIR}" && pwd)"
PREFIX="/${PREFIX#/}"
PREFIX="${PREFIX%/}"
if [[ -z "${PREFIX}" ]]; then
    PREFIX="/usr"
fi

JOBS="${JOBS:-$(nproc)}"

run_rust_release() {
    local mod="$1"
    echo "==> Building ${mod} (release, offline)"
    (cd "${REPO_ROOT}/${mod}" && cargo build --release --offline)
}

run_cmake_build() {
    local mod="$1"
    shift
    echo "==> Configuring and building ${mod} (Release)"
    cmake -S "${REPO_ROOT}/${mod}" -B "${REPO_ROOT}/${mod}/build" -G Ninja \
        -DCMAKE_BUILD_TYPE=Release \
        -DCMAKE_INSTALL_PREFIX="${PREFIX}" \
        "$@"
    cmake --build "${REPO_ROOT}/${mod}/build" -j"${JOBS}"
}

if [[ "${SKIP_BUILD}" -eq 0 ]]; then
    for rmod in veyra-compositor veyra-services veyra-session veyra-portal; do
        run_rust_release "${rmod}"
    done

    run_cmake_build veyra-ui -DCMAKE_INSTALL_LIBDIR=lib
    run_cmake_build veyra-assets
    run_cmake_build veyra-settings
    run_cmake_build veyra-apps
    run_cmake_build veyra-shell \
        -DINSTALL_LIBDIR=lib/caelestia \
        -DINSTALL_QMLDIR=lib/qt6/qml \
        -DINSTALL_QSCONFDIR=/etc/xdg/quickshell/caelestia \
        -DENABLE_MODULES="extras;plugin;shell"

    echo "==> Configuring and building veyra-screencast-helper (Release)"
    cmake -S "${REPO_ROOT}/veyra-portal/helpers/screencast" \
        -B "${REPO_ROOT}/veyra-portal/helpers/screencast/build" -G Ninja \
        -DCMAKE_BUILD_TYPE=Release \
        -DCMAKE_INSTALL_PREFIX="${PREFIX}" \
        -DCMAKE_INSTALL_LIBDIR=lib
    cmake --build "${REPO_ROOT}/veyra-portal/helpers/screencast/build" -j"${JOBS}"
fi

if [[ "${SKIP_TESTS}" -eq 0 ]]; then
    echo "==> Running automated release checks"
    (cd "${REPO_ROOT}/veyra-portal" && cargo test --offline)
    ctest --test-dir "${REPO_ROOT}/veyra-settings/build" --output-on-failure
    ctest --test-dir "${REPO_ROOT}/veyra-apps/build" --output-on-failure
fi

echo "==> Staging into DESTDIR=${DESTDIR} (PREFIX=${PREFIX})"

install -Dm755 "${REPO_ROOT}/veyra-compositor/target/release/veyra-compositor" \
    "${DESTDIR}${PREFIX}/bin/veyra-compositor"
install -Dm755 "${REPO_ROOT}/veyra-services/target/release/veyra-services" \
    "${DESTDIR}${PREFIX}/bin/veyra-services"
install -Dm755 "${REPO_ROOT}/veyra-session/target/release/veyra-session" \
    "${DESTDIR}${PREFIX}/bin/veyra-session"
install -Dm755 "${SCRIPT_DIR}/veyra-shell-launcher.sh" \
    "${DESTDIR}${PREFIX}/bin/veyra-shell"

install -Dm755 "${REPO_ROOT}/veyra-portal/target/release/xdg-desktop-portal-veyra" \
    "${DESTDIR}${PREFIX}/lib/xdg-desktop-portal-veyra"

install -Dm644 "${REPO_ROOT}/veyra-session/data/veyra.desktop" \
    "${DESTDIR}${PREFIX}/share/wayland-sessions/veyra.desktop"
for unit in "${REPO_ROOT}"/veyra-session/systemd/*; do
    install -Dm644 "${unit}" \
        "${DESTDIR}${PREFIX}/lib/systemd/user/$(basename -- "${unit}")"
done

for helper in veyra-consent-dialog veyra-file-chooser; do
    install -Dm755 "${REPO_ROOT}/veyra-portal/helpers/${helper}" \
        "${DESTDIR}${PREFIX}/lib/veyra-portal/${helper}"
done
for qml_helper in consent_dialog.qml file_chooser.qml; do
    install -Dm644 "${REPO_ROOT}/veyra-portal/helpers/${qml_helper}" \
        "${DESTDIR}${PREFIX}/lib/veyra-portal/${qml_helper}"
done
install -Dm644 "${REPO_ROOT}/veyra-portal/data/veyra.portal" \
    "${DESTDIR}${PREFIX}/share/xdg-desktop-portal/portals/veyra.portal"
install -Dm644 "${REPO_ROOT}/veyra-portal/data/veyra-portals.conf" \
    "${DESTDIR}${PREFIX}/share/xdg-desktop-portal/veyra-portals.conf"
install -Dm644 "${REPO_ROOT}/veyra-portal/data/org.freedesktop.impl.portal.desktop.veyra.service" \
    "${DESTDIR}${PREFIX}/share/dbus-1/services/org.freedesktop.impl.portal.desktop.veyra.service"
install -Dm644 "${REPO_ROOT}/veyra-portal/systemd/xdg-desktop-portal-veyra.service" \
    "${DESTDIR}${PREFIX}/lib/systemd/user/xdg-desktop-portal-veyra.service"

for cmod in veyra-ui veyra-assets veyra-settings veyra-apps veyra-shell; do
    DESTDIR="${DESTDIR}" cmake --install "${REPO_ROOT}/${cmod}/build" --prefix "${PREFIX}"
done
DESTDIR="${DESTDIR}" cmake --install "${REPO_ROOT}/veyra-portal/helpers/screencast/build" --prefix "${PREFIX}"

echo "==> Verifying staged release tree"
required_files=(
    "${DESTDIR}${PREFIX}/bin/veyra-compositor"
    "${DESTDIR}${PREFIX}/bin/veyra-services"
    "${DESTDIR}${PREFIX}/bin/veyra-session"
    "${DESTDIR}${PREFIX}/bin/veyra-shell"
    "${DESTDIR}${PREFIX}/bin/veyra-settings"
    "${DESTDIR}${PREFIX}/bin/veyra-files"
    "${DESTDIR}${PREFIX}/bin/veyra-viewer"
    "${DESTDIR}${PREFIX}/bin/veyra-capture"
    "${DESTDIR}${PREFIX}/lib/xdg-desktop-portal-veyra"
    "${DESTDIR}${PREFIX}/lib/veyra-portal/veyra-consent-dialog"
    "${DESTDIR}${PREFIX}/lib/veyra-portal/consent_dialog.qml"
    "${DESTDIR}${PREFIX}/lib/veyra-portal/veyra-file-chooser"
    "${DESTDIR}${PREFIX}/lib/veyra-portal/file_chooser.qml"
    "${DESTDIR}${PREFIX}/lib/veyra-portal/veyra-screencast-helper"
    "${DESTDIR}${PREFIX}/lib/qt6/qml/Veyra/UI/qmldir"
    "${DESTDIR}${PREFIX}/lib/qt6/qml/Caelestia/qmldir"
    "${DESTDIR}${PREFIX}/share/applications/org.veyra.Files.desktop"
    "${DESTDIR}${PREFIX}/share/applications/org.veyra.Viewer.desktop"
    "${DESTDIR}${PREFIX}/share/applications/org.veyra.Capture.desktop"
    "${DESTDIR}${PREFIX}/share/applications/org.veyra.Settings.desktop"
    "${DESTDIR}${PREFIX}/share/wayland-sessions/veyra.desktop"
    "${DESTDIR}${PREFIX}/share/xdg-desktop-portal/portals/veyra.portal"
    "${DESTDIR}${PREFIX}/share/xdg-desktop-portal/veyra-portals.conf"
    "${DESTDIR}${PREFIX}/share/dbus-1/services/org.freedesktop.impl.portal.desktop.veyra.service"
    "${DESTDIR}${PREFIX}/lib/systemd/user/veyra-session.target"
    "${DESTDIR}${PREFIX}/lib/systemd/user/veyra-compositor.service"
    "${DESTDIR}${PREFIX}/lib/systemd/user/veyra-services.service"
    "${DESTDIR}${PREFIX}/lib/systemd/user/veyra-shell.service"
    "${DESTDIR}${PREFIX}/lib/systemd/user/veyra-fcitx5.service"
    "${DESTDIR}${PREFIX}/lib/systemd/user/xdg-desktop-portal-veyra.service"
    "${DESTDIR}/etc/xdg/quickshell/caelestia/shell.qml"
    "${DESTDIR}/etc/xdg/quickshell/caelestia/LICENSE"
    "${DESTDIR}/etc/xdg/quickshell/caelestia/NOTICE"
)
for path in "${required_files[@]}"; do
    if [[ ! -e "${path}" ]]; then
        echo "MISSING staged artifact: ${path}" >&2
        exit 1
    fi
done

icon_count=$(find "${DESTDIR}${PREFIX}/share/icons/hicolor/scalable/apps" -maxdepth 1 -name '*.svg' | wc -l)
wp_count=$(find "${DESTDIR}${PREFIX}/share/backgrounds/veyra" -maxdepth 1 -type f | wc -l)
if [[ "${icon_count}" -lt 5 || "${wp_count}" -lt 4 ]]; then
    echo "Unexpected asset counts: icons=${icon_count} wallpapers=${wp_count}" >&2
    exit 1
fi

leak_hits=$(grep -rnEI "/home/[^/]+/Developers" \
    "${DESTDIR}${PREFIX}/share" \
    "${DESTDIR}${PREFIX}/lib/systemd" \
    "${DESTDIR}${PREFIX}/lib/veyra-portal" \
    "${DESTDIR}${PREFIX}/bin/veyra-shell" \
    "${DESTDIR}/etc/xdg/quickshell/caelestia" || true)
if [[ -n "${leak_hits}" ]]; then
    echo "Hardcoded developer path detected in staged text artifacts:" >&2
    echo "${leak_hits}" >&2
    exit 1
fi

echo "Release staging verified cleanly under ${DESTDIR} (icons=${icon_count}, wallpapers=${wp_count}, 0 developer-path leaks)."
