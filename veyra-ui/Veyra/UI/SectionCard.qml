import QtQuick
import QtQuick.Layouts

StyledRect {
    id: root

    property string title: ""
    property string subtitle: ""

    default property alias content: bodyCol.data

    Layout.fillWidth: true
    color: Theme.surfaceContainer
    radius: Tokens.radiusLarge
    border.width: 1
    border.color: Theme.outlineVariant
    implicitHeight: wrapper.implicitHeight + Tokens.spaceLarge * 2

    Accessible.role: Accessible.Pane
    Accessible.name: title

    ColumnLayout {
        id: wrapper

        anchors.fill: parent
        anchors.margins: Tokens.spaceLarge
        spacing: Tokens.spaceMedium

        ColumnLayout {
            visible: root.title.length > 0 || root.subtitle.length > 0
            Layout.fillWidth: true
            spacing: 2

            VeyraText {
                visible: root.title.length > 0
                text: root.title
                font.pointSize: Tokens.pointTitleMedium
                font.weight: Font.DemiBold
                color: Theme.ink
                Layout.fillWidth: true
            }

            VeyraText {
                visible: root.subtitle.length > 0
                text: root.subtitle
                font.pointSize: Tokens.pointLabelSmall
                color: Theme.inkMuted
                wrapMode: Text.WordWrap
                Layout.fillWidth: true
            }
        }

        ColumnLayout {
            id: bodyCol

            Layout.fillWidth: true
            spacing: Tokens.spaceSmall
        }
    }
}
