pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts

Flow {
    id: root

    property var model: []
    property var currentValue: undefined

    signal selected(var value)

    spacing: Tokens.spaceSmall
    opacity: enabled ? 1.0 : 0.45

    Accessible.role: Accessible.List
    Accessible.name: "Selection"

    Repeater {
        model: root.model

        delegate: StyledRect {
            id: pill

            required property var modelData
            readonly property bool active: root.currentValue === modelData.value

            implicitWidth: itemRow.implicitWidth + Tokens.spaceLarge * 1.5
            implicitHeight: 34
            radius: Tokens.radiusFull
            activeFocusOnTab: root.enabled
            color: active ? Theme.primaryContainer : Theme.surfaceHigh
            border.width: activeFocus ? 2 : (active ? 1 : 0)
            border.color: activeFocus ? Theme.ink : (active ? Theme.primary : "transparent")

            Accessible.role: Accessible.RadioButton
            Accessible.name: modelData.label ?? String(modelData.value)
            Accessible.checked: active

            Keys.onSpacePressed: event => {
                if (root.enabled) {
                    event.accepted = true;
                    root.selected(pill.modelData.value);
                }
            }
            Keys.onReturnPressed: event => {
                if (root.enabled) {
                    event.accepted = true;
                    root.selected(pill.modelData.value);
                }
            }

            RowLayout {
                id: itemRow

                anchors.centerIn: parent
                spacing: Tokens.spaceExtraSmall

                VeyraIcon {
                    visible: pill.active
                    text: "check"
                    font.pointSize: Tokens.pointIconSmall
                    opticalSize: 20
                    color: Theme.primaryContainerInk
                }

                VeyraText {
                    text: pill.modelData.label ?? String(pill.modelData.value)
                    color: pill.active ? Theme.primaryContainerInk : Theme.ink
                    font.pointSize: Tokens.pointBodySmall
                    font.weight: pill.active ? Font.DemiBold : Font.Normal
                }
            }

            StateLayer {
                radius: pill.radius
                disabled: !root.enabled
                color: pill.active ? Theme.primaryContainerInk : Theme.ink
                onClicked: mouse => {
                    if (mouse.button === Qt.LeftButton)
                        root.selected(pill.modelData.value);
                }
            }
        }
    }
}
