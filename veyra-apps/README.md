# `veyra-apps`

Clean-room non-GPL Qt 6/QML first-party utilities for **Veyra Desktop** (Phase 6, closed 2026-12-04 in offline/offscreen/D-Bus/App-Launcher/partial-TTY3 scope), built directly on [`Veyra.UI`](../veyra-ui/README.md) and [`org.veyra.Services1`](../veyra-services/README.md) with zero `veyra-shell` GPL coupling or private compositor internals.

## Shared Common Layer (`common/`)

- [`common/veyra_app_bridge.hpp`](common/veyra_app_bridge.hpp) / [`common/veyra_app_bridge.cpp`](common/veyra_app_bridge.cpp) + [`common/app_init.hpp`](common/app_init.hpp) / [`common/app_init.cpp`](common/app_init.cpp):
  - Connects to `org.veyra.Services1.Config` with `NameOwnerChanged` hot-reconnect and `SetValue` `applied` state parsing.
  - Watches `${XDG_STATE_HOME}/veyra/scheme.json` via `QFileSystemWatcher` (40ms debounce + atomic-rename re-watch + HSL tonal fallback) for live global Monet color synchronization with Nexus / `Theme.palette`.
  - Reads `/etc/os-release` (`ID=nadios`, `ID_LIKE=nixos`, `NAME="Nadi OS"`): `appTitle(en, zh)` omits the `"Veyra "` brand prefix on Nadi OS (`Files` / `文件`) and retains it elsewhere (`Veyra Files` / `Veyra 文件`).
  - Launches async native File Chooser requests via `openFileChooser(requestId, options)` (`veyra-files --chooser --req <json>`).

## Applications Included

- **`veyra-files`** (`apps/files/`, `org.veyra.Files`, [`qml/Main.qml`](apps/files/qml/Main.qml), [`qml/Chooser.qml`](apps/files/qml/Chooser.qml)): Native file manager and native File Chooser (`--chooser` / `--req` / `--chooser-stdin`) matching Nexus 1:1 `font.pointSize` typography, unified click/double-click + extensible right-click `VeyraContextMenu`, 100% user-controlled persistent Pinned sidebar (`${XDG_CONFIG_HOME}/veyra/files-pins.json`) with `+` recommended home directories localized (`家目录`/`下载`/etc.), editable `~`/absolute address bar, physical disk model readout from `/sys/class/block/.../device/model`, `.desktop`-aware `Open Terminal Here` in context menu, sorting/filtering, hidden-file toggle, conflict-safe copy/cut/paste, Trash/rename/mkdir, MIME launch, and session D-Bus `org.freedesktop.FileManager1` (`ShowFolders`, `ShowItems`, `ShowItemProperties`). Also backs [`veyra-portal/helpers/veyra-file-chooser`](../veyra-portal/helpers/veyra-file-chooser) to replace GTK File Chooser across `veyra-portal`, `veyra-viewer`, and `veyra-capture`.
- **`veyra-viewer`** (`apps/viewer/`, `org.veyra.Viewer`, [`qml/Main.qml`](apps/viewer/qml/Main.qml)): Native Nexus M3 image viewer with live Monet theme, native File Chooser opening, folder sibling navigation, smooth zoom/pan/rotate/flip, pure-C++ JPEG EXIF extraction, clipboard copy, `org.freedesktop.FileManager1` reveal, and one-click **Set as Wallpaper** persistence via `org.veyra.Services1.Config` (`shell.wallpaper_path`).
- **`veyra-capture`** (`apps/capture/`, `org.veyra.Capture`, [`qml/MainWindow.qml`](apps/capture/qml/MainWindow.qml), [`qml/OverlayWindow.qml`](apps/capture/qml/OverlayWindow.qml), [`qml/PinWindow.qml`](apps/capture/qml/PinWindow.qml)): Clean-room MIT native Qt 6 / QML / `Veyra.UI` screenshot & annotation utility matching Veyra Settings architecture, featuring resident `veyra-capture --daemon` IPC readiness, zero-copy `zwlr_screencopy_manager_v1` + `memfd` shm instant screen freeze, Snipaste-style window hover snapping & pixel loupe (`C` copies HEX), full 12-tool Flameshot-parity annotation stack (pencil, line, arrow, rect, filled rect, circle, marker, text, auto-increment counter, mosaic pixelate, box blur, invert) with undo/redo, desktop pinning (`PinWindow`), atomic PNG/JPEG/WebP save, and global compositor shortcuts (`Shift+Super+S` / `Print`).

## Workspace XDG Staging

- [`scripts/veyra-apps-env.sh`](scripts/veyra-apps-env.sh) stages `PATH`, `XDG_DATA_DIRS`, `XDG_DATA_HOME`, and `VEYRA_UI_IMPORT_PATH` for `veyra-session/scripts/veyra-tty-isolated.sh`, `veyra-shell/run-tty-isolated.sh`, and `veyra-shell/run.sh` without modifying host `/usr` or `~/.local`. Discovery of all three `.desktop` entries (`org.veyra.{Files,Viewer,Capture}`) alongside system entries was verified via `/usr/bin/qs` (`DesktopEntries.applications.values`).

## Build & Verification

```bash
cmake -S veyra-apps -B veyra-apps/build -G Ninja
cmake --build veyra-apps/build -j$(nproc)
ctest --test-dir veyra-apps/build --output-on-failure
qmllint -I veyra-ui \
  veyra-apps/apps/files/qml/Main.qml \
  veyra-apps/apps/files/qml/Chooser.qml \
  veyra-apps/apps/viewer/qml/Main.qml \
  veyra-apps/apps/capture/qml/Main.qml
```

- **Verified (2026-12-04):** `ctest` passes **3/3** (`test_veyra_files`, `test_veyra_viewer`, `test_veyra_capture`), `qmllint` exits with `0` `Error:` lines across all QML entrypoints, and offscreen smoke runs (`QT_QPA_PLATFORM=offscreen`) for `veyra-files`, `veyra-files --chooser`, `veyra-viewer`, and `veyra-capture` show `0` binding loops / `0` QML errors.
- **Carried into Phase 7:** User live TTY3 visual/interactive confirmation of the latest `veyra-files` polish round & native `--chooser`, deep live TTY3 polish of `veyra-viewer` and `veyra-capture`, and packaging installation (`cmake --install`).
