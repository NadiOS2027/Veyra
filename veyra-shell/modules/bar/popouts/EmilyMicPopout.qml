// Modified for Veyra (2026-12-19): Hover popout for Emily system-bar microphone indicator and one-click hard mute (Phase 2).
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Caelestia.Config
import Caelestia.I18n
import Caelestia.Services
import qs.components
import qs.components.controls
import qs.services
import qs.modules.nexus

ColumnLayout {
    id: root

    implicitWidth: 236
    spacing: Tokens.spacing.small

    StyledText {
        Layout.fillWidth: true
        text: Tr.tr("Emily Microphone")
        font: Tokens.font.title.small
    }

    StyledText {
        Layout.fillWidth: true
        text: {
            if (NadiEmily.micMuted)
                return Tr.tr("Hard-muted (audio capture cut off)");
            if (NadiEmily.micActive)
                return Tr.tr("Actively listening for voice command...");
            if (NadiEmily.wakeActive)
                return NadiEmily.aecActive
                    ? Tr.tr("Local wake standby (WebRTC AEC active)")
                    : Tr.tr("Local wake standby (CPU VAD + KWS)");
            return Tr.tr("Microphone idle");
        }
        color: NadiEmily.micActive || NadiEmily.micMuted
            ? Colours.palette.m3error
            : Colours.palette.m3onSurfaceVariant
        font: Tokens.font.body.small
        wrapMode: Text.WordWrap
    }

    IconTextButton {
        Layout.fillWidth: true
        text: NadiEmily.micMuted ? Tr.tr("Unmute Emily Mic") : Tr.tr("Hard Mute Mic")
        icon: NadiEmily.micMuted ? "mic" : "mic_off"
        type: NadiEmily.micMuted ? IconTextButton.Filled : IconTextButton.Tonal
        onClicked: NadiEmily.setMicMuted(!NadiEmily.micMuted)
    }

    IconTextButton {
        Layout.fillWidth: true
        text: Tr.tr("Emily Settings")
        icon: "tune"
        type: IconTextButton.Tonal
        onClicked: WindowFactory.create(null, { page: "emily" })
    }
}
