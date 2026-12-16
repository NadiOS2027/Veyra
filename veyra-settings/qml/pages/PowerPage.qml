pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Veyra.UI

ColumnLayout {
    id: root

    property var services
    property bool zh: true

    readonly property var powerSnap: services?.systemSnapshot?.power ?? ({})

    anchors.left: parent ? parent.left : undefined
    anchors.right: parent ? parent.right : undefined
    anchors.margins: Tokens.spaceExtraLarge
    spacing: Tokens.spaceLarge

    VeyraText {
        text: root.zh ? "电源与锁屏 ([power])" : "Power & Session Lock ([power])"
        font.pixelSize: Tokens.fontSizeExtraLarge
        font.weight: Font.Bold
    }

    SectionCard {
        title: root.zh ? "硬件电源状态" : "Hardware Power Status"

        SettingRow {
            icon: "battery_full"
            title: root.zh ? "供电与电池" : "Supply & Battery"
            description: root.powerSnap.battery_percent !== undefined
                ? `${root.powerSnap.status ?? "Unknown"} (${root.powerSnap.battery_percent}%)`
                : (root.powerSnap.ac_online ? (root.zh ? "交流电源供电 (台式机/已插电)" : "AC Power Connected") : (root.zh ? "未检测到电池传感器" : "No battery reported"))
            badgeText: root.powerSnap.on_battery ? (root.zh ? "电池供电" : "On Battery") : "AC"
            badgeTone: root.powerSnap.on_battery ? "warning" : "success"
        }
    }

    SectionCard {
        title: root.zh ? "空闲与电源策略" : "Idle & Power Policies"

        SettingRow {
            icon: "lock_clock"
            title: root.zh ? "空闲自动锁屏时间" : "Idle Lock Timeout"
            description: "power.idle_lock_seconds (0 = disabled)"

            VeyraSlider {
                from: 0
                to: 1800
                stepSize: 30
                unit: " s"
                value: Number(root.services?.valueAt("power.idle_lock_seconds", 300) ?? 300)
                onMoved: v => root.services.setValue("power.idle_lock_seconds", Math.round(v))
            }
        }

        SettingRow {
            icon: "monitor_heart"
            title: root.zh ? "空闲熄屏 (DPMS) 时间" : "Idle Display Off (DPMS)"
            description: "power.idle_dpms_seconds (0 = disabled)"

            VeyraSlider {
                from: 0
                to: 3600
                stepSize: 60
                unit: " s"
                value: Number(root.services?.valueAt("power.idle_dpms_seconds", 600) ?? 600)
                onMoved: v => root.services.setValue("power.idle_dpms_seconds", Math.round(v))
            }
        }

        SettingRow {
            icon: "bedtime"
            title: root.zh ? "休眠前强制锁屏" : "Lock Before Sleep"
            description: "power.lock_before_sleep"

            VeyraSwitch {
                checked: Boolean(root.services?.valueAt("power.lock_before_sleep", true) ?? true)
                onToggled: next => root.services.setValue("power.lock_before_sleep", next)
            }
        }

        SettingRow {
            icon: "bolt"
            title: root.zh ? "性能模式" : "Power Profile"
            description: "power.power_profile"

            VeyraSelect {
                model: [
                    { value: "power-saver", label: root.zh ? "节能" : "Power Saver" },
                    { value: "balanced", label: root.zh ? "平衡" : "Balanced" },
                    { value: "performance", label: root.zh ? "性能" : "Performance" }
                ]
                currentValue: String(root.services?.valueAt("power.power_profile", "balanced") ?? "balanced")
                onSelected: value => root.services.setValue("power.power_profile", String(value))
            }
        }
    }
}
