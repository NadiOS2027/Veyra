# veyra-ui (`Veyra.UI`)

Reusable Qt 6 / QML design system and visual primitives for the Veyra desktop environment.

## Module Structure (`Veyra/UI/`)

- `qmldir`: Registers `module Veyra.UI` and singletons `Tokens` and `Theme`.
- [Tokens.qml](Veyra/UI/Tokens.qml): Corner radii, spacing, typography (`Noto Sans`, `CaskaydiaCove NF`, `Material Symbols Rounded`) including Nexus 1:1 `font.pointSize` tokens (`pointTitleMedium`, `pointBodyMedium`, `pointLabelSmall`, `pointIconSmall`, `pointIconMedium`, `pointIconLarge`), frame geometry (`barWidth = 56`, `borderThickness = 10`, `borderRounding = 24`), Material 3 Expressive durations, and bezier curves.
- [Theme.qml](Veyra/UI/Theme.qml): Material 3 dark/light color theme (`ink`, `surface`, `primary`, plus full 25+ role M3/Monet `palette` map synced from `scheme.json`) with `darkMode` toggle and `withAlpha` helper.
- [VeyraAnim.qml](Veyra/UI/VeyraAnim.qml) / [VeyraColorAnim.qml](Veyra/UI/VeyraColorAnim.qml): Expressive spline animation presets.
- [VeyraIcon.qml](Veyra/UI/VeyraIcon.qml) / [VeyraText.qml](Veyra/UI/VeyraText.qml): Variable-axis icon font (with loop-free `opticalSize`/`iconWeight` properties) and animated text primitives.
- [StateLayer.qml](Veyra/UI/StateLayer.qml) / [StyledRect.qml](Veyra/UI/StyledRect.qml): `QtQuick.Shapes` (`Shape.CurveRenderer`) anti-aliased rounded-rectangle Material hover/press ripple interaction layer (with separated left-click and `contextMenuRequested` right-click handling) and themed surface rectangle.
- [FrameShell.qml](Veyra/UI/FrameShell.qml): Pure-QML `Canvas` frame with a rounded interior cutout and subtle inner hairline border.
- Interactive form & desktop controls (Phases 5–6): [SectionCard.qml](Veyra/UI/SectionCard.qml), [SettingRow.qml](Veyra/UI/SettingRow.qml), [VeyraSwitch.qml](Veyra/UI/VeyraSwitch.qml), [VeyraSlider.qml](Veyra/UI/VeyraSlider.qml), [VeyraSelect.qml](Veyra/UI/VeyraSelect.qml), [VeyraButton.qml](Veyra/UI/VeyraButton.qml), [VeyraIconButton.qml](Veyra/UI/VeyraIconButton.qml), [ConnectedCard.qml](Veyra/UI/ConnectedCard.qml), [VeyraContextMenu.qml](Veyra/UI/VeyraContextMenu.qml), [VeyraTextField.qml](Veyra/UI/VeyraTextField.qml), and [VeyraBadge.qml](Veyra/UI/VeyraBadge.qml), all with keyboard navigation and `Accessible.*` annotations.

## Status

- **Implemented**: Clean native QML 6 module (`Veyra.UI`), syntax-validated via `qmllint` (0 `Error:` lines) and consumed by `veyra-settings` and `veyra-apps` (`veyra-files`, `veyra-viewer`, `veyra-capture`).
