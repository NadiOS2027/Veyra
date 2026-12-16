# Veyra — System Architecture

> Status: target architecture; **Phases 1–7 complete** (officially closed 2026-12-04 in offline/headless/real-GPU/soak/`DESTDIR`-staging/single-display named-hardware scope across all 9 module directories: `veyra-compositor` + out-of-process GPL-3.0 `veyra-shell` ADR-012 + clean-room `veyra-ui` + `veyra-services` + `veyra-settings` + `veyra-session` + `veyra-portal` + `veyra-assets` + `veyra-apps`; **132/132** automated tests pass; ready for **Nadi OS** integration).
> Verified baseline: 2026-11-29; see [PLAN.md](PLAN.md).
> Decisions and their implementation status: [DECISIONS.md](DECISIONS.md).

## 1. Current reality and intended structure

The inspected root initially contained nine empty, non-Git directories. As of
2026-12-03, `veyra-compositor` contains the Rust/Smithay (`0.7.0`)
compositor (`coords`, `ipc`, `prism/{mod,pipeline,gpu_timer,effects}`, `layout/{mod,flow,animation}`,
`grabs`, `state`, `wayland/{compositor,dmabuf,ime,layer_shell,screencopy,session_lock,xdg_shell,seat,output}`,
`input`, `backend/{winit,drm,drm_util}`), `veyra-shell` contains the out-of-process
GPL-3.0 `caelestia-shell`-derived Quickshell `0.3.2` desktop shell (with locally
compiled C++ `Caelestia.*` plugin/shaders, `LICENSE`, `NOTICE`, built-in M3
schemes/wallpaper persistence, and zero `Quickshell.Hyprland` / `hyprctl` /
external `caelestia` CLI runtime invocations) speaking `zwlr_layer_shell_v1`,
`ext-session-lock-v1`, and Unix-domain NDJSON IPC v1 (`VEYRA_IPC_SOCKET`),
and `veyra-ui` contains the standalone non-GPL `Veyra.UI` Qt 6/QML design system
(`CMakeLists.txt`, `QtQuick.Shapes` anti-aliased rounded ripples, M3/Monet palette binding,
`VeyraIconButton`/`ConnectedCard`/`VeyraContextMenu`, and Nexus `font.pointSize` tokens),
`veyra-services` contains the non-GPL Rust (`zbus 5` / `tokio` / `toml`) configuration
authority and system-adapter daemon (`org.veyra.Services1`), `veyra-settings`
contains the clean-room Qt 6/QML single GUI settings entry point bound to
`org.veyra.Services1`, `veyra-session` contains the readiness-driven Rust
session orchestrator, `fcitx5` IME supervisor, systemd user unit templates,
`veyra.desktop`, isolated TTY3 session launcher, multi-component soak/recovery harness,
and `packaging/` release-staging + Arch/Nadi OS recipes, `veyra-portal` contains
the non-GPL Rust `xdg-desktop-portal-veyra` backend (`Settings`, `Screenshot`,
`ScreenCast` via `CommandScreenCastProvider` + `veyra-screencast-helper`, `FileChooser`,
`GlobalShortcuts`, `Access`, with `veyra-file-chooser` invoking native `veyra-files --chooser`
when staged), `veyra-assets` contains CC0-1.0
static SVG brand/app icons and 4K dark/light Prism wallpapers (`CMakeLists.txt` + `MANIFEST.md`),
and `veyra-apps` contains clean-room non-GPL Qt 6/QML (`Veyra.UI`) utilities (`veyra-files` with
`org.freedesktop.FileManager1` and native `--chooser`, `veyra-viewer`, and `veyra-capture`),
plus `veyra-apps/scripts/veyra-apps-env.sh` workspace XDG staging, live `${XDG_STATE_HOME}/veyra/scheme.json`
Monet palette synchronization, and Nadi OS `/etc/os-release` app-title handling.
Keeping `veyra-shell` out-of-process isolates its GPL-3.0 license from
`veyra-compositor`, `veyra-apps`, and other Veyra modules (ADR-012, ADR-016, ADR-017). Unless explicitly marked
as implemented Phases 1–7 behavior, all remaining arrows and
subsystems below remain **design targets**.

## 2. Module ownership

| Existing directory | Intended ownership | Boundary |
| --- | --- | --- |
| `veyra-compositor` | Rust/Smithay Wayland server; authoritative window state; Flow layout; input, outputs, scene, scheduling, Prism (including spanning-surface negotiation & `prism_benchmark`), backends, X11 integration | No dependency on shell/UI internals; graphical state changes are validated here |
| `veyra-shell` | Qt 6/QML panel, dock, launcher, overview, notification center, quick settings, widgets, lock-screen presentation, and canonical **Nexus** Settings GUI (`Settings` / `设置`) | Consumes unified `~/.config/veyra` configuration and system state via `veyra-services` (plus `org.nadios.System1` on Nadi OS), exposes single-instance Nexus (`org.veyra.Nexus.desktop` and `>Settings`) as the sole visible GUI settings entry, and sends compositor actions without owning a competing settings store or layout state (ADR-014) |
| `veyra-ui` | Shared QML components, design tokens, typography, spacing, motion, theme, localization/accessibility primitives | Reusable UI without compositor or system-policy ownership |
| `veyra-services` | Configuration authority and adapters for network, audio, Bluetooth, power, notifications, clipboard and device state | Integrates upstream facilities; clipboard operations still require compositor-mediated access rules |
| `veyra-session` | Startup/readiness, environment, supervision, recovery, shutdown, autostart, login-manager integration, soak harness & `packaging/` release staging (`stage-release.sh`, `arch/PKGBUILD`, `nixos/*`) | Lifecycle & packaging policy, not rendering or window placement; compositor crash recovery cannot promise preservation of its client connections |
| `veyra-portal` | Veyra XDG Desktop Portal backend (`xdg-desktop-portal-veyra`): `Settings`, `Screenshot` (`grim` + `PickColor` via `get_cursor_pos`), `ScreenCast` (`CommandScreenCastProvider` + PipeWire/`zwlr_screencopy` helper), `FileChooser`, `GlobalShortcuts`, `Access`, `Request`, `Session` + Qt6/QML dialog helpers (**Complete & portal-tested in M5.4; Phase 6 wired `--chooser`; M7.3 added `veyra-screencast-helper`**) | Backend behind `/usr/lib/xdg-desktop-portal`; fail-closed lock-screen checks, explicit consent (`veyra-consent-dialog` / `veyra-file-chooser` invoking `veyra-files --chooser` with `file_chooser.qml` fallback), `Request::Close()` cancellation, `Session::Close()` revocation, and reserved-shortcut protection; live PipeWire video consumer playback awaits Nadi OS / hardware verification |
| `veyra-settings` | Standalone clean-room Qt/QML fallback configuration client: display/Prism, input, appearance, desktop, power, services | Renamed from `veyra-setings` per ADR-013; hidden from desktop launchers (`NoDisplay=true` per 2026-12-05 ADR-014 update) as a non-shell/headless fallback while consuming `veyra-services` authoritative APIs |
| `veyra-apps` | Prioritized first-party utilities (`veyra-files` + `--chooser`, `veyra-viewer`, `veyra-capture`) on `Veyra.UI` + `org.veyra.Services1` + live `scheme.json` Monet sync (**Closed in Phase 6 2026-12-04 in offline/offscreen/D-Bus/App-Launcher/partial-TTY3 scope**) | Ordinary clean-room clients (non-GPL); interact only via documented XDG/D-Bus/portal interfaces (`org.freedesktop.FileManager1`, `org.freedesktop.portal.Screenshot`, `org.veyra.Services1`), honor Nadi OS `/etc/os-release` title rules, and stage desktop discovery via `scripts/veyra-apps-env.sh` without compositor-internal or GPL `veyra-shell` dependencies |
| `veyra-assets` | CC0-1.0 static icons, `veyra-logo`, and 4K dark/light Prism wallpapers (**Complete in M6.1**) | Track origin/license/version in `MANIFEST.md`; UI behavior and component logic belong in `veyra-ui` |

Notification delivery/state belongs to services; notification presentation belongs
to shell. Session coordinates lifecycle while each component owns its own
reconnection behavior. Prism is internal to compositor; a future crate split
inside that directory is possible, but no crate tree exists today.

## 3. Processes and communication — target

```text
veyra-session -- supervises/readiness --> compositor, services, shell, portal

ordinary applications ----- Wayland ----------------> veyra-compositor
veyra-shell --------------- Wayland surfaces --------> veyra-compositor
veyra-shell <------ versioned compositor control ----> veyra-compositor
shell / settings / apps <--- desktop service APIs ----> veyra-services
veyra-services <--------- upstream system APIs ------> Linux services

sandboxed applications --> xdg-desktop-portal frontend
                        --> veyra-portal backend
                        --> authorized compositor/services operations
                        --> PipeWire streams where required

shell / settings / graphical apps --> veyra-ui --> veyra-assets
veyra-compositor --> renderer/backends --> Linux graphics/input infrastructure
```

The shell and applications are peers as graphical clients; applications do not
render through the shell. Desktop services are not a mandatory pixel-data hop.
Shared UI/assets are library/resource dependencies, not additional IPC servers.

| Interface family | Mechanism / Status | Notes |
| --- | --- | --- |
| Client graphics, input and output description | Standard Wayland protocols (**Enabled in `veyra-compositor`**, including `fcitx5` IME & `zwlr_screencopy_manager_v1`) | `wl_compositor` v6, `wl_shm`, `zwp_linux_dmabuf_v1` v4/v3, `xdg_wm_base`, `zxdg_decoration_manager_v1`, `zwlr_layer_shell_v1` (v1–v4), `ext_session_lock_manager_v1` (v1), `zwlr_screencopy_manager_v1` (v3, lock-screen fail-closed), `wp_fractional_scale_v1`, `wp_viewporter`, `wl_seat`, `wl_data_device`, `wl_output`, `zxdg_output_manager_v1`, `zwp_text_input_manager_v3`, `zwp_input_method_manager_v2`, `zwp_virtual_keyboard_manager_v1` (IME lock-screen suppression and screencopy verified headlessly; live host `fcitx5` typing awaits TTY3 run) |
| Desktop configuration and system adapters | D-Bus `org.veyra.Services1` (**Implemented in `veyra-services` via Rust/`zbus 5`**) | `/org/veyra/Services1/Config` (`org.veyra.Services1.Config`: schema v1 read/set/patch/reload/effective-state + `ConfigChanged` & `EffectiveStateChanged` signals) and `/org/veyra/Services1/System` (`org.veyra.Services1.System`: non-blocking PipeWire/NM/BlueZ/UPower/`powerprofilesctl`/`fcitx5`/`systemctl suspend`/`gsettings` color-scheme); verified in unit + private `dbus-daemon` integration tests |
| Compositor control and observation | Versioned Unix-domain-socket NDJSON IPC v1 (**Implemented in `src/ipc.rs`**, socket path via `VEYRA_IPC_SOCKET` / `$XDG_RUNTIME_DIR/veyra-ipc-$WAYLAND_DISPLAY.sock`) | Event pushes (`type: "state"` including `locked`, `idle`, `keybindings`, `keyboard`, window `x/y/w/h`, `outputs[]`, `flow`, `input`, `type: "toggle_drawer"`, `type: "lock_session"`, `type: "idle_suspend"`) and client commands (`get_state`, `switch_workspace`, `focus_direction`, `center_column`, `cycle_width`, `toggle_floating`, `toggle_fullscreen`, `toggle_prism_ab`, `close_focused`, `cycle_output`, `switch_kb_layout`, `get_cursor_pos`, `set_blur`, `set_output_policy`, `set_xkb_config`, `set_flow_config`, `set_input_config`, `set_idle_config`, `set_dpms`, `set_keybindings`, `quit`; desktop-mutating commands gated with `session_locked` while locked); non-blocking reconnectable stream |
| Shell surface roles and locking | `zwlr_layer_shell_v1` (**Implemented for shell/bar/drawers**); `ext-session-lock-v1` (**Implemented & fail-closed headless-tested** across `veyra-compositor` + `veyra-shell` PAM unlock) | Control IPC never replaces lock security protocol; lock-client crash keeps opaque black screen and blocks desktop input/focus |
| User configuration | Unified XDG TOML tree at `~/.config/veyra/config.toml` (**Implemented in `veyra-services` M5.1 + wired into `veyra-settings` & `veyra-shell` M5.2**, ADR-014) | Authoritative `schema_version = 1` validation, atomic persistence, 200ms hot-reload watcher, requested/applied/effective state tracking, IPC sync to `veyra-compositor`, D-Bus round-trip in `veyra-settings`, and out-of-process `VeyraServices`/`VeyraConfigSync` + single `veyra-settings` routing in `veyra-shell` |
| Session supervision | Explicit `--ready-fd 3` orchestrator + `fcitx5`/daemon supervisor (**Implemented in `veyra-session` M5.3**) + systemd user unit templates (`systemd/*.service`) | Acyclic startup (`config probe -> compositor -> env propagation -> services -> {shell, fcitx5, filtered autostart}`), `XMODIFIERS=@im=fcitx` / `QT_IM_MODULES=wayland;fcitx;ibus` without legacy `GTK_IM_MODULE`, bounded crash recovery, and reverse teardown |

Prefer an upstream protocol over a private extension when it satisfies the
requirement. Before creating a private contract, specify owner, capability/version
negotiation, units, request/reply/events, errors, permissions and recovery. Public
names/paths and exact wire formats remain undecided; these tables are not APIs.

## 4. Compositor internals — conceptual decomposition

```text
Wayland state + input events + output/backend events
                         |
              authoritative compositor state
                         |
       Flow layout (logical coordinates only)
                         |
                 scene description
                         |
      output policy + Prism strategy + frame scheduler
                         |
          renderer / resolve / output submission
```

The Wayland subsystem owns client roles, surface state and configure/commit
lifecycle. Flow owns scrolling columns, window widths, focus/navigation,
floating/fullscreen transitions, workspaces, rules and gesture intent. It does
not choose texture sizes or sampling filters. Output/input subsystems own
transforms, seat/focus and topology. Scene construction turns committed state
into renderable content. Prism selects scale/resolve policy under capability and
budget constraints. Scheduler/backends own damage, synchronization, pacing and
submission.

In `veyra-compositor` (Phases 1–5 complete), this
decomposition is represented by single-crate module boundaries (`src/wayland/`
including `dmabuf.rs`, `ime.rs`, `layer_shell.rs`, `screencopy.rs`, `session_lock.rs`, `seat.rs`, and `xdg_shell.rs`, `src/grabs.rs`,
`src/layout/{flow,animation,mod}.rs` bridging pure logical `FlowEngine` and `Spring`
animations onto `smithay::desktop::Space` + `VeyraRenderElement` highp rounded-window
clips, concentric borders, pop-in/close & bidirectional vertical workspace slides,
and fail-closed lock isolation, `src/coords.rs`,
`src/prism/{mod,pipeline,gpu_timer,effects}.rs` implementing `NativeInteger`,
`NativeFractional`, and `IntegerSupersampling` + filtered `Linear` resolve with
non-blocking `GL_TIME_ELAPSED_EXT` queries and two-stage Dual-Kawase backdrop blur, `src/input.rs`,
`src/state.rs` with per-output `output_policies`, `IdleTracker` auto-lock/DPMS/suspend state, + hotplug recovery, and `src/backend/{winit,drm,drm_util}.rs`
including KMS hardware cursor plane scanout via `renderer_pixman` with automatic
software fallback, cursor-only offscreen reuse, and `DrmOutputTelemetry`) on pinned
`smithay 0.7.0`, `calloop 0.14.4`, and `GlesRenderer`. Both nested Wayland (`--backend winit`)
and standalone DRM/KMS + `libinput` + `libseat` (`--backend drm`, including `HDMI-A-3` `4K@60Hz`
supersampling, KMS cursor plane scanout, cursor-only reuse, `3` VT switch cycles, and isolated TTY3 `veyra-shell` runs) are
confirmed on physical hardware; offline `--release` build, `59` unit tests, `8` real-GPU GLES tests
(`tests/gles_prism_resolve.rs`), and `17` headless protocol integration tests
(`tests/headless_protocol.rs`, including `ext-session-lock-v1` fail-closed crash recovery, shell crash/restart client preservation, `fcitx5` IME lock-screen suppression, and `zwlr_screencopy_manager_v1` pixel capture + lock fail-closed) pass, while physical dual-monitor hotplug/spanning surfaces and Vulkan remain deferred.

## 5. Prism coordinate model

Maintain explicit spaces rather than reusing untyped dimensions:

| Space | Meaning | Typical users |
| --- | --- | --- |
| Logical | User-facing geometry and layout units | Flow, configure sizes, logical pointer positions, workspace geometry |
| Render | Client buffer texels and compositor render targets, each with its own transform | Texture import, clipping, effects, sampling and damage |
| Physical | Output-local device pixels | Final output images, KMS modes and hardware cursor placement |

For one unrotated output, let `W,H` be physical dimensions, `S > 0` the visual
output scale and `R >= 1` an integer reference scene-render multiplier:

```text
L = (W / S, H / S)
T = (W × R / S, H × R / S) = L × R
physical_point = (logical_point - output_logical_origin) × S
render_point   = (logical_point - output_logical_origin) × R
physical_point = render_point × S / R
```

These are ideal equations, not complete protocol or allocation rules. Real
implementation must account for output rotation, origins, transforms, client
buffer scale, viewport/crop, fractional geometry, pixel snapping and rounding.
Use explicit outward-rounded damage bounds and filter footprints; do not infer
input coordinates from rounded texture dimensions. Test forward/inverse input
transforms and cursor hotspots separately from scene rendering.

`R` is a compositor reference policy, not proof every client supplies a buffer at
that scale. Client buffer dimensions and compositor target dimensions must be
tracked independently. Low-resolution client content cannot acquire new detail
by being upscaled into a larger render target.

## 6. Rendering strategies and reference pipeline

Planned strategies are ordinary integer scaling, native fractional scaling,
integer supersampling with a resolve pass, and adaptive per-output selection.
Native integer rendering is a first-class path, not merely a fallback. For an
integer requested scale, prefer `R=S`, so the scene target equals native output
size and no supersampling resolve is required.

For example, a 27-inch 5K (`5120 × 2880`) display at 2x has logical dimensions
`2560 × 1440` and a reference scene target of `5120 × 2880`. Render at the
native output size and present; do not introduce an 8K intermediate scene or
downsampling solely for Prism. This omits the supersampling resolve, not ordinary
scene composition, effects or required client-buffer transforms. The geometry
is calculated; implementation and client behavior remain unverified.

The following pipeline is the correctness reference specifically for the optional
supersampling path, not the pipeline every output must use:

```text
capability/scale policy and client scale requests
    -> actual client buffers (inspect rather than assume)
    -> transformed scene composition into high-resolution target
    -> filtered resolve into physical output image
    -> synchronized presentation
```

At `3840 × 2160`, `S=3/2`, `R=3`, logical dimensions are `2560 × 1440`,
reference render dimensions `7680 × 4320`, and resolve ratio `2:1` per axis.
The target has four times the physical pixel area; that is not a prediction of
total runtime cost. Output at 120 Hz is an unverified reference goal.

If `S=p/q` in lowest terms, selecting `R=p` gives `R/S=q`, an integer resolve
ratio. This is a mathematical candidate, not the automatic choice. For example,
125% (`5/4`) with `R=5` gives a 4:1 ratio and 16 times physical pixel area.
A lower integer multiplier with a noninteger resolve may be more practical.
Compare costs and quality rather than maximizing integer ratios.

Protocol investigation includes output scale/preferred buffer scale,
`wl_surface` buffer mapping, fractional-scale, viewporter, logical output
description, DMA-BUF, explicit synchronization and presentation feedback.
`veyra-compositor` currently enables `wl_compositor` (v6), `wl_shm`,
`zwp_linux_dmabuf_v1` (v4/v3), `xdg_wm_base` (with `xdg_popup`), `wl_seat`,
`wl_data_device`, `wl_output` / `zxdg_output_manager_v1`, `wp_fractional_scale_v1`,
and `wp_viewporter`. Explicit sync (`linux-drm-syncobj`) and presentation
feedback remain unimplemented in Veyra. Check the selected
Smithay/protocol versions and each toolkit. Merely advertising an output scale
of 3 does not establish the desired logical size, configure size, viewport or
buffer content. Native GTK, Qt and Chromium paths need independent tests.

## 7. Adaptive policy, correctness and optimization

Policy inputs should include output mode/refresh, physical size/pixel density,
requested UI scale, GPU limits and memory budget, observed frame times, client
behavior and user preference. Size/density may inform the recommended UI scale;
it must not override a user-selected scale or force supersampling. Evaluate each
output independently: a 5K/2x output can use native integer rendering while a
4K/1.5x output evaluates supersampling or native fractional rendering. Do not
select one fixed internal resolution or a session-wide maximum render scale
for every output. Shared client buffers and spanning surfaces require explicit
per-surface scale negotiation and per-output mapping; independent output policy
does not imply independent buffers from every client. Report the
effective strategy, requested strategy and fallback reason. Apply resource caps
before allocation; fail conservatively to an available lower-cost strategy.
Use stable thresholds/hysteresis for later automatic switching rather than
oscillating scales. Mixed-output and spanning surfaces need explicit rules for
scale selection, per-output composition and transient reconfiguration.

Correctness comes before optimizations:

- Define alpha representation, blending/color space and filter behavior in the
  reference implementation; include transparent edges and clipping in tests.
- Damage transforms must include resolve/filter halos and buffer-age/history
  requirements. Partial repaint must match full repaint.
- Buffer reuse, DMA-BUF imports, fences and presentation must have explicit
  ownership/lifetime rules. “Zero-copy” is a measured path, not an assumption.
- Direct scanout is conditional on actual capabilities and matching geometry,
  format, synchronization and policy. A scene requiring supersampling/resolve
  may prevent scanout; do not promise both paths simultaneously.
- Fused resolve, tiled composition and reduced intermediate buffers are later
  experiments. Per-window downsampling followed by blending is not generally
  equivalent to resolving the composed scene, especially at transparent edges.

HDR, advanced color management, VRR and Vulkan require later scoped decisions.
Existing estimates of memory, bandwidth or millisecond cost do not establish
measured quality, utilization, latency or power. Use the PLAN.md benchmark gate.

## 8. Desktop lifecycle and security boundaries

The intended startup sequence is session environment and required service
readiness, compositor/socket readiness, then shell and dependent integrations.
The actual dependency graph must avoid services waiting for a shell that itself
waits for those services. Use explicit readiness and bounded failure handling.
Shut down in dependency order and document restart limitations.

A shell crash should preserve compositor-managed ordinary clients. A compositor
crash is a different failure class; preserving existing client connections is
not promised. Lock state is enforced by compositor protocol/state, not by shell
visibility. Lock-client failure must remain fail-closed until authenticated
unlock. Authentication implementation is unresolved.

Portal backend requests must preserve frontend authorization, cancellation,
revocation and least-privilege boundaries. Screenshot/screencast/remote-input
APIs must not become unrestricted compositor-control shortcuts. Configuration
adapters must distinguish user-session actions from privileged system changes.
Detailed security contracts and tests remain future implementation work.
