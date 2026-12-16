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
        text: root.zh ? "桌面外壳 ([shell])" : "Desktop Shell ([shell])"
        font.pixelSize: Tokens.fontSizeExtraLarge
        font.weight: Font.Bold
    }

    SectionCard {
        title: root.zh ? "语言、边栏与壁纸" : "Language, Bar & Wallpaper"
        subtitle: root.zh
            ? "由 veyra-shell 消费的唯一权威配置，不再读写旧 ~/.config/caelestia。"
            : "Consumed directly by veyra-shell without any competing caelestia store."

        SettingRow {
            icon: "language"
            title: root.zh ? "界面语言" : "UI Language"
            description: "shell.language"

            VeyraSelect {
                model: [
                    { value: "zh_CN", label: "简体中文 (zh_CN)" },
                    { value: "en_US", label: "English (en_US)" }
                ]
                currentValue: String(root.services?.valueAt("shell.language", "zh_CN") ?? "zh_CN")
                onSelected: value => root.services.setValue("shell.language", String(value))
            }
        }

        SettingRow {
            icon: "dock_to_left"
            title: root.zh ? "主状态栏位置" : "Bar Position"
            description: "shell.bar_position"

            VeyraSelect {
                model: [
                    { value: "left", label: root.zh ? "左侧" : "Left" },
                    { value: "top", label: root.zh ? "顶部" : "Top" },
                    { value: "right", label: root.zh ? "右侧" : "Right" },
                    { value: "bottom", label: root.zh ? "底部" : "Bottom" }
                ]
                currentValue: String(root.services?.valueAt("shell.bar_position", "left") ?? "left")
                onSelected: value => root.services.setValue("shell.bar_position", String(value))
            }
        }

        SettingRow {
            icon: "push_pin"
            title: root.zh ? "常驻显示状态栏" : "Persistent Bar"
            description: "shell.bar_persistent"

            VeyraSwitch {
                checked: Boolean(root.services?.valueAt("shell.bar_persistent", true) ?? true)
                onToggled: next => root.services.setValue("shell.bar_persistent", next)
            }
        }

        SettingRow {
            icon: "dock_to_bottom"
            title: root.zh ? "启用 Dock" : "Enable Dock"
            description: "shell.dock_enabled"

            VeyraSwitch {
                checked: Boolean(root.services?.valueAt("shell.dock_enabled", true) ?? true)
                onToggled: next => root.services.setValue("shell.dock_enabled", next)
            }
        }

        SettingRow {
            icon: "visibility_off"
            title: root.zh ? "Dock 自动隐藏" : "Dock Auto-Hide"
            description: "shell.dock_auto_hide"

            VeyraSwitch {
                checked: Boolean(root.services?.valueAt("shell.dock_auto_hide", false) ?? false)
                onToggled: next => root.services.setValue("shell.dock_auto_hide", next)
            }
        }

        SettingRow {
            icon: "wallpaper"
            title: root.zh ? "当前壁纸路径" : "Wallpaper Path"
            description: "shell.wallpaper_path"

            VeyraTextField {
                monospace: true
                placeholderText: root.zh ? "使用内置默认壁纸" : "Built-in fallback wallpaper"
                text: String(root.services?.valueAt("shell.wallpaper_path", "") ?? "")
                onCommitted: val => root.services.setValue("shell.wallpaper_path", val)
            }
        }

        SettingRow {
            icon: "schedule"
            title: root.zh ? "24 小时制时钟" : "24-Hour Clock"
            description: "shell.use_24h_clock"

            VeyraSwitch {
                checked: Boolean(root.services?.valueAt("shell.use_24h_clock", true) ?? true)
                onToggled: next => root.services.setValue("shell.use_24h_clock", next)
            }
        }

        SettingRow {
            icon: "thermostat"
            title: root.zh ? "温度单位" : "Temperature Unit"
            description: "shell.weather_unit"

            VeyraSelect {
                model: [
                    { value: "celsius", label: "°C" },
                    { value: "fahrenheit", label: "°F" }
                ]
                currentValue: String(root.services?.valueAt("shell.weather_unit", "celsius") ?? "celsius")
                onSelected: value => root.services.setValue("shell.weather_unit", String(value))
            }
        }
    }
}
