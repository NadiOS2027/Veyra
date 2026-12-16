import QtQuick

Text {
    id: root

    property real fill: 0.0
    property int grade: 0
    property real opticalSize: 24
    property int iconWeight: 400

    font.family: Tokens.fontIcons
    font.pointSize: Tokens.pointIconMedium
    font.variableAxes: ({
        "FILL": fill,
        "GRAD": grade,
        "opsz": opticalSize,
        "wght": iconWeight
    })
    color: Theme.ink
    verticalAlignment: Text.AlignVCenter
    horizontalAlignment: Text.AlignHCenter
    renderType: Text.NativeRendering
}
