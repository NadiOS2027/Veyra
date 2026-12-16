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
        text: root.zh ? "Flow 滚动桌面布局 ([desktop])" : "Flow Desktop Layout ([desktop])"
        font.pixelSize: Tokens.fontSizeExtraLarge
        font.weight: Font.Bold
    }

    SectionCard {
        title: root.zh ? "间距与列宽规则" : "Gaps & Column Sizing"

        SettingRow {
            icon: "padding"
            title: root.zh ? "屏幕外边距" : "Outer Gap"
            description: "desktop.outer_gap"

            VeyraSlider {
                from: 0
                to: 48
                stepSize: 2
                unit: " px"
                value: Number(root.services?.valueAt("desktop.outer_gap", 12) ?? 12)
                onMoved: v => root.services.setValue("desktop.outer_gap", Math.round(v))
            }
        }

        SettingRow {
            icon: "view_column"
            title: root.zh ? "列间距" : "Column Gap"
            description: "desktop.column_gap"

            VeyraSlider {
                from: 0
                to: 48
                stepSize: 2
                unit: " px"
                value: Number(root.services?.valueAt("desktop.column_gap", 12) ?? 12)
                onMoved: v => root.services.setValue("desktop.column_gap", Math.round(v))
            }
        }

        SettingRow {
            icon: "view_agenda"
            title: root.zh ? "同行堆叠间距" : "Row Gap"
            description: "desktop.row_gap"

            VeyraSlider {
                from: 0
                to: 48
                stepSize: 2
                unit: " px"
                value: Number(root.services?.valueAt("desktop.row_gap", 12) ?? 12)
                onMoved: v => root.services.setValue("desktop.row_gap", Math.round(v))
            }
        }

        SettingRow {
            icon: "width"
            title: root.zh ? "默认新建列宽" : "Default Column Width"
            description: "desktop.default_column_width"

            VeyraSelect {
                model: [
                    { value: "one-third", label: "1/3" },
                    { value: "half", label: "1/2" },
                    { value: "two-thirds", label: "2/3" },
                    { value: "full", label: "Full" }
                ]
                currentValue: String(root.services?.valueAt("desktop.default_column_width", "half") ?? "half")
                onSelected: value => root.services.setValue("desktop.default_column_width", String(value))
            }
        }

        SettingRow {
            icon: "workspaces"
            title: root.zh ? "工作区数量" : "Workspace Count"
            description: "desktop.workspace_count"

            VeyraSlider {
                from: 1
                to: 16
                stepSize: 1
                value: Number(root.services?.valueAt("desktop.workspace_count", 10) ?? 10)
                onMoved: v => root.services.setValue("desktop.workspace_count", Math.round(v))
            }
        }

        SettingRow {
            icon: "center_focus_strong"
            title: root.zh ? "聚焦时自动居中列" : "Center Column on Focus"
            description: "desktop.center_on_focus"

            VeyraSwitch {
                checked: Boolean(root.services?.valueAt("desktop.center_on_focus", false) ?? false)
                onToggled: next => root.services.setValue("desktop.center_on_focus", next)
            }
        }
    }
}
