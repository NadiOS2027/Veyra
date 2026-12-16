# Contributing to Veyra

Thank you for helping improve **Veyra Desktop Environment**!

## License Boundary Rules (Important)

Veyra maintains strict license separation between clean-room permissive modules and copyleft components (see [`NOTICE`](NOTICE) and [`DECISIONS.md`](DECISIONS.md)):

1. **Do not link or copy code from `veyra-shell/` (`GPL-3.0-only`) into clean-room `MIT` or `Apache-2.0` components** (`veyra-compositor`, `veyra-services`, `veyra-session`, `veyra-portal`, `veyra-link`, `veyra-ui`, `veyra-settings`, `veyra-apps`).
2. Keep all integration across the boundary strictly out-of-process via Wayland protocols, Unix-domain IPC (`VEYRA_IPC_SOCKET`), or D-Bus (`org.veyra.Services1`).
3. Preserve all upstream copyright and modification notices in `veyra-shell/`, `veyra-apps/apps/music/`, `veyra-apps/apps/video/`, and `veyra-assets/`.

## Development & Checks

- Check code formatting and lints before opening a pull request:
  - Rust crates: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`
  - QML/Qt modules: verify `qmllint` cleanliness and `ctest` where applicable
  - Nix packaging: verify `nix build .#<package>` evaluates and builds cleanly
- Never commit hardcoded personal home paths (`/home/<username>/...`), secrets, keys, or compiled binaries (`target/`, `build/`).
- Follow [`AGENTS.md`](AGENTS.md) when updating architectural docs (`PLAN.md`, `ARCHITECTURE.md`, `DECISIONS.md`): clearly distinguish verified test output from design targets.
