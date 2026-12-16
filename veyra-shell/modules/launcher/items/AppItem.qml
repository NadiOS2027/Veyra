import QtQuick
import Quickshell
import Caelestia
import Caelestia.Config
import qs.components
import qs.services
import qs.utils
import qs.modules.launcher.services

Item {
    id: root

    required property var modelData
    required property ScreenState screenState

    implicitHeight: Tokens.sizes.launcher.itemHeight

    anchors.left: parent?.left
    anchors.right: parent?.right

    StateLayer {
        radius: Tokens.rounding.large
        onClicked: {
            Apps.launch(root.modelData);
            root.screenState.launcher = false;
        }
    }

    Item {
        anchors.fill: parent
        anchors.leftMargin: Tokens.padding.medium
        anchors.rightMargin: Tokens.padding.medium
        anchors.margins: Tokens.padding.small

        Item {
            id: icon

            readonly property string papirusSource: CUtils.resolvePapirusIcon(
                root.modelData?.icon ?? "",
                root.modelData?.id ?? "",
                root.modelData?.startupClass ?? "",
                !Colours.light
            )
            readonly property bool hasPapirusIcon: papirusSource.length > 0 && papirusImg.status !== Image.Error
            readonly property string fallbackGlyph: {
                const raw = (root.modelData?.name || root.modelData?.id || "?").trim();
                if (!raw.length)
                    return "?";
                const first = Array.from(raw)[0] ?? "?";
                return first.toUpperCase();
            }

            width: Math.round(parent.height * 0.8)
            height: width
            anchors.verticalCenter: parent.verticalCenter

            Image {
                id: papirusImg

                anchors.fill: parent
                asynchronous: true
                smooth: true
                mipmap: true
                fillMode: Image.PreserveAspectFit
                sourceSize.width: Math.ceil(icon.width * 2)
                sourceSize.height: Math.ceil(icon.height * 2)
                source: icon.papirusSource
                visible: icon.hasPapirusIcon
            }

            Rectangle {
                anchors.fill: parent
                radius: width / 2
                color: Colours.palette.m3primaryContainer
                border.width: 1
                border.color: Qt.alpha(Colours.palette.m3primary, 0.28)
                visible: !icon.hasPapirusIcon

                Behavior on color {
                    CAnim {}
                }

                Behavior on border.color {
                    CAnim {}
                }

                StyledText {
                    anchors.centerIn: parent
                    text: icon.fallbackGlyph
                    color: Colours.palette.m3onPrimaryContainer
                    font: Tokens.font.body.builders.large.size(Math.round(icon.width * 0.46)).weight(Font.DemiBold).build()
                }
            }
        }

        Item {
            anchors.left: icon.right
            anchors.leftMargin: Tokens.spacing.medium
            anchors.verticalCenter: icon.verticalCenter

            implicitWidth: parent.width - icon.width - favouriteIcon.width
            implicitHeight: name.implicitHeight + comment.implicitHeight

            StyledText {
                id: name

                text: root.modelData?.name ?? ""
                font: Tokens.font.body.medium
            }

            StyledText {
                id: comment

                text: (root.modelData?.comment || root.modelData?.genericName || root.modelData?.name) ?? ""
                font: Tokens.font.body.small
                color: Colours.palette.m3outline

                elide: Text.ElideRight
                width: root.width - icon.width - favouriteIcon.width - Tokens.rounding.extraLargeIncreased

                anchors.top: name.bottom
            }
        }

        Loader {
            id: favouriteIcon

            asynchronous: true
            anchors.verticalCenter: parent.verticalCenter
            anchors.right: parent.right
            active: root.modelData && Strings.testRegexList(GlobalConfig.launcher.favouriteApps, root.modelData.id)

            sourceComponent: MaterialIcon {
                text: "favorite"
                fill: 1
                color: Colours.palette.m3primary
            }
        }
    }
}
