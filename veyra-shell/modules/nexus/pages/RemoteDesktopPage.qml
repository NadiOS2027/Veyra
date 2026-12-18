// Modified for Veyra (2026-12-17): Native virtual display & remote desktop policy settings bound reactively to org.veyra.Services1.
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Caelestia.Config
import Caelestia.I18n
import Caelestia.Services
import qs.components
import qs.components.controls
import qs.services
import qs.modules.nexus.common

PageBase {
    id: root

    readonly property var remoteCfg: VeyraServices.config?.remote ?? ({})
    readonly property var effectiveState: VeyraServices.effectiveState ?? ({})

    function toJsArray(seq: var): var {
        if (!seq || seq.length === undefined)
            return [];
        const arr = [];
        for (let i = 0; i < seq.length; i++)
            arr.push(seq[i]);
        return arr;
    }

    readonly property var virtualOutputs: {
        const list = toJsArray(effectiveState.outputs);
        return list.filter(o => o && Boolean(o.virtual));
    }
    readonly property bool hasVirtualDisplay: virtualOutputs.length > 0
    readonly property bool dpmsBlanked: Boolean(effectiveState.remote_physical_dpms_off)

    property string errorMessage: ""

    readonly property var presets: [
        { name: "MacBook 16:10", width: 2560, height: 1600, refresh_hz: 60, scale: 2.0 },
        { name: "MacBook Pro 14\"", width: 3024, height: 1890, refresh_hz: 120, scale: 2.0 },
        { name: "iPad 4:3", width: 2048, height: 1536, refresh_hz: 60, scale: 2.0 },
        { name: "1080p", width: 1920, height: 1080, refresh_hz: 60, scale: 1.0 },
        { name: "2K QHD", width: 2560, height: 1440, refresh_hz: 60, scale: 1.25 },
        { name: "Phone 20:9", width: 2400, height: 1080, refresh_hz: 60, scale: 1.5 }
    ]

    function applyPreset(preset: var): void {
        root.errorMessage = "";
        const ok = VeyraServices.patchConfig({
            remote: {
                virtual_width: preset.width,
                virtual_height: preset.height,
                virtual_refresh_hz: preset.refresh_hz,
                virtual_scale: preset.scale
            }
        });
        if (!ok)
            root.errorMessage = Tr.tr("Failed to apply remote display preset");
    }

    function isPresetActive(preset: var): bool {
        return Number(remoteCfg.virtual_width ?? 1920) === preset.width
            && Number(remoteCfg.virtual_height ?? 1200) === preset.height
            && Number(remoteCfg.virtual_refresh_hz ?? 60) === preset.refresh_hz
            && Math.abs(Number(remoteCfg.virtual_scale ?? 1.0) - preset.scale) < 0.01;
    }

    function createTestVirtualDisplay(): void {
        root.errorMessage = "";
        const w = Number(remoteCfg.virtual_width ?? 1920);
        const h = Number(remoteCfg.virtual_height ?? 1200);
        const hz = Number(remoteCfg.virtual_refresh_hz ?? 60);
        const sc = Number(remoteCfg.virtual_scale ?? 1.0);
        const res = VeyraServices.createVirtualOutput("VIRTUAL-1", w, h, hz * 1000, sc, false);
        if (!res.ok)
            root.errorMessage = String(res.error ?? Tr.tr("Failed to create virtual display"));
    }

    function destroyAllVirtualDisplays(): void {
        root.errorMessage = "";
        const list = root.virtualOutputs;
        if (list.length === 0) {
            const res = VeyraServices.destroyVirtualOutput("VIRTUAL-1");
            if (!res.ok)
                root.errorMessage = String(res.error ?? Tr.tr("Failed to destroy virtual display"));
            return;
        }
        for (let i = 0; i < list.length; i++) {
            const name = String(list[i].name ?? "");
            if (name.length > 0) {
                const res = VeyraServices.destroyVirtualOutput(name);
                if (!res.ok)
                    root.errorMessage = String(res.error ?? Tr.tr("Failed to destroy virtual display"));
            }
        }
    }

    title: Tr.tr("Remote Desktop")

    ColumnLayout {
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.top: parent.top
        width: root.cappedWidth
        spacing: Tokens.spacing.extraSmall / 2

        ConnectedRect {
            first: true
            last: true
            Layout.fillWidth: true
            implicitHeight: statusCol.implicitHeight + Tokens.padding.extraLarge * 2

            ColumnLayout {
                id: statusCol

                anchors.fill: parent
                anchors.margins: Tokens.padding.extraLarge
                spacing: Tokens.spacing.medium

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Tokens.spacing.medium

                    StyledRect {
                        implicitWidth: 44
                        implicitHeight: 44
                        radius: Tokens.rounding.normal
                        color: root.hasVirtualDisplay ? Colours.palette.m3primary : Colours.palette.m3primaryContainer

                        MaterialIcon {
                            anchors.centerIn: parent
                            text: "cast_connected"
                            color: root.hasVirtualDisplay ? Colours.palette.m3onPrimary : Colours.palette.m3onPrimaryContainer
                            fontStyle: Tokens.font.icon.medium
                        }
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 2

                        StyledText {
                            Layout.fillWidth: true
                            text: root.hasVirtualDisplay ? Tr.tr("Virtual Display Active") : Tr.tr("Virtual Display Idle")
                            font: Tokens.font.title.large
                            elide: Text.ElideRight
                        }

                        StyledText {
                            Layout.fillWidth: true
                            text: {
                                if (root.hasVirtualDisplay) {
                                    const vo = root.virtualOutputs[0];
                                    const hz = Math.round(Number(vo.refresh_mhz ?? 60000) / 1000);
                                    const sc = Number(vo.requested_scale ?? 1.0).toFixed(2).replace(/\.?0+$/, "");
                                    const base = `${String(vo.name ?? "VIRTUAL-1")} · ${vo.physical_w}×${vo.physical_h} @ ${hz}Hz · ${sc}×`;
                                    return root.dpmsBlanked ? `${base} · ${Tr.tr("Physical display blanked")}` : base;
                                }
                                return Tr.tr("Ready for UU Remote Unofficial & native virtual displays");
                            }
                            color: Colours.palette.m3outline
                            font: Tokens.font.label.small
                            wrapMode: Text.WordWrap
                        }
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Tokens.spacing.small

                    IconTextButton {
                        text: Tr.tr("Create Test Virtual Display")
                        icon: "add_to_queue"
                        type: IconTextButton.Filled
                        enabled: VeyraServices.available && !root.hasVirtualDisplay
                        onClicked: root.createTestVirtualDisplay()
                    }

                    IconTextButton {
                        text: Tr.tr("Destroy Virtual Display")
                        icon: "desktop_access_disabled"
                        type: IconTextButton.Tonal
                        enabled: VeyraServices.available && root.hasVirtualDisplay
                        onClicked: root.destroyAllVirtualDisplays()
                    }
                }
            }
        }

        ConnectedRect {
            visible: root.errorMessage.length > 0
            first: true
            last: true
            Layout.fillWidth: true
            Layout.topMargin: Tokens.spacing.small
            color: Colours.tPalette.m3errorContainer
            implicitHeight: errText.implicitHeight + Tokens.padding.medium * 2

            StyledText {
                id: errText

                anchors.fill: parent
                anchors.margins: Tokens.padding.medium
                text: root.errorMessage
                color: Colours.palette.m3onErrorContainer
                font: Tokens.font.label.medium
                wrapMode: Text.WordWrap
            }
        }

        SectionHeader {
            text: Tr.tr("Device Resolution Presets")
        }

        ConnectedRect {
            first: true
            last: true
            Layout.fillWidth: true
            implicitHeight: presetFlow.implicitHeight + Tokens.padding.large * 2

            Flow {
                id: presetFlow

                anchors.fill: parent
                anchors.margins: Tokens.padding.large
                spacing: Tokens.spacing.small

                Repeater {
                    model: root.presets

                    delegate: TextButton {
                        required property var modelData

                        readonly property bool selectedPreset: root.isPresetActive(modelData)

                        text: `${modelData.name} (${modelData.width}×${modelData.height} · ${modelData.scale}×)`
                        type: selectedPreset ? TextButton.Filled : TextButton.Tonal
                        onClicked: root.applyPreset(modelData)
                    }
                }
            }
        }

        SectionHeader {
            text: Tr.tr("Virtual Display Settings")
        }

        ToggleRow {
            id: autoVirtualRow

            first: true
            text: Tr.tr("Auto-create virtual display on remote connect")
            subtext: Tr.tr("Automatically creates a matched virtual screen when UU Remote connects and rescues windows on disconnect")
            onToggled: VeyraServices.setValue("remote.virtual_display_enabled", checked)
        }

        Binding {
            target: autoVirtualRow
            property: "checked"
            value: Boolean(root.remoteCfg.virtual_display_enabled ?? true)
        }

        StepperRow {
            id: widthRow

            label: Tr.tr("Virtual width (px)")
            subtext: Tr.tr("Logical pixel width when virtual display starts (640-7680)")
            from: 640
            to: 7680
            stepSize: 16
            onMoved: v => VeyraServices.setValue("remote.virtual_width", Math.round(v))
        }

        Binding {
            target: widthRow
            property: "value"
            value: Number(root.remoteCfg.virtual_width ?? 1920)
        }

        StepperRow {
            id: heightRow

            label: Tr.tr("Virtual height (px)")
            subtext: Tr.tr("Logical pixel height when virtual display starts (480-4320)")
            from: 480
            to: 4320
            stepSize: 16
            onMoved: v => VeyraServices.setValue("remote.virtual_height", Math.round(v))
        }

        Binding {
            target: heightRow
            property: "value"
            value: Number(root.remoteCfg.virtual_height ?? 1200)
        }

        StepperRow {
            id: refreshRow

            label: Tr.tr("Virtual refresh rate (Hz)")
            subtext: Tr.tr("Target compositor frame cadence for the virtual display (24-240 Hz)")
            from: 24
            to: 240
            stepSize: 6
            onMoved: v => VeyraServices.setValue("remote.virtual_refresh_hz", Math.round(v))
        }

        Binding {
            target: refreshRow
            property: "value"
            value: Number(root.remoteCfg.virtual_refresh_hz ?? 60)
        }

        StepperRow {
            id: scaleRow

            last: true
            label: Tr.tr("Virtual display scale (%)")
            subtext: Tr.tr("HiDPI scaling factor in percent (50-400%, e.g. 200 = 2.0×)")
            from: 50
            to: 400
            stepSize: 25
            onMoved: v => VeyraServices.setValue("remote.virtual_scale", Math.round(v) / 100.0)
        }

        Binding {
            target: scaleRow
            property: "value"
            value: Math.round(Number(root.remoteCfg.virtual_scale ?? 1.0) * 100)
        }

        SectionHeader {
            text: Tr.tr("Privacy & Security")
        }

        ToggleRow {
            id: dpmsBlankRow

            first: true
            text: Tr.tr("Blank physical monitors during remote session")
            subtext: Tr.tr("Turns off local physical screens via DRM DPMS while keeping the virtual display streaming")
            onToggled: VeyraServices.setValue("remote.exclusive_physical_dpms", checked)
        }

        Binding {
            target: dpmsBlankRow
            property: "checked"
            value: Boolean(root.remoteCfg.exclusive_physical_dpms ?? false)
        }

        ToggleRow {
            id: lockScreenRow

            last: true
            text: Tr.tr("Allow remote desktop on lock screen")
            subtext: Tr.tr("Permits remote virtual display capture and input while the session is locked")
            onToggled: VeyraServices.setValue("remote.allow_lock_screen", checked)
        }

        Binding {
            target: lockScreenRow
            property: "checked"
            value: Boolean(root.remoteCfg.allow_lock_screen ?? true)
        }

        SectionHeader {
            text: Tr.tr("Status")
        }

        InfoRow {
            first: true
            last: true
            icon: "info"
            iconColour: Colours.palette.m3primary
            label: Tr.tr("Native Nadi OS streaming")
            value: Tr.tr("In Development")
            subtext: Tr.tr("Veyra virtual displays and privacy blanking already power UU Remote Unofficial and will back the built-in Nadi OS remote protocol.")
        }
    }
}
