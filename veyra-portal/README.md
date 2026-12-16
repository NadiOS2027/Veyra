# veyra-portal (`xdg-desktop-portal-veyra`)

Clean-room non-GPL Rust XDG Desktop Portal backend (`org.freedesktop.impl.portal.desktop.veyra` at `/org/freedesktop/portal/desktop`) for Veyra Desktop (Phase 5 — Milestone 5.4).

## Implemented D-Bus Interfaces

- **`org.freedesktop.impl.portal.Request`** (per-call dynamic object at `handle`): cooperates with `CancelToken` so `Close()` immediately aborts in-flight helpers/capture processes.
- **`org.freedesktop.impl.portal.Session`** (per-session dynamic object at `session_handle`): enforces `app_id` ownership, emits `Closed`, and revokes active ScreenCast streams / GlobalShortcuts bindings on `Close()`.
- **`org.freedesktop.impl.portal.Settings` (v2)**: read-only mirror of `org.veyra.Services1.Config` (`~/.config/veyra/config.toml`, `ADR-014`) exposing `org.freedesktop.appearance` (`color-scheme`, `accent-color`, `contrast`) and `org.veyra.appearance`, emitting live `SettingChanged` signals on `ConfigChanged`.
- **`org.freedesktop.impl.portal.Screenshot` (v2)**: `Screenshot` and `PickColor` enforce fail-closed compositor lock checking (`veyra-compositor` IPC `get_state` `"locked"`), explicit `ConsentProvider`, `Request::Close()` cancellation, `get_cursor_pos` pixel sampling via `grim` (PPM P6 `1x1` readback), and `0600` output permissions (`GrimCaptureBackend`).
- **`org.freedesktop.impl.portal.ScreenCast` (v4)**: `CreateSession`, `SelectSources`, `Start` with `app_id` ownership enforcement, lock-screen blocking, `ConsentProvider`, `CommandScreenCastProvider` launching [`helpers/screencast/`](helpers/screencast/main.c) (`veyra-screencast-helper` over `libpipewire-0.3` 1.6.12 + `zwlr_screencopy_manager_v1` v3), and `Session::Close()` child-process termination & stream revocation.
- **`org.freedesktop.impl.portal.FileChooser`**: `OpenFile`, `SaveFile`, `SaveFiles` with `current_folder` NUL-terminated byte-array parsing, RFC 3986 percent-encoded `file://` URIs (including UTF-8 Chinese filenames), `veyra-file-chooser` Qt6/QML dialog helper, and `Request::Close()` cancellation.
- **`org.freedesktop.impl.portal.GlobalShortcuts` (v2)**: `CreateSession`, `BindShortcuts`, `ListShortcuts`, `ConfigureShortcuts`, rejecting compositor-reserved security triggers (`Super+L`, `Ctrl+Alt+BackSpace`, `Ctrl+Shift+Escape`).
- **`org.freedesktop.impl.portal.Access`**: `AccessDialog` backed by `ConsentProvider` (`veyra-consent-dialog` Qt6/QML helper when `WAYLAND_DISPLAY` is active) + cancellation.

## Capability Boundary & Verified Scope

`Screenshot`, `PickColor`, `FileChooser`, and `Access` wire directly into `veyra-compositor` (`zwlr_screencopy_manager_v1` v3 + `get_cursor_pos`) and Qt6/QML helpers (`helpers/{consent_dialog,file_chooser}.qml`, plus native `veyra-files --chooser` via `veyra-file-chooser`, `qmllint` 0 warnings/0 errors). Phase 7 Milestone 7.3 added [`helpers/screencast/`](helpers/screencast/main.c) (`veyra-screencast-helper`, compiled C11 `-Wall -Wextra -Werror` against `libpipewire-0.3` `1.6.12` + `wayland-client` `1.26.0`, `--check-caps` passes) and `CommandScreenCastProvider` (`DefaultScreenCastProvider` stays fail-closed when no helper is present). **`15/15` offline unit+integration tests pass** (including `CommandScreenCastProvider` stream start, `Session.Close()` child termination, `Request.Close()` cancellation, fail-closed error exit, and real `/usr/lib/xdg-desktop-portal` 1.22.1 frontend round-trip) with `cargo clippy` 0 warnings; live PipeWire video consumer streaming (e.g., OBS/Chromium WebRTC inside a live TTY3 PipeWire session) awaits M7.4 live hardware verification.

## Build & Verify

```bash
cd veyra-portal
cargo fmt --check
cargo clippy --offline --all-targets -- -D warnings
cargo build --release --offline
cargo test --offline
```

## Registration Templates (Not Installed System-Wide)

- [`data/veyra.portal`](data/veyra.portal)
- [`data/veyra-portals.conf`](data/veyra-portals.conf)
- [`data/org.freedesktop.impl.portal.desktop.veyra.service`](data/org.freedesktop.impl.portal.desktop.veyra.service)
- [`systemd/xdg-desktop-portal-veyra.service`](systemd/xdg-desktop-portal-veyra.service)
