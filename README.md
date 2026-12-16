# Veyra Desktop Environment (`Veyra`)

Modern, modular Wayland desktop environment powered by Rust/Smithay (`veyra-compositor`), Qt 6 / QML (`veyra-shell` & `Veyra.UI`), unified configuration authority (`veyra-services`), native XDG portals, and integrated first-party applications. Built as the upstream desktop for [**Nadi OS**](https://github.com/NadiOS2027/NadiOS).

[中文简介](#中文简介) | [Architecture](#architecture) | [Nix Flake Usage](#nix-flake-usage) | [Licensing](#licensing)

---

## Highlights

- **Prism HiDPI Rendering (`veyra-compositor`)**: Per-output automatic rendering path selection—integer scales (`2.0x`) render natively with zero offscreen supersampling (`5K@2.0x`), while fractional scales (`1.5x`) can use integer supersampling (`R=3`) with selective 2:1 resolve and partial damage tracking.
- **Flow Scrollable Tiling + Floating**: Horizontal scrollable column layout with stacked columns, configurable fractional column widths (`1–100%`), smooth camera centering, floating mode, and per-output workspace management.
- **Out-of-Process Shell (`veyra-shell`)**: Material 3 Expressive dock/bar/launcher/control drawers, Monet dynamic theming (`scheme.json`), interactive Nexus settings center, notifications, clipboard drawer, and `ext-session-lock-v1` PAM lockscreen running isolated over Wayland, NDJSON IPC, and D-Bus.
- **Single Authoritative Configuration (`veyra-services`)**: Unified `~/.config/veyra/config.toml` (`org.veyra.Services1`) shared across compositor, shell, portals, and standalone `veyra-settings`.
- **Native Ecosystem Apps & Services**:
  - `veyra-apps` (`Files`, `Viewer`, `Capture`, `Music`, `Nadi Play`, `Greeter`, `Portal Dialog`) + Flutter `veyra-video`
  - `veyra-portal` (`xdg-desktop-portal-veyra` supporting Screenshot, PickColor, ScreenCast via PipeWire + `wlr-screencopy`, FileChooser, Settings, GlobalShortcuts)
  - `veyra-link` (LAN mTLS cross-device clipboard, file transfer, and pairing daemon)

---

## Repository Layout

| Directory | Component | License | Description |
|---|---|---|---|
| `veyra-compositor/` | Wayland Compositor | `MIT` | Rust + Smithay Wayland compositor (DRM/KMS + Winit nested, Prism, Flow, IME `text-input-v3`) |
| `veyra-services/` | Services Daemon | `MIT` | Unified `config.toml` authority, D-Bus `org.veyra.Services1`, compositor IPC bridge |
| `veyra-session/` | Session Supervisor | `MIT` | Session startup/readiness, `fcitx5` supervision, crash-isolated supervision, staging scripts |
| `veyra-portal/` | XDG Portal Backend | `MIT` | `xdg-desktop-portal-veyra` + PipeWire `veyra-screencast-helper` + QML consent/file chooser |
| `veyra-link/` | Cross-Device Link | `MIT` | `nadi-link-core` & `nadi-linkd` daemon (`org.nadios.Link1`, protocol v2) |
| `veyra-ui/` | QML Design System | `MIT` | Clean-room `Veyra.UI` Qt 6 / QML Material 3 tokens, theme & controls |
| `veyra-settings/` | Settings App | `MIT` | Clean-room standalone Qt 6 / QML settings frontend |
| `veyra-apps/` | First-Party Apps | `MIT` / `Apache-2.0` | `Files`, `Viewer`, `Capture`, `Music` (`MIT`), `Video` (`Apache-2.0`), `Nadi Play`, `Greeter` |
| `veyra-shell/` | Desktop Shell | `GPL-3.0-only` | Out-of-process Material 3 desktop shell derived from `caelestia-shell` |
| `veyra-assets/` | Brand & Icons | `CC0-1.0` | Clean-room SVG marks, wallpapers, and supplemental Papirus icons |

---

## Nix Flake Usage

This repository exports composable packages (`veyra-compositor`, `veyra-shell`, `veyra-services`, `veyra-portal`, `veyra-session`, `veyra-link`, `veyra-ui`, `veyra-settings`, `veyra-apps`, `veyra-video`, `veyra-assets`, `veyra-papirus-icon-theme`, `default`) and `nixosModules.veyra`.

### Consume in a NixOS Flake

```nix
{
  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    veyra = {
      url = "github:NadiOS2027/Veyra";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs = { nixpkgs, veyra, ... }: {
    nixosConfigurations.my-host = nixpkgs.lib.nixosSystem {
      system = "x86_64-linux";
      modules = [
        veyra.nixosModules.veyra
        { programs.veyra.enable = true; }
      ];
    };
  };
}
```

### Build & Test Individually

```bash
# Build all Veyra packages
nix build .#default

# Build or test specific Rust / C++ modules
nix build .#veyra-compositor
cargo test --manifest-path veyra-compositor/Cargo.toml --offline --lib
```

For full Nadi OS distribution images, Live ISOs, `nadi-sysd`, and installer workflows, see [**NadiOS2027/NadiOS**](https://github.com/NadiOS2027/NadiOS).

---

## Related Repositories (`NadiOS2027`)

- [**NadiOS**](https://github.com/NadiOS2027/NadiOS) — NixOS-based distribution built natively around Veyra Desktop
- [**nadi_flatpak**](https://github.com/NadiOS2027/nadi_flatpak) — Nadi OS dedicated Flatpak repository (`https://flatpak.nadios.org/nadi.flatpakrepo`)
- [**NadiLink-Android**](https://github.com/NadiOS2027/NadiLink-Android) — Android companion app for Link to Nadi OS (`org.nadios.link`)

---

## Licensing

See [`LICENSE`](LICENSE) and [`NOTICE`](NOTICE) for full multi-license boundaries. In particular, `veyra-shell/` is strictly `GPL-3.0-only` and runs exclusively out-of-process with no static or dynamic linking against MIT/Apache-2.0 components.

---

## 中文简介

**Veyra** 是一套基于 **Rust + Smithay** 与 **Qt 6 / QML** 构建的现代 Wayland 桌面环境，也是 [**Nadi OS**](https://github.com/NadiOS2027/NadiOS) 的上游核心桌面项目：

- **Prism 混合 DPI 渲染引擎**：整数缩放（如 5K@2x）零离屏直出，分数缩放（如 4K@1.5x）自动采用整数超采样与局部脏区合成；
- **Flow 横向滚动平铺布局**：支持列宽百分比无级调节、多工作区、浮动窗口与多显示器动态切换；
- **进程隔离外壳 (`veyra-shell`)**：基于 `caelestia-shell` 深度改造（`GPL-3.0-only`），通过标准 Wayland 协议、NDJSON IPC 与 D-Bus 与 MIT 核心组件严格隔离通信；
- **统一配置单一权威 (`veyra-services`)**：围绕 `~/.config/veyra/config.toml` 实现低延迟热重载与生效状态回传；
- **原生应用与互联**：内置 Files、Viewer、Capture、Music、Video、Nadi Play（聚合 Flatpak 与如意玲珑），以及跨设备互联 `veyra-link`。
