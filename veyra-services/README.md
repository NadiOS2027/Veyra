# `veyra-services`

Authoritative configuration authority and system-adapter service for **Veyra Desktop** (ADR-014).

## Ownership

- **Unified configuration tree (`~/.config/veyra/config.toml`)**: `veyra-services` owns schema versioning (`schema_version = 1`), domain validation, atomic persistence, external-edit hot reload (200 ms polling watcher), and requested / applied / effective state reporting.
- **No competing settings stores**: `[display]`, `[input]`, `[appearance]` (including scheduled light/dark switching `auto_color_scheme_schedule` / `light_mode_start` / `dark_mode_start`), `[desktop]`, `[shell]`, `[power]`, `[keybindings]`, and `[services]` live under one TOML root consumed by `veyra-compositor`, `veyra-shell`, `veyra-settings`, and `veyra-portal`.
- **D-Bus interface (`org.veyra.Services1`)**:
  - `/org/veyra/Services1/Config` (`org.veyra.Services1.Config`): `GetSchemaVersion`, `GetConfigPath`, `GetConfigJson`, `GetConfigToml`, `GetValue`, `SetValue`, `PatchConfigJson`, `ReloadFromDisk`, `ResetDefaults`, `GetEffectiveStateJson`, plus `ConfigChanged` and `EffectiveStateChanged` signals.
  - `/org/veyra/Services1/System` (`org.veyra.Services1.System`): non-blocking PipeWire (`wpctl`), NetworkManager (`nmcli`), BlueZ (`bluetoothctl`), `/sys/class/power_supply`, `powerprofilesctl`, `gsettings` color-scheme sync, and `fcitx5` queries/toggles.
- **Compositor bridge**: Async reconnectable Unix-domain client to `veyra-compositor` IPC v1 (`VEYRA_IPC_SOCKET`) pushing compositor-owned config (`set_output_policy`, `set_xkb_config`, `set_input_config`, `set_flow_config`, `set_blur`, `set_idle_config`, `set_keybindings`), listening for compositor `idle_suspend` requests (`systemctl suspend` adapter), and tracking per-output effective Prism strategies + fallback reasons. (`11/11` offline unit+D-Bus integration tests pass.)

## Offline Build, Lint, and Tests

```bash
cd veyra-services
cargo fmt --check
cargo clippy --offline --all-targets -- -D warnings
cargo test --offline
cargo build --offline --release
```

## CLI Quick Reference

```bash
veyra-services --validate
veyra-services --print-config
veyra-services --get appearance.color_scheme
veyra-services --set appearance.color_scheme '"light"'
veyra-services --system-snapshot
```
