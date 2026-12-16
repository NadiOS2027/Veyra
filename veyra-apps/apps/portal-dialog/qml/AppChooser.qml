pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Veyra.UI

ApplicationWindow {
    id: root

    readonly property int choiceCount: PortalDialog.choices.length
    readonly property int visibleRows: Math.min(5, Math.max(1, choiceCount))
    readonly property int computedHeight: Math.min(560, Math.max(280, 212 + visibleRows * 64))

    width: 480
    height: computedHeight
    minimumWidth: 400
    maximumWidth: 560
    minimumHeight: 260
    maximumHeight: 580
    visible: true
    color: Theme.surfaceLow
    title: PortalDialog.title

    Behavior on color {
        VeyraColorAnim {}
    }

    Binding {
        target: Theme
        property: "palette"
        value: AppBridge.palette
    }
    Binding {
        target: Theme
        property: "darkMode"
        value: AppBridge.darkMode
    }
    Binding {
        target: Theme
        property: "accentColor"
        value: AppBridge.accentColor
    }

    function t(en: string, zh: string): string {
        return AppBridge.trBi(en, zh);
    }

    function moveSelection(delta: int): void {
        const n = PortalDialog.choices.length;
        if (n <= 0)
            return;
        let curIdx = -1;
        for (let i = 0; i < n; ++i) {
            if (String(PortalDialog.choices[i].id) === PortalDialog.selectedId) {
                curIdx = i;
                break;
            }
        }
        const nextIdx = curIdx < 0
            ? (delta > 0 ? 0 : n - 1)
            : Math.max(0, Math.min(n - 1, curIdx + delta));
        PortalDialog.selectedId = String(PortalDialog.choices[nextIdx].id);
        choiceList.positionViewAtIndex(nextIdx, ListView.Contain);
    }

    onClosing: close => {
        close.accepted = true;
        PortalDialog.cancel();
    }
    onActiveChanged: {
        if (active)
            keyScope.forceActiveFocus();
    }

    FocusScope {
        id: keyScope

        anchors.fill: parent
        focus: true
        Component.onCompleted: forceActiveFocus()

        Keys.onPressed: event => {
            if (event.key === Qt.Key_Escape) {
                PortalDialog.cancel();
                event.accepted = true;
            } else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
                if (PortalDialog.selectedId.length > 0)
                    PortalDialog.acceptChoice(PortalDialog.selectedId);
                event.accepted = true;
            } else if (event.key === Qt.Key_Up) {
                root.moveSelection(-1);
                event.accepted = true;
            } else if (event.key === Qt.Key_Down) {
                root.moveSelection(1);
                event.accepted = true;
            }
        }

        ColumnLayout {
            anchors.fill: parent
            anchors.margins: Tokens.spaceLargeIncreased
            spacing: Tokens.spaceLarge

        // Material 3 Expressive dialog header
        RowLayout {
            Layout.fillWidth: true
            spacing: Tokens.spaceMedium

            StyledRect {
                implicitWidth: 44
                implicitHeight: 44
                radius: Tokens.radiusFull
                color: Theme.primaryContainer

                VeyraIcon {
                    anchors.centerIn: parent
                    text: "open_in_new"
                    fill: 1.0
                    color: Theme.primaryContainerInk
                    font.pointSize: Tokens.pointIconMedium
                    opticalSize: 24
                }
            }

            ColumnLayout {
                Layout.fillWidth: true
                spacing: 2

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Tokens.spaceSmall

                    VeyraText {
                        Layout.fillWidth: true
                        text: PortalDialog.title
                        font.pointSize: Tokens.pointTitleMedium
                        font.weight: Font.Bold
                        elide: Text.ElideRight
                    }

                    VeyraBadge {
                        visible: PortalDialog.contentType.length > 0
                        text: PortalDialog.contentType
                        tone: "info"
                    }
                }

                VeyraText {
                    Layout.fillWidth: true
                    text: PortalDialog.subtitle
                    color: Theme.inkMuted
                    font.pointSize: Tokens.pointBodySmall
                    wrapMode: Text.WordWrap
                    maximumLineCount: 2
                    elide: Text.ElideRight
                }
            }
        }

        // Application list card container
        StyledRect {
            Layout.fillWidth: true
            Layout.fillHeight: true
            radius: Tokens.radiusLarge
            color: Theme.surface

            ListView {
                id: choiceList

                anchors.fill: parent
                anchors.margins: Tokens.spaceSmall
                spacing: Tokens.spaceExtraSmall
                clip: true
                model: PortalDialog.choices

                delegate: ConnectedCard {
                    id: appRow

                    required property var modelData
                    required property int index

                    readonly property string appId: String(modelData.id || "")
                    readonly property bool hasIcon: Boolean(modelData.hasIcon)
                    readonly property string iconName: String(modelData.iconName || "")

                    width: choiceList.width
                    height: 60
                    first: index === 0
                    last: index === PortalDialog.choices.length - 1
                    selected: PortalDialog.selectedId === appId
                    normalColor: Theme.surfaceContainer
                    selectedColor: Theme.primaryContainer
                    rippleColor: selected ? Theme.primaryContainerInk : Theme.ink
                    onClicked: PortalDialog.selectedId = appId
                    onDoubleClicked: {
                        PortalDialog.selectedId = appId;
                        PortalDialog.acceptChoice(appId);
                    }

                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: Tokens.spaceMedium
                        anchors.rightMargin: Tokens.spaceMedium
                        spacing: Tokens.spaceMedium

                        StyledRect {
                            implicitWidth: 38
                            implicitHeight: 38
                            radius: Tokens.radiusMedium
                            color: appRow.selected ? Theme.primary : Theme.surfaceHigh

                            Image {
                                id: appIconImg

                                anchors.centerIn: parent
                                width: 26
                                height: 26
                                sourceSize.width: 48
                                sourceSize.height: 48
                                smooth: true
                                asynchronous: false
                                visible: status === Image.Ready
                                source: appRow.hasIcon
                                    ? ("image://appicon/" + encodeURIComponent(appRow.iconName))
                                    : ""
                            }

                            VeyraIcon {
                                anchors.centerIn: parent
                                visible: appIconImg.status !== Image.Ready
                                text: "apps"
                                color: appRow.selected ? Theme.primaryInk : Theme.inkMuted
                                font.pointSize: Tokens.pointIconMedium
                                opticalSize: 20
                            }
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 1

                            VeyraText {
                                Layout.fillWidth: true
                                text: String(appRow.modelData.name || appRow.appId)
                                color: appRow.selected ? Theme.primaryContainerInk : Theme.ink
                                font.pointSize: Tokens.pointBodyMedium
                                font.weight: appRow.selected ? Font.DemiBold : Font.Medium
                                elide: Text.ElideRight
                            }

                            VeyraText {
                                Layout.fillWidth: true
                                text: String(appRow.modelData.description || appRow.appId)
                                color: appRow.selected ? Theme.primaryContainerInk : Theme.inkMuted
                                opacity: appRow.selected ? 0.85 : 1.0
                                font.pointSize: Tokens.pointLabelSmall
                                elide: Text.ElideRight
                            }
                        }

                        VeyraIcon {
                            visible: appRow.selected
                            text: "check_circle"
                            fill: 1.0
                            color: Theme.primary
                            font.pointSize: Tokens.pointIconMedium
                            opticalSize: 22
                        }
                    }
                }

                VeyraText {
                    anchors.centerIn: parent
                    visible: PortalDialog.choices.length === 0
                    text: root.t("No compatible applications available", "暂无可用的兼容应用程序")
                    color: Theme.inkMuted
                    font.pointSize: Tokens.pointBodyMedium
                }
            }
        }

        // Bottom Material 3 action buttons
        RowLayout {
            Layout.fillWidth: true
            spacing: Tokens.spaceSmall

            Item {
                Layout.fillWidth: true
            }

            VeyraButton {
                text: root.t("Cancel", "取消")
                variant: "text"
                onClicked: PortalDialog.cancel()
            }

            VeyraButton {
                icon: "open_in_new"
                text: root.t("Open", "打开")
                variant: "filled"
                enabled: PortalDialog.selectedId.length > 0
                onClicked: PortalDialog.acceptChoice(PortalDialog.selectedId)
            }
        }
        }
    }
}
