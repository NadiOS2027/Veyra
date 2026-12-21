// Modified for Veyra (2026-12-18): Real-time GPU GLSL volumetric Siri fluid plasma orb for Emily.
pragma ComponentBehavior: Bound

import QtQuick
import Caelestia.Shaders

Item {
    id: root

    property string state: "idle"
    property bool active: true
    property real hoverBoost: 0.0
    property real introProgress: 1.0
    property real audioLevel: 0.0

    readonly property bool isAlert: state === "error" || state === "awaiting_approval"
    readonly property bool isListening: state === "listening"
    readonly property bool isThinking: state === "thinking" || state === "transcribing" || state === "verifying"
    readonly property bool isSpeaking: state === "speaking"

    readonly property real targetEnergy: {
        if (isListening)
            return 1.0;
        if (isThinking)
            return 0.94;
        if (isSpeaking)
            return 0.90;
        if (isAlert)
            return 0.80;
        return Math.min(0.85, 0.56 + hoverBoost * 0.22);
    }

    readonly property real targetMode: {
        if (isAlert)
            return 4.0;
        if (isSpeaking)
            return 3.0;
        if (isThinking)
            return 2.0;
        if (isListening)
            return 1.0;
        return 0.0;
    }

    readonly property real timeScale: {
        if (isThinking)
            return 2.35;
        if (isListening || isSpeaking)
            return 1.85;
        return 1.15 + hoverBoost * 0.35;
    }

    property real shaderTime: 0.0
    property real smoothEnergy: targetEnergy
    property real smoothMode: targetMode
    property real smoothLevel: 0.0

    Behavior on smoothEnergy {
        NumberAnimation {
            duration: 320
            easing.type: Easing.OutCubic
        }
    }

    Behavior on smoothMode {
        NumberAnimation {
            duration: 300
            easing.type: Easing.OutCubic
        }
    }

    implicitWidth: 96
    implicitHeight: 96

    FrameAnimation {
        running: root.active && root.visible
        onTriggered: {
            const next = root.shaderTime + frameTime * root.timeScale;
            root.shaderTime = next > 6283.185 ? next - 6283.185 : next;

            // Asymmetric audio-meter envelope: snappy attack, silky release.
            const target = (root.isListening || root.isSpeaking)
                ? Math.max(0.0, Math.min(1.0, root.audioLevel))
                : 0.0;
            const rate = target > root.smoothLevel ? 18.0 : 7.5;
            const step = Math.min(1.0, frameTime * rate);
            root.smoothLevel = root.smoothLevel + (target - root.smoothLevel) * step;
        }
    }

    ShaderEffect {
        id: orbShader

        anchors.fill: parent
        blending: true

        property real uTime: root.shaderTime
        property real uEnergy: root.smoothEnergy
        property real uMode: root.smoothMode
        property real uIntro: root.introProgress
        property real uLevel: root.smoothLevel

        vertexShader: Shaders.passthrough
        fragmentShader: Shaders.emilyOrb
    }
}
