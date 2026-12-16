import QtQuick

Text {
    id: root

    property bool animate: false

    renderType: Text.NativeRendering
    color: Theme.ink
    font.family: Tokens.fontSans
    font.pointSize: Tokens.pointBodyMedium

    Behavior on color {
        VeyraColorAnim {}
    }

    Behavior on text {
        enabled: root.animate
        SequentialAnimation {
            VeyraAnim {
                target: root
                property: "opacity"
                to: 0.0
                duration: Tokens.animFastEffects
                easing.bezierCurve: Tokens.curveExpressiveFastEffects
            }
            PropertyAction {}
            VeyraAnim {
                target: root
                property: "opacity"
                to: 1.0
                duration: Tokens.animFastEffects
                easing.bezierCurve: Tokens.curveExpressiveFastEffects
            }
        }
    }
}
