# `veyra-settings`

Standalone clean-room (non-GPL) Qt 6 / QML graphical settings center for **Veyra Desktop** (ADR-013, ADR-014).

## Architecture

- Built on `Veyra.UI` ([veyra-ui](../veyra-ui)).
- **Single GUI Settings Entry**: Maps 1:1 to `~/.config/veyra/config.toml` via D-Bus (`org.veyra.Services1`) — never maintains a private or competing persistence store.
- Live-updates on external TOML edits via `ConfigChanged` / `EffectiveStateChanged` D-Bus signals and shows compositor-effective Prism strategies and fallback reasons.

## Build & Verification

```bash
cmake -S veyra-settings -B veyra-settings/build -G Ninja
cmake --build veyra-settings/build
ctest --test-dir veyra-settings/build --output-on-failure
```

## CLI Usage

```bash
veyra-settings --page display      # display | input | appearance | desktop | shell | power | services
```
