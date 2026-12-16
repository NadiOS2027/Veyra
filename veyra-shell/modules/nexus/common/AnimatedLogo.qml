pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Effects
import qs.components
import qs.services

Item {
    id: root

    property real blurAmount: skipIntroAnimation ? 0.0 : 0.6
    property bool skipIntroAnimation: false

    signal animationCompleted

    implicitWidth: 108
    implicitHeight: 108

    Logo {
        id: logo

        anchors.fill: parent
        transformOrigin: Item.Center
        scale: root.skipIntroAnimation ? 1.0 : 0.78
        opacity: root.skipIntroAnimation ? 1.0 : 0.0

        layer.enabled: root.blurAmount > 0
        layer.effect: MultiEffect {
            blurEnabled: true
            blur: root.blurAmount
            blurMax: 32
        }
    }

    ParallelAnimation {
        running: !root.skipIntroAnimation
        onFinished: root.animationCompleted()

        NumberAnimation {
            target: logo
            property: "scale"
            from: 0.78
            to: 1.0
            duration: 550
            easing.type: Easing.OutCubic
        }

        NumberAnimation {
            target: logo
            property: "opacity"
            from: 0.0
            to: 1.0
            duration: 450
            easing.type: Easing.OutQuad
        }

        NumberAnimation {
            target: root
            property: "blurAmount"
            from: 0.6
            to: 0.0
            duration: 550
            easing.type: Easing.OutCubic
        }
    }
}
