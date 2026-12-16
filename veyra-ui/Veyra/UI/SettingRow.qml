import QtQuick
import QtQuick.Layouts

Item {
    id: root

    property string icon: ""
    property string title: ""
    property string description: ""
    property string badgeText: ""
    property string badgeTone: "neutral"

    default property alias control: controlBox.data

    implicitHeight: Math.max(48, row.implicitHeight + Tokens.spaceSmall * 2)
    Layout.fillWidth: true

    Accessible.role: Accessible.Grouping
    Accessible.name: title

    RowLayout {
        id: row

        anchors.fill: parent
        anchors.topMargin: Tokens.spaceSmall
        anchors.bottomMargin: Tokens.spaceSmall
        spacing: Tokens.spaceLarge

        VeyraIcon {
            visible: root.icon.length > 0
            text: root.icon
            color: Theme.primary
            font.pointSize: Tokens.pointIconMedium
            Layout.alignment: Qt.AlignVCenter
        }

        ColumnLayout {
            Layout.fillWidth: true
            Layout.alignment: Qt.AlignVCenter
            spacing: 2

            RowLayout {
                Layout.fillWidth: true
                spacing: Tokens.spaceSmall

                VeyraText {
                    text: root.title
                    font.pointSize: Tokens.pointBodyMedium
                    font.weight: Font.Medium
                    color: Theme.ink
                    wrapMode: Text.WordWrap
                    Layout.fillWidth: true
                }

                VeyraBadge {
                    visible: root.badgeText.length > 0
                    text: root.badgeText
                    tone: root.badgeTone
                }
            }

            VeyraText {
                visible: root.description.length > 0
                text: root.description
                font.pointSize: Tokens.pointLabelSmall
                color: Theme.inkMuted
                wrapMode: Text.WordWrap
                Layout.fillWidth: true
            }
        }

        RowLayout {
            id: controlBox

            Layout.alignment: Qt.AlignVCenter | Qt.AlignRight
            spacing: Tokens.spaceSmall
        }
    }
}
