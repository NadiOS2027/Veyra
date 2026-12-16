# Veyra Release Staging & Distribution Packaging (`veyra-session/packaging/`)

> Phase 7 Milestone 7.1 deliverable (2026-12-04). Keeps license isolation between
> out-of-process GPL-3.0-or-later `veyra-shell` and non-GPL Veyra modules (ADR-012, ADR-017).

## Staged Release Tree (`DESTDIR` Verification)

Stage all 9 modules into an isolated root without touching host `/usr` or `/etc`:

```bash
./veyra-session/packaging/stage-release.sh \
  --destdir /tmp/veyra-stage
```

The script builds all Rust binaries (`--release --offline`) and CMake/Ninja packages (`Release`), runs `veyra-portal` + `veyra-settings` + `veyra-apps` automated tests, installs into `${DESTDIR}`, verifies required binaries, QML modules (`Veyra/UI`, `Caelestia`), `.desktop` entries (`org.veyra.{Files,Viewer,Capture,Settings}`, `veyra`), CC0-1.0 icons/wallpapers, D-Bus/portal configs, systemd user units, GPL-3.0 `LICENSE` + `NOTICE`, and asserts zero developer workspace path leaks across staged text artifacts.

## Distribution Recipes

- **Arch Linux (`arch/PKGBUILD`)**: Split package (`veyra-core`, GPL-3.0-or-later `veyra-shell`, `veyra-apps`, `veyra-assets`). Syntax-checked with `bash -n`; full `makepkg` package generation requires an explicit host packaging run.
- **Nadi OS / NixOS (`nixos/flake.nix`, `nixos/nadi-os-module.nix`)**: Flake and NixOS module recipe declaring official `/etc/os-release` identity (`ID=nadios`, `ID_LIKE=nixos`, `NAME="Nadi OS"`), `programs.veyra.enable`, default `xdg.portal` routing (`veyra`), and Wayland-native `fcitx5` session variables. **Status on Arch Linux host:** Unbuilt recipe (`nix` is not installed on the local Arch host; Rust/shell derivations are not yet instantiated in `flake.nix`).
