#!/usr/bin/env bash
# Stage built Veyra Phase 6 utilities, .desktop entries, icons, and wallpapers into
# the current shell/session environment without touching host /usr or ~/.local.

_veyra_apps_env_init() {
    local self_dir
    self_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
    local apps_dir
    apps_dir="$(cd "${self_dir}/.." && pwd)"
    local root_dir
    root_dir="$(cd "${apps_dir}/.." && pwd)"
    local build_dir="${apps_dir}/build"
    local xdg_stage="${build_dir}/xdg-data"

    if [[ -d "${build_dir}" ]]; then
        case ":${PATH}:" in
            *":${build_dir}:"*) ;;
            *) export PATH="${build_dir}:${PATH}" ;;
        esac
    fi

    if [[ -d "${root_dir}/veyra-ui" && -z "${VEYRA_UI_IMPORT_PATH:-}" ]]; then
        export VEYRA_UI_IMPORT_PATH="${root_dir}/veyra-ui"
    fi

    mkdir -p \
        "${xdg_stage}/applications" \
        "${xdg_stage}/icons/hicolor/scalable/apps" \
        "${xdg_stage}/backgrounds/veyra" \
        "${xdg_stage}/xdg-desktop-portal/portals"

    if [[ -f "${root_dir}/veyra-portal/data/veyra.portal" ]]; then
        ln -sfn "${root_dir}/veyra-portal/data/veyra.portal" "${xdg_stage}/xdg-desktop-portal/portals/veyra.portal"
    fi

    if [[ -f /usr/share/icons/hicolor/index.theme && ! -e "${xdg_stage}/icons/hicolor/index.theme" ]]; then
        ln -sfn /usr/share/icons/hicolor/index.theme "${xdg_stage}/icons/hicolor/index.theme"
    fi

    local desktop
    for desktop in \
        "${apps_dir}/apps/files/data/org.veyra.Files.desktop" \
        "${apps_dir}/apps/viewer/data/org.veyra.Viewer.desktop" \
        "${apps_dir}/apps/capture/data/org.veyra.Capture.desktop" \
        "${apps_dir}/apps/music/data/org.veyra.Music.desktop"
    do
        if [[ -f "${desktop}" ]]; then
            ln -sfn "${desktop}" "${xdg_stage}/applications/$(basename "${desktop}")"
        fi
    done

    local icon
    for icon in "${root_dir}/veyra-assets/icons/hicolor/scalable/apps"/*.svg; do
        if [[ -f "${icon}" ]]; then
            ln -sfn "${icon}" "${xdg_stage}/icons/hicolor/scalable/apps/$(basename "${icon}")"
        fi
    done

    local wall
    for wall in "${root_dir}/veyra-assets/wallpapers"/*; do
        if [[ -f "${wall}" ]]; then
            ln -sfn "${wall}" "${xdg_stage}/backgrounds/veyra/$(basename "${wall}")"
        fi
    done

    local base_xdg="${XDG_DATA_DIRS:-/usr/local/share:/usr/share}"
    case ":${base_xdg}:" in
        *":${xdg_stage}:"*) export XDG_DATA_DIRS="${base_xdg}" ;;
        *) export XDG_DATA_DIRS="${xdg_stage}:${base_xdg}" ;;
    esac

    # Also mirror into isolated session XDG_DATA_HOME (e.g. /tmp/veyra-tty3/data)
    # without modifying the user's real ~/.local/share directory.
    if [[ -n "${XDG_DATA_HOME:-}" && "${XDG_DATA_HOME}" != "${HOME}/.local/share" ]]; then
        mkdir -p "${XDG_DATA_HOME}/applications" "${XDG_DATA_HOME}/icons/hicolor/scalable/apps"
        if [[ -f /usr/share/icons/hicolor/index.theme && ! -e "${XDG_DATA_HOME}/icons/hicolor/index.theme" ]]; then
            ln -sfn /usr/share/icons/hicolor/index.theme "${XDG_DATA_HOME}/icons/hicolor/index.theme"
        fi
        for desktop in "${xdg_stage}/applications"/*.desktop; do
            [[ -e "${desktop}" ]] && ln -sfn "${desktop}" "${XDG_DATA_HOME}/applications/$(basename "${desktop}")"
        done
        for icon in "${xdg_stage}/icons/hicolor/scalable/apps"/*.svg; do
            [[ -e "${icon}" ]] && ln -sfn "${icon}" "${XDG_DATA_HOME}/icons/hicolor/scalable/apps/$(basename "${icon}")"
        done
        mkdir -p "${XDG_DATA_HOME}/xdg-desktop-portal/portals"
        if [[ -f "${root_dir}/veyra-portal/data/veyra.portal" ]]; then
            ln -sfn "${root_dir}/veyra-portal/data/veyra.portal" "${XDG_DATA_HOME}/xdg-desktop-portal/portals/veyra.portal"
        fi
    fi
    if [[ -n "${XDG_CONFIG_HOME:-}" && "${XDG_CONFIG_HOME}" != "${HOME}/.config" ]]; then
        mkdir -p "${XDG_CONFIG_HOME}/xdg-desktop-portal"
        if [[ -f "${root_dir}/veyra-portal/data/veyra-portals.conf" ]]; then
            ln -sfn "${root_dir}/veyra-portal/data/veyra-portals.conf" "${XDG_CONFIG_HOME}/xdg-desktop-portal/veyra-portals.conf"
        fi
    fi
}

_veyra_apps_env_init
unset -f _veyra_apps_env_init
