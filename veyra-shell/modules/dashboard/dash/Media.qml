// Modified for Veyra (2026-12-05): Remove decorative Bongo Cat GIF and vertically center media controls for clean M3 alignment.
pragma ComponentBehavior: Bound

import QtQuick
import Caelestia.Components
import Caelestia.Config
import Caelestia.I18n
import qs.components
import qs.components.controls
import qs.components.widgets
import qs.services

Item {
    id: root

    property real playerProgress: {
        const active = Players.active;
        return active?.length ? (active.position % active.length) / active.length : 0;
    }

    readonly property real arcCoverGap: Tokens.spacing.extraSmall

    anchors.top: parent.top
    anchors.bottom: parent.bottom
    implicitWidth: Tokens.sizes.dashboard.mediaWidth

    Behavior on playerProgress {
        Anim {
            type: Anim.StandardLarge
        }
    }

    Timer {
        running: Players.active?.isPlaying ?? false
        interval: GlobalConfig.dashboard.mediaUpdateInterval
        triggeredOnStart: true
        repeat: true
        onTriggered: Players.active?.positionChanged()
    }

    Item {
        id: contentStack

        anchors.left: parent.left
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        implicitWidth: root.implicitWidth
        implicitHeight: controls.y + controls.implicitHeight + Tokens.padding.large

        CircularProgress {
            id: prog

            anchors.centerIn: cover
            implicitSize: cover.width + root.arcCoverGap + thickness * 2

            fgColour: Colours.palette.m3primary
            strokeWidth: Tokens.sizes.dashboard.mediaProgressThickness
            startAngle: -90 - sweepAngle / 2
            sweepAngle: Tokens.sizes.dashboard.mediaProgressSweep
            value: root.playerProgress

            wavy: true
            waveFrequency: 8
            waveDuration: 2000
            wavePaused: !Players.active?.isPlaying
        }

        CoverArt {
            id: cover

            anchors.top: parent.top
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.margins: Tokens.padding.medium + root.arcCoverGap + prog.thickness
            implicitHeight: width
        }

        StyledText {
            id: title

            anchors.top: cover.bottom
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.topMargin: Tokens.spacing.medium

            animate: true
            horizontalAlignment: Text.AlignHCenter
            text: (Players.active?.trackTitle ?? Tr.tr("No media")) || Tr.tr("Unknown title")
            color: Colours.palette.m3primary
            font: Tokens.font.title.small

            width: root.implicitWidth - Tokens.padding.extraLargeIncreased
            elide: Text.ElideRight
        }

        StyledText {
            id: album

            anchors.top: title.bottom
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.topMargin: Tokens.spacing.small

            animate: true
            horizontalAlignment: Text.AlignHCenter
            text: (Players.active?.trackAlbum ?? Tr.tr("No media")) || Tr.tr("Unknown album")
            color: Colours.palette.m3outline
            font: Tokens.font.body.small

            width: root.implicitWidth - Tokens.padding.extraLargeIncreased
            elide: Text.ElideRight
        }

        StyledText {
            id: artist

            anchors.top: album.bottom
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.topMargin: Tokens.spacing.small

            animate: true
            horizontalAlignment: Text.AlignHCenter
            text: (Players.active?.trackArtist ?? Tr.tr("No media")) || Tr.tr("Unknown artist")
            color: Colours.palette.m3secondary

            width: root.implicitWidth - Tokens.padding.extraLargeIncreased
            elide: Text.ElideRight
        }

        ButtonRow {
            id: controls

            anchors.top: artist.bottom
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.topMargin: Tokens.spacing.medium
            anchors.margins: Tokens.padding.large

            spacing: Tokens.spacing.extraSmall

            IconButton {
                type: IconButton.Tonal
                icon: "skip_previous"
                isRound: true
                shapeMorph: true
                disabled: !Players.active?.canGoPrevious
                onClicked: Players.active?.previous()
            }

            IconButton {
                fillWidth: true
                icon: Players.active?.isPlaying ? "pause" : "play_arrow"
                isRound: true
                shapeMorph: true
                checked: Players.active?.isPlaying ?? false
                disabled: !Players.active?.canTogglePlaying
                onClicked: Players.active?.togglePlaying()
            }

            IconButton {
                type: IconButton.Tonal
                icon: "skip_next"
                isRound: true
                shapeMorph: true
                disabled: !Players.active?.canGoNext
                onClicked: Players.active?.next()
            }
        }
    }
}
