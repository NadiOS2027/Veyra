// Modified for Veyra (2026-12-05): Native Nexus OS Core page bound to org.nadios.System1 via NadiSystem D-Bus bridge (Nadi OS M3); system locale control moved to Language & Region.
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

    readonly property var osState: NadiSystem.state ?? ({})
    readonly property var osJob: NadiSystem.job ?? ({})
    readonly property var updateInfo: NadiSystem.updateInfo ?? ({})
    readonly property string jobStatus: String(osJob.status ?? "idle")
    property string selectedOtaChannel: String(osState.otaChannel ?? "stable")
    readonly property var jobLogs: {
        const raw = osJob.log_lines;
        if (!raw || typeof raw.length !== "number")
            return [];
        const out = [];
        for (let i = 0; i < raw.length; i++)
            out.push(String(raw[i]));
        return out;
    }

    readonly property list<MenuItem> greeterModeItems: [
        MenuItem { text: Tr.tr("Session Lock (0 ms continuity)"); value: "session-lock" },
        MenuItem { text: Tr.tr("Multi-user Greeter Handoff"); value: "greetd-handoff" }
    ]

    readonly property list<MenuItem> otaChannelItems: [
        MenuItem { text: Tr.tr("Stable (Releases)"); value: "stable" },
        MenuItem { text: Tr.tr("Rolling (main)"); value: "main" },
        MenuItem { text: Tr.tr("Offline Local"); value: "local" }
    ]

    onOsStateChanged: {
        const ch = String(osState.otaChannel ?? "");
        if (ch)
            selectedOtaChannel = ch;
    }

    function findMenuItem(items: list<MenuItem>, val: string): MenuItem {
        const key = String(val || "");
        return items.find(i => i.value === key) ?? items[0];
    }

    function rowSubtext(key: string, defaultDesc: string): string {
        if (NadiSystem.isOverridden(key))
            return `${Tr.tr("Managed by custom.nix")}: ${NadiSystem.overrideReason(key)}`;
        return defaultDesc;
    }

    title: Tr.tr("Nadi OS")

    ColumnLayout {
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.top: parent.top
        width: root.cappedWidth
        spacing: Tokens.spacing.extraSmall / 2

        SectionHeader {
            first: true
            text: Tr.tr("System Status")
        }

        InfoRow {
            first: true
            label: Tr.tr("System daemon")
            value: NadiSystem.available ? Tr.tr("Connected (org.nadios.System1)") : Tr.tr("Unavailable")
            subtext: NadiSystem.lastError ? NadiSystem.lastError : Tr.tr("Polkit-protected declarative Nadi OS configuration manager")
        }

        InfoRow {
            label: Tr.tr("Active generation")
            value: NadiSystem.activeGeneration > 0 ? `#${NadiSystem.activeGeneration}` : Tr.tr("Unknown")
        }

        InfoRow {
            last: root.jobLogs.length === 0
            label: Tr.tr("Rebuild transaction")
            value: {
                if (root.jobStatus === "running")
                    return `${Tr.tr("Running")} (${root.osJob.operation ?? ""})`;
                if (root.jobStatus === "succeeded")
                    return osJob.requires_reboot ? Tr.tr("Succeeded (reboot recommended)") : Tr.tr("Succeeded");
                if (root.jobStatus === "failed")
                    return Tr.tr("Failed (state restored)");
                return Tr.tr("Idle");
            }
            subtext: root.osJob.last_error ? String(root.osJob.last_error) : ""
        }

        ConnectedRect {
            visible: root.jobLogs.length > 0
            last: true
            Layout.fillWidth: true
            implicitHeight: logText.implicitHeight + Tokens.padding.medium * 2

            StyledText {
                id: logText

                anchors.fill: parent
                anchors.margins: Tokens.padding.medium
                anchors.leftMargin: Tokens.padding.largeIncreased
                anchors.rightMargin: Tokens.padding.largeIncreased
                text: root.jobLogs.slice(-8).join("\n")
                color: Colours.palette.m3onSurfaceVariant
                font: Tokens.font.label.small
                wrapMode: Text.WrapAnywhere
            }
        }

        SectionHeader {
            text: Tr.tr("System Updates (OTA)")
        }

        SelectRow {
            id: otaChannelRow

            first: true
            menuOnTop: true
            label: Tr.tr("Update channel")
            subtext: root.rowSubtext("otaChannel", Tr.tr("Source channel used when updating Nadi OS declarations and binaries (Cachix binary cache)"))
            menuItems: root.otaChannelItems
            disabled: !NadiSystem.available || NadiSystem.busy || NadiSystem.isOverridden("otaChannel")
            onSelected: item => {
                root.selectedOtaChannel = item.value;
                if (item.value !== "local")
                    NadiSystem.checkUpdates(item.value);
            }
        }

        Binding {
            target: otaChannelRow
            property: "active"
            value: root.findMenuItem(root.otaChannelItems, root.selectedOtaChannel)
        }

        ConnectedRect {
            last: true
            Layout.fillWidth: true
            implicitHeight: otaLayout.implicitHeight + otaLayout.anchors.margins * 2

            RowLayout {
                id: otaLayout

                anchors.fill: parent
                anchors.margins: Tokens.padding.medium
                anchors.leftMargin: Tokens.padding.largeIncreased
                anchors.rightMargin: Tokens.padding.largeIncreased
                spacing: Tokens.spacing.medium

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2

                    StyledText {
                        Layout.fillWidth: true
                        text: {
                            if (NadiSystem.checkingUpdates)
                                return Tr.tr("Checking for Nadi OS updates...");
                            if (root.selectedOtaChannel === "local")
                                return Tr.tr("Offline local source mode selected");
                            if (root.updateInfo.error)
                                return Tr.tr("Failed checking updates");
                            if (root.updateInfo.update_available)
                                return `${Tr.tr("Update available")}: ${String(root.updateInfo.latest_version ?? root.updateInfo.target_ref ?? "")}`;
                            if (root.updateInfo.latest_version)
                                return Tr.tr("System is up to date");
                            return Tr.tr("Click Check for Updates to query Nadi OS releases");
                        }
                        font: Tokens.font.body.medium
                        elide: Text.ElideRight
                    }

                    StyledText {
                        Layout.fillWidth: true
                        text: {
                            if (root.updateInfo.error)
                                return String(root.updateInfo.error);
                            const cur = String(root.updateInfo.current_version ?? "");
                            const curRev = String(root.updateInfo.current_rev ?? "");
                            const latestRev = String(root.updateInfo.latest_rev ?? "");
                            if (cur || latestRev) {
                                const revLabel = curRev.startsWith("local:") ? Tr.tr("Offline source") : curRev.slice(0, 7);
                                const left = revLabel ? (cur ? `${cur} (${revLabel})` : revLabel) : cur;
                                const right = latestRev ? latestRev.slice(0, 7) : "";
                                return right ? `${Tr.tr("Current")}: ${left || Tr.tr("Local")} · ${Tr.tr("Remote")}: ${right}` : `${Tr.tr("Current")}: ${left}`;
                            }
                            return Tr.tr("Upgrades create a new NixOS generation and roll back safely if anything fails");
                        }
                        color: Colours.palette.m3outline
                        font: Tokens.font.label.small
                        wrapMode: Text.Wrap
                    }
                }

                TextButton {
                    text: NadiSystem.checkingUpdates ? Tr.tr("Checking...") : Tr.tr("Check for Updates")
                    type: TextButton.Tonal
                    disabled: !NadiSystem.available || NadiSystem.busy || NadiSystem.checkingUpdates || root.selectedOtaChannel === "local"
                    onClicked: NadiSystem.checkUpdates(root.selectedOtaChannel)
                }

                TextButton {
                    text: Tr.tr("Upgrade System")
                    type: root.updateInfo.update_available ? TextButton.Filled : TextButton.Tonal
                    disabled: !NadiSystem.available || NadiSystem.busy || NadiSystem.checkingUpdates || root.selectedOtaChannel === "local"
                    onClicked: NadiSystem.upgradeSystem(root.selectedOtaChannel, "boot")
                }
            }
        }

        SectionHeader {
            text: Tr.tr("Declarative OS Core")
        }

        ToggleRow {
            id: xwaylandRow

            first: true
            text: Tr.tr("XWayland compatibility")
            subtext: root.rowSubtext("xwaylandEnable", Tr.tr("Enable legacy X11 client translation via XWayland"))
            disabled: !NadiSystem.available || NadiSystem.busy || NadiSystem.isOverridden("xwaylandEnable")
            onToggled: NadiSystem.applyPatch({ xwaylandEnable: checked }, "switch")
        }

        Binding {
            target: xwaylandRow
            property: "checked"
            value: Boolean(root.osState.xwaylandEnable ?? false)
        }

        ToggleRow {
            id: flatpakRow

            text: Tr.tr("Flatpak sandboxed apps")
            subtext: root.rowSubtext("flatpakEnable", Tr.tr("Enable system-wide Flatpak portal integration for GUI apps"))
            disabled: !NadiSystem.available || NadiSystem.busy || NadiSystem.isOverridden("flatpakEnable")
            onToggled: NadiSystem.applyPatch({ flatpakEnable: checked }, "switch")
        }

        Binding {
            target: flatpakRow
            property: "checked"
            value: Boolean(root.osState.flatpakEnable ?? true)
        }

        ToggleRow {
            id: linyapsRow

            text: Tr.tr("Linyaps sandboxed apps")
            subtext: root.rowSubtext("linyapsEnable", Tr.tr("Enable system-wide Linyaps (Linglong) sandboxed desktop applications"))
            disabled: !NadiSystem.available || NadiSystem.busy || NadiSystem.isOverridden("linyapsEnable")
            onToggled: NadiSystem.applyPatch({ linyapsEnable: checked }, "switch")
        }

        Binding {
            target: linyapsRow
            property: "checked"
            value: Boolean(root.osState.linyapsEnable ?? true)
        }

        ToggleRow {
            id: nvidiaRow

            text: Tr.tr("NVIDIA Open Kernel Driver")
            subtext: root.rowSubtext("nvidiaEnable", Tr.tr("NVIDIA official nvidia-open kernel modules + proprietary userspace (RTX 20–50 / GTX 16, not nouveau); requires reboot"))
            disabled: !NadiSystem.available || NadiSystem.busy || NadiSystem.isOverridden("nvidiaEnable")
            onToggled: NadiSystem.applyPatch({ nvidiaEnable: checked }, "boot")
        }

        Binding {
            target: nvidiaRow
            property: "checked"
            value: Boolean(root.osState.nvidiaEnable ?? false)
        }

        SelectRow {
            id: greeterModeRow

            last: true
            menuOnTop: true
            label: Tr.tr("Greeter mode")
            subtext: root.rowSubtext("greeterMode", Tr.tr("Veyra-Greeter DRM continuity strategy at boot"))
            menuItems: root.greeterModeItems
            disabled: !NadiSystem.available || NadiSystem.busy || NadiSystem.isOverridden("greeterMode")
            onSelected: item => NadiSystem.applyPatch({ greeterMode: item.value }, "switch")
        }

        Binding {
            target: greeterModeRow
            property: "active"
            value: root.findMenuItem(root.greeterModeItems, root.osState.greeterMode ?? "session-lock")
        }

        SectionHeader {
            text: Tr.tr("System Generations & Rollback")
        }

        InfoRow {
            visible: NadiSystem.generations.length === 0
            first: true
            last: true
            label: Tr.tr("No system generations detected")
            value: Tr.tr("Refresh")
        }

        Repeater {
            model: NadiSystem.generations

            ConnectedRect {
                id: genRow

                required property var modelData
                required property int index

                first: index === 0
                last: index === NadiSystem.generations.length - 1
                Layout.fillWidth: true
                implicitHeight: genLayout.implicitHeight + genLayout.anchors.margins * 2

                RowLayout {
                    id: genLayout

                    anchors.fill: parent
                    anchors.margins: Tokens.padding.medium
                    anchors.leftMargin: Tokens.padding.largeIncreased
                    anchors.rightMargin: Tokens.padding.largeIncreased
                    spacing: Tokens.spacing.medium

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 0

                        StyledText {
                            Layout.fillWidth: true
                            text: `${Tr.tr("Generation")} #${genRow.modelData.id}${genRow.modelData.active ? ` (${Tr.tr("Active")})` : ""}`
                            font: Tokens.font.body.small
                            elide: Text.ElideRight
                        }

                        StyledText {
                            Layout.fillWidth: true
                            text: genRow.modelData.nixos_version || String(genRow.modelData.profile_path ?? "")
                            color: Colours.palette.m3outline
                            font: Tokens.font.label.small
                            elide: Text.ElideRight
                        }
                    }

                    TextButton {
                        text: genRow.modelData.active ? Tr.tr("Current") : Tr.tr("Rollback")
                        type: genRow.modelData.active ? TextButton.Text : TextButton.Tonal
                        disabled: genRow.modelData.active || NadiSystem.busy || !NadiSystem.available
                        onClicked: NadiSystem.rollback(Number(genRow.modelData.id))
                    }
                }
            }
        }
    }
}
