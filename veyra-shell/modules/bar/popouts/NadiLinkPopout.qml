pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Caelestia.Config
import Caelestia.I18n
import Caelestia.Services
import qs.components
import qs.services

ColumnLayout {
    id: root

    readonly property var connectedPeers: NadiLink.pairedPeers.filter(p => Boolean(p.connected))

    spacing: Tokens.spacing.small

    StyledText {
        text: Tr.tr("Link to Nadi OS")
        font.weight: Font.Medium
    }

    StyledText {
        visible: !NadiLink.available || !NadiLink.enabled || root.connectedPeers.length === 0
        text: {
            if (!NadiLink.available)
                return Tr.tr("Service unavailable");
            if (!NadiLink.enabled)
                return Tr.tr("Disabled");
            return Tr.tr("No devices connected");
        }
        color: Colours.palette.m3onSurfaceVariant
    }

    Repeater {
        model: NadiLink.available && NadiLink.enabled ? root.connectedPeers : []

        StyledText {
            required property var modelData

            text: {
                const name = String(modelData.device_name || modelData.device_id || "");
                const rtt = modelData.rtt_ms !== undefined && modelData.rtt_ms !== null ? ` (${modelData.rtt_ms} ms)` : "";
                return name + rtt;
            }
            color: Colours.palette.m3onSurface
        }
    }
}
