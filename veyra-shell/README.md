# veyra-shell (GPL-3.0 Caelestia Derivative)

Desktop shell for Veyra derived from `caelestia-shell` (commit `d88fc0a1`), licensed under **GNU GPL v3.0**. See [LICENSE](LICENSE) and [NOTICE](NOTICE) for full copyright, attribution, modification list, and the out-of-process copyleft boundary.

## Architecture & Copyleft Boundary

- **Full Caelestia UI & C++ SDF/Shader Plugin**: Keeps the complete Caelestia QML presentation, Material 3 Expressive animations, `BlobGroup` / `BlobInvertedRect`, compiled QML modules, and `.qsb` shaders intact.
- **Self-Contained Veyra Compositor & Services Integration**: Replaces all `Quickshell.Hyprland`, `hyprctl`, and external `caelestia` CLI runtime invocations across [`services/Hypr.qml`](services/Hypr.qml), [`modules/drawers/ContentWindow.qml`](modules/drawers/ContentWindow.qml), [`modules/bar/popouts/kblayout/KbLayoutModel.qml`](modules/bar/popouts/kblayout/KbLayoutModel.qml), [`modules/areapicker/Picker.qml`](modules/areapicker/Picker.qml), [`services/Wallpapers.qml`](services/Wallpapers.qml), [`services/Colours.qml`](services/Colours.qml), [`services/BuiltInSchemes.js`](services/BuiltInSchemes.js), and [`modules/lock/Lock.qml`](modules/lock/Lock.qml) with standard `zwlr_layer_shell_v1`, `ext-session-lock-v1` (including PAM unlock and fail-closed re-lock on shell restart), Veyra's versioned Unix-domain-socket NDJSON IPC v1 (`VEYRA_IPC_SOCKET`), and the Phase 5 M5.2 [`VeyraServices`](plugin/src/Caelestia/Services/veyraservices.hpp) (`org.veyra.Services1`) + [`VeyraConfigSync`](daemons/VeyraConfigSync.qml) D-Bus bridge backed by `~/.config/veyra/config.toml`.
- **Single Native Nexus Settings GUI & Unified XDG Paths (M5.2 + 2026-12-03 update)**: Active shell XDG config/state/cache/runtime directories use `/veyra` (`/veyra/shell` for Caelestia layout cache) rather than `/caelestia`. Following the 2026-12-03 user direction, unified GUI settings (`Display & Prism`, `Desktop & Flow`, `Input & IME` with `fcitx5`, `Power & lock`, `Wallpaper & style`, `Services`, `Language & region`, and `About`) live directly inside Caelestia's native Material 3 [`modules/nexus/`](modules/nexus/PageRegistry.qml) window (`WindowFactory.qml` reuses one active window) with reactive `VeyraServices.config` / `effectiveState` D-Bus bindings to `~/.config/veyra/config.toml`.
- **Process Isolation**: Runs strictly as a separate Wayland client process; `veyra-compositor`, `veyra-services`, `veyra-settings`, and `veyra-ui` do not link against `veyra-shell` or its C++ plugins.

## Current Scope & Phase 5+ Dependencies

- **Phase 4 Complete (Single-Display TTY3 & Headless Verified)** + **Phase 5 M5.2 Harmonized (CMake Build & `qmllint` Verified)**: Bar, drawers, launcher, workspaces, keyboard layout popout, built-in Material 3 dark/light schemes, wallpaper persistence, `Super+L` / `>Lock` session lock, IPC reconnection, unified `/veyra` XDG paths, reactive `VeyraServices` / `VeyraConfigSync` D-Bus config sync, and expanded single-instance Nexus settings GUI. Note: live multi-process TTY3 graphical interaction of the updated Nexus controls and `default_column_width` awaits user re-test.
- **Deferred to Phase 5 M5.3+**: `veyra-session` readiness/`fcitx5` supervision (M5.3), `Recorder` screen recording / `AreaPicker` live window capture via `veyra-portal` (`wlr-screencopy-unstable-v1` + PipeWire screencast, M5.4), `zh_CN` `.po` translation catalogs in `Caelestia.I18n`, live `fcitx5` IME typing verification, and full accessibility audit.

## Build C++ Plugin & Shaders

```bash
cmake -S veyra-shell \
      -B veyra-shell/build \
      -G Ninja -DVERSION=1.0.0 -DGIT_REVISION=d88fc0a1-veyra \
      -DDISTRIBUTOR=Veyra -DENABLE_MODULES="extras;plugin"
cmake --build veyra-shell/build
```

## Launch on `veyra-compositor`

```bash
cd veyra-compositor
RUST_LOG=veyra_compositor=info,smithay=warn cargo run --release --bin veyra-compositor -- \
  --scale 1.5 --prism-mode auto --spawn ../veyra-shell/run.sh
```

## Isolated TTY3 DRM Testing

To test `veyra-compositor` (`--backend drm`) + `veyra-shell` on TTY3 without interfering with a concurrent Hyprland / Caelestia session on another TTY:

```bash
./veyra-shell/run-tty-isolated.sh
```

Common options / environment overrides:
- Reset the isolated test profile (`/tmp/veyra-tty3` by default): `./run-tty-isolated.sh --reset`
- Override scale or compositor flags: `VEYRA_SCALE=2.0 ./run-tty-isolated.sh --disable-hw-cursor`

What `run-tty-isolated.sh` isolates:
- Starts an isolated session D-Bus (`dbus-run-session`) and clears `WAYLAND_DISPLAY`, `DISPLAY`, `HYPRLAND_INSTANCE_SIGNATURE`, `HYPRLAND_CMD`, and `DBUS_SESSION_BUS_ADDRESS`.
- Redirects `XDG_CONFIG_HOME`, `XDG_STATE_HOME`, `XDG_CACHE_HOME`, `XDG_DATA_HOME`, and `XDG_RUNTIME_DIR` into `/tmp/veyra-tty3` (seeding host `caelestia` config/state once if present, while preserving `PIPEWIRE_RUNTIME_DIR` and `PULSE_RUNTIME_PATH` / `PULSE_SERVER`).
- Binds Wayland socket `wayland-veyra` (`VEYRA_SOCKET_NAME`) instead of colliding with `wayland-1`.
