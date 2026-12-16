import QtQuick

Item {
    id: root

    property bool checked: false

    signal toggled(bool checked)
    signal clicked

    implicitWidth: 52
    implicitHeight: 32
    activeFocusOnTab: enabled
    opacity: enabled ? 1.0 : 0.45

    Accessible.role: Accessible.CheckBox
    Accessible.name: "Toggle"
    Accessible.checked: checked

    function activate(): void {
        if (!enabled)
            return;
        const next = !checked;
        toggled(next);
        clicked();
    }

    Keys.onSpacePressed: event => {
        event.accepted = true;
        activate();
    }
    Keys.onReturnPressed: event => {
        event.accepted = true;
        activate();
    }

    StyledRect {
        id: track

        anchors.fill: parent
        radius: height / 2
        color: root.checked ? Theme.primary : Theme.surfaceHighest
        border.width: root.activeFocus ? 2 : (root.checked ? 0 : 2)
        border.color: root.activeFocus ? Theme.ink : Theme.outline

        Rectangle {
            id: thumb

            readonly property real targetSize: root.checked ? 24 : 16
            width: stateLayer.pressed ? 26 : targetSize
            height: width
            radius: width / 2
            y: (parent.height - height) / 2
            x: root.checked ? parent.width - width - 4 : (parent.height - width) / 2
            color: root.checked ? Theme.primaryInk : Theme.outline

            Behavior on x {
                VeyraAnim {
                    duration: Tokens.animFastSpatial
                    easing.bezierCurve: Tokens.curveExpressiveFastSpatial
                }
            }
            Behavior on width {
                VeyraAnim {
                    duration: Tokens.animFastEffects
                }
            }
            Behavior on color {
                VeyraColorAnim {}
            }
        }

        StateLayer {
            id: stateLayer

            radius: track.radius
            disabled: !root.enabled
            color: root.checked ? Theme.primaryInk : Theme.ink
            onClicked: root.activate()
        }
    }
}
