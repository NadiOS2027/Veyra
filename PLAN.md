# Veyra — Master Project Plan

> Status: **Phases 1–7 complete** (officially closed 2026-12-04 per user direction in offline/headless/real-GPU/soak/`DESTDIR`-staging/single-display named-hardware scope across all 9 module directories; **132/132** automated workspace tests pass; ready for **Nadi OS** integration, with M7.4 live TTY3 full-session hardware-matrix checks and distro package builds explicitly carried into Nadi OS development).
> Baseline date: 2026-11-29 (Asia/Kuala_Lumpur).
> Primary project documentation language: English.

## 1. Purpose and evidence rules

This document defines Veyra's vision, constraints, priorities, and milestone gates.
Read it together with [AGENTS.md](AGENTS.md), [ARCHITECTURE.md](ARCHITECTURE.md),
and [DECISIONS.md](DECISIONS.md). Local module plans may refine implementation
details; they must not silently redefine project-wide boundaries.

Every capability statement must distinguish:

- **Verified fact:** observed in the local tree or demonstrated by a recorded test.
- **Design target:** intended behavior or an adopted architectural direction.
- **Unverified hypothesis:** an expectation requiring an experiment or measurement.

An accepted design decision does not imply an implemented feature. A directory
name, upstream library capability, earlier discussion, or successful build alone
does not establish working Veyra functionality.

## 2. Verified baseline

On 2026-11-29, the Veyra workspace initially contained nine empty,
non-Git module directories. Re-inspection after Milestone 1 (2026-11-29) shows:

| Existing directory | Observed contents | Git status at inspection |
| --- | --- | --- |
| `veyra-apps` | Phase 6 M6.2–M6.4 complete (non-GPL Qt 6/QML on `Veyra.UI` + `org.veyra.Services1`; offline/offscreen/D-Bus/App-Launcher/partial-TTY3 scope): `CMakeLists.txt`, `README.md`, `scripts/veyra-apps-env.sh` (workspace XDG launcher/portal staging verified via `/usr/bin/qs`), `common/{app_init,veyra_app_bridge}.{hpp,cpp}` (live `${XDG_STATE_HOME}/veyra/scheme.json` Monet palette watcher + `/etc/os-release` Nadi OS bare-vs-prefixed app title rule + async `openFileChooser`), `apps/files/*` (`veyra-files` + `org.freedesktop.FileManager1` + `Chooser.qml` `--chooser`/`--req` native File Chooser replacing GTK dialogs + 100% user-controlled localized sidebar + editable address bar + sysfs disk model name + `.desktop` terminal launch + extensible `VeyraContextMenu` + Nexus 1:1 `font.pointSize`), `apps/viewer/*` (`veyra-viewer` + JPEG EXIF + `shell.wallpaper_path` + native File Chooser), `apps/capture/*` (`veyra-capture` + `org.freedesktop.portal.Screenshot` + `grim`/`slurp`/`get_cursor_pos` fallback + native File Chooser), `apps/*/data/org.veyra.*.desktop`, `tests/*`; **3/3** `ctest` pass (`test_veyra_files`, `test_veyra_viewer`, `test_veyra_capture`), `qmllint` 0 `Error:` lines, 4 offscreen GUI launches clean (`0` errors/`0` binding loops) | Not a Git work tree; no `.git` entry |
| `veyra-assets` | Phase 6 M6.1 complete (CC0-1.0 static brand & theme bundle): `CMakeLists.txt`, `README.md`, `MANIFEST.md`, `icons/hicolor/scalable/apps/{veyra-logo,org.veyra.{Files,Viewer,Capture,Settings}}.svg`, `wallpapers/{veyra-prism-dark,veyra-prism-light}.{svg,png}` (`3840 × 2160` PNGs rendered via `rsvg-convert`); CMake/Ninja configure exits `0` | Not a Git work tree; no `.git` entry |
| `veyra-compositor` | Phases 1–7 complete (`--ready-fd`/`$NOTIFY_SOCKET`, `text-input-v3` / `input-method-v2` / `virtual-keyboard-v1` `fcitx5` IME, `zwlr_screencopy_manager_v1` with lock-screen fail-closed, idle auto-lock/DPMS/suspend executor, runtime-reconfigurable `KeybindTable`, dynamic `set_output_policy`/`set_xkb_config`/`set_flow_config`/`set_input_config`/`set_idle_config`/`set_dpms`/`set_keybindings` IPC v1, spanning-surface `wl_output.enter`/`leave` + highest overlapped scale negotiation via `outputs_for_window`/`preferred_scale_for_outputs`; **87/87** offline tests): `Cargo.toml`, `Cargo.lock`, `README.md`, `src/` (`coords`, `ipc`, `readiness`, `prism/{mod,pipeline,gpu_timer,effects}`, `layout/{mod,flow,animation}`, `grabs`, `state`, `wayland/{compositor,dmabuf,ime,layer_shell,screencopy,session_lock,xdg_shell,seat,output}`, `input`, `backend/{winit,drm,drm_util}`), `examples/{shm_smoke_client,prism_benchmark}.rs`, `tests/{gles_prism_resolve,headless_protocol}.rs` | Not a Git work tree; no `.git` entry |
| `veyra-portal` | Phase 5 M5.4 + Phase 7 M7.1/M7.3 complete (`Cargo.toml`, `Cargo.lock`, `README.md`, `src/{lib,main,portal,request,session,settings_sync,compositor_lock,backends,readiness}.rs`, `helpers/{consent_dialog.qml,veyra-consent-dialog,file_chooser.qml,veyra-file-chooser,screencast/{CMakeLists.txt,main.c,wlr-screencopy-unstable-v1.xml}}`, `tests/integration.rs`, `data/*`, `systemd/*`): `org.freedesktop.impl.portal.desktop.veyra` (`Settings`, `Screenshot` + `PickColor` via `grim` / `get_cursor_pos`, `ScreenCast` backed by `CommandScreenCastProvider` + `veyra-screencast-helper` over `libpipewire-0.3` 1.6.12 & `zwlr_screencopy_manager_v1` v3, `FileChooser`, `GlobalShortcuts`, `Access`, `Request`, `Session`), `org.veyra.Services1` settings mirror, release helper discovery without embedded workspace paths, lock-screen blocking, cancellation & revocation; `cargo clippy` 0 warnings & **15/15** offline unit+integration tests pass (including real `/usr/lib/xdg-desktop-portal` 1.22.1 frontend round-trip & `ScreenCast` child lifecycle) | Not a Git work tree; no `.git` entry |
| `veyra-services` | Phase 5 M5.1 + M5.4 complete (`Cargo.toml`, `Cargo.lock`, `README.md`, `src/{lib,main,config,state,watcher,compositor_bridge,adapters,dbus,readiness}.rs`, `tests/integration.rs`): unified `~/.config/veyra/config.toml` (`schema_version = 1`), atomic persistence, 200ms hot-reload watcher, scheduled light/dark mode (`auto_color_scheme_schedule`, `light_mode_start`/`dark_mode_start`) + `gsettings` sync, `[keybindings]` schema + conflict/VT-switch validation, IPC v1 compositor bridge (`set_idle_config`, `set_keybindings`, `idle_suspend` -> `systemctl suspend`), `powerprofilesctl` sync, `org.veyra.Services1` D-Bus service; **11/11** offline tests pass (including private `dbus-daemon`) | Not a Git work tree; no `.git` entry |
| `veyra-session` | Phase 5 M5.3 + Phase 7 M7.1/M7.3 complete (`Cargo.toml`, `Cargo.lock`, `README.md`, `src/{lib,main,readiness,env,config_probe,autostart,process,supervisor}.rs`, `tests/{integration,soak_recovery}.rs`, `data/veyra.desktop`, `systemd/*`, `scripts/veyra-tty-isolated.sh`, `packaging/{README.md,stage-release.sh,veyra-shell-launcher.sh,arch/PKGBUILD,nixos/{flake.nix,nadi-os-module.nix}}`): readiness-driven `--ready-fd 3` startup, D-Bus activation propagation, dynamic `org.veyra.Services1.Config` `fcitx5` IME supervision, XDG autostart deduplication, bounded crash recovery, ordered reverse teardown, 40-mutation FD/RSS soak & 5-crash recovery harness, and full 9-module `DESTDIR` release staging; `cargo clippy` 0 warnings & **15/15** offline unit+integration+soak tests pass | Not a Git work tree; no `.git` entry |
| `veyra-settings` | Phase 5 M5.2 + Phase 7 M7.1 packaging complete (renamed from `veyra-setings` per ADR-013; `CMakeLists.txt`, `README.md`, `data/org.veyra.Settings.desktop`, `src/{main,servicesclient}.{hpp,cpp}`, `qml/Main.qml`, 7 TOML-aligned pages `qml/pages/*.qml`, `tests/test_settings_roundtrip.cpp`): non-GPL Qt 6/QML (`Veyra.UI`) single GUI settings entry bound to `org.veyra.Services1`; CMake build + `test_settings_roundtrip` (`1/1` against `veyra-services` + private `dbus-daemon`) + `qmllint` exit `0` | Not a Git work tree; no `.git` entry |
| `veyra-shell` | Phase 4 **GPL-3.0 derivative of `caelestia-shell`** (`d88fc0a1`) + Phase 5 harmonized + Phase 7 M7.1 non-Git CMake install (`cmake --build` 0 errors, `zh_CN.mo` + `en_US.mo` compiled via `Caelestia.I18n`): full Caelestia Material 3 QML UI + compiled C++ `Caelestia.*` plugin/SDF shaders (`build/`), `CMakeLists.txt` (non-Git fallback + installs `LICENSE` and `NOTICE`), `LICENSE`, `NOTICE`, `README.md`, `run.sh`, `run-tty-isolated.sh`, Veyra IPC v1 + `ext-session-lock-v1`, `/veyra` XDG paths, `VeyraServices` (`org.veyra.Services1`) + `VeyraConfigSync`, unified single-instance Nexus GUI | Not a Git work tree; no `.git` entry |
| `veyra-ui` | Standalone clean-room `Veyra.UI` Qt 6/QML module (`CMakeLists.txt`, `README.md`, `Veyra/UI/{qmldir,Tokens,Theme,VeyraAnim,VeyraColorAnim,VeyraIcon,VeyraText,StateLayer,StyledRect,FrameShell,VeyraBadge,VeyraButton,VeyraIconButton,ConnectedCard,VeyraContextMenu,VeyraSwitch,VeyraSlider,VeyraSelect,VeyraTextField,SettingRow,SectionCard}.qml`) with `QtQuick.Shapes` anti-aliased rounded ripple (`StateLayer`), M3/Monet `palette` map (`Theme`), and Nexus 1:1 `font.pointSize` tokens (`Tokens`); `cmake --install` verified + `qmllint` exits `0` with 0 `Error:` lines | Not a Git work tree; no `.git` entry |

The root still has no `.git` entry; all nine planned module directories (`veyra-apps`,
`veyra-assets`, `veyra-compositor`, `veyra-services`, `veyra-session`,
`veyra-portal`, `veyra-settings`, `veyra-shell`, and `veyra-ui`) now contain
implementation code or static asset definitions.

Locally verified host toolchain and hardware facts (2026-11-29):

- **OS & toolchain:** Arch Linux (`Linux 7.3.6-arch1-1 x86_64`), `rustc 1.99.1`,
  `cargo 1.99.1`, system Wayland/EGL/GLES/GBM/DRM/libinput/xkbcommon libraries,
  `Qt 6.12.1`, and `gtk4 4.24.2`.
- **Pinned compositor dependencies:** `smithay 0.7.0`, `calloop 0.14.4`, and
  `wayland-server 0.31.14` in [veyra-compositor/Cargo.lock](veyra-compositor/Cargo.lock).
- **Detected GPUs:** Intel Arrow Lake-S (`00:02.0`) and NVIDIA GeForce RTX 5060
  Ti (`02:00.0`, driver `620.73.04`).

Phase 1, Phase 2, and Phase 3 M3.1–M3.3 evidence recorded in [veyra-compositor/README.md](veyra-compositor/README.md):

- **Locally verified in sandbox (`veyra-compositor`, offline):** `cargo fmt --check`,
  `cargo clippy --all-targets --offline -- -D warnings`, `cargo build --all-targets --offline`,
  and `cargo test --offline -- --nocapture`:
  - `33` unit tests (`coords`, `prism` policy/budget/p50-p95-p99 timing, `layout::flow`
    logical columns/centering/workspaces/restoration, `layout::animation` critically-damped
    springs, and `backend::drm_util` refresh calculation, preferred mode selection, CRTC
    assignment, multi-output logical origins, `Argb8888` KMS cursor buffer, `DrmOutputTelemetry`
    VBlank percentiles, and independent 5K/200% vs 4K/150% DRM Prism policy);
  - `3` real-GPU OpenGL ES tests in `tests/gles_prism_resolve.rs` on `/dev/dri/renderD129`
    (`NVIDIA GeForce RTX 5060 Ti`, `OpenGL ES 3.2 NVIDIA 620.73.04`) verifying
    `6646×4200 -> 3323×2100` `Xbgr8888` offscreen+resolve pixel RGB/alpha (`255`) and
    `Flipped180` orientation parity, `256000`-byte exact partial-damage vs full-repaint
    equivalence, hardware `GL_TIME_ELAPSED_EXT` render/resolve queries, and `discard_in_flight()`
    query isolation across strategy changes (`glErr=0x0`);
  - `7` headless Wayland protocol tests in `tests/headless_protocol.rs` covering SHM lifecycle,
    maximize/unmaximize + `xdg_popup`, `wp_fractional_scale_v1` / `wp_viewporter` / `wl_compositor`
    v6 negotiation (`preferred_scale=360` at 4K/150%), Flow multi-client configure/scrolling/centering/workspaces,
    concurrent mixed-DPI / conservative `1.25x` fallback policies, and multi-output hotplug
    disconnect recovery + pointer clamping.
- **User-reported host graphical verification (Phases 1 & 2 on Arch Linux host Wayland session, `WAYLAND_DISPLAY=wayland-2`, Intel Arrow Lake-S + NVIDIA RTX 5060 Ti `620.73.04`):**
  - Core globals & GPU sharing: `zwp_linux_dmabuf_v1` (v4/v5 on `/dev/dri/renderD129`,
    `672` formats), `zxdg_output_manager_v1` (v3), `wl_compositor` v6, `wp_fractional_scale_manager_v1`,
    `wp_viewporter`, `xdg_wm_base`, `wl_shm`, `wl_seat`, and `wl_output`.
  - Native toolkit matrix confirmed working for display, drag/resize, popups,
    and input: `shm_smoke_client`, Chromium (`google-chrome-stable --ozone-platform=wayland`),
    GTK4 (`nautilus`), Qt 6 (`qml6`), and `kitty`.
  - Phase 1 release timing after `eglSwapInterval(0)` + `surface_bound` fixes (`1046`
    frames, zero ANR): `avg_render_us=149`, `max_render_us=2541`,
    `avg_submit_us=49`, `max_submit_us=2330`.
  - Phase 2 `1.5x` supersampling acceptance (`--scale 1.5 --prism-mode auto`): confirmed all 4
    native Wayland apps open cleanly with crisp supersampled output (visibly sharper than `1.5x`
    direct fractional).
  - Phase 2 `2.0x` `NativeInteger` acceptance (`--scale 2.0 --prism-mode auto`): confirmed
    `effective_strategy=NativeInteger`, `estimated_mb=0`, zero offscreen allocation, native `2x`
    client buffers (`2426×1834` for `1213×917` logical), and `58`-frame exit summary
    (`avg_render_us=341`, `max_render_us=1781`, `avg_resolve_us=0`, `avg_submit_us=148`).
  - Phase 2 same-session A/B benchmark (`--scale 1.5 --prism-mode auto` + `Ctrl+Shift+P` toggle,
    host window `3323×2100`, `264` frames, `gpu_timers_supported=true`):
    `IntegerSupersampling { render_scale: 3 }` (`6646×4200 -> 3323×2100`, `117` frames,
    `offscreen_mb=106`) measured CPU render `avg/p50/p95/p99/max = 352/236/597/3970/7220 µs`,
    CPU resolve `46/32/80/367/934 µs`, GPU render `101/56/164/1342/4969 µs` (`116` samples),
    and GPU resolve `809/297/4689/9361/9361 µs` (`67` samples); `NativeFractional` (`3323×2100`,
    `147` frames, `offscreen_mb=0`) measured CPU render `248/187/405/1869/4235 µs`, CPU
    resolve `0 µs`, GPU render `120/86/342/746/799 µs` (`142` samples), GPU resolve `0`
    (with `1` lagging async sample from the prior strategy before the M2.3 polish fix).
- **Separate X11 compatibility status (per §5 & ADR-010):** `/usr/bin/Xwayland`
  and `/usr/bin/glxgears` are present on the host while `xwayland-satellite` is
  not installed; X11 bridge runtime remains evaluated separately and disabled in
  the native Wayland compositor.
- **User-reported Phase 3 physical host / TTY confirmations:**
  - M3.1 Flow tiling + `zxdg_decoration_manager_v1` SSD + focus borders + spring animations confirmed on nested host session (`WAYLAND_DISPLAY=wayland-2`).
  - M3.2–M3.3 standalone TTY run (`--backend drm --scale 1.5 --prism-mode auto --spawn kitty`, `m33.log`, `/dev/dri/card2` + `/dev/dri/renderD129` NVIDIA GeForce RTX 5060 Ti `620.73.04`, `HDMI-A-3` `3840×2160 @ 60.00 Hz`, `atomic_modesetting=true`, `cursor_w=256`, `cursor_h=256`, `hw_cursor_planes=1`, `gpu_timers_supported=true`) confirmed working across `3` Flow windows, `3` `Ctrl+Alt+F1` `PauseSession`/`ActivateSession` VT switches, live `Ctrl+Shift+P` A/B toggle, `Ctrl+Shift+C`/scroll feel, and clean `Ctrl+Shift+Escape` exit (`2437` frames total; `hw_cursor_frames=1543`, `sw_cursor_frames=0`, `cursor_only_frames=817`, `composited_frames=2042`, `direct_scanout_frames=0`, `vblank_p50_us=16686` across `2037` samples):
    - `IntegerSupersampling { render_scale: 3 }` (`7680×4320 -> 3840×2160`, `2422` frames, `126 MiB` offscreen): CPU render `avg/p50/p95/p99/max = 105/68/254/303/2964 µs`, CPU resolve `81/38/360/731/3466 µs`, CPU submit `195/160/539/878/16582 µs`, GPU render `1929/639/8184/13961/60359 µs` (`1591` samples), GPU resolve `376/191/1547/4365/9615 µs` (`1591` samples).
    - `NativeFractional` (`15` frames, `0 MiB` offscreen): CPU render `198/241/280/280/280 µs`, CPU resolve `0 µs`, CPU submit `110/143/160/160/160 µs`, GPU render `4578/3984/11880/11880/11880 µs` (`14` samples).
- **Still unverified / unimplemented:** Physical multi-monitor hotplug/spanning-surface runtime tests and `Ctrl+Shift+O` switching on two simultaneously connected displays; power measurements; `--disable-hw-cursor` software fallback TTY run; and all eight non-compositor modules. (Exit on NVIDIA atomic DRM emits one benign upstream log `smithay::backend::drm::device::atomic: Failed to restore previous state. Error: Invalid argument (os error 22)`.) Earlier Gamescope/XWayland observations and GPU cost estimates were not reproduced here and must not be reported as Veyra measurements.

## 3. Vision — design target

**Veyra Desktop** aims to be a complete, modular Linux Wayland desktop environment:

> Clarity in every pixel. Flow in every motion.

Its defining directions are a Rust/Smithay compositor, a Qt 6/QML desktop shell,
Niri-inspired scrolling tiling, comprehensive graphical settings, a shared design
system, and **Veyra Prism**, an adaptive HiDPI subsystem with optional integer
supersampling. Its policy selects a suitable path for each display and requested
UI scale; supersampling is not mandatory.
Prism belongs inside `veyra-compositor`; it is not a tenth repository or an
external nested-compositor wrapper. “Veyra Flow” is the working name for the
logical scrolling layout engine, not an existing crate or standalone service.

Long-term completeness includes notifications, launcher, overview, locking,
session management, network/audio/power integration, portals, file-management
integration, accessibility, and Chinese/English localization. None exists in
the inspected tree. First-party applications are incremental work, not a reason
to delay the rendering feasibility experiment.

## 4. Architectural commitments — design targets

1. Keep compositor, shell, services, session, portals, settings, UI, applications,
   and assets within the nine boundaries in ARCHITECTURE.md. Use the canonical
   directory spelling `veyra-settings` (renamed from `veyra-setings` per ADR-013).
2. Use Rust and Smithay for the compositor; begin by evaluating Calloop and an
   EGL/OpenGL ES renderer. Vulkan is a future evaluation, not an initial rewrite.
   Pin actual dependency versions only after checking the chosen upstream APIs.
3. Use Qt 6/QML for shell and graphical interfaces; introduce C++ only where
   integration needs it. A Quickshell experiment may inform the design but is
   not a shipped implementation or an established dependency.
4. Keep layout in logical coordinates, independent of output and render scale.
   Make logical/render/physical transforms explicit and testable.
5. Support planned integer, native fractional, and supersampling paths. Adapt
   per output, within measured resource limits, with a user override and a
   conservative fallback. Prefer native integer rendering when the requested
   scale is an integer; do not add an oversized intermediate target or resolve
   pass solely to enable supersampling. Never force a common render resolution
   such as 8K across outputs.
6. Keep the shell outside the compositor process. Noncritical desktop component
   failure should be recoverable without destroying the graphical session.
7. Prefer documented upstream Wayland/D-Bus/XDG interfaces. Version private
   compositor IPC and document ownership, failures, and compatibility.
8. Share a configuration model between GUI and files; keep one authoritative
   owner for each setting and define validation and migration before exposing it.
9. Measure correctness, image quality, frame pacing, memory, and power. Do not
   translate theoretical bandwidth into a claimed GPU utilization or frame time.

## 5. Milestone roadmap — Phases 1–7 complete (ready for Nadi OS integration)

Milestones are ordered by dependencies, not dates:
- **Phase 0 (Foundation):** `veyra-compositor` Cargo build/lint/test skeleton is
  established; repository/Git initialization and non-compositor module
  foundations remain pending.
- **Phase 1 (Nested prototype):** **Complete** (user-confirmed host matrix for
  native Chromium, GTK4 `nautilus`, Qt 6 `qml6`, `kitty`, and `shm_smoke_client`,
  with separated render/submit timing recorded in [veyra-compositor/README.md](veyra-compositor/README.md);
  X11 compatibility is documented separately and deferred).
- **Phase 2 (Prism feasibility):** **Complete** (nested prototype scope) —
  Adaptive per-output policy (`Auto`/`NativeInteger`/`NativeFractional`/`Supersample`),
  `wp_fractional_scale_v1`, `wp_viewporter`, `wl_compositor` v6, opaque `Xbgr8888`
  offscreen composition + `Linear` resolve, non-blocking `GL_TIME_ELAPSED_EXT` GPU
  timer queries, `/dev/dri/renderD129` pixel/damage/timer verification, mixed-DPI /
  1.25x fallback headless tests, and host `1.5x` 4-app, `2.0x` `NativeInteger`, and
  `264`-frame A/B measurements are recorded in [veyra-compositor/README.md](veyra-compositor/README.md).
  Multi-output spanning-surface runtime composition and power profiling remain future Phase 4+ items.
- **Phase 3 (Standalone compositor and Flow):** **Complete** (standalone single-display
  named-hardware scope) — Milestones 3.1–3.3 (`FlowEngine` + `FlowLayout` + tuned
  critically-damped `Spring` animations + `zxdg_decoration_manager_v1` SSD +
  standalone `--backend drm` DRM/KMS + GBM + `libinput` + `libseat` + KMS hardware
  cursor plane via `renderer_pixman` + cursor-only supersampling fast path + per-output
  VBlank/scanout telemetry + multi-output viewport/hotplug logic) pass all offline checks
  (`33`/`3`/`7`) and were confirmed in the user's standalone Arch Linux TTY run (`m33.log`:
  `4K@60Hz` `R=3` `8K->4K` supersampling, `1543` HW cursor frames with `0` SW fallbacks,
  `817` cursor-only frames, `vblank_p50_us=16686`, and `3` clean VT switch cycles;
  see [veyra-compositor/README.md](veyra-compositor/README.md)). Physical multi-monitor
  spanning-surface / hotplug validation remains tracked alongside Phase 4+.
- **Phase 4 (Desktop shell and shared UI):** **Complete** (single-display named-hardware & headless protocol scope; remaining localization catalog/IME/capture items carried into Phase 5+) — **Verified facts:**
  - `veyra-compositor` implements `zwlr_layer_shell_v1`, compositor-enforced `ext-session-lock-v1` (fail-closed black screen + zero desktop input/focus leak on lock-client crash), versioned NDJSON IPC v1 (`VEYRA_IPC_SOCKET` including `locked`, `lock_session`, `toggle_drawer`, window geometry `x/y/w/h`, XKB `keyboard` layouts/LEDs, `switch_kb_layout`, `get_cursor_pos`, `set_blur`, and locked-state command gating), Dual-Kawase frosted layer blur, `highp` GLES rounded-window/concentric-border shaders, unified pop-in/close animations, bidirectional full-height vertical workspace slide, exclusive-layer focus/viewport restoration, and tiled CSD geometry recovery; **72/72 offline tests pass** (`51` unit + `7` GPU GLES + `14` headless protocol, including `headless_session_lock_lifecycle_and_fail_closed_crash_recovery` and `headless_shell_crash_and_restart_preserves_clients_and_reclaims_viewport`).
  - Per user direction (ADR-012), `veyra-shell` runs out-of-process under GPL-3.0 with `LICENSE`, `NOTICE`, compiled C++ SDF/shader plugins (`cmake --build`), zero `Quickshell.Hyprland` / `hyprctl` / external `caelestia` CLI runtime invocations, self-contained Material 3 dark/light schemes (`BuiltInSchemes.js`) + wallpaper persistence, and `WlSessionLock` (`Super+L`, Launcher `>Lock`, PAM unlock, automatic fail-closed re-lock on shell restart), while `veyra-ui` remains clean-room (`Veyra.UI`) for non-GPL first-party apps/settings.
  - User-confirmed on isolated TTY3 DRM (`./run-tty-isolated.sh` on NVIDIA RTX 5060 Ti `4K@60Hz` / `1.5x` & native): shell launch, App Launcher (`OsIcon` & `Super+D`), workspaces, `kitty` / Chrome rendering & first-window CSD sizing, smooth 4K/1.5x rounded corners, and startup/PAM lock UI load; `Super+L` lock, bidirectional workspace slide UI, and TTY3 kill/restart of `quickshell` were additionally verified in headless protocol tests (`72/72`), with live TTY3 confirmation available in [veyra-compositor/README.md](veyra-compositor/README.md).
  - **Carried into Phase 5+:** `zh_CN` `.po` translation catalogs (`po_files` currently empty in `veyra-shell/plugin/src/Caelestia/I18n/CMakeLists.txt`), Wayland `text-input-v3` IME, full AT-SPI/`Accessible.*` audit, `wlr-screencopy-unstable-v1` / PipeWire screencast portal for `AreaPicker` and `Recorder`, and physical multi-monitor runtime testing.
- **Phase 5 (Services, settings and integration):** **Complete** (Milestones 5.1–5.4 offline/headless/real-portal/named-hardware scope; live TTY3 soak of newly added auto-idle/screencopy/`zh_CN`/helper-UI/keybindings/schedule paths + Phase 6–7 & Nadi OS OS-integration carryovers tracked below) — Architecture locked by ADR-013/014/015. **M5.1 verified facts (2026-12-03):** `veyra-compositor` adds `--ready-fd`/`$NOTIFY_SOCKET` readiness, native `text-input-v3`/`input-method-v2`/`virtual-keyboard-v1` `fcitx5` IME + lock-screen suppression, `zwlr_screencopy_manager_v1` (with fail-closed lock-screen gating), idle auto-lock/DPMS/suspend executor + DRM blanking, dynamic `[keybindings]` table (`set_keybindings` IPC v1), and dynamic config IPC v1 (`84/84` offline tests: `59` unit + `8` GPU GLES + `17` headless protocol; `--release` build passes); `veyra-services` implements unified `~/.config/veyra/config.toml` (`schema_version = 1`), atomic save + 200ms hot-reload watcher, scheduled light/dark theme switcher (`auto_color_scheme_schedule` + `gsettings` fallback), `[keybindings]` schema/conflict/VT-switch validation, async IPC v1 compositor bridge (`set_idle_config`, `set_keybindings`, `idle_suspend` -> `systemctl suspend` adapter), `powerprofilesctl` sync, and `org.veyra.Services1` D-Bus (`11/11` offline tests: `8` unit + `3` private `dbus-daemon` integration; `--release` build passes). **M5.2 verified facts (2026-12-03):** `veyra-ui` adds 8 accessible keyboard-navigable form controls (`VeyraBadge`, `VeyraButton`, `VeyraSwitch`, `VeyraSlider`, `VeyraSelect`, `VeyraTextField`, `SettingRow`, `SectionCard`; `qmllint` exits `0`); `veyra-settings` preserves the clean-room Qt 6/QML standalone settings client bound bidirectionally to `org.veyra.Services1` (`test_settings_roundtrip` `1/1` against `veyra-services`); per explicit user direction, `veyra-shell` migrates XDG `/caelestia` paths to `/veyra`, compiles `zh_CN.mo` (`988` translated messages) + `en_US.mo` into `Caelestia.I18n` (`cmake --build` 0 errors), unifies configuration through `VeyraServices` + `VeyraConfigSync`, keeps `>` launcher commands strictly English-keyed (`Actions.qml` / `ActionItem.qml`), adds Country -> City + Open-Meteo global geocoding Weather (`WorldCities.js` ~230+ cities / ~68 countries + live global search), adds non-Nadi OS OS-locale/portal scope warnings, adds scheduled Light/Dark mode controls (`WallpaperAndStyle.qml`), and adds `ShortcutsPage.qml` (`qmllint` reports `0` `Error:` lines on modified/added QMLs). **M5.3 verified facts (2026-12-03):** `veyra-session` implements `--ready-fd 3` startup synchronization, D-Bus activation env propagation, filtered XDG autostart, Wayland-native `fcitx5` supervision + live `ConfigChanged` toggle, bounded crash recovery (`250ms`–`5s`, 5/60s circuit breaker), ordered reverse teardown, systemd user unit templates, `veyra.desktop`, and `scripts/veyra-tty-isolated.sh` (`13/13` offline tests: `8` unit + `5` integration). **M5.4 verified facts (2026-12-03):** `veyra-portal` (`xdg-desktop-portal-veyra`) implements `Request`, `Session`, `Settings`, `Screenshot` (`grim` + `PickColor` via `get_cursor_pos`), `ScreenCast`, `FileChooser`, `GlobalShortcuts`, and `Access`, plus Qt6/QML interactive helpers (`veyra-consent-dialog` / `veyra-file-chooser`, `qmllint` 0 warnings/0 errors), `org.veyra.Services1` live settings mirror, fail-closed compositor lock-screen block, `Request::Close()` cancellation, `Session::Close()` revocation, and reserved-shortcut blocking (`12/12` offline tests: `6` unit + `6` integration including real `/usr/lib/xdg-desktop-portal` 1.22.1 frontend round-trip). **Phase 6–7 & Nadi OS carryovers (explicitly marked out of Phase 5 closure):** OS-wide timezone & `/etc/locale.conf` mutation plus out-of-the-box system-wide `xdg-desktop-portal-veyra` / `prefers-color-scheme` registration (reserved for future NixOS-based **Nadi OS**, warned in UI on other distros); continuous PipeWire ScreenCast frame streaming (`pw-stream` / `pipewire-rs`); physical multi-monitor hotplug/spanning validation; full AT-SPI accessibility audit; and user-verified live TTY3 exercise of the newly closed features.
- **Phase 6 (Application experience):** **Complete** (officially closed 2026-12-04 in offline/offscreen/D-Bus/App-Launcher/partial-TTY3 verification scope; live TTY3 confirmation of final `veyra-files` fixes & native `--chooser`, deep live polish of `veyra-viewer`/`veyra-capture`, and packaging install carry into Phase 7) — Architecture locked by ADR-016. **M6.1 verified facts (2026-12-03):** [veyra-assets/README.md](veyra-assets/README.md) provides CC0-1.0 clean-room SVG icons (`veyra-logo`, `org.veyra.{Files,Viewer,Capture,Settings}`), dual 4K (`3840 × 2160`) dark & light Prism wallpapers (`svg` + pre-rendered `png` verified via `file`), [veyra-assets/MANIFEST.md](veyra-assets/MANIFEST.md), and CMake installation rules (`cmake -S veyra-assets -B veyra-assets/build -G Ninja` exits `0`). **M6.2–M6.4 & post-TTY3 polish verified facts (2026-12-03 – 2026-12-04):** [veyra-apps/README.md](veyra-apps/README.md) delivers non-GPL Qt 6/QML (`Veyra.UI`) utilities sharing `veyra-app-common` (`VeyraAppBridge` over `org.veyra.Services1` with `NameOwnerChanged` hot-reconnect, `SetValue` reply `applied` parsing, live `${XDG_STATE_HOME}/veyra/scheme.json` Monet palette sync, `/etc/os-release` Nadi OS bare-vs-prefixed `appTitle` rule, bilingual `trBi` switching, and async `openFileChooser`): (1) `veyra-files` with directory navigation, unified click/double-click + extensible `VeyraContextMenu` (replacing the action bar), 100% user-controlled localized sidebar + `+` recommended folders, editable `~`/absolute address bar, sysfs physical disk model display, `.desktop`-aware terminal launch, sorting/filtering, hidden-file toggle, trash/copy/cut/paste, `org.freedesktop.FileManager1` (`ShowFolders`, `ShowItems`, `ShowItemProperties`), and native `veyra-files --chooser` (`Chooser.qml`) wired into `veyra-portal/helpers/veyra-file-chooser`, `veyra-viewer`, and `veyra-capture` to replace GTK File Chooser; (2) `veyra-viewer` with Nexus M3 styling, sibling scan, zoom/pan/rotate/flip, pure-C++ JPEG EXIF metadata parser, **Set as Wallpaper** persistence via `shell.wallpaper_path`, and **Reveal in Files** via `org.freedesktop.FileManager1`; and (3) `veyra-capture` with Nexus M3 styling, Fullscreen/Region/PickColor capture modes, countdown cancel, `org.freedesktop.portal.Screenshot` async request/`Response` client (handling `(ddd)`/`av`/`ad`/`QVariantList` color tuples), `grim`/`slurp`/`get_cursor_pos` fallback, HEX/RGB/HSL swatch copy, and atomic PNG saves. In parallel, `Veyra.UI` added `VeyraIconButton`, `ConnectedCard`, `VeyraContextMenu`, `QtQuick.Shapes` anti-aliased rounded Material ripple (`StateLayer`), M3/Monet `palette` mapping (`Theme`), and Nexus 1:1 `font.pointSize` tokens (`Tokens`), while `veyra-apps/scripts/veyra-apps-env.sh` stages `PATH`/`XDG_DATA_DIRS`/`XDG_DATA_HOME`/`VEYRA_UI_IMPORT_PATH` into session/shell launchers (verified via real `/usr/bin/qs` `DesktopEntries.applications.values` discovering all 3 `org.veyra.{Files,Viewer,Capture}` entries alongside 44 system entries). `cmake --build veyra-apps/build` exits `0`, `ctest --test-dir veyra-apps/build --output-on-failure` passes **3/3** (`test_veyra_files`, `test_veyra_viewer`, `test_veyra_capture`), `/usr/lib/qt6/bin/qmllint -I veyra-ui` reports `0` `Error:` lines across all updated `Veyra.UI` controls and app QMLs, 4 offscreen GUI smoke launches (`veyra-files`, `veyra-files --chooser`, `veyra-viewer`, `veyra-capture`) run with `0` binding loops / `0` QML errors, and regression suites pass (`veyra-compositor` **84/84**, `veyra-services` **11/11**, `veyra-portal` **12/12**, `veyra-settings` **1/1**, `veyra-session` **13/13**). **Phase 7 carryovers:** user live TTY3 confirmation of the final `veyra-files` 4-item fix round and native `--chooser`, deep live TTY3 polish of `veyra-viewer` and `veyra-capture`, physical multi-monitor validation, Prism optimization/profiling benchmarks, and distro/NixOS/`cmake --install` packaging.
- **Phase 7 (Daily-use and release readiness):** **Complete** (officially closed 2026-12-04 per user direction across M7.1–M7.3 offline/real-GPU/soak/`DESTDIR`-staging verification scope with **132/132** cross-workspace tests passing; M7.4 live TTY3 hardware-matrix checks & distro package builds explicitly carried into **Nadi OS** development; architecture locked by ADR-017).
  - **M7.1 verified facts (2026-12-04):** Added [veyra-ui/CMakeLists.txt](veyra-ui/CMakeLists.txt) and [veyra-settings/data/org.veyra.Settings.desktop](veyra-settings/data/org.veyra.Settings.desktop); removed hardcoded developer paths from [veyra-settings/CMakeLists.txt](veyra-settings/CMakeLists.txt), [veyra-apps/CMakeLists.txt](veyra-apps/CMakeLists.txt), and `--release` builds of [veyra-portal/src/main.rs](veyra-portal/src/main.rs) (`helper_search_candidates` with `VEYRA_PORTAL_HELPER_DIR` + `/usr/lib/veyra-portal`; `veyra-portal` `cargo fmt --check`, `cargo clippy -- -D warnings`, and **13/13** tests pass); updated [veyra-shell/CMakeLists.txt](veyra-shell/CMakeLists.txt) + [veyra-shell/NOTICE](veyra-shell/NOTICE) for non-Git fallback `VERSION`/`GIT_REVISION` and GPL-3.0 `LICENSE` + `NOTICE` installation; and created [veyra-session/packaging/](veyra-session/packaging/README.md) (`stage-release.sh`, `veyra-shell-launcher.sh`, Arch Linux split `arch/PKGBUILD` passing `bash -n`, and unbuilt Nadi OS `nixos/{flake.nix,nadi-os-module.nix}`). Full `stage-release.sh --destdir /tmp/veyra-stage-m71` run exited `0` (all 4 Rust `--release --offline` crates + all 5 CMake `Release` modules built and installed cleanly; `veyra-portal` **13/13**, `veyra-settings` **1/1**, `veyra-apps` **3/3** passed; `0` developer workspace leaks in staged text files and `0` local workspace strings in staged `xdg-desktop-portal-veyra`, with `220` upstream `~/.cargo/registry/src/...` dependency panic strings noted for distro `--remap-path-prefix`/`strip`).
  - **M7.2 verified facts (2026-12-04):** Added spanning-surface scale negotiation (`outputs_for_window`, `preferred_scale_for_outputs`, and `wl_output.enter`/`leave` + highest overlapped scale dispatch in `notify_all_surfaces_scale_preferences`) in [veyra-compositor/src/state.rs](veyra-compositor/src/state.rs), `2` GPU GLES tests (`gles_five_k_native_integer_skips_supersampling_and_matches_direct_reference` and `gles_concurrent_mixed_dpi_5k_native_and_4k_supersample_spanning_surface`) in [veyra-compositor/tests/gles_prism_resolve.rs](veyra-compositor/tests/gles_prism_resolve.rs), `1` headless protocol test (`headless_spanning_surface_mixed_dpi_scale_negotiation_and_live_policy_update`) in [veyra-compositor/tests/headless_protocol.rs](veyra-compositor/tests/headless_protocol.rs), and [veyra-compositor/examples/prism_benchmark.rs](veyra-compositor/examples/prism_benchmark.rs). `veyra-compositor` `cargo fmt --check`, `cargo clippy --all-targets --offline -- -D warnings`, and `cargo test --offline` pass (**87/87**: `59` unit + `10` GPU GLES + `18` headless protocol). Controlled real-GPU benchmark (`cargo run --release --offline --example prism_benchmark -- --frames 60 --warmup 10` on `/dev/dri/renderD129` NVIDIA RTX 5060 Ti, GLES 3.2 NVIDIA `620.73.04`, 4 surfaces + `320×180` moving logical patch, `GL Err = 0`, excluding KMS presentation/power/bandwidth %) measured GPU render/resolve `p50` (`µs`): `5K@2.0x NativeInteger` (`0 MiB` offscreen) `342/0`, `4K@1.5x NativeFractional` (`0 MiB`) `192/0`, `4K@1.5x R=3 Full` (`126.6 MiB`) `810/156`, `4K@1.5x R=3 Partial` (`126.6 MiB`) `174/155`, and concurrent `5K Native + 4K R=3` `1157/156` (full table in [veyra-compositor/README.md](veyra-compositor/README.md)).
  - **M7.3 verified facts (2026-12-04):** Added `veyra-screencast-helper` ([veyra-portal/helpers/screencast/](veyra-portal/helpers/screencast/main.c)) built with CMake/Ninja (`-Wall -Wextra -Werror`, `libpipewire-0.3` `1.6.12` + `wayland-client` `1.26.0` + bundled upstream `wlr-screencopy-unstable-v1.xml`, `--check-caps` passes) and wired `CommandScreenCastProvider` + `--screencast-helper` into [veyra-portal/src/backends.rs](veyra-portal/src/backends.rs) and [veyra-portal/src/main.rs](veyra-portal/src/main.rs) (`15/15` `veyra-portal` tests pass including stream startup, `Session.Close()` child termination, `Request.Close()` cancellation, and fail-closed errors). Updated `stage-release.sh` & `arch/PKGBUILD` and re-verified full `DESTDIR` staging (`0` leaks, staged `veyra-screencast-helper --check-caps` passes). Added [veyra-session/tests/soak_recovery.rs](veyra-session/tests/soak_recovery.rs) (`15/15` `veyra-session` tests pass): `40` alternating D-Bus + atomic TOML mutations converged `veyra-portal` `Settings` (`color-scheme = 2`) with `veyra-services fd 12->12 (delta=0), rss 8216->8876 KiB (+660 KiB)` and `veyra-portal fd 12->12 (delta=0), rss 7820->7960 KiB (+140 KiB)`, and `3x SIGKILL` `veyra-shell` + `2x SIGKILL` `veyra-services` preserved compositor PID while recovering `org.veyra.Services1`.
  - **Final closure regression sweep (2026-12-04):** All automated suites passed **132/132** in a single end-to-end verification pass (`veyra-compositor` `87/87`, `veyra-services` `11/11`, `veyra-portal` `15/15`, `veyra-session` `15/15`, `veyra-settings` `1/1`, `veyra-apps` `3/3`), plus `veyra-screencast-helper --check-caps` exit `0`.
  - **Carried into Nadi OS integration & M7.4 hardware matrix:** Live TTY3 confirmation of final `veyra-files` fixes & native `--chooser`, deep live TTY3 polish of `veyra-viewer`/`veyra-capture`, interactive `fcitx5` typing, live PipeWire `ScreenCast` consumer playback (e.g. OBS/Chromium WebRTC), physical dual-monitor hotplug/spanning validation, multi-vendor (AMD/Intel) GPU runs, NixOS `flake.nix` / `nadi-os-module.nix` builds on a Nix host + `makepkg` package generation, power profiling, `linux-drm-syncobj` explicit sync, and X11/XWayland compatibility.

| Phase | Scope | Required evidence before completion |
| --- | --- | --- |
| 0 — Foundation | Boundaries, toolchain and dependency selection, local module plans, interface conventions, build/test skeleton | Reproducible minimal build and checks; documented ownership and interface proposals; actual repository initialization only within an authorized task |
| 1 — Nested prototype | Smithay nested Wayland backend, basic native clients, explicit coordinate spaces, minimal input/window lifecycle; evaluate X11 compatibility separately | Native Chromium/Chrome, GTK and Qt examples launch, resize and receive correct input; reproducible logs/configuration; an X11 compatibility result labeled separately from native Wayland |
| 2 — Prism feasibility | Integer render-scale requests, reference supersampling and resolve, native fractional fallback, damage correctness, per-output policies | 5K/200% native integer geometry without supersampling resolve; 4K/150% supersampling reference geometry; simultaneous mixed-output policies; client buffer-scale evidence; visual comparisons and GPU timings; correct pointer/popups/dragging; mixed-DPI migration and fallback tests |
| 3 — Standalone compositor and Flow | DRM/KMS, input/seat lifecycle, scrolling columns, floating/fullscreen, workspaces/multi-output; frame scheduling, hardware cursor and sync/scanout evaluation | Standalone session on named hardware/driver; layout and hotplug tests; stable frame pacing; explicit capability/fallback reporting; suspend/resume and output-loss recovery results |
| 4 — Desktop shell and shared UI | Qt/QML panel, dock, launcher, quick settings, notifications UI, overview, theme and localization primitives; lock UI integration | Usable shell on real documented interfaces; shell restart preserves clients; keyboard/accessibility basics; locking validated as a compositor security contract rather than a full-screen QML window |
| 5 — Services, settings and integration | Configuration, network/audio/Bluetooth/power adapters, GUI settings, session supervision, portal backend | GUI/file configuration round trips; independent service restart; deterministic readiness/shutdown; permission/cancellation tests and real application portal tests |
| 6 — Application experience | File-manager integration and prioritized first-party utilities | Coherent UI, localization and accessibility; install/launch/integration evidence; scope chosen from demonstrated desktop needs |
| 7 — Daily-use and release readiness | Optimization, recovery, multi-vendor validation, packaging, distribution checks | Reproducible release builds, integration coverage, hardware matrix, soak tests, documented limitations and measured regressions |

Minimal session and configuration scaffolding may be introduced earlier when a
prototype needs them; full desktop integration remains Phase 5. Basic rendering
measurement starts in Phase 1, not Phase 7. Native Wayland feasibility is the
first critical gate; shell polish must not hide a failed scaling model.

Arch Linux is the locally detected host distribution and the initial validation
platform. Nix/Flakes may later supply reproducible environments. NixOS, Fedora,
openSUSE and GPU-vendor support require independent validation.

## 6. Prism reference and acceptance criteria

For physical dimensions `W × H`, requested visual scale `S > 0`, and chosen
integer scene render scale `R >= 1`:

```text
Logical dimensions: L = (W / S, H / S)
Reference render dimensions: T = (W × R / S, H × R / S)
Render-to-physical ratio per axis: R / S
Reference render-target pixel-area ratio: (R / S)^2
```

Select the path per output using its native mode, physical size/pixel density,
requested UI scale, client behavior, resource budget and user preference. Physical
size/density can inform an initial recommendation; the user controls UI size.
Do not infer a fixed strategy from the diagonal size or the label “HiDPI.”

| Example configuration | Logical desktop | Reference scene target | Intended path |
| --- | --- | --- | --- |
| 27-inch 5K (`5120 × 2880`), 200%, `S=R=2` | `2560 × 1440` | `5120 × 2880` | Native integer rendering; no supersampling resolve |
| 4K (`3840 × 2160`), 150%, `S=1.5`, candidate `R=3` | `2560 × 1440` | `7680 × 4320` | Optional supersampling with 2:1 resolve, subject to validation/budget |

These are calculated reference geometries and design targets, not runtime
results. With integer `S` and `R=S`, the target equals the physical output and
`R/S=1`: integer UI scaling does not require a larger-than-output scene target.
Both displays may use different paths in the same session. The policy must not
promote the 5K display to 8K because a different output uses supersampling.
Client-buffer mapping and surfaces spanning outputs still need separate tests.

The supersampling reference is `3840 × 2160 @ 120 Hz`, `S = 1.5`, logical `2560 × 1440`,
`R = 3`, render `7680 × 4320`, and a `2:1` resolve per axis. This is an
experimental target, not a default, benchmark, or hardware guarantee.

Test the same scene against a native fractional baseline. Record hardware,
driver, toolkit versions, backend, output mode, policy, actual client buffers,
filter/color handling, memory, GPU timestamps and frame-time distribution.
Cover static text, scrolling, transparency, rounded edges, popups, video,
cross-output moves, cursor/input alignment and scale changes. Include full
repaint and partial-damage cases. A 120 Hz target has an approximately 8.33 ms
frame interval; meeting it end to end is unverified.

## 7. Open hypotheses and deferred choices

| Question | Validation or decision gate |
| --- | --- |
| Can native clients supply the desired high-resolution buffers while preserving logical geometry? | Phase 1–2 client/toolkit matrix; inspect negotiated state and actual buffer dimensions |
| Does Prism improve quality enough for its cost? | Controlled visual comparisons plus measured frame time, memory and power |
| Can mixed-DPI, multi-output surfaces avoid resampling artifacts and input errors? | Cross-output and fractional-origin tests, including spanning surfaces |
| Is fused/tiled resolve equivalent to the reference scene pipeline? | Alpha, color-space, clipping, filter-halo and damage comparisons before optimization |
| Which X11 compatibility approach fits? | Evaluate XWayland integration or xwayland-satellite against actual dependencies, scale behavior and focus/input needs |
| Which private IPC schema, configuration schema and service split should ship? | Document a minimal versioned contract before implementation; TOML, zbus and systemd user services are planned candidates |

Do not promise universal native-client scale compliance, zero-copy, direct
scanout, explicit sync, HDR, VRR, or a particular GPU cost without evidence.
HDR/color management and alternative GPU backends need separate decisions.

## 8. Plan maintenance

Record durable rationale in DECISIONS.md and interface changes in
ARCHITECTURE.md. Keep temporary work lists in module/task records rather than
turning this charter into a running transcript. When completing a gate, link
the implementation revision, test instructions, results and remaining limits.
Refresh the baseline through a new inspection; never rewrite planned work as
implemented merely because an agent generated code.
