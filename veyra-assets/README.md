# `veyra-assets`

Static visual brand marks, first-party application icons (`org.veyra.*`), and default 4K Material-3 Prism wallpapers for **Veyra Desktop** (Phase 6 Milestone 6.1).

## Layout & Provenance

- `icons/hicolor/scalable/apps/`: scalable SVG application and logo marks (`veyra-logo.svg`, `org.veyra.Files.svg`, `org.veyra.Viewer.svg`, `org.veyra.Capture.svg`, `org.veyra.Settings.svg`).
- `wallpapers/`: clean-room 4K (`3840x2160`) dark & light Prism wallpapers in SVG + pre-rendered PNG forms.
- [`MANIFEST.md`](MANIFEST.md): complete origin, dimensions, and CC0-1.0 license record.

## Packaging Configuration (Not Installed System-Wide by Default)

```bash
cmake -S veyra-assets -B veyra-assets/build
```
