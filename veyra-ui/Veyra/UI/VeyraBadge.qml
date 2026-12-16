import QtQuick

StyledRect {
    id: root

    property string text: ""
    property string tone: "neutral" // neutral | info | success | warning | error

    readonly property color bgColor: {
        switch (tone) {
        case "info":
            return Theme.infoContainer;
        case "success":
            return Theme.withAlpha(Theme.success, 0.22);
        case "warning":
            return Theme.warningContainer;
        case "error":
            return Theme.withAlpha(Theme.error, 0.22);
        default:
            return Theme.surfaceHigh;
        }
    }

    readonly property color fgColor: {
        switch (tone) {
        case "info":
            return Theme.info;
        case "success":
            return Theme.success;
        case "warning":
            return Theme.warning;
        case "error":
            return Theme.error;
        default:
            return Theme.inkMuted;
        }
    }

    visible: text.length > 0
    color: bgColor
    radius: Tokens.radiusFull
    implicitWidth: label.implicitWidth + Tokens.spaceMedium * 1.5
    implicitHeight: Math.max(24, label.implicitHeight + Tokens.spaceExtraSmall * 2)

    Accessible.role: Accessible.StaticText
    Accessible.name: text

    VeyraText {
        id: label

        anchors.centerIn: parent
        text: root.text
        color: root.fgColor
        font.pointSize: Tokens.pointLabelSmall
        font.weight: Font.Medium
    }
}
