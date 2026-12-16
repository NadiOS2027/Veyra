import QtQuick
import QtQuick.Shapes
import qs.components
import qs.services
import qs.utils

Item {
    id: root

    readonly property real designWidth: 128
    readonly property real designHeight: 128

    property color primaryColour: Colours.palette.m3primary
    property color secondaryColour: Colours.palette.m3tertiary
    property alias topColour: root.primaryColour
    property alias bottomColour: root.secondaryColour
    property bool useNadiBrand: SysInfo.isNadiOs

    implicitWidth: designWidth
    implicitHeight: designHeight

    Behavior on primaryColour {
        CAnim {}
    }

    Behavior on secondaryColour {
        CAnim {}
    }

    Item {
        anchors.centerIn: parent
        width: root.designWidth
        height: root.designHeight
        scale: Math.min(root.width / width, root.height / height)
        transformOrigin: Item.Center

        Shape {
            id: nadiShape

            visible: root.useNadiBrand
            x: 0
            y: 0
            width: root.designWidth
            height: root.designHeight
            preferredRendererType: Shape.CurveRenderer

            ShapePath {
                fillColor: "transparent"
                strokeColor: root.primaryColour
                strokeWidth: 14
                capStyle: ShapePath.RoundCap
                joinStyle: ShapePath.RoundJoin

                PathSvg {
                    path: "M24 94 C24 44 58 24 64 64 C70 104 104 84 104 34"
                }
            }
        }

        Shape {
            id: veyraShape

            visible: !root.useNadiBrand
            x: 0
            y: -2
            width: root.designWidth
            height: root.designHeight
            preferredRendererType: Shape.CurveRenderer

            ShapePath {
                fillColor: root.primaryColour
                strokeColor: "transparent"

                PathSvg {
                    path: "M17.5 23h21.2c2.8 0 4.4 1.0 5.7 3.4l32.1 58.9c.8 1.5.7 3.0-.1 4.5l-8.8 16.1c-1.2 2.1-2.8 3.1-5.1 3.1h-3.2c-2.4 0-4.1-1.1-5.3-3.2L13.6 29.3c-1.9-3.5-.2-6.3 3.9-6.3Z"
                }
            }

            ShapePath {
                fillColor: root.secondaryColour
                strokeColor: "transparent"

                PathSvg {
                    path: "M90.5 23h19.9c4.0 0 5.9 2.8 3.9 6.3L84.8 81.5c-.9 1.6-3.1 1.6-4.0-.1L67.5 57.0c-.7-1.4-.7-2.8.1-4.2l15.7-25.6c1.7-2.8 3.6-4.2 7.2-4.2Z"
                }
            }
        }
    }
}
