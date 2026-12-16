# veyra-session

Readiness-driven Wayland session orchestrator, process supervisor, and native `fcitx5` IME lifecycle manager for Veyra Desktop (Phase 5 — Milestone 5.3, non-GPL Rust crate).

## Ownership & Acyclic Startup Order

`veyra-session` owns desktop lifecycle, environment propagation, readiness synchronization, and bounded crash recovery—never window layout, rendering, or a competing configuration database (`ADR-014`).

Startup executes strictly by explicit pipe readiness (`--ready-fd 3`, zero `sleep` delays):

1. **Bootstrap Policy Probe**: invokes `veyra-services --print-config` once to obtain `display.default_scale`, `display.default_prism_mode`, `input.ime_enabled`, and `input.ime_engine` from `~/.config/veyra/config.toml`.
2. **Compositor Startup**: launches `veyra-compositor --ready-fd 3` and waits for `WAYLAND_DISPLAY` + `VEYRA_IPC_SOCKET` before starting any client or D-Bus daemon.
3. **Activation Environment**: computes canonical Wayland variables (`XDG_CURRENT_DESKTOP=Veyra`, `QT_QPA_PLATFORM=wayland;xcb`, `GDK_BACKEND=wayland,x11`, `VEYRA_SETTINGS_BIN`, plus Wayland-native `fcitx5` variables when enabled) and calls `dbus-update-activation-environment`.
4. **Services Authority Startup**: launches `veyra-services --ready-fd 3 --ipc-socket <VEYRA_IPC_SOCKET>` and waits for `VEYRA_CONFIG_PATH`.
5. **Parallel Client Activation**: starts supervised `veyra-shell`, dynamic `fcitx5 -D -r` (when `input.ime_enabled == true && input.ime_engine == "fcitx5"`), and filtered XDG Autostart applications (deduplicating any `.desktop` entry for `fcitx5`).
6. **Systemd Readiness**: sends `READY=1` to `$NOTIFY_SOCKET` when present.

## Built-in `fcitx5` Native Wayland Policy (`ADR-015`)

- Exports `XMODIFIERS=@im=fcitx` and `QT_IM_MODULES=wayland;fcitx;ibus`.
- Deliberately omits and scrubs legacy `GTK_IM_MODULE` / `QT_IM_MODULE` so native GTK4, Qt 6, and Chromium/Chrome Wayland clients communicate with `veyra-compositor`'s `zwp_text_input_manager_v3` / `zwp_input_method_manager_v2` protocols.
- Subscribes to `org.veyra.Services1.Config` `ConfigChanged` over session D-Bus: toggling `input.ime_enabled` in `veyra-settings` or `~/.config/veyra/config.toml` starts or terminates `fcitx5` live without restarting the compositor.

## Fault Isolation & Teardown

- `veyra-services`, `veyra-shell`, and `fcitx5` are each supervised independently with exponential backoff (`250ms` -> `5s`), `15s` stable-uptime reset, and a `5` crashes in `60s` circuit breaker. Crashes in non-compositor components never tear down `veyra-compositor` or ordinary application windows.
- `veyra-compositor` exit or `SIGTERM` / `SIGINT` / `SIGHUP` initiates reverse-dependency teardown: autostart + `veyra-shell` + `fcitx5` -> `veyra-services` -> `veyra-compositor`.

## Build & Verify

```bash
cd veyra-session
cargo fmt --check
cargo clippy --offline --all-targets -- -D warnings
cargo build --release --offline
cargo test --offline -- --nocapture
./target/release/veyra-session --dry-run-env
```

- **Phase 7 M7.3 Recovery & Soak Coverage ([`tests/soak_recovery.rs`](tests/soak_recovery.rs), `15/15` total tests pass):**
  - `soak_config_reload_and_portal_settings_convergence_with_fd_rss_bounds`: 40 alternating config mutations (`20` `SetValue` + `20` atomic `config.toml` rewrites) against live `veyra-services` and `xdg-desktop-portal-veyra` over private `dbus-daemon`, verifying portal `Settings.Read` convergence (`color-scheme = 2`) with observed resource deltas `veyra-services fd 12->12 (delta=0), rss 8216->8876 KiB (+660 KiB)` and `veyra-portal fd 12->12 (delta=0), rss 7820->7960 KiB (+140 KiB)`.
  - `soak_repeated_service_and_shell_crashes_preserve_session_and_recover_dbus`: 3× `SIGKILL` on `veyra-shell` and 2× `SIGKILL` on real `veyra-services` under `run_session`, verifying unchanged compositor PID, exact restart counts (`3` shell / `2` services), and live `org.veyra.Services1.Config.GetConfigJson` recovery.

## Reference Templates & Isolated TTY3 Launch

- Wayland login manager entry template: [`data/veyra.desktop`](data/veyra.desktop)
- Systemd user unit templates (not installed system-wide): [`systemd/`](systemd/veyra-session.target)
- Isolated TTY3 full-session launcher (`veyra-compositor` + `veyra-services` + `veyra-shell` + `fcitx5`):

```bash
./scripts/veyra-tty-isolated.sh
```
