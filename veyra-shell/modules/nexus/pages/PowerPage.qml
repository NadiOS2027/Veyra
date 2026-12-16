// Modified for Veyra (2026-12-03): macOS-style Lock Screen, Display Off, Sleep Time, and Energy Mode settings bound reactively to org.veyra.Services1 (ADR-014).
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

    readonly property var powerCfg: VeyraServices.config?.power ?? ({})

    readonly property list<MenuItem> profileItems: [
        MenuItem { text: Tr.tr("Power Saver"); value: "power-saver" },
        MenuItem { text: Tr.tr("Balanced"); value: "balanced" },
        MenuItem { text: Tr.tr("Performance"); value: "performance" }
    ]

    readonly property list<MenuItem> lockTimeItems: [
        MenuItem { text: Tr.tr("Never"); value: 0 },
        MenuItem { text: Tr.tr("1 minute"); value: 60 },
        MenuItem { text: Tr.tr("2 minutes"); value: 120 },
        MenuItem { text: Tr.tr("5 minutes"); value: 300 },
        MenuItem { text: Tr.tr("10 minutes"); value: 600 },
        MenuItem { text: Tr.tr("15 minutes"); value: 900 },
        MenuItem { text: Tr.tr("30 minutes"); value: 1800 },
        MenuItem { text: Tr.tr("1 hour"); value: 3600 }
    ]

    readonly property list<MenuItem> displayTimeItems: [
        MenuItem { text: Tr.tr("Never"); value: 0 },
        MenuItem { text: Tr.tr("1 minute"); value: 60 },
        MenuItem { text: Tr.tr("2 minutes"); value: 120 },
        MenuItem { text: Tr.tr("5 minutes"); value: 300 },
        MenuItem { text: Tr.tr("10 minutes"); value: 600 },
        MenuItem { text: Tr.tr("15 minutes"); value: 900 },
        MenuItem { text: Tr.tr("30 minutes"); value: 1800 },
        MenuItem { text: Tr.tr("1 hour"); value: 3600 }
    ]

    readonly property list<MenuItem> sleepTimeItems: [
        MenuItem { text: Tr.tr("Never"); value: 0 },
        MenuItem { text: Tr.tr("5 minutes"); value: 300 },
        MenuItem { text: Tr.tr("10 minutes"); value: 600 },
        MenuItem { text: Tr.tr("15 minutes"); value: 900 },
        MenuItem { text: Tr.tr("20 minutes"); value: 1200 },
        MenuItem { text: Tr.tr("30 minutes"); value: 1800 },
        MenuItem { text: Tr.tr("1 hour"); value: 3600 },
        MenuItem { text: Tr.tr("2 hours"); value: 7200 }
    ]

    function findProfileItem(val: string): MenuItem {
        const key = String(val || "balanced");
        return profileItems.find(i => i.value === key) ?? profileItems[1];
    }

    function findNearestTimeout(items: list<MenuItem>, seconds: real, fallbackIdx: int): MenuItem {
        const s = Math.max(0, Math.round(Number(seconds)));
        const exact = items.find(i => Number(i.value) === s);
        if (exact)
            return exact;
        let best = items[fallbackIdx];
        let bestDist = Infinity;
        for (let i = 0; i < items.length; ++i) {
            const dist = Math.abs(Number(items[i].value) - s);
            if (dist < bestDist) {
                bestDist = dist;
                best = items[i];
            }
        }
        return best;
    }

    title: Tr.tr("Power & lock")

    ColumnLayout {
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.top: parent.top
        width: root.cappedWidth
        spacing: Tokens.spacing.extraSmall / 2

        SectionHeader {
            first: true
            text: Tr.tr("Lock Screen & Screen Saver")
        }

        SelectRow {
            id: lockTimeRow

            first: true
            label: Tr.tr("Lock screen after inactivity")
            subtext: Tr.tr("Engage compositor session lock after idle time")
            menuItems: root.lockTimeItems
            onSelected: item => VeyraServices.setValue("power.idle_lock_seconds", Number(item.value))
        }

        Binding {
            target: lockTimeRow
            property: "active"
            value: root.findNearestTimeout(root.lockTimeItems, root.powerCfg.idle_lock_seconds ?? 300, 3)
        }

        SelectRow {
            id: displayTimeRow

            label: Tr.tr("Turn display off when inactive")
            subtext: Tr.tr("Put displays to DPMS sleep after inactivity")
            menuItems: root.displayTimeItems
            onSelected: item => VeyraServices.setValue("power.idle_dpms_seconds", Number(item.value))
        }

        Binding {
            target: displayTimeRow
            property: "active"
            value: root.findNearestTimeout(root.displayTimeItems, root.powerCfg.idle_dpms_seconds ?? 600, 4)
        }

        SelectRow {
            id: sleepTimeRow

            label: Tr.tr("Put computer to sleep when inactive")
            subtext: Tr.tr("Suspend the system automatically after inactivity")
            menuItems: root.sleepTimeItems
            onSelected: item => VeyraServices.setValue("power.idle_suspend_seconds", Number(item.value))
        }

        Binding {
            target: sleepTimeRow
            property: "active"
            value: root.findNearestTimeout(root.sleepTimeItems, root.powerCfg.idle_suspend_seconds ?? 1200, 4)
        }

        ToggleRow {
            id: lockBeforeSleepRow

            last: true
            text: Tr.tr("Lock screen before sleep")
            subtext: Tr.tr("Require password immediately after display or system wakes")
            onToggled: VeyraServices.setValue("power.lock_before_sleep", checked)
        }

        Binding {
            target: lockBeforeSleepRow
            property: "checked"
            value: Boolean(root.powerCfg.lock_before_sleep ?? true)
        }

        SectionHeader {
            text: Tr.tr("Energy Mode")
        }

        SelectRow {
            id: profileRow

            first: true
            last: true
            menuOnTop: true
            label: Tr.tr("Power profile")
            subtext: Tr.tr("Synchronized with top/left Battery popout via org.veyra.Services1")
            menuItems: root.profileItems
            onSelected: item => VeyraServices.setValue("power.power_profile", item.value)
        }

        Binding {
            target: profileRow
            property: "active"
            value: root.findProfileItem(root.powerCfg.power_profile ?? "balanced")
        }
    }
}
