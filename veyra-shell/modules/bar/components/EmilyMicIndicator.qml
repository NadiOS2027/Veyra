// Modified for Veyra (2026-12-19): Unforgeable system-level Emily microphone listening indicator and one-click hard mute toggle (Phase 2).
pragma ComponentBehavior: Bound

import QtQuick
import Caelestia.Config
import Caelestia.Services
import qs.components
import qs.components.effects
import qs.services

StyledRect {
    id: root

    readonly property bool isRecording: NadiEmily.micActive
    readonly property bool isMuted: NadiEmily.micMuted
    readonly property bool isWakeStandby: !isRecording && !isMuted && NadiEmily.wakeActive

    implicitWidth: Tokens.sizes.bar.innerWidth
    implicitHeight: Tokens.sizes.bar.innerWidth
    radius: Tokens.rounding.full

    color: isRecording
        ? Colours.palette.m3error
        : isMuted
            ? Colours.tPalette.m3errorContainer
            : Colours.tPalette.m3surfaceContainerHigh

    StateLayer {
        radius: Tokens.rounding.full
        onClicked: NadiEmily.setMicMuted(!NadiEmily.micMuted)
    }

    MaterialIcon {
        id: micIcon

        anchors.centerIn: parent
        animate: true
        text: root.isMuted ? "mic_off" : (root.isRecording ? "mic" : "graphic_eq")
        color: root.isRecording
            ? Colours.palette.m3onError
            : root.isMuted
                ? Colours.palette.m3onErrorContainer
                : Colours.palette.m3primary
        fontStyle: Tokens.font.icon.medium
        fill: root.isRecording ? 1 : 0

        SequentialAnimation on opacity {
            running: root.isRecording
            loops: Animation.Infinite

            NumberAnimation {
                from: 1.0
                to: 0.65
                duration: 650
                easing.type: Easing.InOutSine
            }
            NumberAnimation {
                from: 0.65
                to: 1.0
                duration: 650
                easing.type: Easing.InOutSine
            }
        }
    }
}
