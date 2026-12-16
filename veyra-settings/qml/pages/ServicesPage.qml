pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Veyra.UI

ColumnLayout {
    id: root

    property var services
    property bool zh: true

    readonly property var audioSnap: services?.systemSnapshot?.audio ?? ({})
    readonly property var netSnap: services?.systemSnapshot?.network ?? ({})
    readonly property var btSnap: services?.systemSnapshot?.bluetooth ?? ({})

    anchors.left: parent ? parent.left : undefined
    anchors.right: parent ? parent.right : undefined
    anchors.margins: Tokens.spaceExtraLarge
    spacing: Tokens.spaceLarge

    VeyraText {
        text: root.zh ? "系统服务与统一配置 ([services])" : "Services & Authoritative Config ([services])"
        font.pixelSize: Tokens.fontSizeExtraLarge
        font.weight: Font.Bold
    }

    SectionCard {
        title: root.zh ? "实时系统适配器" : "Live System Adapters"

        SettingRow {
            icon: "volume_up"
            title: root.zh ? "主输出音量 (PipeWire)" : "Master Volume (PipeWire)"
            description: root.audioSnap.available
                ? (root.audioSnap.muted ? (root.zh ? "已静音" : "Muted") : `${Math.round(Number(root.audioSnap.volume ?? 0) * 100)}%`)
                : String(root.audioSnap.detail ?? "PipeWire unavailable")
            badgeText: root.audioSnap.available ? (root.zh ? "就绪" : "Ready") : (root.zh ? "不可用" : "Unavailable")
            badgeTone: root.audioSnap.available ? "success" : "warning"

            RowLayout {
                spacing: Tokens.spaceSmall

                VeyraSlider {
                    enabled: Boolean(root.audioSnap.available)
                    from: 0.0
                    to: 1.0
                    stepSize: 0.05
                    decimals: 2
                    value: Number(root.audioSnap.volume ?? 0.5)
                    onMoved: v => root.services.setAudioVolume(v)
                }

                VeyraButton {
                    enabled: Boolean(root.audioSnap.available)
                    text: root.audioSnap.muted ? (root.zh ? "取消静音" : "Unmute") : (root.zh ? "静音" : "Mute")
                    variant: "outlined"
                    onClicked: root.services.setAudioMuted(!Boolean(root.audioSnap.muted))
                }
            }
        }

        SettingRow {
            icon: "wifi"
            title: "Wi-Fi (NetworkManager)"
            description: String(root.netSnap.detail ?? "")
            badgeText: String(root.netSnap.state ?? "unknown")
            badgeTone: root.netSnap.available ? "info" : "warning"

            VeyraSwitch {
                enabled: Boolean(root.netSnap.available)
                checked: Boolean(root.netSnap.wifi_enabled)
                onToggled: next => root.services.setWifiEnabled(next)
            }
        }

        SettingRow {
            icon: "bluetooth"
            title: root.zh ? "蓝牙控制器 (BlueZ)" : "Bluetooth Adapter (BlueZ)"
            description: String(root.btSnap.detail ?? "")
            badgeText: root.btSnap.available ? (root.btSnap.powered ? (root.zh ? "开启" : "On") : (root.zh ? "关闭" : "Off")) : (root.zh ? "不可用" : "Unavailable")
            badgeTone: root.btSnap.powered ? "success" : "neutral"

            VeyraSwitch {
                enabled: Boolean(root.btSnap.available)
                checked: Boolean(root.btSnap.powered)
                onToggled: next => root.services.setBluetoothEnabled(next)
            }
        }
    }

    SectionCard {
        title: root.zh ? "通知与服务行为 ([services])" : "Notifications & Service Behavior ([services])"

        SettingRow {
            icon: "notifications_off"
            title: root.zh ? "通知免打扰 (DND)" : "Do Not Disturb"
            description: "services.notifications_dnd"

            VeyraSwitch {
                checked: Boolean(root.services?.valueAt("services.notifications_dnd", false) ?? false)
                onToggled: next => root.services.setValue("services.notifications_dnd", next)
            }
        }

        SettingRow {
            icon: "timer"
            title: root.zh ? "通知默认停留时长" : "Notification Timeout"
            description: "services.notifications_timeout_ms"

            VeyraSlider {
                from: 1000
                to: 15000
                stepSize: 500
                unit: " ms"
                value: Number(root.services?.valueAt("services.notifications_timeout_ms", 5000) ?? 5000)
                onMoved: v => root.services.setValue("services.notifications_timeout_ms", Math.round(v))
            }
        }

        SettingRow {
            icon: "content_paste"
            title: root.zh ? "剪贴板历史开关" : "Clipboard History"
            description: "services.clipboard_history_enabled"

            VeyraSwitch {
                checked: Boolean(root.services?.valueAt("services.clipboard_history_enabled", true) ?? true)
                onToggled: next => root.services.setValue("services.clipboard_history_enabled", next)
            }
        }
    }

    SectionCard {
        title: root.zh ? "权威配置诊断" : "Authoritative Configuration Diagnostics"
        subtitle: String(root.services?.configPath ?? "~/.config/veyra/config.toml")

        RowLayout {
            spacing: Tokens.spaceMedium

            VeyraButton {
                icon: "refresh"
                text: root.zh ? "从磁盘重载" : "Reload from Disk"
                variant: "tonal"
                onClicked: root.services.reloadFromDisk()
            }

            VeyraButton {
                icon: "restore"
                text: root.zh ? "恢复默认配置" : "Reset Defaults"
                variant: "outlined"
                onClicked: root.services.resetDefaults()
            }
        }
    }
}
