// Modified for Veyra (2026-12-03): Input, XKB, pointer, and fcitx5 IME settings page inside Nexus bound reactively to org.veyra.Services1.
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

    readonly property var inputCfg: VeyraServices.config?.input ?? ({})

    readonly property list<MenuItem> imeEngineItems: [
        MenuItem { text: "fcitx5 (Wayland Native)"; value: "fcitx5" },
        MenuItem { text: Tr.tr("Disabled (none)"); value: "none" }
    ]

    readonly property list<MenuItem> accelItems: [
        MenuItem { text: Tr.tr("Very slow (-0.50)"); value: -0.5 },
        MenuItem { text: Tr.tr("Slow (-0.25)"); value: -0.25 },
        MenuItem { text: Tr.tr("Default (0.00)"); value: 0.0 },
        MenuItem { text: Tr.tr("Fast (+0.25)"); value: 0.25 },
        MenuItem { text: Tr.tr("Faster (+0.50)"); value: 0.5 },
        MenuItem { text: Tr.tr("Fastest (+0.75)"); value: 0.75 }
    ]

    function findImeEngineItem(val: string): MenuItem {
        const key = String(val || "fcitx5");
        return imeEngineItems.find(i => i.value === key) ?? imeEngineItems[0];
    }

    function findAccelItem(val: real): MenuItem {
        const target = Number(val ?? 0.0);
        let best = accelItems[2];
        let bestDist = 999;
        for (let i = 0; i < accelItems.length; i++) {
            const dist = Math.abs(Number(accelItems[i].value) - target);
            if (dist < bestDist) {
                bestDist = dist;
                best = accelItems[i];
            }
        }
        return best;
    }

    title: Tr.tr("Input & IME")

    ColumnLayout {
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.top: parent.top
        width: root.cappedWidth
        spacing: Tokens.spacing.extraSmall / 2

        SectionHeader {
            first: true
            text: Tr.tr("Chinese Input Method (fcitx5)")
        }

        ToggleRow {
            id: imeEnabledRow

            first: true
            text: Tr.tr("Enable Wayland fcitx5 IME")
            subtext: Tr.tr("Native text-input-v3 / input-method-v2 supervision via veyra-session")
            onToggled: VeyraServices.setValue("input.ime_enabled", checked)
        }

        Binding {
            target: imeEnabledRow
            property: "checked"
            value: Boolean(root.inputCfg.ime_enabled ?? true)
        }

        SelectRow {
            id: imeEngineRow

            last: true
            label: Tr.tr("IME engine")
            subtext: Tr.tr("Supervised input method engine")
            menuItems: root.imeEngineItems
            onSelected: item => VeyraServices.setValue("input.ime_engine", item.value)
        }

        Binding {
            target: imeEngineRow
            property: "active"
            value: root.findImeEngineItem(root.inputCfg.ime_engine ?? "fcitx5")
        }

        SectionHeader {
            text: Tr.tr("Keyboard & XKB")
        }

        ToggleRow {
            id: numLockRow

            first: true
            text: Tr.tr("Enable Num Lock by default")
            subtext: Tr.tr("Keep numeric keypad active from the login screen through the desktop session")
            onToggled: VeyraServices.setValue("input.num_lock", checked)
        }

        Binding {
            target: numLockRow
            property: "checked"
            value: Boolean(root.inputCfg.num_lock ?? false)
        }

        TextFieldRow {
            label: Tr.tr("XKB layout")
            subtext: Tr.tr("Comma-separated layouts (e.g. us or us,cn)")
            placeholderText: "us"
            value: String(root.inputCfg.xkb_layout ?? "us")
            onEditingFinished: v => {
                const clean = v.trim();
                if (clean.length > 0 && clean !== String(root.inputCfg.xkb_layout ?? "us"))
                    VeyraServices.setValue("input.xkb_layout", clean);
            }
        }

        TextFieldRow {
            label: Tr.tr("XKB variant")
            subtext: Tr.tr("Optional layout variants")
            value: String(root.inputCfg.xkb_variant ?? "")
            onEditingFinished: v => {
                const clean = v.trim();
                if (clean !== String(root.inputCfg.xkb_variant ?? ""))
                    VeyraServices.setValue("input.xkb_variant", clean);
            }
        }

        TextFieldRow {
            label: Tr.tr("XKB options")
            subtext: Tr.tr("E.g. grp:alt_shift_toggle,ctrl:nocaps")
            value: String(root.inputCfg.xkb_options ?? "")
            onEditingFinished: v => {
                const clean = v.trim();
                if (clean !== String(root.inputCfg.xkb_options ?? ""))
                    VeyraServices.setValue("input.xkb_options", clean);
            }
        }

        StepperRow {
            label: Tr.tr("Repeat delay (ms)")
            subtext: Tr.tr("Delay before key repeat starts")
            value: Number(root.inputCfg.repeat_delay_ms ?? 250)
            from: 100
            to: 1000
            stepSize: 25
            onMoved: v => VeyraServices.setValue("input.repeat_delay_ms", Math.round(v))
        }

        StepperRow {
            last: true
            label: Tr.tr("Repeat rate (Hz)")
            subtext: Tr.tr("Characters repeated per second")
            value: Number(root.inputCfg.repeat_rate_hz ?? 25)
            from: 5
            to: 100
            stepSize: 5
            onMoved: v => VeyraServices.setValue("input.repeat_rate_hz", Math.round(v))
        }

        SectionHeader {
            text: Tr.tr("Pointer & touchpad")
        }

        ToggleRow {
            id: natScrollRow

            first: true
            text: Tr.tr("Natural scrolling")
            subtext: Tr.tr("Invert wheel/trackpad scroll direction")
            onToggled: VeyraServices.setValue("input.natural_scroll", checked)
        }

        Binding {
            target: natScrollRow
            property: "checked"
            value: Boolean(root.inputCfg.natural_scroll ?? false)
        }

        SelectRow {
            id: accelRow

            last: true
            label: Tr.tr("Pointer acceleration")
            subtext: Tr.tr("Compositor pointer speed bias")
            menuOnTop: true
            menuItems: root.accelItems
            onSelected: item => VeyraServices.setValue("input.pointer_accel", item.value)
        }

        Binding {
            target: accelRow
            property: "active"
            value: root.findAccelItem(root.inputCfg.pointer_accel ?? 0.0)
        }
    }
}
