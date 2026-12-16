// SPDX-License-Identifier: MIT
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Veyra.UI

Window {
    id: root

    required property string pinId
    property int pinWidth: 320
    property int pinHeight: 200
    property real zoomScale: 1.0

    width: Math.max(120, Math.round(pinWidth * zoomScale))
    height: Math.max(80, Math.round(pinHeight * zoomScale))
    visible: false
    flags: Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint
    color: "transparent"
    title: AppBridge.appTitle("Pinned Capture", "桌面贴图")

    readonly property bool zh: AppBridge.isChinese

    StyledRect {
        id: frame

        anchors.fill: parent
        radius: Tokens.radiusMedium
        color: Theme.surfaceLowest
        border.width: 2
        border.color: Theme.primary
        clip: true

        Image {
            anchors.fill: parent
            anchors.margins: 2
            source: "image://capture/" + root.pinId
            fillMode: Image.PreserveAspectFit
            smooth: true
            cache: false
        }

        MouseArea {
            id: dragArea

            anchors.fill: parent
            hoverEnabled: true
            acceptedButtons: Qt.LeftButton | Qt.RightButton

            onPressed: mouse => {
                if (mouse.button === Qt.LeftButton)
                    root.startSystemMove();
                else if (mouse.button === Qt.RightButton)
                    Capture.closePin(root.pinId);
            }

            onDoubleClicked: Capture.copyPinToClipboard(root.pinId)

            onWheel: wheel => {
                const factor = wheel.angleDelta.y > 0 ? 1.1 : 0.9;
                root.zoomScale = Math.max(0.35, Math.min(3.0, root.zoomScale * factor));
            }
        }

        StyledRect {
            visible: dragArea.containsMouse || actionRowHover.hovered
            anchors.top: parent.top
            anchors.right: parent.right
            anchors.margins: 8
            radius: Tokens.radiusFull
            color: Theme.withAlpha(Theme.surfaceContainer, 0.92)
            border.width: 1
            border.color: Theme.outlineVariant
            implicitWidth: actionRow.implicitWidth + 12
            implicitHeight: 36

            HoverHandler {
                id: actionRowHover
            }

            RowLayout {
                id: actionRow
                anchors.centerIn: parent
                spacing: 4

                VeyraIconButton {
                    size: 28
                    iconSize: Tokens.pointIconSmall
                    icon: "content_copy"
                    variant: "text"
                    onClicked: Capture.copyPinToClipboard(root.pinId)
                }
                VeyraIconButton {
                    size: 28
                    iconSize: Tokens.pointIconSmall
                    icon: "save"
                    variant: "text"
                    onClicked: Capture.savePinAs(root.pinId)
                }
                VeyraIconButton {
                    size: 28
                    iconSize: Tokens.pointIconSmall
                    icon: "close"
                    variant: "text"
                    onClicked: Capture.closePin(root.pinId)
                }
            }
        }
    }
}
