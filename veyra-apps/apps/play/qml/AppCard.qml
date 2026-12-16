pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Veyra.UI

StyledRect {
    id: root

    property string canonicalKey: ""
    property string appName: ""
    property string appSummary: ""
    property string iconSource: ""
    property string fallbackIconName: ""
    property string primaryOriginLabel: ""
    property string primaryVersion: ""
    property bool hasFlatpak: false
    property bool hasLinyaps: false
    property bool isMultiSource: false
    property bool nadiOptimized: false
    property bool isInstalled: false
    property bool hasUpdate: false
    property bool compact: false

    signal activated(string canonicalKey)

    function t(en: string, zh: string): string {
        return AppBridge.trBi(en, zh);
    }

    implicitHeight: compact ? 168 : 184
    clip: true
    radius: Tokens.radiusLarge
    color: stateLayer.hovered ? Theme.surfaceHigh : Theme.surfaceContainer
    border.width: 1
    border.color: stateLayer.hovered ? Theme.withAlpha(Theme.primary, 0.5) : Theme.outlineVariant

    Behavior on color {
        VeyraColorAnim {}
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: Tokens.spaceMedium
        spacing: Tokens.spaceSmall

        RowLayout {
            Layout.fillWidth: true
            spacing: Tokens.spaceMedium

            AppIcon {
                iconSource: root.iconSource
                fallbackIconName: root.fallbackIconName
                appName: root.appName
                size: 52
            }

            ColumnLayout {
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                spacing: 4

                VeyraText {
                    Layout.fillWidth: true
                    text: root.appName
                    color: Theme.ink
                    font.pointSize: Tokens.pointTitleSmall
                    font.weight: Font.DemiBold
                    elide: Text.ElideRight
                    maximumLineCount: 1
                }

                Flow {
                    Layout.fillWidth: true
                    spacing: 4

                    VeyraBadge {
                        visible: root.hasUpdate
                        text: root.t("Update", "可更新")
                        tone: "warning"
                    }
                    VeyraBadge {
                        visible: !root.hasUpdate && root.isInstalled
                        text: root.t("Installed", "已安装")
                        tone: "success"
                    }
                    VeyraBadge {
                        visible: root.nadiOptimized
                        text: root.t("Nadi", "Nadi 优化")
                        tone: "success"
                    }
                    VeyraBadge {
                        visible: root.hasFlatpak
                        text: "Flatpak"
                        tone: "info"
                    }
                    VeyraBadge {
                        visible: root.hasLinyaps
                        text: root.t("Linyaps", "玲珑")
                        tone: "neutral"
                    }
                }
            }
        }

        VeyraText {
            Layout.fillWidth: true
            Layout.fillHeight: true
            text: root.appSummary.length > 0 ? root.appSummary : root.canonicalKey
            color: Theme.inkMuted
            font.pointSize: Tokens.pointBodySmall
            wrapMode: Text.WordWrap
            elide: Text.ElideRight
            maximumLineCount: 2
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: Tokens.spaceSmall

            VeyraText {
                Layout.fillWidth: true
                text: root.isMultiSource
                    ? root.t("Multiple sources available", "可选多个来源")
                    : root.primaryOriginLabel
                color: root.isMultiSource ? Theme.primary : Theme.inkMuted
                font.pointSize: Tokens.pointLabelSmall
                font.weight: root.isMultiSource ? Font.DemiBold : Font.Normal
                elide: Text.ElideRight
            }

            VeyraText {
                visible: root.primaryVersion.length > 0
                text: root.primaryVersion
                color: Theme.inkMuted
                font.pointSize: Tokens.pointLabelSmall
                elide: Text.ElideRight
                Layout.maximumWidth: 96
            }
        }
    }

    StateLayer {
        id: stateLayer
        radius: root.radius
        color: Theme.ink
        onClicked: mouse => {
            if (mouse.button === Qt.LeftButton)
                root.activated(root.canonicalKey);
        }
    }
}
