pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Veyra.UI

ColumnLayout {
    id: root

    property var services
    property bool zh: true

    anchors.left: parent ? parent.left : undefined
    anchors.right: parent ? parent.right : undefined
    anchors.margins: Tokens.spaceExtraLarge
    spacing: Tokens.spaceLarge

    VeyraText {
        text: root.zh ? "外观与材质 ([appearance])" : "Appearance ([appearance])"
        font.pixelSize: Tokens.fontSizeExtraLarge
        font.weight: Font.Bold
    }

    SectionCard {
        title: root.zh ? "主题与配色" : "Theme & Palette"

        SettingRow {
            icon: "dark_mode"
            title: root.zh ? "色彩模式" : "Color Scheme"
            description: "appearance.color_scheme (shared with veyra-shell & portal)"

            VeyraSelect {
                model: [
                    { value: "dark", label: root.zh ? "深色 (Dark)" : "Dark" },
                    { value: "light", label: root.zh ? "浅色 (Light)" : "Light" }
                ]
                currentValue: String(root.services?.valueAt("appearance.color_scheme", "dark") ?? "dark")
                onSelected: value => root.services.setValue("appearance.color_scheme", String(value))
            }
        }

        SettingRow {
            icon: "gradient"
            title: root.zh ? "Material 3 变体" : "Material 3 Variant"
            description: "appearance.m3_variant"

            VeyraSelect {
                model: [
                    { value: "tonalspot", label: "Tonal Spot" },
                    { value: "vibrant", label: "Vibrant" },
                    { value: "expressive", label: "Expressive" },
                    { value: "neutral", label: "Neutral" }
                ]
                currentValue: String(root.services?.valueAt("appearance.m3_variant", "tonalspot") ?? "tonalspot")
                onSelected: value => root.services.setValue("appearance.m3_variant", String(value))
            }
        }

        SettingRow {
            icon: "colorize"
            title: root.zh ? "强调色 (Hex)" : "Accent Color (Hex)"
            description: "appearance.accent_color"

            VeyraTextField {
                monospace: true
                placeholderText: "#F48FB1"
                text: String(root.services?.valueAt("appearance.accent_color", "#F48FB1") ?? "#F48FB1")
                onCommitted: val => root.services.setValue("appearance.accent_color", val)
            }
        }

        SettingRow {
            icon: "font_download"
            title: root.zh ? "界面字体" : "UI Font Family"
            description: "appearance.font_family"

            VeyraTextField {
                text: String(root.services?.valueAt("appearance.font_family", "Inter") ?? "Inter")
                onCommitted: val => root.services.setValue("appearance.font_family", val)
            }
        }
    }

    SectionCard {
        title: root.zh ? "窗口圆角与磨砂模糊" : "Corner Radius & Blur"

        SettingRow {
            icon: "rounded_corner"
            title: root.zh ? "窗口圆角半径" : "Window Corner Radius"
            description: "appearance.corner_radius"

            VeyraSlider {
                from: 0
                to: 32
                stepSize: 1
                unit: " px"
                value: Number(root.services?.valueAt("appearance.corner_radius", 12.0) ?? 12.0)
                onMoved: v => root.services.setValue("appearance.corner_radius", v)
            }
        }

        SettingRow {
            icon: "blur_on"
            title: root.zh ? "启用背景磨砂模糊" : "Enable Backdrop Blur"
            description: "appearance.blur_enabled"

            VeyraSwitch {
                checked: Boolean(root.services?.valueAt("appearance.blur_enabled", true) ?? true)
                onToggled: next => root.services.setValue("appearance.blur_enabled", next)
            }
        }

        SettingRow {
            icon: "opacity"
            title: root.zh ? "模糊 Alpha 忽略阈值" : "Blur Ignore-Alpha Threshold"
            description: "appearance.blur_ignore_alpha"

            VeyraSlider {
                from: 0.05
                to: 0.90
                stepSize: 0.05
                decimals: 2
                value: Number(root.services?.valueAt("appearance.blur_ignore_alpha", 0.45) ?? 0.45)
                onMoved: v => root.services.setValue("appearance.blur_ignore_alpha", v)
            }
        }
    }
}
