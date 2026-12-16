# Veyra — Decision Records

> Initial record date: 2026-11-29.
> Source: the referenced “Mac HiDPI缩放原理” design discussion and the current
> user request to document that direction after inspecting the local tree.

## Record semantics

**Accepted direction** records design intent adopted for this planning baseline;
it does not imply implemented code or an independently validated technical claim.
**Proposed** requires a later design/experiment outcome. **Deferred** intentionally
leaves a choice open. Future records may become superseded with an explicit link
to their replacement; preserve their original rationale.

Each record separates decision status from implementation/evidence status.
Verified local facts live in [PLAN.md](PLAN.md); architecture details live in
[ARCHITECTURE.md](ARCHITECTURE.md). At the initial baseline, all nine module
directories were empty and not Git work trees. As of 2026-12-02, `veyra-compositor`
has completed Phase 1 (nested Wayland + DMA-BUF + grabs/popups + toolkit matrix),
Phase 2 (Prism nested supersampling, native integer/fractional paths, GPU timer
queries, and controlled host A/B comparison; see [veyra-compositor/README.md](veyra-compositor/README.md)),
Phase 3 (Flow logical scrolling layout + spring animations + SSD + standalone DRM/KMS +
`libinput` + `libseat` + KMS hardware cursor plane via `renderer_pixman` + cursor-only
supersampling fast path + per-output telemetry confirmed on physical Arch Linux host
& TTY), while the other eight directories remain empty and no Git work trees exist.
Physical dual-monitor runtime testing and Phases 4–7 exit evidence remain pending.

## ADR-001 — Modular desktop and exact directory boundaries

- **Decision status:** Accepted direction.
- **Implementation/evidence:** `veyra-compositor` now contains the Milestone 1
  prototype ([veyra-compositor/README.md](veyra-compositor/README.md)); the
  other eight directories (`veyra-apps`, `veyra-assets`, `veyra-portal`,
  `veyra-services`, `veyra-session`, `veyra-setings`, `veyra-shell`, `veyra-ui`)
  remain empty and uninitialized.
- **Context:** Veyra aims to become a complete desktop while keeping rendering,
  presentation, integration and lifecycle ownership distinct.
- **Decision:** Retain `veyra-apps`, `veyra-assets`, `veyra-compositor`,
  `veyra-portal`, `veyra-services`, `veyra-session`, `veyra-setings`,
  `veyra-shell`, and `veyra-ui`. Preserve the existing `veyra-setings` spelling.
  Root documents coordinate them; initialize/build modules only in future scoped work.
  *(Directory typo-preservation clause superseded by ADR-013 on 2026-12-03: `veyra-setings` renamed to `veyra-settings`.)*
- **Rationale:** Clear ownership avoids duplicated state and incompatible local decisions.
- **Alternatives/consequences:** A monolithic desktop process is simpler to wire but
  couples failures and releases. Multiple components require explicit compatibility,
  packaging and lifecycle contracts. Do not silently add a tenth repository.
- **Validation/revisit:** Verify contracts as consumers appear; revisit boundaries
  only for demonstrated coupling, with migration impact documented.

## ADR-002 — Rust/Smithay compositor, staged GPU backend

- **Decision status:** Accepted direction for Rust/Smithay; `smithay 0.7.0`,
  `calloop 0.14.4`, and `GlesRenderer` on nested `winit` are pinned in
  `veyra-compositor/Cargo.lock` for Milestone 1; Vulkan remains deferred.
- **Implementation/evidence:** [veyra-compositor/Cargo.toml](veyra-compositor/Cargo.toml)
  and [veyra-compositor/Cargo.lock](veyra-compositor/Cargo.lock) pin `smithay 0.7.0`
  with nested (`backend_winit`), standalone (`backend_drm`, `backend_gbm`,
  `backend_udev`, `backend_libinput`, `backend_session_libseat`), and cursor-scaling
  (`renderer_pixman`) features enabled. Offline `cargo fmt --check`,
  `cargo clippy --all-targets --offline -- -D warnings`,
  `cargo build --all-targets --offline`, and `cargo test --offline` (`33` unit tests +
  `3` GLES GPU tests + `7` headless protocol tests) pass locally in sandbox. Nested host
  and physical TTY runs verified `zwp_linux_dmabuf_v1`, `1.5x` supersampling, `2.0x`
  `NativeInteger`, Flow layout/animations, standalone `--backend drm` on `HDMI-A-3`
  `4K@60Hz` (`1543` HW cursor frames / `0` SW fallbacks / `817` cursor-only frames / `3`
  VT switches); physical multi-monitor runtime testing remains pending and Vulkan remains deferred.
- **Context:** The compositor owns Wayland state, layout, input/output and rendering.
- **Decision:** Build the prototype around Rust/Smithay, starting nested before
  standalone DRM/KMS. Evaluate and pin a compatible event-loop/renderer stack.
- **Rationale:** Use framework infrastructure while focusing project work on
  layout, coordinate correctness and Prism rather than a full new graphics stack.
- **Alternatives/consequences:** A compositor fork or initial Vulkan implementation
  changes maintenance and integration scope. Smithay selection alone does not
  prove protocol, driver, synchronization or backend support in Veyra.
- **Validation/revisit:** Phase 1 native-client build/runtime experiments and Phase 3
  named-hardware tests; revisit backend choices after measured limitations.

## ADR-003 — Qt 6/QML desktop presentation outside compositor

- **Decision status:** Accepted direction (revised with explicit license-isolation boundary in ADR-012).
- **Implementation/evidence:** Phase 4 Milestone 4.1 established `veyra-ui` ([veyra-ui/README.md](veyra-ui/README.md), clean-room non-GPL QML design system for future first-party apps/settings) and a GPL-3.0 `caelestia-shell`-derived Quickshell `0.3.2` desktop shell in [veyra-shell/README.md](veyra-shell/README.md) with compiled C++ QML/SDF/shader modules (`veyra-shell/build/qml/Caelestia/*`) running strictly out-of-process over `zwlr_layer_shell_v1` and Unix socket IPC v1 (`VEYRA_IPC_SOCKET`). Live host graphical & shell-restart preservation tests remain pending.
- **Context:** Desktop presentation needs a shared design system and independent recovery.
- **Decision:** Use Qt 6/QML for shell and graphical settings, sharing `veyra-ui`
  and assets. Use C++ where integration requires it. Keep shell in a separate
  process using documented interfaces. Quickshell is an optional prototype candidate.
- **Rationale:** Support consistent UI without making the compositor depend on
  shell implementation details or its process health.
- **Alternatives/consequences:** An in-process shell avoids IPC but couples failure;
  separate processes need versioned state/actions, reconnection and packaging.
- **Validation/revisit:** Demonstrate shell crash/restart with clients preserved,
  usable keyboard/accessibility behavior and Chinese/English presentation.

## ADR-004 — Scroll-first Flow layout in logical coordinates

- **Decision status:** Accepted direction.
- **Implementation/evidence:** [veyra-compositor/src/layout/flow.rs](veyra-compositor/src/layout/flow.rs),
  [veyra-compositor/src/layout/animation.rs](veyra-compositor/src/layout/animation.rs),
  and [veyra-compositor/src/layout/mod.rs](veyra-compositor/src/layout/mod.rs)
  implement Phase 3 Flow (`FlowEngine`, `center_focused_column`, critically-damped `Spring`
  animations, `FlowLayout` in strict `Logical` coordinates, and `Ctrl+Shift+Scroll` /
  `Super+Scroll` horizontal camera panning; `9` Flow tests + `4` Spring tests +
  headless multi-client & multi-output recovery tests, confirmed by host/TTY runs).
  Touchpad gesture scrolling remains future work.
- **Context:** Niri-style spatial navigation is central to the project vision.
- **Decision:** Prefer horizontally scrolling columns and configurable widths,
  with floating/fullscreen, workspaces, multi-output, keyboard and gesture support
  developed in stages. Keep layout independent of rendering policy.
- **Rationale:** Preserve spatial relationships and predictable navigation at any scale.
- **Alternatives/consequences:** Stacking or fixed-grid tiling may be future modes;
  the initial model needs explicit focus, visibility, relocation and output rules.
  Inspiration does not imply Niri code reuse or identical behavior.
- **Validation/revisit:** Pure logical-layout tests and real input workflows,
  including output removal and scaling changes, before declaring Flow usable.

## ADR-005 — Prism inside compositor with explicit coordinate spaces

- **Decision status:** Accepted direction; client interoperability remains a hypothesis.
- **Implementation/evidence:** [veyra-compositor/src/coords.rs](veyra-compositor/src/coords.rs)
  (`5` unit tests), [veyra-compositor/src/prism/mod.rs](veyra-compositor/src/prism/mod.rs)
  (`8` unit tests covering `NativeInteger`, `NativeFractional`,
  `IntegerSupersampling`, and p50/p95/p99 per-strategy telemetry),
  [veyra-compositor/src/prism/pipeline.rs](veyra-compositor/src/prism/pipeline.rs),
  [veyra-compositor/src/prism/gpu_timer.rs](veyra-compositor/src/prism/gpu_timer.rs),
  `tests/gles_prism_resolve.rs` (`3` real-GPU tests on `/dev/dri/renderD129`),
  and `headless_prism_protocols_and_scale_negotiation` in
  [veyra-compositor/tests/headless_protocol.rs](veyra-compositor/tests/headless_protocol.rs)
  verify `wp_fractional_scale_v1`, `wp_viewporter`, and `wl_compositor` v6
  negotiation headlessly. User-reported host runs on `WAYLAND_DISPLAY=wayland-2`
  confirmed 4 native Wayland apps render crisply at `1.5x` supersampling alongside
  `2.0x` `NativeInteger` zero-offscreen rendering and a `264`-frame A/B timing session
  ([veyra-compositor/README.md](veyra-compositor/README.md)). Runtime multi-output
  spanning-surface composition remains pending Phase 3+.
- **Context:** Quality-oriented HiDPI is a defining differentiator, but client scale
  and output scale must not be conflated.
- **Decision:** Make Prism an internal compositor rendering subsystem. Separate
  logical, render and physical coordinates. Support integer, fractional and
  integer-supersampling strategies, preserving an available lower-cost fallback.
- **Rationale:** Keep scale policy close to scene/output control without an
  external nested compositor as the final desktop architecture.
- **Alternatives/consequences:** An external wrapper is useful for experiments
  but does not validate native Veyra behavior. Larger render targets cost memory,
  bandwidth and application work and cannot restore detail clients did not render.
- **Validation/revisit:** Native GTK, Qt and Chromium buffer/geometry/input tests,
  fractional fallback, multi-output transitions and capability-limit handling.

## ADR-006 — Exact-ratio supersampling is a candidate, not a universal default

- **Decision status:** Accepted direction for bounded, user-overridable policy;
  automatic thresholds and filter choices are proposed.
- **Implementation/evidence:** `OutputRenderPolicy::resolve` in
  [veyra-compositor/src/prism/mod.rs](veyra-compositor/src/prism/mod.rs) selects
  `IntegerSupersampling { render_scale: 3 }` (`7680 × 4320`, `4.0x` area) for
  4K/150% under default `PrismBudget` while conservatively falling back to
  `NativeFractional` for 4K/125% (`R=5`, `16.0x` area), verified by unit tests
  and headless protocol negotiation (`preferred_scale=360` at 150%, `150` at 125%).
  User-reported nested A/B comparison (`3323×2100 @ 1.5x`, `264` frames) and standalone
  TTY DRM run (`HDMI-A-3` `3840×2160 @ 60.00 Hz`, `/dev/dri/card2`, `2437` frames, RTX 5060 Ti
  `620.73.04`) recorded standalone `R=3` (`7680×4320`, `126 MiB` offscreen, `2422` frames,
  `1591` GPU timer samples) GPU render/resolve medians (`p50`) of `639 / 191 µs` and `p99` of
  `13961 / 4365 µs`, CPU render/resolve `p50` of `68 / 38 µs` and `p99` of `303 / 731 µs`,
  plus `817` zero-re-render `cursor_only_frames`. Dynamic automatic hysteresis and power
  measurements remain future work.
- **Context:** For `S=p/q`, `R=p` yields an integer `q:1` resolve but may require
  excessive render-target area.
- **Decision:** Use 4K/150%, `R=3`, 8K reference composition and 2:1 resolve as a
  Phase 2 experiment. Compare native fractional and lower-cost integer candidates
  before selecting policy per output. Expose effective strategy and fallback reason.
- **Rationale:** Exact ratios alone do not justify 16-times-area cases such as
  125% with `R=5`. Correctness, frame pacing and resource limits matter.
- **Alternatives/consequences:** Always selecting the largest/exact multiplier
  wastes resources. Automatic policy requires hysteresis, budgets, client checks
  and reproducible measurements. No 1–2 ms or fixed-memory guarantee is adopted.
- **Validation/revisit:** Controlled visual comparisons, GPU timestamps, frame
  distributions, allocations and power on named hardware at recorded refresh rates.

## ADR-007 — Standard interfaces and shared configuration authority

- **Decision status:** Accepted direction; compositor IPC v1 implemented, D-Bus/user-config schemas remain proposed.
- **Implementation/evidence:** [veyra-compositor/src/ipc.rs](veyra-compositor/src/ipc.rs) implements versioned (`version: 1`) newline-delimited JSON control IPC over a Unix domain socket (`VEYRA_IPC_SOCKET`, default `$XDG_RUNTIME_DIR/veyra-ipc-$WAYLAND_DISPLAY.sock`) alongside `zwlr_layer_shell_v1` in [veyra-compositor/src/wayland/layer_shell.rs](veyra-compositor/src/wayland/layer_shell.rs), verified by unit tests and `headless_layer_shell_global_and_ipc_roundtrip`. D-Bus service schemas and TOML user config remain unimplemented for Phase 5.
- **Context:** Multiple processes need consistent state and documented control.
- **Decision:** Prefer standard Wayland for graphical roles and D-Bus for services;
  use a versioned Unix-domain-socket contract for compositor-specific control.
  GUI and configuration files share an authoritative schema/owner per setting.
  TOML, Rust/zbus and systemd user services are preferred candidates to validate.
- **Rationale:** Avoid private coupling, competing settings stores and unnecessary
  replacement of Linux system services.
- **Alternatives/consequences:** Ad hoc shared files and direct internal access
  couple components. Versioned interfaces require capability discovery, validation,
  migration, access control, explicit errors and recovery semantics.
- **Validation/revisit:** Producer/consumer integration, malformed/version-mismatch
  handling, settings round trips, atomic persistence and restart/reconnect tests.

## ADR-008 — Correctness reference before fused rendering optimizations

- **Decision status:** Accepted direction for sequencing; fusion/tiling algorithms deferred.
- **Implementation/evidence:** [veyra-compositor/src/prism/pipeline.rs](veyra-compositor/src/prism/pipeline.rs)
  implements the reference opaque `Fourcc::Xbgr8888` offscreen `GlesTexture`
  (`T = L × R`) composition followed by a `TextureFilter::Linear` resolve pass to
  physical output dimensions (`W × H`), alongside separated CPU (`render`/`resolve`/`submit`)
  and `GL_TIME_ELAPSED_EXT` GPU timing. `tests/gles_prism_resolve.rs` verifies pixel
  RGB/alpha (`255`), `Flipped180` orientation parity, and `256000`-byte exact
  partial-damage vs full-repaint equivalence on `/dev/dri/renderD129`. Fused/tiled
  optimizations remain deferred for future comparison against this reference.
- **Context:** Avoiding full-resolution intermediate writes could save resources,
  but compositing and filtering order affects transparency and edges.
- **Decision:** Establish high-resolution scene composition followed by resolve as
  a correctness reference. Optimize damage, reuse and scheduling before adopting
  fused or tiled paths demonstrated equivalent for the supported scene model.
- **Rationale:** Per-window downsampling and later blending is not a general
  substitute for resolving an already composed high-resolution scene.
- **Alternatives/consequences:** Immediate fusion risks hiding correctness defects.
  Reference buffers cost resources but enable meaningful comparisons. Scanout,
  zero-copy and explicit-sync availability remain conditional.
- **Validation/revisit:** Full/partial repaint equivalence including alpha, color,
  rounded edges, effects, filter halos, synchronization and buffer lifetime.

## ADR-009 — Feasibility gates before desktop breadth

- **Decision status:** Accepted direction.
- **Implementation/evidence:** Phase 1 (nested Wayland prototype + native toolkit
  matrix), Phase 2 (Prism adaptive nested HiDPI feasibility + host A/B telemetry),
  and Phase 3 (Flow layout + spring animations + SSD + standalone `--backend drm` with
  KMS hardware cursor plane, cursor-only fast path, and per-output telemetry on Arch Linux
  TTY `4K@60Hz`; see [veyra-compositor/README.md](veyra-compositor/README.md)) are complete;
  Phases 4–7 remain pending.
- **Context:** A polished shell cannot establish whether native Wayland Prism is feasible.
- **Decision:** Follow Phase 0–7 in PLAN.md: foundation, nested prototype, Prism,
  standalone compositor/Flow, shell, services/settings, applications, release readiness.
  Measure from the first prototype; add minimal lifecycle/config scaffolds when needed.
- **Rationale:** Resolve core technical risk before expanding desktop scope.
- **Alternatives/consequences:** UI-first development demonstrates appearance sooner
  but may build on an unvalidated scale model. Gate failures must be documented,
  not hidden by moving to the next phase.
- **Validation/revisit:** Record source revisions and reproducible acceptance
  evidence per phase. Roadmap changes must explain dependencies and tradeoffs.

## ADR-010 — Deferred compatibility, security and release choices

- **Decision status:** Deferred implementation choices within accepted desktop goals.
- **Implementation/evidence:** Compositor-enforced `ext-session-lock-v1` and fail-closed lock-client crash recovery are now implemented and verified in `veyra-compositor` ([session_lock.rs](veyra-compositor/src/wayland/session_lock.rs), `headless_session_lock_lifecycle_and_fail_closed_crash_recovery` in [headless_protocol.rs](veyra-compositor/tests/headless_protocol.rs)) alongside `veyra-shell`'s `WlSessionLock` + PAM unlock; X11/XWayland compatibility, portal permission/capture backends, and multi-distro packaging remain deferred to Phase 5+.
- **Context:** X11 integration, secure locking, capture permissions and distribution
  packaging require concrete framework/platform capabilities.
- **Decision:** Evaluate XWayland integration versus xwayland-satellite; define
  compositor-enforced lock/authentication behavior; implement portal contracts
  against upstream interfaces; validate Arch Linux first as a target platform.
  Nix/Flakes, other distributions, HDR/VRR and Vulkan remain future evaluations.
- **Rationale:** Preserve the goals without treating suggested tools as installed
  dependencies or claiming secure/compatible behavior before tests.
- **Alternatives/consequences:** A lock overlay is insufficient; unrestricted capture
  IPC bypasses portal mediation. Broader platform claims multiply verification work.
- **Validation/revisit:** X11 focus/scale/input matrix, fail-closed lock-client crash
  tests, permission/revocation/cancellation tests, hardware and packaging matrices.

## ADR-011 — Native integer rendering is the preferred path when scale is integer

- **Date:** 2026-11-29.
- **Decision status:** Accepted direction, clarified by the user's 27-inch 5K/2x
  example. Refines ADR-005/006 and the scope of ADR-008; their prior rationale
  remains intact.
- **Implementation/evidence:** Unit tests in [veyra-compositor/src/coords.rs](veyra-compositor/src/coords.rs)
  (`five_k_200_percent_stays_native_integer`) and [veyra-compositor/src/prism/mod.rs](veyra-compositor/src/prism/mod.rs)
  (`five_k_200_percent_uses_native_integer_without_supersampling`,
  `mixed_outputs_do_not_promote_5k_to_8k`) verify `5120 / 2 = 2560`,
  `2880 / 2 = 1440`, `NativeInteger` selection (`estimated_target_bytes == 0`),
  and independence from a concurrent 4K/150% supersampled output; user-reported
  host `--scale 2.0 --prism-mode auto` run (`58` frames on RTX 5060 Ti) verified
  `effective_strategy=NativeInteger`, `estimated_mb=0`, zero offscreen allocation,
  native `2x` client buffers (`2426×1834`), and `avg_resolve_us=0`. Multi-output
  spanning-surface runtime testing remains pending Phase 3+.
- **Context:** Adaptive HiDPI must select the appropriate solution for each
  display and requested UI scale. Describing Prism only as a supersampling
  engine could encourage an unnecessary 8K intermediate on an integer-scale output.
- **Decision:** Treat Prism as adaptive HiDPI with optional integer supersampling.
  Prefer native integer rendering for integer requested scales. At 27-inch 5K/2x,
  use a `2560 × 1440` logical desktop and a native `5120 × 2880` reference target,
  with no supersampling resolve. The 4K/150% 8K reference remains an optional
  experiment for that configuration, not a resolution imposed on other outputs.
  ADR-008's high-resolution reference/resolve requirement applies to the
  supersampling path only.
- **Rationale:** Choose rendering work to suit the actual display and UI scale.
  An integer-scale output needs no extra supersampling pass to satisfy its native
  geometry. Size/density may guide recommendations; the user controls UI size.
- **Alternatives/consequences:** A fixed 8K pipeline or a global maximum scale
  introduces unnecessary resampling/work on other outputs. Independent output
  policy still requires correct shared-buffer, spanning-surface and input mapping.
  Ordinary composition/effects remain possible on the native integer path.
- **Validation/revisit:** Inspect actual allocations and render passes to establish
  no supersampling target/resolve on 5K/2x; verify native client buffers, text,
  geometry and input. Test concurrent 5K/2x and 4K/1.5x outputs with different
  effective strategies, including cross-output movement. Record actual hardware
  and measured results before claiming support or a performance benefit.

## ADR-012 — GPL-3.0 derivative `veyra-shell` isolated out-of-process (2026-12-02)

- **Decision status:** Accepted direction (authorized user direction on 2026-12-02 to switch `veyra-shell` from a clean-room rewrite to a direct derivative of `caelestia-shell` with GPL-3.0 compliance).
- **Implementation/evidence:**
  - [veyra-shell/LICENSE](veyra-shell/LICENSE) preserves GNU GPL v3.0 verbatim; [veyra-shell/NOTICE](veyra-shell/NOTICE) records upstream attribution (`caelestia-shell` commit `d88fc0a1`), modification date (`2026-12-02`), altered files, and third-party notices; each modified QML/HPP file carries a prominent top-of-file modification notice per GPL-3.0 §5(a)–(c).
  - CMake/Ninja compiles the Caelestia C++ plugins and `.qsb` shaders locally into `veyra-shell/build/` (`319/319` initial targets + clean incremental rebuilds); `Quickshell.Hyprland`, `hyprctl`, and external `caelestia` CLI runtime invocations are all removed in favor of `services/Hypr.qml` (Veyra NDJSON IPC v1), built-in M3 dark/light schemes (`services/BuiltInSchemes.js`), native wallpaper persistence, and `ext-session-lock-v1` (`modules/lock/`).
  - Headless protocol tests (`headless_shell_crash_and_restart_preserves_clients_and_reclaims_viewport`, `headless_session_lock_lifecycle_and_fail_closed_crash_recovery`) pass; isolated TTY3 DRM testing (`veyra-shell/run-tty-isolated.sh`) confirmed shell startup, App Launcher, workspace switching, window animations/rounded corners, and Chrome CSD geometry behavior, while `zh_CN` translation catalogs, `text-input-v3` IME, and portal-backed screen recording remain Phase 5+ work.
- **Context:** Recreating Caelestia's full SDF blob geometry, shaders, and multi-panel interactions from scratch created unacceptable visual fidelity gaps for the prototype phase.
- **Decision:** Fork `caelestia-shell` cleanly inside `veyra-shell/` under **GNU GPL v3.0**, replace only the compositor IPC/focus/shortcut integration layer (`services/Hypr.qml`, `CustomShortcut.qml`, `Shortcuts.qml`, `ContentWindow.qml`, `Interactions.qml`, `popouts/Wrapper.qml`, `workspaces/`, `windowinfo/`), and keep all other Veyra components strictly separated at OS process + Wayland + Unix-socket IPC boundaries (no in-process linking against `veyra-shell` or `plugin/`). Keep `veyra-ui` independent and clean-room for non-GPL first-party tools (`veyra-settings`, `veyra-apps`). Harmonization of `veyra-shell`'s configuration paths and duplicate settings UI into Veyra's unified configuration authority is governed by ADR-014.
- **Rationale:** Preserves exact upstream Caelestia visuals, SDF blob morphing, and Material 3 animations immediately while keeping `veyra-compositor` and other Veyra modules decoupled from GPLv3 copyleft propagation.
- **Alternatives/consequences:** `veyra-shell` itself must always be distributed with full GPL-3.0 source, `LICENSE`, and `NOTICE` (including source for its `plugin/` and `extras/` C++ modules). Any future non-GPL shell replacement remains cleanly swappable because the contract with `veyra-compositor` is solely `zwlr_layer_shell_v1` + versioned NDJSON IPC v1.
- **Validation/revisit:** Completed headless client-preservation / fail-closed lock tests and isolated TTY3 shell runs; revisit once `veyra-session`, `veyra-portal`, `zh_CN` `.po` catalogs, and `text-input-v3` IME land in Phase 5+.

## ADR-013 — Rename `veyra-setings` to `veyra-settings` (2026-12-03)

- **Date:** 2026-12-03.
- **Decision status:** Accepted direction (explicit user renaming task on 2026-12-03; supersedes the typo-preservation clause of ADR-001).
- **Implementation/evidence:** The directory `veyra-setings` was renamed on disk to `veyra-settings`, active path references were updated across [AGENTS.md](AGENTS.md), [PLAN.md](PLAN.md), [ARCHITECTURE.md](ARCHITECTURE.md), and [DECISIONS.md](DECISIONS.md), and `veyra-settings` is now implemented in M5.2 ([veyra-settings/README.md](veyra-settings/README.md)).
- **Context:** The original empty baseline directory had a single-`t` spelling (`veyra-setings`), which ADR-001 temporarily froze until an explicit rename was authorized.
- **Decision:** Use the canonical directory spelling `veyra-settings` everywhere for active code, docs, and build targets, while retaining historical provenance notes where ADR-001 explains the earlier state.
- **Rationale:** Entering Phase 5 with a misspelled module directory would propagate typos into CMake targets, binary names, desktop entries, and package metadata.
- **Alternatives/consequences:** Keeping a symlink or parallel directory risks split paths and stale imports; replacing it cleanly while the directory is empty avoids migration churn.
- **Validation/revisit:** Verify `veyra-settings` exists, `veyra-setings` is removed, and no executable code or build script references `veyra-setings`.

## ADR-014 — Unified Configuration Authority (`~/.config/veyra`) and Single Settings Entry (`veyra-settings`) with Full `veyra-shell` Harmonization (2026-12-03)

- **Date:** 2026-12-03.
- **Decision status:** Accepted direction (explicit user mandate on 2026-12-03; refines ADR-007 and ADR-012).
- **Implementation/evidence:** Phase 5 Milestones 5.1–5.4 complete across offline, headless, and real portal round-trip checks: [veyra-services/README.md](veyra-services/README.md) implements the unified `~/.config/veyra/config.toml` (`schema_version = 1`) store, atomic writes, 200ms hot-reload watcher, `org.veyra.Services1` D-Bus interfaces, `powerprofilesctl` system power-profile sync, `systemctl suspend` adapter, scheduled `appearance.color_scheme` evaluation (`auto_color_scheme_schedule`, `light_mode_start`/`dark_mode_start`) with `gsettings` user-session fallback, `[keybindings]` schema/conflict/VT-switch validation, and async compositor IPC sync including `default_column_width_percent` (`1..=100%`), `center_on_focus`, `set_idle_config`, `set_keybindings`, and `idle_suspend` (**11/11** offline tests pass including private `dbus-daemon`; `--release` build passes), and `veyra-compositor` supports dynamic runtime `set_output_policy` (with live layer-shell scale/configure push and DRM/Winit damage-tracker invalidation), `set_xkb_config`, `set_flow_config` (free `1..=100%` widths and symmetric single/edge column centering), `set_input_config`, `set_idle_config` / `set_dpms` idle auto-lock/DPMS/suspend execution, `set_keybindings` runtime `KeybindTable` hot-reload, `zwlr_screencopy_manager_v1` (lock-screen fail-closed), and two-stage Dual-Kawase backdrop blur for translucent XDG windows (**84/84** offline tests pass, `--release` build passes). Per the explicit 2026-12-03 user updates, [veyra-shell/README.md](veyra-shell/README.md) restores single-instance Nexus (`WindowFactory.qml`) and hosts reactive `Display & Prism`, `Desktop & Flow` (`1..100%` column width), `Input & IME` (`fcitx5`), `Shortcuts` (`ShortcutsPage.qml`), macOS-style `Power & lock` (synchronized with top/left `Battery.qml`), Wallpaper Monet dynamic palette generation (`BuiltInSchemes.js` + `ColourSelect.qml`), scheduled light/dark switcher (`WallpaperAndStyle.qml`), full file-category `AppsPage.qml` (`xdg-mime` + `shell.default_apps`), Country -> City + live Open-Meteo global city `Weather` selection (`WorldCities.js` + `LanguageAndRegion.qml`), non-Nadi OS distro warnings (noting OS-level timezone/`/etc/locale.conf` and out-of-the-box system-wide portal `color-scheme` integration belong exclusively to future NixOS-based **Nadi OS**), and English-only `>` launcher command matching (`Actions.qml` + `ActionItem.qml`), while compiling `zh_CN.mo` (`988` translated messages) + `en_US.mo` into `Caelestia.I18n` (`cmake --build` 0 errors, `qmllint` reports `0` `Error:` lines on modified/added QMLs), and migrating active XDG paths from `/caelestia` to `/veyra`. [veyra-settings/README.md](veyra-settings/README.md) remains preserved on disk as the standalone clean-room buildable client (`1/1` `test_settings_roundtrip`). In M5.3–M5.4, [veyra-session/README.md](veyra-session/README.md) consumes `veyra-services --print-config` & `ConfigChanged` cleanly (**13/13** offline tests), and [veyra-portal/README.md](veyra-portal/README.md) mirrors `org.veyra.Services1` into Freedesktop `Settings`, runs `PickColor` / `Screenshot` via `grim` + `get_cursor_pos`, and stages Qt6/QML consent/file-chooser helpers via real `/usr/lib/xdg-desktop-portal` 1.22.1 (**12/12** offline tests pass). Live TTY3 verification of the newly closed features awaits the next TTY3 run.
- **Context:** Carrying `caelestia-shell`'s standalone config directory and in-shell settings suite (`Nexus`) alongside `veyra-services`, `veyra-settings`, and `veyra-compositor` CLI flags would create competing sources of truth, conflicting settings, and GUI/file divergence.
- **Decision:** Enforce **"one configuration tree (`~/.config/veyra`), one GUI settings entry (`veyra-settings`), one coherent desktop"**:
  1. `veyra-services` is the sole authoritative configuration owner: a versioned TOML hierarchy under `~/.config/veyra/` (centered on `~/.config/veyra/config.toml`) with schema validation, defaults, migration, atomic writes, file-watch hot reload, and requested/applied/effective state reporting over D-Bus.
  2. Every setting appears exactly once with an unambiguous module owner (`compositor`, `shell`, `ui`, `services`, `portal`); edits made via `veyra-settings` GUI and direct edits to `~/.config/veyra/` TOML files remain bidirectionally synchronized with zero conflicting stores.
  3. `veyra-settings` (clean-room non-GPL Qt 6/QML on `veyra-ui`) is the single GUI settings entry point and matches the unified `~/.config/veyra` schema.
  4. `veyra-shell` preserves its visual and interactive Material 3 UI fidelity while being refactored into Veyra's system: migrate XDG paths from `caelestia` to `veyra` (`~/.config/veyra`, `~/.local/share/veyra`, `~/.cache/veyra`, `~/.local/state/veyra`), route shell configuration reads and quick-control mutations through `veyra-services`, and retire/replace duplicate `Nexus` system settings pages with direct delegation/launch of `veyra-settings`.
- **Rationale:** Guarantees predictable behavior across compositor, shell, settings GUI, and portals while keeping `veyra-shell`'s GPL-3.0 boundary strictly out-of-process over D-Bus/Wayland/IPC (ADR-012).
- **2026-12-05 Addendum (Single Visible Settings Entry Convergence):** To eliminate duplicate `Settings` vs `Veyra Settings` entries in desktop app launchers while keeping Nexus as the complete GUI settings surface (including Network, Bluetooth, Audio, and Nadi OS integration), [org.veyra.Nexus.desktop](veyra-shell/data/org.veyra.Nexus.desktop) (`Settings` / `设置`, routed directly to single-instance Nexus in `Apps.qml` and via `veyra-open-settings`) is now the single visible GUI settings entry in normal app lists and `>` launcher actions, while [org.veyra.Settings.desktop](veyra-settings/data/org.veyra.Settings.desktop) sets `NoDisplay=true` as a headless/non-shell fallback.
- **Alternatives/consequences:** Keeping two config trees (`~/.config/caelestia` + `~/.config/veyra`) creates immediate drift and user confusion. Consolidating requires refactoring `veyra-shell/plugin/src/Caelestia/Config/` and `modules/nexus` cleanly in Phase 5, plus explicit runtime reload contracts in `veyra-compositor`.
- **Validation/revisit:** Verify 1:1 mapping between `~/.config/veyra/config.toml` and `veyra-settings` controls, bidirectional GUI <-> TOML file-edit round trips, live shell/compositor reflection, and absence of writes to `~/.config/caelestia`.

## ADR-015 — Built-in Wayland `fcitx5` Chinese IME Integration (2026-12-03)

- **Date:** 2026-12-03.
- **Decision status:** Accepted direction (explicit user mandate on 2026-12-03).
- **Implementation/evidence:** Host Arch Linux has `fcitx5` `5.1.25` installed. `veyra-compositor` implements `zwp_text_input_manager_v3`, `zwp_input_method_manager_v2` (cursor-anchored `zwp_input_popup_surface_v2` overlay rendering and lock-screen suppression), and `zwp_virtual_keyboard_manager_v1` in [veyra-compositor/src/wayland/ime.rs](veyra-compositor/src/wayland/ime.rs) (`82/82` offline compositor tests pass). In M5.3, [veyra-session/README.md](veyra-session/README.md) supervises `fcitx5 -D -r` with native Wayland env (`XMODIFIERS=@im=fcitx`, `QT_IM_MODULES=wayland;fcitx;ibus`, no legacy `GTK_IM_MODULE`), deduplicates XDG autostart entries, and dynamically starts/stops `fcitx5` on `org.veyra.Services1.Config` `ConfigChanged` (`13/13` offline `veyra-session` tests pass, including `dynamic_ime_toggle_via_dbus_config_changed` on private `dbus-daemon`). Live host interactive Chinese typing on TTY3 remains to be verified by the user.
- **Context:** Daily Chinese and bilingual desktop use on native Wayland requires compositor-mediated input method support rather than ad-hoc environment workarounds.
- **Decision:** Integrate `fcitx5` natively in Phase 5 as a built-in desktop capability:
  1. Register `zwp_text_input_manager_v3`, `zwp_input_method_manager_v2` (including `zwp_input_popup_surface_v2` cursor-anchored popup positioning across Flow/floating/layer surfaces), and `zwp_virtual_keyboard_manager_v1` in `veyra-compositor`.
  2. Supervise `fcitx5` lifecycle, Wayland-native environment variables, and crash restart cleanly in `veyra-session` alongside the unified `~/.config/veyra` input configuration managed by `veyra-services` and `veyra-settings`.
- **Rationale:** Native Wayland `text-input-v3` + `input-method-v2` avoids XWayland-only IME hacks, keeps popup placement accurate under Prism scaling and Flow scrolling, and aligns input settings under one authoritative config.
- **Alternatives/consequences:** Deferring IME beyond Phase 5 leaves Chinese input broken in native Qt 6, GTK4, and Wayland Chromium clients; enabling it requires testing popup positioning under scaled/scrolled coordinates and fail-closed lock interaction (IME popups must remain suppressed while session-locked).
- **Validation/revisit:** Headless protocol tests for `text-input-v3` / `input-method-v2` focus transfer and lock suppression, plus host interactive Chinese typing tests with `fcitx5` in Qt 6, GTK4, and native Wayland Chromium/Chrome.

## ADR-016 — Phase 6 First-Party Application Experience (`veyra-apps`) and Brand/Theme Assets (`veyra-assets`) (2026-12-03; closed 2026-12-04)

- **Date:** 2026-12-03 (updated for Phase 6 closure 2026-12-04).
- **Decision status:** Accepted direction (explicit user scope confirmation on 2026-12-03 for Phase 6 M6.1–M6.4, refined through 2026-12-04 TTY3 polish rounds and closed 2026-12-04 per user instruction).
- **Implementation/evidence:** Phase 6 Milestones 6.1–6.4 officially closed on 2026-12-04 across CMake build, unit/D-Bus integration tests, QML linting, real Quickshell `DesktopEntries` staging verification, and offscreen GUI launch checks:
  - [veyra-assets/README.md](veyra-assets/README.md) & [veyra-assets/MANIFEST.md](veyra-assets/MANIFEST.md): original CC0-1.0 clean-room SVG icons (`veyra-logo`, `org.veyra.{Files,Viewer,Capture,Settings}`), dual 4K (`3840 × 2160`) dark & light Prism wallpapers (`svg` + pre-rendered `png` verified by `file`), and `CMakeLists.txt` (`cmake -S veyra-assets -B veyra-assets/build -G Ninja` exits `0`).
  - [veyra-apps/README.md](veyra-apps/README.md): non-GPL C++20 / Qt 6.12.1 / QML utilities built cleanly on `Veyra.UI` (`veyra-ui`) and `veyra-app-common` (`VeyraAppBridge` subscribing to `org.freedesktop.DBus` `NameOwnerChanged` and `org.veyra.Services1.Config` `ConfigChanged`/`SetValue` with `applied` parsing, watching `${XDG_STATE_HOME}/veyra/scheme.json` for live global Monet color sync, reading `/etc/os-release` so Nadi OS — `ID=nadios`, `ID_LIKE=nixos`, `NAME="Nadi OS"` — omits the `"Veyra "` brand prefix while other distros retain it, and providing async `openFileChooser`), plus workspace XDG launcher/portal staging ([veyra-apps/scripts/veyra-apps-env.sh](veyra-apps/scripts/veyra-apps-env.sh) sourced by `veyra-session/scripts/veyra-tty-isolated.sh`, `veyra-shell/run-tty-isolated.sh`, and `veyra-shell/run.sh`, verified via real `/usr/bin/qs` `DesktopEntries.applications.values` discovering all 3 `org.veyra.{Files,Viewer,Capture}` entries alongside 44 system entries) and `.desktop` files (`org.veyra.Files`, `org.veyra.Viewer`, `org.veyra.Capture`):
    - `veyra-files`: native file manager (`FileListModel`, `FileManagerController`, `FileManagerDbus` registering `org.freedesktop.FileManager1` `ShowFolders`, `ShowItems`, `ShowItemProperties`) plus native File Chooser mode (`veyra-files --chooser` / `--req` rendering `qml/Chooser.qml`, wired into `veyra-portal/helpers/veyra-file-chooser`, `veyra-viewer`, and `veyra-capture` to replace GTK dialogs). Post-TTY3 polish aligned typography 1:1 with Nexus `font.pointSize`, replaced the action column with extensible right-click `VeyraContextMenu`, made the left Pinned sidebar 100% user-controlled with `+` recommended home folders localized (`家目录`/`下载`/etc.), added editable `~`/absolute path navigation, showed physical disk model names from `/sys/class/block/.../device/model` in the storage card, and moved `.desktop`-aware `Open Terminal Here` into the context menu.
    - `veyra-viewer`: Nexus M3 image viewer (`ImageViewerController` with sibling navigation, zoom/pan/rotate/flip, pure-C++ JPEG EXIF parser, **Set as Wallpaper** via `shell.wallpaper_path`, **Reveal in Files** via `org.freedesktop.FileManager1`, live Monet palette, and native `openFileChooser`).
    - `veyra-capture`: Nexus M3 screenshot & color picker (`CaptureController` supporting Fullscreen/Region/PickColor, countdown cancel, non-blocking `org.freedesktop.portal.Screenshot` requests with `(ddd)`/`av`/`ad`/`QVariantList` color decoding, `grim`/`slurp`/`get_cursor_pos` fallback, HEX/RGB/HSL swatch copy, atomic PNG save, live Monet palette, and native `openFileChooser` Save As).
  - [veyra-ui/README.md](veyra-ui/README.md): clean-room `Veyra.UI` added `VeyraIconButton`, `ConnectedCard`, `VeyraContextMenu`, `QtQuick.Shapes` (`Shape.CurveRenderer`) anti-aliased rounded Material ripple in `StateLayer.qml` (fixing rectangular corner bleed on rounded controls), full M3/Monet `palette` map in `Theme.qml`, and Nexus 1:1 `font.pointSize` tokens in `Tokens.qml`.
  - Latest verification observed (2026-12-04): `cmake --build veyra-apps/build` exits `0`, `ctest --test-dir veyra-apps/build --output-on-failure` passes **3/3** (`test_veyra_files` `0.16s`, `test_veyra_viewer` `0.15s`, `test_veyra_capture` `0.14s`), `/usr/lib/qt6/bin/qmllint -I veyra-ui` reports `0` `Error:` lines on all updated `Veyra.UI` controls and `files/{Main,Chooser}.qml`, `viewer/Main.qml`, `capture/Main.qml`, 4 offscreen launches (`QT_QPA_PLATFORM=offscreen`) report `0` binding loops / `0` QML errors, and regression suites pass (`veyra-compositor` `84/84`, `veyra-services` `11/11`, `veyra-portal` `12/12`, `veyra-settings` `1/1`, `veyra-session` `13/13`). Phase 7 carryovers: final live TTY3 confirmation of the last `veyra-files` fixes & native `--chooser`, deep per-app TTY3 polish of `veyra-viewer`/`veyra-capture`, physical multi-monitor validation, and host/NixOS packaging.
- **Context:** Phase 6 transitions Veyra from core compositor/shell/services into usable daily desktop utilities and visual identity while preserving strict license isolation (ADR-012) and clean desktop boundaries (no `veyra-shell` GPL linkage, no private compositor backdoors, no host-system installation side effects during repo builds).
- **Decision:** Build all Phase 6 brand assets in `veyra-assets` under clean-room CC0-1.0 authorship and implement the three prioritized utilities (`veyra-files`, `veyra-viewer`, `veyra-capture`) inside `veyra-apps` on `Veyra.UI` + `org.veyra.Services1` + live `scheme.json` Monet tokens + standard XDG D-Bus/portal interfaces (`org.freedesktop.FileManager1`, `org.freedesktop.portal.Screenshot`) + Nadi OS `/etc/os-release` title rules + unified native `veyra-files --chooser`, staged cleanly in-workspace via `veyra-apps-env.sh` without installing into host `/usr` during unprivileged development.
- **Rationale:** Reusing `Veyra.UI` keeps all non-GPL desktop applications visually coherent with `veyra-settings` and Nexus (rounded `Shape` ripples, `font.pointSize` scale, live Monet palette), while standard Freedesktop interfaces decouple file reveal, native file picking, wallpaper switching, and screenshot/color-picker capture from compositor or shell internals.
- **Alternatives/consequences:** Adding utilities directly inside `veyra-shell` would propagate GPL-3.0 and blur desktop boundaries; keeping `veyra-apps` independent lets users install or substitute individual apps cleanly while sharing `Veyra.UI`.
- **Validation/revisit:** `ctest` coverage across all 3 apps (`test_veyra_files`, `test_veyra_viewer` against live `veyra-services` + `dbus-daemon`, `test_veyra_capture` against async `org.freedesktop.portal.Screenshot` mock), `/usr/bin/qs` `DesktopEntries` staging verification, `qmllint`, offscreen launch smoke checks, and Phase 7 live TTY3 / packaging verification.

## ADR-017 — Phase 7 Daily-Use and Release Readiness Roadmap (M7.1–M7.4) & Multi-Distro Packaging Boundaries (2026-12-04; closed 2026-12-04)

- **Date:** 2026-12-04 (officially closed 2026-12-04 per user direction).
- **Decision status:** Accepted & closed (user authorized launching and closing Phase 7 on 2026-12-04 so development can transition to **Nadi OS**; M7.1–M7.3 verified across **132/132** automated workspace tests, real-GPU Prism benchmarks, FD/RSS soak, and `DESTDIR` staging, while M7.4 live TTY3 hardware-matrix checks & distro package builds carry explicitly into Nadi OS development).
- **Implementation/evidence:**
  - **Milestone 7.1 verified facts (2026-12-04):**
    - [veyra-ui/CMakeLists.txt](veyra-ui/CMakeLists.txt) adds CMake/Ninja installation rules for `Veyra/UI/{qmldir,*.qml}` into `${CMAKE_INSTALL_LIBDIR}/qt6/qml/Veyra/UI`.
    - [veyra-settings/data/org.veyra.Settings.desktop](veyra-settings/data/org.veyra.Settings.desktop) + [veyra-settings/CMakeLists.txt](veyra-settings/CMakeLists.txt) add `.desktop` installation and replace hardcoded developer workspace test definitions with `${CMAKE_CURRENT_SOURCE_DIR}/../...` (matching [veyra-apps/CMakeLists.txt](veyra-apps/CMakeLists.txt)).
    - [veyra-shell/CMakeLists.txt](veyra-shell/CMakeLists.txt) adds a prominent GPL-3.0 §5(a) modification header, non-Git fallback `VERSION` (`1.0.0`) / `GIT_REVISION` (`d88fc0a1-veyra`), and installs [veyra-shell/NOTICE](veyra-shell/NOTICE) alongside `LICENSE` into `INSTALL_QSCONFDIR` (updated in `NOTICE`).
    - [veyra-portal/src/main.rs](veyra-portal/src/main.rs) replaces unconditional `CARGO_MANIFEST_DIR` lookup in `discover_helper` with `helper_search_candidates(...)` prioritizing `VEYRA_PORTAL_HELPER_DIR`, `<exe_dir>/veyra-portal/`, `/usr/lib/veyra-portal/`, and `/usr/libexec/veyra-portal/`, while gating `CARGO_MANIFEST_DIR` behind `#[cfg(debug_assertions)]` (`cargo fmt --check`, `cargo clippy --offline --all-targets -- -D warnings`, and **13/13** `veyra-portal` unit+integration tests pass).
    - [veyra-session/packaging/](veyra-session/packaging/README.md) provides `stage-release.sh`, `veyra-shell-launcher.sh`, Arch Linux split recipe [arch/PKGBUILD](veyra-session/packaging/arch/PKGBUILD) (`bash -n` exit `0`), and unbuilt NixOS/Nadi OS recipe [nixos/flake.nix](veyra-session/packaging/nixos/flake.nix) + [nixos/nadi-os-module.nix](veyra-session/packaging/nixos/nadi-os-module.nix) (`nix` not present on Arch host).
    - End-to-end `stage-release.sh --destdir /tmp/veyra-stage-m71` exited `0`: built all 4 Rust `--release --offline` binaries and all 5 CMake/Ninja `Release` modules, ran `veyra-portal` (**13/13**), `veyra-settings` (**1/1**), and `veyra-apps` (**3/3**) tests cleanly, verified all required binaries, QML modules, `.desktop` files, icons (`5`), wallpapers (`4`), systemd user units, portal templates, `LICENSE` + `NOTICE`, `0` developer workspace leaks across staged text artifacts, and `0` local workspace strings in staged `xdg-desktop-portal-veyra` (`220` `~/.cargo/registry/src/...` upstream dependency panic-location strings remain unless `--remap-path-prefix` / `strip` is applied by distro builders).
  - **Milestone 7.2 verified facts (2026-12-04):**
    - [veyra-compositor/src/state.rs](veyra-compositor/src/state.rs) implements multi-output spanning-surface scale negotiation (`outputs_for_window`, `preferred_scale_for_outputs`, and `wl_output.enter`/`leave` + highest overlapped scale updates in `notify_all_surfaces_scale_preferences`), keeping per-output policies independent (`5K@2.0x NativeInteger` is never promoted when a sibling output uses `4K@1.5x R=3`).
    - [veyra-compositor/tests/gles_prism_resolve.rs](veyra-compositor/tests/gles_prism_resolve.rs) and [veyra-compositor/tests/headless_protocol.rs](veyra-compositor/tests/headless_protocol.rs) add `3` new tests passing alongside all existing tests (**87/87**: `59` unit + `10` GPU GLES + `18` headless protocol; `cargo fmt --check` and `cargo clippy --all-targets --offline -- -D warnings` clean).
    - [veyra-compositor/examples/prism_benchmark.rs](veyra-compositor/examples/prism_benchmark.rs) ran on `/dev/dri/renderD129` (`NVIDIA GeForce RTX 5060 Ti/PCIe/SSE2`, `OpenGL ES 3.2 NVIDIA 620.73.04`, `60` measured frames after `10` warmup frames, `GL Err = 0`; headless surfaceless EGL scope excluding scanout/power/bandwidth %) showing CPU/GPU render & resolve times for `5K@2.0x` direct, `4K@1.5x NativeFractional`, `4K@1.5x R=3` full & partial damage (`gpu_render_p50` dropping from `810 us` full to `174 us` partial), and concurrent `5K + 4K R=3` rendering (recorded in [veyra-compositor/README.md](veyra-compositor/README.md)).
  - **Milestone 7.3 verified facts (2026-12-04):**
    - [veyra-portal/helpers/screencast/](veyra-portal/helpers/screencast/main.c) implements `veyra-screencast-helper` (`libpipewire-0.3` `1.6.12` + `wayland-client` `1.26.0` + bundled upstream `wlr-screencopy-unstable-v1.xml`, built C11 `-Wall -Wextra -Werror`, `--check-caps` passes) and [veyra-portal/src/backends.rs](veyra-portal/src/backends.rs) + [veyra-portal/src/main.rs](veyra-portal/src/main.rs) wire `CommandScreenCastProvider` (`15/15` `veyra-portal` tests pass; `stage-release.sh` installs & verifies it in `${DESTDIR}/usr/lib/veyra-portal/veyra-screencast-helper`). Live PipeWire video consumer streaming awaits M7.4 live TTY3 verification.
    - [veyra-session/tests/soak_recovery.rs](veyra-session/tests/soak_recovery.rs) verifies `40` alternating D-Bus/file config reloads against live `veyra-services` + `xdg-desktop-portal-veyra` (`veyra-services fd 12->12, +660 KiB RSS`; `veyra-portal fd 12->12, +140 KiB RSS`; portal `Settings.Read` converges to `2`) and `3x SIGKILL` `veyra-shell` + `2x SIGKILL` `veyra-services` crash recovery preserving compositor PID (`15/15` `veyra-session` tests pass).
  - **Final Phase 7 Closure Sweep (2026-12-04):** Full end-to-end automated regression passed **132/132** (`veyra-compositor` `87/87`, `veyra-services` `11/11`, `veyra-portal` `15/15`, `veyra-session` `15/15`, `veyra-settings` `1/1`, `veyra-apps` `3/3`) plus `veyra-screencast-helper --check-caps` (`{"pipewire_version":"1.6.12","status":"ok"}`); live TTY3 verification (final `veyra-files`/`--chooser`, `veyra-viewer`/`veyra-capture` deep polish, live `fcitx5` typing, live PipeWire `ScreenCast` playback, physical multi-monitor, multi-vendor GPUs) and NixOS/`makepkg` package builds remain explicitly tracked as **Nadi OS** integration gates.
- **Context:** Phase 7 spans four distinct verification tracks before daily-use / release readiness can be claimed: (M7.1) reproducible release builds & split-license staging/packaging, (M7.2) real-GPU Prism benchmarking & mixed-DPI/spanning-surface correctness, (M7.3) multi-component recovery/soak testing & PipeWire ScreenCast evaluation, and (M7.4) live TTY3 hardware-matrix verification (including final Phase 6 UI checks).
- **Decision:** Keep the 9-directory workspace root unchanged by housing unified release staging and packaging recipes under `veyra-session/packaging/`, preserve strict GPL-3.0-or-later split packaging (`veyra-shell`) separate from clean-room MIT/Apache-2.0 (`veyra-core`, `veyra-apps`) and CC0-1.0 (`veyra-assets`) packages, and treat Nadi OS NixOS recipes explicitly as unbuilt target artifacts until evaluated on a Nix/NixOS host.
- **Rationale:** Split packages prevent copyleft propagation into non-GPL system components and third-party consumers, while `DESTDIR` staging lets release layout, `.desktop`/D-Bus/systemd placement, and hardcoded-path regressions be audited without mutating the developer's Arch Linux host `/usr`.
- **Alternatives/consequences:** Adding a 10th top-level `veyra-packaging/` directory would violate workspace structure norms (`AGENTS.md`); installing directly onto `/` during development would pollute the host system and break hermetic testing.
- **Validation/revisit:** M7.1 verified via `stage-release.sh --destdir` + `cargo test` + `ctest` + `bash -n`; M7.2–M7.4 benchmarks, soak tests, PipeWire ScreenCast decision, `makepkg`/NixOS builds, and live TTY3 matrix checks will update this record and `PLAN.md` as each milestone closes.

## ADR-018 — Nadi OS Integration Contract, Dual-Layer Configuration & Zero-Black-Screen `Veyra-Greeter` Handoff (2026-12-04)

- **Date:** 2026-12-04.
- **Decision status:** **Accepted design direction** (explicitly approved by user on 2026-12-04). Architecture plan ([NADI_OS_PLAN.md](NADI_OS_PLAN.md)), [flake.nix](flake.nix), and `NadiOS` repository scaffolding represent **design targets** awaiting host Nix toolchain installation (`nix` absent on Arch host during this inspection) and named-hardware DRM/KMS verification.
- **Context:** Transitioning from Veyra Desktop (Phases 1–7 closed) into **Nadi OS** (NixOS-based distribution) requires reconciling immutable NixOS generations with responsive GUI desktop settings, separating OS distro orchestration from the upstream Veyra repository, guaranteeing zero black-screen flicker between login (`Veyra-Greeter`) and desktop (`veyra-shell`), and establishing a clean user application layer.
- **Decision:**
  1. **Repository Split & Flake Consumption:** House Nadi OS configuration, `nadi-sysd`, installer, and VM tests in a dedicated sibling repository `../NadiOS` referencing `github:NadiOS2027/Veyra` (or `path:../Veyra` locally) via Nix Flake input while preserving GPL-3.0 isolation between `veyra-shell` and clean-room components (ADR-012, ADR-016, ADR-017).
  2. **Host Toolchain Strategy:** Use native **Nix + Flakes** on the host for reproducible `nix build`, `nixosTest` QEMU VMs, and Live ISO generation.
  3. **Dual-Layer State Architecture & 3 Setting Execution Paths:**
     - **Layer 1 (`~/.config/veyra/config.toml` overlaid on `/etc/veyra/defaults.toml`, owned by `veyra-services`):** Instant (~10–50 ms), unprivileged hot-reloaded desktop settings (Prism scale/mode, Flow widths, wallpapers/Monet colors, schedules, keybindings, user IME toggle, idle lock/DPMS, weather, default apps).
     - **Layer 2a (Mutable OS Runtime Daemons):** High-frequency host states intentionally kept outside immutable `/nix/store` (`time.timeZone = null` -> `systemd-timedated`, NetworkManager, BlueZ, `power-profiles-daemon`) apply immediately and persist across rebuilds.
     - **Layer 2b (`/etc/nadi/state.json` + Polkit + `nadi-sysd` `org.nadios.System1`):** Immutable OS settings (system `/etc/locale.conf`, GPU driver profile, XWayland toggle, system services, NixOS generation updates & rollbacks) batch in a pending queue, pass schema validation without corrupting live `state.json`, build a new NixOS generation asynchronously (`switch` for pure services or `boot` for kernel/GPU/locale changes), and defer with read-only badges whenever user-authored `/etc/nadi/custom.nix` overrides an option.
  4. **Zero-Black-Screen `Veyra-Greeter` Transition Specification (Dual-Path DRM/KMS Continuity):**
     - Match `LockSurface.qml` (`veyra-shell`) visual grammar across boot -> lock/greeter -> desktop (`Plymouth` -> frosted wallpaper -> smooth unblur `1.0 -> 0.0` + subtle zoom `1.04 -> 1.00` + bar/dock spring glide-in over `~420 ms`).
     - **Path 1 (`session-lock` — default for single-user workstations):** Launch `veyra-compositor` once under the primary user session with compositor-enforced `ext-session-lock-v1` active *before* desktop surfaces map; `Veyra-Greeter` / PAM unlocks inside the same compositor & DRM CRTC, guaranteeing mathematically `0 ms` black-screen flicker.
     - **Path 2 (`greetd-handoff` — multi-user workstation login):** `veyra-compositor --greeter` renders `Veyra-Greeter` (reading per-user cached wallpaper + `scheme.json`), dissolves login widgets into the frosted-blur wallpaper (`blur=1.0, scale=1.04`), executes `drmDropMaster` via `libseat` **while keeping its `drm_fd` and active scanout FB open** (preventing kernel `drm_fb_release` CRTC blanking), waits while the user's `veyra-compositor --handoff-fd` initializes on the same VT and defers its first atomic KMS commit until `veyra-shell` commits the matching frosted-blur entrance frame (~1.5 s safety timeout fallback), performs one atomic VBlank swap, signals `HANDOFF_DONE` for greeter teardown, and smoothly unblurs into the desktop.
  5. **Application Ecosystem:** NixOS declarative core + Veyra desktop + first-party utilities, paired with **Flatpak (Flathub)** integrated via `xdg-desktop-portal-veyra` (`veyra-files --chooser`, `Screenshot`, `ScreenCast`, `Settings`) as the default graphical app layer plus optional `custom.nix` packages.
- **Rationale:** Separating fast user-state from atomic OS-state preserves NixOS rollback guarantees without sacrificing desktop fluidity, while overlapping DRM master handoff / single-compositor `session-lock` eliminates kernel FB-destruction blanking between login and desktop.
- **Alternatives/consequences:** Running `nixos-rebuild switch` on every GUI toggle would make settings unusable; letting GUI regex-edit arbitrary `.nix` files breaks hand-written user configs; exiting a greeter compositor normally triggers `drm_fb_release` black flicker before the user compositor paints its first frame.
- **Validation/revisit:** Verify `flake.nix` evaluation once `nix` is installed (M0), test `nadi-vm` + `nadi-sysd` transaction & rollback in `nixosTest` (M1–M3), and benchmark/measure real-hardware zero-black-screen `Veyra-Greeter` handoff across NVIDIA, AMD, and Intel DRM/KMS drivers (M4).

## ADR-019 — Isolated GPL-3.0 `veyra-capture` Derived from Upstream Flameshot v15.0.0 (2026-12-07)

- **Date:** 2026-12-07.
- **Decision status:** **Accepted** (explicit user task on 2026-12-07 replacing the prior clean-room `veyra-capture` utility with a Flameshot-based implementation under strict GPL-3.0 license isolation).
- **Context:** Providing full interactive annotation tools (freehand, arrows, text, blur/pixelate, numbers, color picker, undo/redo, pins) by rebuilding them from scratch duplicated mature upstream work, whereas directly importing [Flameshot](https://github.com/flameshot-org/flameshot) (`v15.0.0`, `GPL-3.0-or-later`) into MIT `veyra-apps` would violate clean-room license separation.
- **Decision:**
  1. Remove the old MIT `veyra-capture` target, QML app, `.desktop` file, and unit test from `veyra-apps/` so `veyra-apps` remains strictly clean-room MIT (`veyra-files`, `veyra-viewer`, `veyra-greeter`, `veyra-portal-dialog`).
  2. Maintain `veyra-capture/` as an isolated top-level **GPL-3.0-or-later** module and standalone Nix derivation (`meta.license = lib.licenses.gpl3Plus`) derived from upstream Flameshot `v15.0.0`, carrying verbatim [`veyra-capture/LICENSE`](veyra-capture/LICENSE), [`veyra-capture/NOTICE`](veyra-capture/NOTICE), and GPL-3.0 §5(a)–(c) file modification headers.
  3. Prohibit any static or dynamic linking between `veyra-capture` and MIT Veyra components (`veyra-compositor`, `veyra-services`, `veyra-portal`, `veyra-session`, `veyra-ui`, `veyra-apps`, `veyra-settings`). Desktop integration runs solely out-of-process via Wayland (`grim` / `zwlr_screencopy_manager_v1`), XDG Portal (`org.freedesktop.portal.Screenshot`), Wayland clipboard (`KSystemClipboard` / `wl-copy`), read-only D-Bus config signals (`org.veyra.Services1.Config`), `${XDG_STATE_HOME}/veyra/scheme.json`, and `/etc/os-release`.
  4. Adapt UI and defaults to Veyra Desktop / Nadi OS via self-contained GPL-3.0 [`VeyraTheme`](veyra-capture/src/utils/veyratheme.cpp) (Monet M3 styling & bare Nadi OS titles), native Wayland launcher/fullscreen flags, `org.veyra.Capture` desktop/D-Bus identity, and isolated `~/.config/veyra/capture.ini` configuration.
- **Rationale:** Parallels ADR-012 (`veyra-shell` GPL-3.0 isolation): keeping Flameshot-derived code in a separate directory, separate CMake build, separate binary, and separate Nix package preserves MIT freedom for core compositor, portal, services, session, UI toolkit, settings, and file/image utilities while still shipping a deeply integrated, theme-matched capture tool.
- **Alternatives/consequences:** Dual-maintaining GPL-3.0 and MIT source trees requires strict enforcement against sharing C++/CMake targets across `veyra-apps` and `veyra-capture`; upstream Flameshot updates must merge against `veyra-capture/` and keep `NOTICE` accurate.
- **Validation/revisit:** Verified via `nix build .#veyra-capture .#veyra-apps`, license/artifact isolation audit, `NadiOS` VM image build, and live isolated QEMU Wayland session tests (`CaptureLauncher`, `veyra-capture gui`, `wl-copy` / Clipboard History, `full`, `config`).

## ADR-020 — Clean-Room MIT Native `veyra-capture` Superseding GPL-3.0 Flameshot Derivation (2026-12-07)

- **Date:** 2026-12-07.
- **Decision status:** **Accepted** (explicit user task on 2026-12-07 replacing the temporary GPL-3.0 Flameshot fork with an original clean-room MIT implementation).
- **Supersedes:** [ADR-019](#adr-019--isolated-gpl-30-veyra-capture-derived-from-upstream-flameshot-v1500-2026-12-07).
- **Context:** While the isolated GPL-3.0 Flameshot fork shipped annotation tooling quickly, its Qt Widgets chrome and external portal/process launch flow still diverged visually and architecturally from native `Veyra.UI` / `veyra-settings`, incurred non-trivial region-capture cold-start latency, and forced dual-license isolation.
- **Decision:**
  1. Remove `veyra-capture/` (Flameshot v15.0.0 fork) and its standalone GPL-3.0 Nix derivation from the repository and packaging.
  2. Re-implement `veyra-capture` cleanly under MIT inside `veyra-apps/apps/capture/` directly on `Veyra.UI` and `VeyraAppBridge` (Settings-style left navigation rail + live Monet `scheme.json` / `org.veyra.Services1` theme synchronization + shared native file chooser).
  3. Achieve Snipaste-class millisecond screen freeze by running a resident `veyra-capture --daemon` process supervised by `veyra-shell`, binding `zwlr_screencopy_manager_v1` directly with reusable `memfd` shm buffers and compositor IPC window rectangles (`CaptureCanvasItem` partial dirty-rect painting, hover window snap, pixel loupe, `PinWindow`), and providing full 12-tool annotation parity.
  4. Move global screenshot shortcuts (`capture_region = "Shift+Super+S"`, `capture_fullscreen = "Print"`) into the authoritative compositor/services keybinding system (`veyra-services`, `veyra-compositor`, and Nexus Settings -> Shortcuts).
- **Rationale:** Native `Veyra.UI` integration guarantees 1:1 visual coherence with Settings, direct `zwlr_screencopy_manager_v1` capture inside a warm resident process eliminates portal/process startup overhead, and pure-MIT ownership eliminates GPL-3.0 license proliferation across utility binaries.
- **Validation/revisit:** Verified via `veyra-compositor` + `veyra-services` Cargo tests, `veyra-apps` `test_veyra_capture` CTest, Nix package builds, and live isolated `nadi-vm` QEMU Wayland verification covering instant `Shift+Super+S` / `Print` capture timing, window snapping, all annotation tools, desktop pinning, Settings UI consistency, and Nexus Shortcuts integration.

## Adding or updating a record

Use a new stable ADR number and include date, decision status, implementation
evidence, context, decision, rationale, alternatives/consequences and validation.
State who or which authorized task accepted a proposed direction. Link code,
tests and measurements when they exist; until then say they do not exist.
Supersede old decisions explicitly rather than rewriting their history.
