// Added for Veyra (2026-12-13): Placeholder Nexus Settings page for native Remote Desktop (in development).
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Caelestia.Config
import Caelestia.I18n
import qs.components
import qs.services
import qs.modules.nexus.common

PageBase {
    id: root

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
                        color: Colours.palette.m3primaryContainer

                        MaterialIcon {
                            anchors.centerIn: parent
                            text: "cast_connected"
                            color: Colours.palette.m3onPrimaryContainer
                            fontStyle: Tokens.font.icon.medium
                        }
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 2

                        StyledText {
                            Layout.fillWidth: true
                            text: Tr.tr("In Development")
                            font: Tokens.font.title.large
                            elide: Text.ElideRight
                        }

                        StyledText {
                            Layout.fillWidth: true
                            text: Tr.tr("Remote Desktop")
                            color: Colours.palette.m3outline
                            font: Tokens.font.label.small
                            elide: Text.ElideRight
                        }
                    }
                }

                StyledText {
                    Layout.fillWidth: true
                    text: Tr.tr("Native remote desktop streaming is currently under development. Native dynamic virtual displays are already built into Veyra compositor.")
                    color: Colours.palette.m3onSurfaceVariant
                    font: Tokens.font.body.small
                    wrapMode: Text.WordWrap
                }
            }
        }

        SectionHeader {
            text: Tr.tr("Capabilities")
        }

        InfoRow {
            first: true
            last: true
            icon: "monitor"
            iconColour: Colours.palette.m3primary
            label: Tr.tr("Virtual display engine")
            value: Tr.tr("Ready")
            subtext: Tr.tr("Dynamic resolution, refresh rate, Prism HiDPI scaling, exclusive physical display blanking, and zero-copy DMABUF frame export")
        }
    }
}
