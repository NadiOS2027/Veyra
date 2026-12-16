pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Veyra.UI

ApplicationWindow {
    id: root

    readonly property int maxDialogHeight: 460
    readonly property int minDialogHeight: 220
    readonly property int computedHeight: Math.max(
        minDialogHeight,
        Math.min(maxDialogHeight, Math.ceil(mainLayout.implicitHeight + Tokens.spaceLargeIncreased * 2))
    )

    width: 460
    height: computedHeight
    minimumWidth: 360
    maximumWidth: 520
    minimumHeight: computedHeight
    maximumHeight: computedHeight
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
                PortalDialog.acceptConsent();
                event.accepted = true;
            }
        }

        ColumnLayout {
            id: mainLayout

            anchors.fill: parent
            anchors.margins: Tokens.spaceLargeIncreased
            spacing: Tokens.spaceLarge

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
                    text: "shield_person"
                    fill: 1.0
                    color: Theme.primaryContainerInk
                    font.pointSize: Tokens.pointIconMedium
                    opticalSize: 24
                }
            }

            VeyraText {
                Layout.fillWidth: true
                text: PortalDialog.title
                font.pointSize: Tokens.pointTitleMedium
                font.weight: Font.Bold
                wrapMode: Text.WordWrap
                maximumLineCount: 2
            }
        }

        StyledRect {
            Layout.fillWidth: true
            Layout.fillHeight: true
            implicitHeight: Math.max(76, Math.min(240, Math.ceil(bodyText.implicitHeight)) + Tokens.spaceLarge * 2)
            Layout.preferredHeight: implicitHeight
            radius: Tokens.radiusLarge
            color: Theme.surface
            clip: true

            Flickable {
                id: bodyFlick

                anchors.fill: parent
                anchors.margins: Tokens.spaceLarge
                contentWidth: width
                contentHeight: bodyText.implicitHeight
                interactive: contentHeight > height
                clip: true
                boundsBehavior: Flickable.StopAtBounds

                ScrollBar.vertical: ScrollBar {
                    policy: bodyFlick.contentHeight > bodyFlick.height ? ScrollBar.AsNeeded : ScrollBar.AlwaysOff
                }

                VeyraText {
                    id: bodyText

                    width: bodyFlick.width
                    height: Math.max(bodyFlick.height, implicitHeight)
                    text: PortalDialog.body
                    color: Theme.inkMuted
                    font.pointSize: Tokens.pointBodyMedium
                    wrapMode: Text.Wrap
                    verticalAlignment: Text.AlignVCenter
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: Tokens.spaceSmall

            Item {
                Layout.fillWidth: true
            }

            VeyraButton {
                text: root.t("Deny", "拒绝")
                variant: "text"
                onClicked: PortalDialog.cancel()
            }

            VeyraButton {
                icon: "check"
                text: root.t("Allow", "允许")
                variant: "filled"
                onClicked: PortalDialog.acceptConsent()
            }
        }
        }
    }
}
