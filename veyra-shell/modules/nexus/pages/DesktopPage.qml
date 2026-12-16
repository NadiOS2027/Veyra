// Modified for Veyra (2026-12-03): Desktop & Flow scrolling layout settings page inside Nexus bound reactively to org.veyra.Services1.
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Caelestia.Config
import Caelestia.I18n
import Caelestia.Services
import qs.components.controls
import qs.modules.nexus.common

PageBase {
    id: root

    readonly property var desktopCfg: VeyraServices.config?.desktop ?? ({})

    title: Tr.tr("Desktop & Flow")

    ColumnLayout {
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.top: parent.top
        width: root.cappedWidth
        spacing: Tokens.spacing.extraSmall / 2

        SectionHeader {
            first: true
            text: Tr.tr("Column behavior")
        }

        StepperRow {
            id: colWidthRow

            first: true
            label: Tr.tr("Default column width (%)")
            subtext: Tr.tr("Percentage of usable screen width for tiled Flow columns (1-100%)")
            from: 1
            to: 100
            stepSize: 1
            onMoved: v => VeyraServices.setValue("desktop.default_column_width_percent", Math.round(v))
        }

        Binding {
            target: colWidthRow
            property: "value"
            value: Number(root.desktopCfg.default_column_width_percent ?? 80)
        }

        ToggleRow {
            id: centerFocusRow

            last: true
            text: Tr.tr("Center focused column")
            subtext: Tr.tr("Automatically center the Flow camera when focus moves")
            onToggled: VeyraServices.setValue("desktop.center_on_focus", checked)
        }

        Binding {
            target: centerFocusRow
            property: "checked"
            value: Boolean(root.desktopCfg.center_on_focus ?? false)
        }

        SectionHeader {
            text: Tr.tr("Spacing & workspaces")
        }

        StepperRow {
            first: true
            label: Tr.tr("Outer gap")
            subtext: Tr.tr("Logical screen edge padding (px)")
            value: Number(root.desktopCfg.outer_gap ?? 12)
            from: 0
            to: 64
            stepSize: 2
            onMoved: v => VeyraServices.setValue("desktop.outer_gap", Math.round(v))
        }

        StepperRow {
            label: Tr.tr("Column gap")
            subtext: Tr.tr("Horizontal spacing between columns (px)")
            value: Number(root.desktopCfg.column_gap ?? 12)
            from: 0
            to: 64
            stepSize: 2
            onMoved: v => VeyraServices.setValue("desktop.column_gap", Math.round(v))
        }

        StepperRow {
            label: Tr.tr("Row gap")
            subtext: Tr.tr("Vertical spacing between stacked windows (px)")
            value: Number(root.desktopCfg.row_gap ?? 12)
            from: 0
            to: 64
            stepSize: 2
            onMoved: v => VeyraServices.setValue("desktop.row_gap", Math.round(v))
        }

        StepperRow {
            last: true
            label: Tr.tr("Workspaces")
            subtext: Tr.tr("Total Flow workspaces configured for the session")
            value: Number(root.desktopCfg.workspace_count ?? 10)
            from: 1
            to: 20
            stepSize: 1
            onMoved: v => VeyraServices.setValue("desktop.workspace_count", Math.round(v))
        }
    }
}
