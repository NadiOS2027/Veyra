pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Veyra.UI

ColumnLayout {
    id: root

    property var services
    property bool zh: true

    readonly property var imeSnap: services?.systemSnapshot?.ime ?? ({})

    anchors.left: parent ? parent.left : undefined
    anchors.right: parent ? parent.right : undefined
    anchors.margins: Tokens.spaceExtraLarge
    spacing: Tokens.spaceLarge

    VeyraText {
        text: root.zh ? "输入与 fcitx5 中文输入法" : "Input & fcitx5 IME"
        font.pixelSize: Tokens.fontSizeExtraLarge
        font.weight: Font.Bold
    }

    SectionCard {
        title: root.zh ? "内置中文输入法 ([input] / fcitx5)" : "Built-in IME ([input] / fcitx5)"
        subtitle: root.zh
            ? "通过合成器原生 text-input-v3 + input-method-v2 为 Qt 6 / GTK4 / Wayland Chromium 提供中文输入。"
            : "Native Wayland text-input-v3 + input-method-v2 IME supervised with fcitx5."

        SettingRow {
            icon: "translate"
            title: root.zh ? "启用内置中文输入法" : "Enable Wayland IME"
            description: "input.ime_enabled"
            badgeText: root.imeSnap.installed
                ? (root.imeSnap.running ? (root.zh ? "fcitx5 运行中" : "fcitx5 running") : (root.zh ? "fcitx5 已安装" : "fcitx5 installed"))
                : (root.zh ? "未检测到 fcitx5" : "fcitx5 not found")
            badgeTone: root.imeSnap.running ? "success" : (root.imeSnap.installed ? "info" : "warning")

            VeyraSwitch {
                checked: Boolean(root.services?.valueAt("input.ime_enabled", true) ?? true)
                onToggled: next => root.services.setValue("input.ime_enabled", next)
            }
        }

        SettingRow {
            icon: "keyboard_alt"
            title: root.zh ? "IME 引擎" : "IME Engine"
            description: "input.ime_engine"

            VeyraSelect {
                model: [
                    { value: "fcitx5", label: "fcitx5" },
                    { value: "none", label: root.zh ? "禁用" : "None" }
                ]
                currentValue: String(root.services?.valueAt("input.ime_engine", "fcitx5") ?? "fcitx5")
                onSelected: value => root.services.setValue("input.ime_engine", String(value))
            }
        }
    }

    SectionCard {
        title: root.zh ? "键盘 XKB 与指针 ([input])" : "Keyboard XKB & Pointer ([input])"

        SettingRow {
            icon: "dialpad"
            title: root.zh ? "默认开启数字键盘" : "Enable Num Lock by default"
            description: "input.num_lock"

            VeyraSwitch {
                checked: Boolean(root.services?.valueAt("input.num_lock", false) ?? false)
                onToggled: next => root.services.setValue("input.num_lock", next)
            }
        }

        SettingRow {
            icon: "keyboard"
            title: root.zh ? "XKB 键盘布局" : "XKB Layout"
            description: "input.xkb_layout (e.g. us, us,cn)"

            VeyraTextField {
                monospace: true
                text: String(root.services?.valueAt("input.xkb_layout", "us") ?? "us")
                onCommitted: val => root.services.setValue("input.xkb_layout", val)
            }
        }

        SettingRow {
            icon: "tune"
            title: root.zh ? "XKB 切换选项" : "XKB Options"
            description: "input.xkb_options"

            VeyraTextField {
                monospace: true
                placeholderText: "grp:alt_shift_toggle"
                text: String(root.services?.valueAt("input.xkb_options", "") ?? "")
                onCommitted: val => root.services.setValue("input.xkb_options", val)
            }
        }

        SettingRow {
            icon: "timer"
            title: root.zh ? "重复触发延迟" : "Repeat Delay"
            description: "input.repeat_delay_ms"

            VeyraSlider {
                from: 100
                to: 1000
                stepSize: 25
                unit: " ms"
                value: Number(root.services?.valueAt("input.repeat_delay_ms", 250) ?? 250)
                onMoved: v => root.services.setValue("input.repeat_delay_ms", Math.round(v))
            }
        }

        SettingRow {
            icon: "speed"
            title: root.zh ? "重复速率" : "Repeat Rate"
            description: "input.repeat_rate_hz"

            VeyraSlider {
                from: 5
                to: 80
                stepSize: 1
                unit: " Hz"
                value: Number(root.services?.valueAt("input.repeat_rate_hz", 25) ?? 25)
                onMoved: v => root.services.setValue("input.repeat_rate_hz", Math.round(v))
            }
        }

        SettingRow {
            icon: "swap_vert"
            title: root.zh ? "自然滚动" : "Natural Scroll"
            description: "input.natural_scroll"

            VeyraSwitch {
                checked: Boolean(root.services?.valueAt("input.natural_scroll", false) ?? false)
                onToggled: next => root.services.setValue("input.natural_scroll", next)
            }
        }

        SettingRow {
            icon: "mouse"
            title: root.zh ? "指针加速度" : "Pointer Acceleration"
            description: "input.pointer_accel"

            VeyraSlider {
                from: -1.0
                to: 1.0
                stepSize: 0.05
                decimals: 2
                value: Number(root.services?.valueAt("input.pointer_accel", 0.0) ?? 0.0)
                onMoved: v => root.services.setValue("input.pointer_accel", v)
            }
        }
    }
}
