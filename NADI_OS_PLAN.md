# Nadi OS — Complete Architecture & Implementation Plan

> **Document status:** Approved architectural blueprint & M0 kickoff (2026-12-04).
> **Evidence boundary:** Upstream **Veyra Desktop** (Phases 1–7, `132/132` automated workspace checks) represents **verified facts** inside the `Veyra` repository. All **Nadi OS** components (`nadi-sysd`, `Veyra-Greeter` zero-black-screen KMS handoff, NixOS system modules, Live ISO, and VM tests) remain **design targets** until built and validated with Nix/QEMU and physical DRM/KMS hardware.

---

## 1. Vision & Core Invariant

**Nadi OS** is a NixOS-based Linux desktop distribution (`ID=nadios`, `ID_LIKE=nixos`, `NAME="Nadi OS"`) engineered natively around **Veyra Desktop** (`veyra-compositor` + Prism/Flow, `veyra-shell`, `veyra-services`, `veyra-portal`, `veyra-session`, `veyra-settings`, `veyra-apps`, `veyra-assets`).

Core engineering invariant:
1. **Desktop interactions stay instant (~10–50 ms)** without triggering NixOS rebuilds or root password prompts.
2. **OS-level configuration stays immutable, declarative, and rollback-safe** via NixOS generations and structured `/etc/nadi/state.json`.
3. **Hand-authored user Nix (`/etc/nadi/custom.nix`) is never parsed or overwritten** by GUI tooling.
4. **Boot -> Greeter -> Desktop maintains visual continuity with zero black-screen frames.**

---

## 2. Dual-Layer State Architecture & Setting Execution Paths

```text
  Nexus (veyra-shell) / veyra-settings
                 │
   ┌─────────────┼────────────────────────────┐
   ▼             ▼                            ▼
Path A        Path B                       Path C
Desktop (~90%) Mutable OS Daemons          Immutable OS Core
(zero root)   (instant + persistent)       (pending queue + atomic)
   │             │                            │
veyra-services timedated / NM /            Polkit -> nadi-sysd
   │           BlueZ / powerprofilesctl      │  (org.nadios.System1)
~/.config/veyra/                           Validate temp copy -> state.json
config.toml                                  │
   │ (overlaid on /etc/veyra/defaults.toml)  nixos-rebuild switch / boot
IPC v1 / D-Bus                               │  (fails cleanly, rollback safe)
hot-reload                                 Defer if overridden in custom.nix
```

| Setting Path | Owner | Persistence | Rebuild Required? | Examples |
| --- | --- | --- | --- | --- |
| **Path A (User Desktop)** | `veyra-services` (`org.veyra.Services1`) | `~/.config/veyra/config.toml` + read-only `/etc/veyra/defaults.toml` | Never | Prism scale/mode, Flow widths, wallpapers, Monet palette, dark/light schedule, keybindings, user `fcitx5` toggle, idle/lock/DPMS, weather, default apps |
| **Path B (Mutable OS Runtime)** | Upstream systemd/desktop daemons | `/var/lib/*`, `/etc/NetworkManager`, `/etc/localtime` (`time.timeZone = null`) | Never | Timezone, Wi-Fi/VPN, Bluetooth pairing, audio routing, system power profile |
| **Path C (Immutable OS Core)** | `nadi-sysd` (`org.nadios.System1`) + NixOS | `/etc/nadi/state.json` (read via `builtins.fromJSON` at `lib.mkDefault`), user overrides in `/etc/nadi/custom.nix` | Batch pending queue (`Apply`) -> `switch` or `boot` | `/etc/locale.conf` system locale, GPU drivers (NVIDIA/AMD/Intel), XWayland (`xwayland-satellite`), Virt/Podman/CUPS, system-wide updates, generation rollback & GC |

### `custom.nix` Precedence Rule
- Settings derived from `/etc/nadi/state.json` use `lib.mkDefault`.
- User-defined `/etc/nadi/custom.nix` uses normal/higher Nix priority, automatically winning conflicts.
- `nadi-sysd` exposes active overrides so Nexus labels affected controls **"Managed by `custom.nix`"** instead of silently ignoring clicks.

---

## 3. Repository & Packaging Topology (License Boundary Preserved)

1. **`Veyra` (Upstream Desktop Repo — Verified Baseline)**
   - Exposes top-level [`flake.nix`](flake.nix) exporting all 9 modules (`veyra-compositor`, `veyra-services`, `veyra-session`, `veyra-portal`, `veyra-screencast-helper`, `veyra-assets`, `veyra-ui`, `veyra-settings`, `veyra-apps`, GPL-3.0-or-later `veyra-shell`) and `nixosModules.veyra`.
   - `veyra-shell` stays strictly out-of-process over `zwlr_layer_shell_v1` / `ext-session-lock-v1` / NDJSON IPC v1 / `org.veyra.Services1` (ADR-012).
2. **`NadiOS` (Distribution Repo — Design Target)**
   - Imports `veyra` via Nix Flake input (`inputs.veyra.url = "path:../Veyra"` during local development).
   - Owns NixOS system modules (`identity.nix`, `managed-state.nix`, `desktop-veyra.nix`, `greeter.nix`, `graphics.nix`, `audio-pipewire.nix`, `i18n-ime.nix`, `portals.nix`, `flatpak.nix`), non-GPL Rust `nadi-sysd` + `nadi-ctl`, Live ISO & installer, and `nixosTest` QEMU test suites.

---

## 4. `Veyra-Greeter` Zero-Black-Screen Transition Design (`Design Target`)

### Why Traditional Display Managers Flash Black
In conventional setups (`greetd` -> greeter compositor exits -> user session compositor starts), when the greeter compositor shuts down, the Linux kernel runs **`drm_fb_release`**, destroying the last active framebuffer and blanking CRTC scanout to black for 300–1500 ms before the user compositor completes EGL/GLES initialization and first-window mapping.

### Visual Choreography (No Cut, No Black Frame)
1. **Boot -> Greeter (`Plymouth` -> `Veyra-Greeter`)**: Silent kernel + minimal centered `veyra-logo` (`Plymouth`) cross-fades cleanly into `Veyra-Greeter`'s frosted backdrop without mode-set flicker (`boot.plymouth.enable` + seamless DRM fbdev handoff).
2. **Greeter Canvas**: `Veyra-Greeter` (Qt 6/QML on `Veyra.UI`) uses identical typography, pill card geometry, Monet palette, clock, and avatar/password box as `veyra-shell`'s `LockSurface.qml`. On multi-user systems, switching the selected user preloads that user's cached wallpaper and `scheme.json` Monet palette into view.
3. **Submit Password -> Desktop Reveal (~420 ms total)**:
   - Password card & clock gracefully dissolve (`opacity: 1 -> 0`, `scale: 1 -> 0.96`, `160 ms`) while backdrop remains locked at **`blur = 1.0`, `scale = 1.04`**.
   - Under zero black flash, **bar, dock, and active workspace unblur (`blur: 1.0 -> 0.0`), settle zoom (`1.04 -> 1.00`), and spring-glide into position (`~280 ms` cubic-bezier)** directly from the exact pixel frame the greeter displayed.

### Dual Technical Execution Paths

| Mode | Intended Use Case | Transition Mechanism | Latency / Reliability |
| --- | --- | --- | --- |
| **Path 1: `session-lock` (Default single-user workstation)** | Personal desktops / laptops (`1` primary user) | `greetd` starts the user's `veyra-compositor` + `veyra-session` directly with `--start-locked` (`ext-session-lock-v1` fail-closed active *before* desktop maps). `LockSurface.qml` authenticates via PAM inside the **exact same compositor process & DRM CRTC**. | **Mathematically `0 ms` black screen**; immune to NVIDIA/AMD/Intel multi-process modeset quirks. |
| **Path 2: `greetd-handoff` (Multi-user workstation)** | Shared machines / user switching | `veyra-compositor --greeter` renders `Veyra-Greeter`. After PAM succeeds, greeter dissolves widgets to bare frosted wallpaper (`blur=1.0, scale=1.04`), releases DRM master (`drmDropMaster` via `libseat`) **without closing `drm_fd` or destroying its scanout FB**, keeping CRTC scanout alive cleanly. User's `veyra-compositor --handoff-fd` starts on the same VT, **defers its first atomic KMS flip** until `veyra-shell` commits its matching frosted-blur entrance frame (bounded by a ~1.5 s timeout fallback), atomically swaps CRTC FB in one VBlank, and writes `HANDOFF_DONE` so greeter exits cleanly, then immediately plays the unblur/zoom/spring reveal. | Eliminates `drm_fb_release` black gap even across separate UID/processes; requires dedicated NVIDIA + AMD + Intel DRM hardware verification in M4. |

---

## 5. Six Veyra × NixOS Integration Deliverables

1. **Official OS Identity**: `/etc/os-release` strictly writes `ID=nadios`, `ID_LIKE=nixos`, `NAME="Nadi OS"`, triggering bare localized app names (`文件`, `Files`, `Viewer`, `Capture`) and unlocking OS settings in Nexus (already implemented on Veyra side).
2. **`/etc/veyra/defaults.toml` Baseline Merge**: Small `veyra-services` enhancement loading system defaults beneath user `~/.config/veyra/config.toml` so out-of-the-box Prism/Flow/wallpapers ship declaratively without clobbering user choices.
3. **Out-of-the-Box Portal, Audio, PipeWire & CJK Font Stack**: System-wide `xdg-desktop-portal-veyra` (`veyra-files --chooser`, `Screenshot`, `PickColor`, PipeWire `veyra-screencast-helper`), `PipeWire` + `WirePlumber`, `udisks2`/`gvfs`/`power-profiles-daemon`, `fcitx5` (`fcitx5-chinese-addons`/`rime`), Noto CJK, Emoji, CaskaydiaCove NF, Material Symbols.
4. **Nexus OS Management Pages**: Real `/etc/locale.conf` switcher, timezone sync (`timedated`), Generations viewer + 1-click Rollback + GC, Async System Flake Updater, Hardware Driver/XWayland toggles.
5. **Default Application Ecosystem**: Immutable NixOS core + Veyra desktop, paired with **Flatpak (Flathub)** as the default sandboxed GUI app layer + optional `custom.nix` system packages.
6. **Reproducible VM, ISO & Installer**: `nixosTest` headless QEMU verification + Live ISO + guided installation writing `/etc/nadi/` flake skeleton.

---

## 6. Milestone Roadmap (M0 – M5)

| Milestone | Scope | Exit Evidence Required |
| --- | --- | --- |
| **M0 — Nix Packaging Foundation** | Host Nix+Flakes enabled; `Veyra/flake.nix` builds all 9 modules + `veyra-screencast-helper` cleanly with GPL-3.0 split | `nix flake check` & `nix build` pass for all 9 packages on `x86_64-linux`; `0` developer-path leaks |
| **M1 — NadiOS Base & Minimal VM** | `NadiOS/` repository, `flake.nix`, base NixOS modules, `nadi-vm` configuration | `nixosConfigurations.nadi-vm` builds and boots cleanly under QEMU with exact Nadi OS `/etc/os-release` |
| **M2 — Full Veyra VM & `Veyra-Greeter`** | `veyra-services` `defaults.toml` layering + `Veyra-Greeter` Path 1/Path 2 compositor flags + automated QEMU GUI `nixosTest` | QEMU boots cleanly into `Veyra-Greeter` -> Veyra desktop (`fcitx5`, bare-title `Files`, native `--chooser`, Monet theme) with zero black frames |
| **M3 — `nadi-sysd` & Nexus System Pages** | Non-GPL Rust `nadi-sysd` (`org.nadios.System1`) + Polkit + `state.json`/`custom.nix` checker + `nadi-ctl` + Nexus OS pages | VM `nixosTest` mutates locale/XWayland -> builds generation -> verifies activation & 1-click rollback; invalid configs fail safely |
| **M4 — Real Hardware Matrix (Former M7.4)** | Native hardware deployment (RTX 5060 Ti 4K + AMD/Intel targets): `Veyra-Greeter` KMS handoff measurements, `veyra-files`/`viewer`/`capture`, PipeWire OBS/WebRTC, dual-monitor hotplug & spanning, `fcitx5`, suspend/power | Hardware matrix report recording driver versions, KMS handoff timings, measured tests, and explicit remaining gaps |
| **M5 — Live ISO & Installer** | Bootable `nadi-iso` + graphical/TUI installer writing `/etc/nadi/` flake skeleton | Fresh install on empty QEMU disk boots cleanly into installed Nadi OS desktop |
