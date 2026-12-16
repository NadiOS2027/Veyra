// Modified for Veyra (2026-12-02): Show Veyra Shell and compositor IPC status instead of host caelestia CLI version.
import QtQuick
import QtQuick.Layouts
import Quickshell.Io
import Caelestia
import Caelestia.Config
import Caelestia.I18n
import Caelestia.Services
import qs.components
import qs.services
import qs.utils
import qs.modules.nexus.common

PageBase {
    id: root

    property string quickshellVersion: Quickshell.env("VEYRA_QUICKSHELL_VERSION") || ""

    title: Tr.tr("About")

    ColumnLayout {
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.top: parent.top
        width: root.cappedWidth
        spacing: Tokens.spacing.extraSmall / 2

        // e.g. "Quickshell 0.3.2 (revision tag-v0.3.2, distributed by Nixpkgs)"
        Process {
            running: true
            command: ["quickshell", "--version"]
            stdout: StdioCollector {
                onStreamFinished: {
                    const parsed = text.trim().split(/\s+/)[1]?.replace(/,$/, "") ?? "";
                    if (parsed)
                        root.quickshellVersion = parsed;
                }
            }
        }

        // Hero
        ConnectedRect {
            Layout.fillWidth: true
            first: true
            last: true
            implicitHeight: hero.implicitHeight + Tokens.padding.extraLarge * 2

            ColumnLayout {
                id: hero

                anchors.centerIn: parent
                width: parent.width - Tokens.padding.largeIncreased * 2
                spacing: Tokens.spacing.small

                AnimatedLogo {
                    Layout.alignment: Qt.AlignHCenter
                    Layout.preferredWidth: implicitWidth
                    Layout.preferredHeight: implicitHeight
                }

                StyledText {
                    Layout.alignment: Qt.AlignHCenter
                    Layout.topMargin: Tokens.spacing.small
                    text: SysInfo.isNadiOs ? "Nadi OS" : "Veyra Shell"
                    font: Tokens.font.headline.builders.large.width(110).build()
                }

                StyledText {
                    Layout.alignment: Qt.AlignHCenter
                    text: SysInfo.isNadiOs
                        ? (SysInfo.osBuildId || SysInfo.osVersion || (CUtils.version ? `v${CUtils.version}` : "…"))
                        : (CUtils.version ? `v${CUtils.version}` : "…")
                    color: Colours.palette.m3onSurfaceVariant
                    font: Tokens.font.body.medium
                }
            }
        }

        // System
        SectionHeader {
            text: Tr.tr("System")
        }

        InfoRow {
            first: true
            label: Tr.tr("Hostname")
            value: SysInfo.hostname
        }

        InfoRow {
            label: Tr.trCtx("Device", "system model name")
            value: SysInfo.device
        }

        InfoRow {
            label: Tr.tr("Distro")
            value: SysInfo.osPrettyName || SysInfo.osName
        }

        InfoRow {
            label: Tr.tr("Kernel")
            value: SysInfo.kernel
        }

        InfoRow {
            last: true
            // TRANSLATORS: OS build date version on Nadi OS, or BIOS/UEFI firmware version on other distros
            label: SysInfo.isNadiOs ? Tr.tr("Build version") : Tr.tr("Firmware")
            value: SysInfo.isNadiOs ? (SysInfo.osBuildId || SysInfo.osVersion || "…") : SysInfo.firmware
        }

        // Software
        SectionHeader {
            text: Tr.tr("Software")
        }

        InfoRow {
            first: true
            label: Tr.tr("Veyra version")
            value: CUtils.version || "…"
        }

        InfoRow {
            label: Tr.tr("Compositor")
            value: Hypr.ipcConnected ? `veyra-compositor (${Hypr.veyraOutput?.prism_strategy ?? "IPC v1"})` : "veyra-compositor (disconnected)"
        }

        InfoRow {
            label: Tr.tr("Services")
            value: VeyraServices.available ? "org.veyra.Services1 (connected)" : "org.veyra.Services1 (disconnected)"
        }

        InfoRow {
            label: "Quickshell"
            value: root.quickshellVersion || "…"
        }

        InfoRow {
            last: true
            label: "Qt"
            value: CUtils.qtVersion || "…"
        }

        // Acknowledgements
        SectionHeader {
            text: Tr.tr("Acknowledgements")
        }

        NavRow {
            first: true
            last: true
            icon: "favorite"
            text: Tr.tr("Open-source licences & credits")
            subtext: SysInfo.isNadiOs
                ? Tr.tr("Open-source projects and licences used in Veyra Desktop and Nadi OS")
                : Tr.tr("Open-source projects and licences used in Veyra Desktop")
            onClicked: root.nState.openSubPage(1)
        }
    }
}
