import QtQuick
import QtQuick.Layouts

StyledRect {
    id: root

    property string text: ""
    property string icon: ""
    property string variant: "tonal" // filled | tonal | outlined | text
    property real baseRadius: Tokens.radiusFull
    readonly property alias pressed: stateLayer.pressed

    signal clicked

    implicitWidth: row.implicitWidth + Tokens.spaceLarge * 2
    implicitHeight: 42
    radius: stateLayer.pressed && baseRadius >= Tokens.radiusLarge ? Tokens.radiusMedium : baseRadius
    activeFocusOnTab: enabled
    opacity: enabled ? 1.0 : 0.45

    Behavior on radius {
        VeyraAnim {
            duration: Tokens.animFastEffects
            easing.bezierCurve: Tokens.curveExpressiveFastEffects
        }
    }

    color: {
        switch (variant) {
        case "filled":
            return Theme.primary;
        case "outlined":
        case "text":
            return "transparent";
        default:
            return Theme.secondaryContainer;
        }
    }

    border.width: variant === "outlined" ? 1 : (activeFocus ? 2 : 0)
    border.color: activeFocus ? Theme.primary : (variant === "outlined" ? Theme.outlineVariant : "transparent")

    readonly property color contentColor: {
        switch (variant) {
        case "filled":
            return Theme.primaryInk;
        case "outlined":
        case "text":
            return Theme.primary;
        default:
            return Theme.secondaryContainerInk;
        }
    }

    Accessible.role: Accessible.Button
    Accessible.name: text.length > 0 ? text : icon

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

    RowLayout {
        id: row

        anchors.centerIn: parent
        spacing: Tokens.spaceSmall

        VeyraIcon {
            visible: root.icon.length > 0
            text: root.icon
            color: root.contentColor
            font.pointSize: Tokens.pointIconSmall
            opticalSize: 20
        }

        VeyraText {
            visible: root.text.length > 0
            text: root.text
            color: root.contentColor
            font.pointSize: Tokens.pointLabelLarge
            font.weight: Font.DemiBold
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
        color: root.contentColor
        onClicked: mouse => {
            if (mouse.button === Qt.LeftButton)
                root.clicked();
        }
    }
}
