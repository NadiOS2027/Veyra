import QtQuick

StyledRect {
    id: root

    property string icon: ""
    property real iconFill: 0.0
    property real iconSize: Tokens.pointIconMedium
    property string variant: "tonal" // filled | tonal | surface | text | outlined
    property int size: 40
    readonly property alias pressed: stateLayer.pressed
    readonly property alias hovered: stateLayer.hovered

    signal clicked

    implicitWidth: size
    implicitHeight: size
    radius: width / 2
    activeFocusOnTab: enabled
    opacity: enabled ? 1.0 : 0.42

    color: {
        switch (variant) {
        case "filled":
            return Theme.primary;
        case "surface":
            return Theme.surfaceHigh;
        case "outlined":
        case "text":
            return "transparent";
        default:
            return Theme.secondaryContainer;
        }
    }

    border.width: variant === "outlined" ? 1 : (activeFocus ? 2 : 0)
    border.color: activeFocus ? Theme.primary : (variant === "outlined" ? Theme.outlineVariant : "transparent")

    readonly property color iconColor: {
        switch (variant) {
        case "filled":
            return Theme.primaryInk;
        case "surface":
            return Theme.ink;
        case "outlined":
        case "text":
            return Theme.inkMuted;
        default:
            return Theme.secondaryContainerInk;
        }
    }

    Accessible.role: Accessible.Button
    Accessible.name: icon

    Keys.onSpacePressed: event => {
        if (root.enabled) {
            event.accepted = true;
            root.clicked();
        }
    }
    Keys.onReturnPressed: event => {
        if (root.enabled) {
            event.accepted = true;
            root.clicked();
        }
    }

    VeyraIcon {
        anchors.centerIn: parent
        text: root.icon
        fill: root.iconFill
        color: root.iconColor
        font.pointSize: root.iconSize
        opticalSize: Math.max(20, Math.min(48, Math.round(root.iconSize * 1.33)))
        scale: stateLayer.pressed ? 0.88 : 1.0

        Behavior on scale {
            VeyraAnim {
                duration: Tokens.animFastEffects
                easing.bezierCurve: Tokens.curveExpressiveFastEffects
            }
        }
    }

    StateLayer {
        id: stateLayer

        radius: root.radius
        topLeftRadius: root.radius
        topRightRadius: root.radius
        bottomLeftRadius: root.radius
        bottomRightRadius: root.radius
        disabled: !root.enabled
        color: root.iconColor
        onClicked: mouse => {
            if (mouse.button === Qt.LeftButton)
                root.clicked();
        }
    }
}
