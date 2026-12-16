# veyra-compositor

> Status: **Phases 1–5 complete** (single-display named-hardware, headless protocol & offline verification scope: `zwlr_layer_shell_v1`, `ext-session-lock-v1`, `zwlr_screencopy_manager_v1`, `text-input-v3`/`input-method-v2`/`virtual-keyboard-v1` `fcitx5` IME, NDJSON IPC v1 + idle auto-lock/DPMS/suspend executor, Dual-Kawase blur, `highp` rounded windows/borders, pop-in/close & bidirectional vertical workspace slide); Phases 6–7 & physical multi-monitor runtime validation remain deferred.  
> Baseline docs: [PLAN.md](../PLAN.md), [ARCHITECTURE.md](../ARCHITECTURE.md), [DECISIONS.md](../DECISIONS.md).

## 1. Scope & Module Boundaries

`veyra-compositor` is the authoritative Wayland compositor for Veyra. It runs either nested (`--backend winit`) or standalone on Linux TTY/KMS (`--backend drm`, auto-detected when `WAYLAND_DISPLAY`/`DISPLAY` are unset) while preserving explicit boundaries for Prism (Phase 2), Flow & DRM/KMS (Phase 3), and Shell/IPC (Phase 4):

- [`src/coords.rs`](src/coords.rs): Explicit `Logical`, `Render`, and `Physical` coordinate spaces and forward/inverse conversions (keeps layout independent of render/output scale).
- [`src/prism/mod.rs`](src/prism/mod.rs): Prism policy engine (`PrismMode`, `PrismBudget`, `OutputRenderPolicy::resolve`, `toggle_fractional_ab`) and per-strategy `FrameTimingStats` / `TimingBucket` tracking CPU (`render`/`resolve`/`submit`) and GPU (`render`/`resolve`) avg/p50/p95/p99/max microseconds.
- [`src/prism/gpu_timer.rs`](src/prism/gpu_timer.rs): Non-blocking `GL_TIME_ELAPSED_EXT` GPU timer query ring (`GpuTimerPool`) with `GL_GPU_DISJOINT_EXT` handling, `discard_in_flight()` across live strategy switches, and automatic no-op fallback if unsupported.
- [`src/prism/pipeline.rs`](src/prism/pipeline.rs): `PrismPipeline` implementing direct composition (`NativeInteger` / `NativeFractional`) and reference offscreen opaque `Xbgr8888` `GlesTexture` (`T = L × R`) composition followed by a `TextureFilter::Linear` resolve pass (`W × H`, skipping redundant full-screen clear on opaque `Xbgr8888` targets), isolating surfaceless offscreen FBO passes from host `EGLSurface` bind/submit.
- [`src/layout/animation.rs`](src/layout/animation.rs): Analytical critically-damped `Spring` animations in logical coordinates driving crisp horizontal camera glides, column/window repositioning, and workspace switch slides with zero idle wakeups once settled.
- [`src/layout/flow.rs`](src/layout/flow.rs): Pure logical Veyra Flow engine (`FlowEngine<K>`, `FlowConfig`, `ColumnWidthPreset`, `FocusDirection`, `WindowLayer`) managing multi-workspace horizontally scrolling columns, width presets (`1/3`, `1/2`, `2/3`, `1.0`), focused column centering (`center_focused_column`), column stacking/moving, floating geometry, and maximized/fullscreen restoration.
- [`src/prism/effects.rs`](src/prism/effects.rs): `VeyraEffectPipeline` providing `#version 100` `precision highp float` SDF rounded-window clipping (`RoundedSurfaceRenderElement`), physical-coordinate concentric borders (`RoundedBorderRenderElement`), close/workspace snapshot shaders (`ClosingSurfaceRenderElement`), and Dual-Kawase frosted layer backdrop blur (`FrostedLayerRenderElement`).
- [`src/layout/mod.rs`](src/layout/mod.rs): `FlowLayout` bridging `FlowEngine<ObjectId>` and `Spring` animations onto `smithay::desktop::Space<Window>`, unified `VeyraRenderElement` scene emission (client surfaces/popups, highp rounded clips/borders, pop-in/close animations, bidirectional full-height vertical workspace slide with `OutgoingWorkspaceWindow` snapshots), terminal cell-rounding centering, tiled CSD stale-geometry nudge recovery, explicit primary-output viewport selection (`set_viewport_for_output`), `xdg_toplevel` configure/state synchronization (`Tiled*`, `Activated`, `Maximized`, `Fullscreen`), `ext-session-lock-v1` fail-closed black render/isolation, and `surface_under` / `output_for_point` / `lock_surface_under` hit-testing.
- [`src/state.rs`](src/state.rs): Authoritative `VeyraState`, `IdleConfig` / `IdleTracker` auto-lock/DPMS/suspend state, `SurfaceFocus`, `ClientState`, DMA-BUF v4/v3 initialization, `wl_compositor` v6 / `wp_fractional_scale_v1` / `wp_viewporter` / `zxdg_decoration_manager_v1` (`Mode::ServerSide`) / `ext-session-lock-v1` / `zwlr_screencopy_manager_v1` state, XKB layout cache & LED snapshot, per-output `output_policies`, spanning-surface multi-output negotiation (`outputs_for_window`, `preferred_scale_for_outputs`, `notify_all_surfaces_scale_preferences`), separated `cursor_dirty` vs `pending_redraw`, hotplug recovery (`set_active_primary_output`, `clamp_pointer_to_outputs`, `cycle_active_output`), Flow workspace/layout actions, resize anchor state, and Wayland socket registration.
- [`src/grabs.rs`](src/grabs.rs): `MoveSurfaceGrab` and `ResizeSurfaceGrab` implementing `PointerGrab<VeyraState>` for interactive floating move/resize (automatically promoting dragged/resized tiled windows onto Flow's floating layer).
- [`src/ipc.rs`](src/ipc.rs): Versioned (`version: 1`) NDJSON Unix domain socket IPC server (`VEYRA_IPC_SOCKET` / `$XDG_RUNTIME_DIR/veyra-ipc-$WAYLAND_DISPLAY.sock`) pushing compositor `locked`, `idle`, workspace, `output` + `outputs[]` (with effective strategy & fallback reason), Prism, `flow`, `input`, window (`x`/`y`/`w`/`h`), and `keyboard` (`layouts`/`active_layout`/`caps_lock`/`num_lock`) state snapshots plus `toggle_drawer` / `lock_session` / `idle_suspend` events while accepting client commands (`get_state`, `switch_workspace`, `focus_direction`, `center_column`, `cycle_width`, `toggle_floating`, `toggle_fullscreen`, `toggle_prism_ab`, `close_focused`, `cycle_output`, `switch_kb_layout`, `get_cursor_pos`, `set_blur`, `set_output_policy`, `set_xkb_config`, `set_flow_config`, `set_input_config`, `set_idle_config`, `set_dpms`, `quit`; gated while locked).
- [`src/readiness.rs`](src/readiness.rs): Startup readiness emitter supporting `--ready-fd <fd>` (`WAYLAND_DISPLAY` + `VEYRA_IPC_SOCKET` lines) and `$NOTIFY_SOCKET` (`READY=1` datagram).
- [`src/wayland/`](src/wayland/mod.rs): `wl_compositor` (v6), `wl_shm`, `zwp_linux_dmabuf_v1` (`dmabuf.rs`), `wp_fractional_scale_v1`, `wp_viewporter`, `xdg_shell` + `zxdg_decoration_manager_v1` (toplevels, server-side decoration preference, maximize/fullscreen, move/resize requests, constrained `xdg_popup` tracking & grabs), `zwlr_layer_shell_v1` (`layer_shell.rs`: `Overlay`/`Top`/`Bottom`/`Background` stacking, exclusive zone Flow viewport reservation, input-region passthrough, and `Exclusive`/`OnDemand` keyboard focus), `zwlr_screencopy_manager_v1` (`screencopy.rs`: v3 frame capture with fail-closed lock-screen suppression), `ext-session-lock-v1` (`session_lock.rs`: compositor-enforced lock boundary with fail-closed opaque black screen on lock-client death), native Wayland `fcitx5` IME (`ime.rs`: `zwp_text_input_manager_v3`, `zwp_input_method_manager_v2` with cursor-anchored popups & lock-screen suppression, and `zwp_virtual_keyboard_manager_v1`), `wl_seat` (including `SurfaceFocus` and `cursor_dirty` tracking), `wl_data_device`, and `wl_output` / `zxdg_output_manager_v1`.
- [`src/input.rs`](src/input.rs): `WinitInput` / `LibinputInputBackend` → Smithay `Seat` pointer/keyboard dispatch across surfaces/popups, click-to-focus, `Ctrl+Shift+Scroll` / `Super+Scroll` horizontal camera panning, VT switching (`Ctrl+Alt+F1..F12`), and compositor shortcuts for Prism and Flow (see §3).
- [`src/backend/winit.rs`](src/backend/winit.rs): Nested `winit` + `GlesRenderer` backend, `EGLDevice` render-node resolution for DMA-BUF v4 feedback, synchronous DMA-BUF import validation (`after_dispatch`), `PrismPipeline` execution, and separated `render` / `resolve` / `submit` timing.
- [`src/backend/drm_util.rs`](src/backend/drm_util.rs): Pure-logic KMS mode refresh calculation, preferred mode selection, CRTC assignment planning, multi-output horizontal placement, `DrmCapabilityReport`, `DrmOutputTelemetry` (cursor/scanout counters + VBlank p50/p95/p99), KMS-compatible `Fourcc::Argb8888` default cursor builder, and multi-output Prism policy unit tests.
- [`src/backend/drm.rs`](src/backend/drm.rs): Standalone DRM/KMS + GBM + `libinput` + `libseat` backend (`--backend drm`), `udev` connector hotplug/disconnect recovery, direct scanout (`FrameFlags::DEFAULT`), KMS hardware cursor plane scanout (`ALLOW_CURSOR_PLANE_SCANOUT` + `renderer_pixman` HiDPI cursor scaling with automatic software fallback), cursor-only supersampling fast path (`can_reuse_offscreen`), per-output Prism policy sync + telemetry, VBlank interval pacing, and `Ctrl+Alt+F1..F12` VT suspend/resume.
- [`examples/shm_smoke_client.rs`](examples/shm_smoke_client.rs): Self-contained `wl_shm` + `xdg_toplevel` + `wl_seat` test client that renders a `480x320` test pattern, dynamically resizes on `xdg_toplevel::configure`, logs pointer/keyboard events, and exits on `Esc` or `xdg_toplevel::close`.
- [`examples/prism_benchmark.rs`](examples/prism_benchmark.rs): Real-GPU headless EGL/GLES benchmark harness (`--frames`, `--warmup`, `--json`) comparing `5K@2.0x` direct `NativeInteger`, `4K@1.5x` `NativeFractional`, `4K@1.5x R=3` full/partial-damage supersampling, and concurrent mixed-DPI rendering with `GL_TIME_ELAPSED_EXT` GPU timer readbacks.
- [`tests/gles_prism_resolve.rs`](tests/gles_prism_resolve.rs): GPU-backed GLES tests verifying `6646×4200 -> 3323×2100` offscreen+resolve pixel RGB/alpha (`255`) and orientation against `Transform::Flipped180` direct reference, `5K@2.0x` direct `NativeInteger` rendering without supersampling, concurrent mixed-DPI (`5K@2.0x` + `4K@1.5x R=3`) spanning-surface rendering, byte-for-byte partial-damage vs full-repaint equivalence, hardware `GL_TIME_ELAPSED_EXT` render+resolve timer queries, `discard_in_flight()` cross-strategy isolation, Dual-Kawase frosted blur + cutout, Dual-Kawase frosted rounded translucent XDG window blur, and `highp` 4K/1.5x rounded-corner & concentric-border symmetry.
- [`tests/headless_protocol.rs`](tests/headless_protocol.rs): Headless integration tests verifying core globals, `wl_shm` mapping, maximize/unmaximize configure round-trips, `xdg_popup` constrained geometry, Phase 2 Prism protocol negotiation (`wp_fractional_scale_v1`, `wp_viewporter`, `wl_compositor` v6), mixed-DPI / conservative `1.25x` fallback policies, spanning-surface scale negotiation across mixed-DPI outputs + live policy switches (`headless_spanning_surface_mixed_dpi_scale_negotiation_and_live_policy_update`), Phase 3 Flow multi-client configure/scrolling/centering/workspaces, multi-output hotplug disconnect recovery + pointer clamping, and Phase 4 `zwlr_layer_shell_v1` + IPC v1 (`get_state`, `switch_workspace`, `switch_kb_layout`, `get_cursor_pos`, window geometry), initial configure bounds/SSD handshake, tiled CSD stale-geometry nudge recovery, `ext-session-lock-v1` fail-closed crash recovery, and shell crash/restart Flow client preservation + viewport reclaim.

## 2. Build & Headless Verification (Verified Locally)

Verified on Arch Linux (`rustc 1.99.1`, `smithay 0.7.0`, `Cargo.lock` locked):

```bash
cd veyra-compositor

# Gate A: formatting, lint, and full build
cargo fmt --check
cargo clippy --all-targets --offline -- -D warnings
cargo build --all-targets --offline

# Gate B: unit tests (59) + GPU GLES pixel/timer tests (10) + headless protocol tests (18) = 87
cargo test --offline -- --nocapture

# Gate C (M7.2): real-GPU Prism benchmark on /dev/dri/renderD129
cargo run --release --offline --example prism_benchmark -- --frames 60 --warmup 10
```

Notes:
- First-time dependency resolution requires network access (`cargo fetch`); subsequent builds and tests run offline via `--offline`.
- Gate B runs hermetically using `ListeningSocket::bind_absolute` in a `tempfile::TempDir`, so it does not require `XDG_RUNTIME_DIR` or a host compositor.

## 3. Host Graphical Verification

> [!IMPORTANT]
> In sandboxed environments where `XDG_RUNTIME_DIR` is unset or inaccessible, graphical startup (`winit`) cannot connect to the host display server. Build/headless success does **not** establish graphical runtime success. Run the steps below inside an active desktop Wayland session.

### Phase 4 Veyra Shell Verification (TTY3 & Headless Verified)

Launch `veyra-compositor` + `veyra-shell` in isolated DRM TTY3 mode or nested mode:

```bash
# Isolated TTY3 DRM session (does not interfere with an active TTY session)
./veyra-shell/run-tty-isolated.sh

# Or nested host launch at 1.5x Prism
cd veyra-compositor
RUST_LOG=veyra_compositor=info,smithay=warn cargo run --release --bin veyra-compositor -- \
  --scale 1.5 --prism-mode auto --spawn ../veyra-shell/run.sh
```

Verified behaviors & shortcuts:
- `Super+D`, `Super+Space`, standalone `Super` tap, or clicking `OsIcon` toggles Launcher cleanly without stealing clicks through `Region` `Intersection.Xor` passthrough;
- `Super+1..0` switches workspaces smoothly with bidirectional full-height vertical slide animations; `Super+L` (or Launcher `>Lock`) activates `ext-session-lock-v1` + PAM lock screen (and re-locks fail-closed if `veyra-shell` restarts while locked);
- Killing and restarting `veyra-shell` reclaims layer exclusive zone / restores Flow keyboard focus without terminating ordinary Flow clients, and reconnects IPC state seamlessly.

### Phase 3 Milestones 3.2–3.3 Standalone TTY Verification (TTY Verified)

Run on a real Linux TTY (`Ctrl+Alt+F3`, logged into a session with `seatd` or `systemd-logind`, no host `WAYLAND_DISPLAY` / `DISPLAY`):

```bash
cd veyra-compositor
RUST_LOG=veyra_compositor=info,smithay=warn cargo run --release --bin veyra-compositor -- --backend drm --scale 1.5 --prism-mode auto --spawn kitty
```

On dual-GPU laptops/desktops (`Intel + NVIDIA`), you can explicitly select a card node with `--drm-device /dev/dri/card1` or `--drm-device /dev/dri/card2` if auto-detection picks an unexpected connector, or pass `--disable-hw-cursor` to force composited software cursor fallback. Verify:
- `Standalone DRM/KMS capability report` logs card path, render node, `atomic_modesetting`, `cursor_w`/`cursor_h`, `hw_cursor_enabled`, `hw_cursor_planes`, GL renderer, DMA-BUF format count, `cursor_mode`, and `scanout_policy`;
- Mouse cursor moves smoothly via `libinput` + KMS cursor plane, `Ctrl+Shift+C` centers the focused column, `Ctrl+Shift+Scroll` (or `Super+Scroll`) pans horizontally, `Ctrl+Shift+O` switches active output on multi-display setups, `Ctrl+Shift+P` switches Prism A/B cleanly, and `Ctrl+Alt+F1..F12` suspends/resumes cleanly;
- On exit, `Standalone DRM per-output telemetry summary` reports `hw_cursor_frames`, `sw_cursor_frames`, `cursor_only_frames`, `direct_scanout_frames`, `composited_frames`, and `vblank_p50_us` / `vblank_p95_us` / `vblank_p99_us`.

### Phase 3 M3.1 Flow Shortcuts & Host Verification (Host Confirmed)

1. **Launch nested compositor at `1.5x` (or `1.0x`/`2.0x`) and open 3+ Wayland apps:**

```bash
cd veyra-compositor
RUST_LOG=veyra_compositor=info,smithay=warn cargo run --release --bin veyra-compositor -- --scale 1.5 --prism-mode auto
```

2. **Interactive Flow & Prism shortcuts (`Ctrl+Shift+...` inside the focused nested/DRM window):**
   - `Ctrl+Shift+H/L/J/K` (or `Arrow` keys): Focus left/right column or up/down stacked window (scrolls camera automatically).
   - `Ctrl+Shift+C`: Center focused column horizontally in the active viewport.
   - `Ctrl+Shift+O`: Switch active primary output and warp pointer on multi-display setups.
   - `Ctrl+Shift+,` / `Ctrl+Shift+.`: Move focused column left/right.
   - `Ctrl+Shift+R`: Cycle column width preset (`1/3 -> 1/2 -> 2/3 -> Full`).
   - `Ctrl+Shift+S`: Stack focused window into the left column / expel back to its own column.
   - `Ctrl+Shift+Space`: Toggle floating vs tiled mode (dragging titlebar or resizing edges auto-floats a tiled window).
   - `Ctrl+Shift+Scroll` (or `Super+Scroll`): Pan active workspace camera horizontally.
   - `Ctrl+Shift+M` / `Ctrl+Shift+F`: Toggle maximized / fullscreen while preserving prior tiled or floating geometry.
   - `Ctrl+Shift+1..4`: Switch between workspaces `1..4`; `Ctrl+Shift+[` / `Ctrl+Shift+]`: Move focused window to previous/next workspace.
   - `Ctrl+Shift+P` (Prism live A/B toggle) | `Ctrl+Shift+Q` (close window) | `Ctrl+Shift+Escape` (quit).

### Phase 2 Prism Experiments (Host Verified)

1. **Test 150% fractional scale with automatic Prism supersampling (`R=3` -> `2:1` resolve) and live A/B toggle (`Ctrl+Shift+P`):**

```bash
cd veyra-compositor
RUST_LOG=veyra_compositor=debug,smithay=info cargo run --release --bin veyra-compositor -- --scale 1.5 --prism-mode auto
```

Confirm startup logs show `effective_strategy=IntegerSupersampling { render_scale: 3 }`, `preferred_client_scale=3.0`, and `Allocated Prism supersampling offscreen render target` on the first frame.

2. **Inspect advertised HiDPI protocols & client buffer scales from a second terminal:**

```bash
WAYLAND_DISPLAY=wayland-2 wayland-info | grep -E "wl_compositor|wp_fractional_scale_manager_v1|wp_viewporter|zwp_linux_dmabuf_v1"

# Test native toolkits and observe debug buffer_w/buffer_h/buffer_scale/viewport_dst logs in terminal 1:
WAYLAND_DISPLAY=wayland-2 kitty
WAYLAND_DISPLAY=wayland-2 GDK_BACKEND=wayland GDK_DEBUG=no-portals GTK_A11Y=none ADW_DISABLE_PORTAL=1 dbus-run-session -- nautilus
WAYLAND_DISPLAY=wayland-2 QT_QPA_PLATFORM=wayland qml6 /tmp/veyra_qt6_test.qml
WAYLAND_DISPLAY=wayland-2 google-chrome-stable --ozone-platform=wayland --user-data-dir=/tmp/veyra-chrome-test
```

3. **Compare Supersampling vs Native Fractional (`Ctrl+Shift+P`):**
   - While a text-heavy window (e.g. `kitty` or `nautilus`) is visible at `--scale 1.5`, press `Ctrl+Shift+P` inside the nested window to toggle live between `IntegerSupersampling { render_scale: 3 }` and `NativeFractional`.
   - Observe visual sharpness (static text, rounded edges, transparency), pointer alignment, and per-frame `render_us` / `resolve_us` / `submit_us`.

4. **Test 200% integer scale (`NativeInteger` without supersampling resolve):**

```bash
RUST_LOG=veyra_compositor=debug,smithay=info cargo run --release --bin veyra-compositor -- --scale 2.0 --prism-mode auto
```

Confirm `effective_strategy=NativeInteger`, `estimated_mb=0`, **no** `Allocated Prism supersampling offscreen render target` log, and `avg_resolve_us=0` on exit.

### Host Troubleshooting (Dual-GPU / NVIDIA Wayland)

- `veyra-compositor` explicitly configures `eglSwapInterval(0)` once the render pass binds the `EGLSurface` (working around Smithay `0.7.0` omitting `eglSwapInterval`), tracks `surface_bound` so `eglQuerySurface(EGL_BUFFER_AGE_EXT)` is not called on an unbound/surfaceless context, and skips redundant `submit()` calls when a frame has no damage.
- If `zwp_linux_dmabuf_v1` client imports fail on the Intel + NVIDIA hybrid host (`Failed to import client DMA-BUF into GlesRenderer`), compare against `--disable-dmabuf` (SHM fallback).
- If the nested window stalls inside `backend.submit()` on NVIDIA Wayland, compare against XWayland:

```bash
WINIT_UNIX_BACKEND=x11 RUST_LOG=veyra_compositor=info,smithay=warn cargo run --release --bin veyra-compositor
```

## 4. X11 Compatibility Assessment (Separate from Native Wayland)

Per [PLAN.md](../PLAN.md) §5 and [DECISIONS.md](../DECISIONS.md) (ADR-010), X11 compatibility is tracked separately from native Wayland feasibility:

- **Host environment facts (verified 2026-11-29)**:
  - `/usr/bin/Xwayland` and `/usr/bin/glxgears` are installed on the host.
  - `xwayland-satellite` is **not** installed (`MISSING`).
  - `veyra-compositor` does **not** currently enable Smithay's `xwayland` Cargo feature or spawn any X11 bridge; no X11 client has been tested yet.
- **Architectural tradeoff (design evaluation, not runtime evidence)**:
  1. **Smithay built-in `xwayland` (`XWayland` + compositor XWM)**: Tightest control over focus, stacking, window geometry, and future Prism scale/viewport policy for X11 windows, at the cost of implementing and maintaining an X11 Window Manager (`XwmHandler`) inside `veyra-compositor`.
  2. **External `xwayland-satellite` (rootless X11-to-Wayland bridge)**: Keeps `veyra-compositor` free of X11 WM/ICCCM/EWMH complexity (matches Niri's decoupled approach), at the cost of an external runtime dependency (`xwayland-satellite` must be installed/supervised) and indirect control over X11 HiDPI scaling/fractional geometry.
- **Recommended evaluation step**: Keep X11 disabled while validating Prism on native Wayland; evaluate `xwayland-satellite` vs a minimal Smithay `xwayland` prototype separately once Phase 2 native scaling behaves cleanly.

## 5. Recorded Verification Evidence

### Phase 1 Closure (2026-11-29)

1. **Locally verified checks (sandbox, offline)**:
   - `cargo fmt --check`, `cargo clippy --all-targets --offline -- -D warnings`, `cargo build --all-targets --offline`, `cargo test --offline -- --nocapture` passed.
2. **User-reported host graphical verification (`WAYLAND_DISPLAY=wayland-2`, Arch Linux, Intel Arrow Lake-S + NVIDIA RTX 5060 Ti `620.73.04`)**:
   - Globals verified: `zwp_linux_dmabuf_v1` (v5 on `/dev/dri/renderD129`, `672` formats), `zxdg_output_manager_v1` (v3), `wl_compositor`, `xdg_wm_base`, `wl_shm`, `wl_seat`, `wl_output`.
   - Native Wayland client matrix confirmed working for display, drag/resize, popups, and input: `shm_smoke_client`, `google-chrome-stable --ozone-platform=wayland`, GTK4 (`nautilus`), Qt 6 (`qml6`), and `kitty`.
   - Release timings after `eglSwapInterval(0)` fix (`1046` frames, zero ANR): `avg_render_us=149`, `max_render_us=2541`, `avg_submit_us=49`, `max_submit_us=2330`.

### Phase 2 Closure (2026-11-29)

1. **Locally verified checks (sandbox, offline):**
   - `cargo fmt --check`, `cargo clippy --all-targets --offline -- -D warnings`, and `cargo build --all-targets --offline` pass.
   - `cargo test --offline -- --nocapture` passes `21` unit tests (`coords`, `prism`, `layout::flow`), `3` real-GPU `/dev/dri/renderD129` pixel/damage/timer-query tests (`tests/gles_prism_resolve.rs`), and `5` headless Wayland protocol tests (`tests/headless_protocol.rs`).
2. **User-reported host graphical verification (`WAYLAND_DISPLAY=wayland-2`, Arch Linux, NVIDIA RTX 5060 Ti `620.73.04`):**
   - **`1.5x` supersampling (`--scale 1.5 --prism-mode auto`)**: Confirmed 4 native Wayland apps open cleanly with crisp supersampled output (visibly sharper than `1.5x` direct fractional) after the `glBindFramebuffer(0)` + `egl.unbind()` + `glDrawBuffers([GL_BACK])` resolve transition fix.
   - **`2.0x` native integer (`--scale 2.0 --prism-mode auto`)**: Confirmed `effective_strategy=NativeInteger`, `estimated_mb=0`, zero offscreen allocation, native `2x` client buffer sizing (`2426×1834` for `1213×917` logical), and `58`-frame exit summary (`avg_render_us=341`, `max_render_us=1781`, `avg_resolve_us=0`, `avg_submit_us=148`, `max_submit_us=1716`).
   - **Same-session controlled A/B benchmark (`--scale 1.5 --prism-mode auto` + `Ctrl+Shift+P`, host viewport `3323×2100`, `264` total frames, `gpu_timers_supported=true`):**

| Strategy | Physical / Target | Frames | Offscreen | CPU Render (`avg/p50/p95/p99/max µs`) | CPU Resolve (`avg/p50/p95/p99/max µs`) | CPU Submit (`avg/p50/p95/p99/max µs`) | GPU Render (`samples: avg/p50/p95/p99/max µs`) | GPU Resolve (`samples: avg/p50/p95/p99/max µs`) |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `IntegerSupersampling { R=3 }` | `3323×2100` / `6646×4200` | `117` | `106 MiB` | `352 / 236 / 597 / 3970 / 7220` | `46 / 32 / 80 / 367 / 934` | `60 / 32 / 70 / 759 / 2165` | `116`: `101 / 56 / 164 / 1342 / 4969` | `67`: `809 / 297 / 4689 / 9361 / 9361` |
| `NativeFractional` | `3323×2100` / direct | `147` | `0 MiB` | `248 / 187 / 405 / 1869 / 4235` | `0` | `48 / 54 / 102 / 179 / 193` | `142`: `120 / 86 / 342 / 746 / 799` | `0` (prior-strategy `1` async sample fixed in final polish via `discard_in_flight()`) |

### Phase 3 Closure (2026-12-02)

1. **Locally verified checks (sandbox, offline):**
   - `cargo fmt --check`, `cargo clippy --all-targets --offline -- -D warnings`, `cargo build --all-targets --offline`, and `cargo test --offline -- --nocapture` pass (`33` unit tests covering `coords`, `prism`, `layout::flow`, `layout::animation`, and `backend::drm_util`; `3` GPU GLES tests; and `7` headless protocol tests covering `zxdg_decoration_manager_v1`, Flow scrolling/centering, and multi-output hotplug disconnect + pointer clamping).
   - `./target/debug/veyra-compositor --help` confirms `--backend <auto|winit|drm>`, `--drm-device <path>`, and `--disable-hw-cursor` CLI flags.
2. **User-reported host verification (`WAYLAND_DISPLAY=wayland-2`, M3.1):**
   - Confirmed aligned Flow tiling with `zxdg_decoration_manager_v1` SSD, focus borders, and critically-damped spring animations on the nested host session.
3. **User-reported standalone TTY hardware verification (`--backend drm --scale 1.5 --prism-mode auto --spawn kitty`, `m33.log`, Arch Linux):**
   - **Device & capabilities**: `/dev/dri/card2` + render node `/dev/dri/renderD129` (`NVIDIA GeForce RTX 5060 Ti/PCIe/SSE2`, driver `620.73.04`), connector `HDMI-A-3` `3840×2160 @ 60.00 Hz`, `atomic_modesetting=true`, `dmabuf_formats=672`, `cursor_w=256`, `cursor_h=256`, `hw_cursor_enabled=true`, `hw_cursor_planes=1`, `gpu_timers_supported=true`.
   - **Workflow & VT lifecycle**: Mapped `3` Flow windows cleanly, confirmed `Ctrl+Shift+C` centering, `Ctrl+Shift+Scroll` horizontal camera panning, live `Ctrl+Shift+P` A/B toggling, `3` full `Ctrl+Alt+F1` `PauseSession` -> `ActivateSession` VT switch cycles (including graceful non-fatal handling of one in-flight `EACCES` page-flip commit racing `PauseSession`), and clean exit on `Ctrl+Shift+Escape`.
   - **Cursor & VBlank telemetry (`HDMI-A-3`, `2437` total frames)**: `hw_cursor_frames=1543`, `sw_cursor_frames=0` (`100%` KMS cursor plane hit), `cursor_only_frames=817` (zero-re-render offscreen reuse), `composited_frames=2042`, `direct_scanout_frames=0` (expected during composited/supersampled path), `vblank_samples=2037`, `vblank_p50_us=16686` (`60.00 Hz` on-demand pacing; `vblank_p95_us=499904`, `vblank_p99_us=530184` reflect idle periods).

| Strategy | Physical / Target | Frames | Offscreen | CPU Render (`avg/p50/p95/p99/max µs`) | CPU Resolve (`avg/p50/p95/p99/max µs`) | CPU Submit (`avg/p50/p95/p99/max µs`) | GPU Render (`samples: avg/p50/p95/p99/max µs`) | GPU Resolve (`samples: avg/p50/p95/p99/max µs`) |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `IntegerSupersampling { R=3 }` | `3840×2160` / `7680×4320` | `2422` | `126 MiB` | `105 / 68 / 254 / 303 / 2964` | `81 / 38 / 360 / 731 / 3466` | `195 / 160 / 539 / 878 / 16582` | `1591`: `1929 / 639 / 8184 / 13961 / 60359` | `1591`: `376 / 191 / 1547 / 4365 / 9615` |
| `NativeFractional` | `3840×2160` / direct | `15` | `0 MiB` | `198 / 241 / 280 / 280 / 280` | `0` | `110 / 143 / 160 / 160 / 160` | `14`: `4578 / 3984 / 11880 / 11880 / 11880` | `0` |

### Phase 4 Closure (2026-12-03)

1. **Locally verified checks (offline sandbox & GPU):**
   - `cargo fmt --check`, `cargo clippy --all-targets --offline -- -D warnings`, `cargo test --offline`, and `cargo build --release --offline --bin veyra-compositor` pass (`51` unit tests + `7` GPU GLES tests on `/dev/dri/renderD129` + `14` headless Wayland protocol tests = **72/72 passed**).
   - GPU GLES tests additionally verify Dual-Kawase blur and `highp` 4K/1.5x rounded-corner & concentric-border symmetry; headless protocol tests additionally verify `zwlr_layer_shell_v1` + IPC v1 (`get_state`, `switch_workspace`, `switch_kb_layout`, `get_cursor_pos`, `keyboard`, window geometry), initial configure bounds/SSD timing, tiled CSD stale-geometry nudge recovery, `ext-session-lock-v1` fail-closed crash recovery, and shell crash/restart Flow client preservation + viewport/focus reclaim.
   - `cmake --build veyra-shell/build` succeeds (`37/37` incremental plugin targets) and `/usr/lib/qt6/bin/qmllint` reports `0` syntax errors across modified `veyra-shell` QML files.
2. **User-reported TTY3 hardware verification (`run-tty-isolated.sh`, Arch Linux, NVIDIA RTX 5060 Ti `4K@60Hz`):**
   - Confirmed isolated TTY3 startup with `veyra-shell`, `Super+D` & `OsIcon` App Launcher opening, multi-workspace switching, `kitty` / Chrome rendering & first-window CSD sizing fixes, unified pop-in/close animations, and smooth 4K/1.5x rounded corners.

### Phase 5 Milestone 5.1 (2026-12-03)

- **Locally verified checks (offline sandbox & GPU):**
  - `cargo fmt --check`, `cargo clippy --all-targets --offline -- -D warnings`, `cargo test --offline`, and `cargo build --release --offline` pass (**79/79**: `55` unit tests including `--ready-fd` / `$NOTIFY_SOCKET`, symmetrical single/edge column centering, and `1..=100%` column width IPC parsing + `8` GPU GLES tests including `gles_frosted_rounded_window_blurs_translucent_interior_and_clips_corners` + `16` headless protocol tests).
  - Headless tests now additionally verify `zwp_text_input_manager_v3` + `zwp_input_method_manager_v2` + `zwp_virtual_keyboard_manager_v1` IME activation, UTF-8 commit strings, popup cursor-rect anchoring, and lock-screen suppression (`headless_ime_text_input_and_input_method_roundtrip_with_lock_suppression`), plus dynamic `set_output_policy`, `set_xkb_config`, `set_flow_config`, and `set_input_config` over IPC v1 (`headless_ipc_dynamic_output_xkb_flow_config`). Live policy switches also update `zwlr_layer_shell_v1` surface scale preferences, invalidate DRM/Winit backdrop/damage caches, and run two-stage Dual-Kawase blur for translucent XDG windows.

### Phase 7 Milestone 7.2 Real-GPU Prism Benchmark & Spanning-Surface Verification (2026-12-04)

1. **Locally verified checks (offline sandbox & real GPU):**
   - `cargo fmt --check`, `cargo clippy --all-targets --offline -- -D warnings`, and `cargo test --offline` pass (**87/87**: `59` unit + `10` GPU GLES + `18` headless protocol).
   - Added `outputs_for_window`, `preferred_scale_for_outputs`, and `wl_output.enter`/`leave` + highest overlapped scale propagation inside `notify_all_surfaces_scale_preferences`, verified end-to-end by `headless_spanning_surface_mixed_dpi_scale_negotiation_and_live_policy_update` and GPU GLES tests (`gles_five_k_native_integer_skips_supersampling_and_matches_direct_reference`, `gles_concurrent_mixed_dpi_5k_native_and_4k_supersample_spanning_surface`).
2. **Real-GPU benchmark (`cargo run --release --offline --example prism_benchmark -- --frames 60 --warmup 10`):**
   - **Device & driver:** `/dev/dri/renderD129` (`NVIDIA Corporation` / `NVIDIA GeForce RTX 5060 Ti/PCIe/SSE2`, `OpenGL ES 3.2 NVIDIA 620.73.04`).
   - **Controlled workload:** 4 desktop surfaces (3 opaque + 1 translucent) + moving `320×180` logical patch; `10` warmup frames + `60` measured frames per scenario; `GL Err = 0` across all 5 scenarios.
   - **Explicit limits:** Headless surfaceless EGL measurement — excludes KMS scanout/presentation latency, board power draw, and derived memory-bandwidth utilization %.

| Scenario | Frames | Physical | Render Target | Area | Offscreen MiB | Damage | CPU r/res p50 (µs) | GPU Render avg/p50/p95/p99 (µs) | GPU Resolve avg/p50/p95/p99 (µs) | GL Err |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `5K_200_native_integer_full` | `60` | `5120×2880` | `5120×2880` | `1.00x` | `0.0` | Full | `39/0` | `342/342/345/350` | `0/0/0/0` | `0` |
| `4K_150_native_fractional_full` | `60` | `3840×2160` | `3840×2160` | `1.00x` | `0.0` | Full | `38/0` | `217/192/193/1739` | `0/0/0/0` | `0` |
| `4K_150_supersample_r3_full` | `60` | `3840×2160` | `7680×4320` | `4.00x` | `126.6` | Full | `37/17` | `806/810/814/844` | `168/156/158/916` | `0` |
| `4K_150_supersample_r3_partial` | `60` | `3840×2160` | `7680×4320` | `4.00x` | `126.6` | Partial | `35/16` | `207/174/232/1742` | `154/155/157/167` | `0` |
| `mixed_dpi_5k_native_plus_4k_r3_concurrent` | `60` | `5120×2880` (+`3840×2160`) | `7680×4320` (+`5120×2880` direct) | `4.00x` | `126.6` | Full | `75/17` | `1210/1157/1462/2582` | `156/156/158/170` | `0` |

## 6. Known Limitations (Phase 7 M7.2)

- **Physical multi-monitor runtime**: Multi-output `output_policies`, spanning-surface `wl_output.enter`/`leave` + scale negotiation, mixed-DPI `5K@2.0x` + `4K@1.5x R=3` concurrent GLES composition, hotplug promotion/clamping, and `Ctrl+Shift+O` switching pass headless & offscreen GLES tests; live physical dual-monitor hotplug/switching and spanning-surface inspection remain deferred to physical M7.4 verification.
- **Benign NVIDIA atomic exit restore log**: Exiting `--backend drm` on NVIDIA `620.73.04` logs `ERROR smithay::backend::drm::device::atomic: Failed to restore previous state. Error: Invalid argument (os error 22)` after session summary without impacting TTY restoration.
- **Live host `fcitx5` typing & remaining Phase 5–7 items**: Wayland IME protocols pass headless client/IME round-trip tests; interactive `fcitx5` Chinese input in host Qt/GTK/Chrome awaits `veyra-session` supervision (M5.3) and host verification. Remaining deferred items: `zh_CN` `.po` catalogs, full AT-SPI/`Accessible.*` audit, `wlr-screencopy-unstable-v1` / `veyra-portal` (`ScreenCast`/`Screenshot`/`Settings`), `veyra-settings` (`veyra-ui` form controls), `veyra-shell` path/config harmonization, `--disable-hw-cursor` software fallback TTY run, power measurements, touchpad gesture scrolling, `wl_touch`, `linux-drm-syncobj` explicit sync, presentation feedback, and X11/XWayland integration.
