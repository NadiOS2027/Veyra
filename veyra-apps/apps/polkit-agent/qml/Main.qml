pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Veyra.UI

ApplicationWindow {
    id: root

    property bool showDetails: false
    property bool revealPassword: false

    readonly property int maxDialogHeight: 620
    readonly property int minDialogHeight: 280
    readonly property int computedHeight: Math.max(
        minDialogHeight,
        Math.min(maxDialogHeight, Math.ceil(mainLayout.implicitHeight + Tokens.spaceLargeIncreased * 2))
    )

    width: 480
    height: computedHeight
    minimumWidth: 420
    maximumWidth: 560
    minimumHeight: computedHeight
    maximumHeight: computedHeight
    visible: Agent.active
    color: Theme.surfaceLow
    title: AppBridge.trBi("Authentication Required", "需要管理员授权")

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

    Connections {
        target: Agent

        function onRequestStateChanged(): void {
            if (Agent.active) {
                root.showDetails = false;
                root.revealPassword = false;
                secretInput.text = "";
                root.raise();
                root.requestActivate();
                focusTimer.restart();
            } else {
                secretInput.text = "";
            }
        }

        function onFeedbackChanged(): void {
            if (Agent.errorMessage.length > 0 && Agent.active) {
                secretInput.selectAll();
                secretInput.forceActiveFocus();
            }
        }
    }

    Timer {
        id: focusTimer

        interval: 60
        repeat: false
        onTriggered: {
            root.requestActivate();
            secretInput.forceActiveFocus();
        }
    }

    onActiveChanged: {
        if (active && Agent.active)
            secretInput.forceActiveFocus();
    }

    onClosing: close => {
        if (Agent.active) {
            close.accepted = false;
            Agent.cancel();
        }
    }

    ColumnLayout {
        id: mainLayout

        anchors.fill: parent
        anchors.margins: Tokens.spaceLargeIncreased
        spacing: Tokens.spaceMedium

        // Header with shield badge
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
                    text: "admin_panel_settings"
                    fill: 1.0
                    color: Theme.primaryContainerInk
                    font.pointSize: Tokens.pointIconMedium
                    opticalSize: 24
                }
            }

            ColumnLayout {
                Layout.fillWidth: true
                spacing: 2

                VeyraText {
                    Layout.fillWidth: true
                    text: AppBridge.trBi("Authentication Required", "需要管理员授权")
                    font.pointSize: Tokens.pointTitleMedium
                    font.weight: Font.Bold
                }

                VeyraText {
                    Layout.fillWidth: true
                    text: Agent.actionId
                    font.pointSize: Tokens.pointLabelSmall
                    font.family: Tokens.fontMono
                    color: Theme.inkMuted
                    elide: Text.ElideRight
                }
            }
        }

        // Message & Credential card
        StyledRect {
            Layout.fillWidth: true
            Layout.fillHeight: true
            implicitHeight: Math.ceil(cardCol.implicitHeight) + Tokens.spaceLarge * 2
            Layout.preferredHeight: implicitHeight
            Layout.minimumHeight: Math.min(implicitHeight, 180)
            radius: Tokens.radiusLarge
            color: Theme.surface
            clip: true

            Flickable {
                id: cardFlick

                anchors.fill: parent
                anchors.margins: Tokens.spaceLarge
                contentWidth: width
                contentHeight: cardCol.implicitHeight
                interactive: contentHeight > height
                clip: true
                boundsBehavior: Flickable.StopAtBounds

                ScrollBar.vertical: ScrollBar {
                    policy: cardFlick.contentHeight > cardFlick.height ? ScrollBar.AsNeeded : ScrollBar.AlwaysOff
                }

                ColumnLayout {
                    id: cardCol

                    width: cardFlick.width
                    spacing: Tokens.spaceMedium

                    Item {
                        Layout.fillWidth: true
                        implicitHeight: Math.min(144, Math.ceil(messageText.implicitHeight))
                        Layout.preferredHeight: implicitHeight
                        Layout.minimumHeight: implicitHeight
                        clip: true

                        Flickable {
                            id: messageFlick

                            anchors.fill: parent
                            contentWidth: width
                            contentHeight: messageText.implicitHeight
                            interactive: contentHeight > height
                            clip: true
                            boundsBehavior: Flickable.StopAtBounds

                            ScrollBar.vertical: ScrollBar {
                                policy: messageFlick.contentHeight > messageFlick.height ? ScrollBar.AsNeeded : ScrollBar.AlwaysOff
                            }

                            VeyraText {
                                id: messageText

                                width: messageFlick.width
                                text: Agent.message.length > 0
                                    ? Agent.message
                                    : AppBridge.trBi("An application is attempting to perform a privileged action.", "一个程序正试图执行需要管理员权限的操作。")
                                font.pointSize: Tokens.pointBodyMedium
                                wrapMode: Text.Wrap
                                color: Theme.ink
                            }
                        }
                    }

                    // Identity selector when multiple admin users exist
                    RowLayout {
                        visible: Agent.identities.length > 1
                        Layout.fillWidth: true
                        spacing: Tokens.spaceMedium

                        VeyraText {
                            text: AppBridge.trBi("User", "授权用户")
                            font.pointSize: Tokens.pointBodySmall
                            color: Theme.inkMuted
                        }

                        VeyraSelect {
                            Layout.fillWidth: true
                            model: Agent.identities.map(item => ({
                                label: item.displayName,
                                value: item.index
                            }))
                            currentValue: Agent.selectedIdentityIndex
                            onSelected: val => { Agent.selectedIdentityIndex = Number(val); }
                        }
                    }

                    // Single user identity pill + prompt label
                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 6

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: Tokens.spaceSmall

                            VeyraText {
                                text: Agent.promptLabel.length > 0
                                    ? Agent.promptLabel
                                    : AppBridge.trBi("Password", "密码")
                                font.pointSize: Tokens.pointLabelMedium
                                font.weight: Font.Medium
                                color: Theme.ink
                            }

                            Item { Layout.fillWidth: true }

                            VeyraText {
                                visible: Agent.identities.length === 1
                                text: Agent.identities.length === 1 ? Agent.identities[0].displayName : ""
                                font.pointSize: Tokens.pointLabelSmall
                                color: Theme.inkMuted
                            }
                        }

                        StyledRect {
                            Layout.fillWidth: true
                            implicitHeight: 42
                            Layout.preferredHeight: 42
                            Layout.minimumHeight: 42
                            radius: Tokens.radiusSmall
                            color: Theme.surfaceLowest
                            border.width: secretInput.activeFocus ? 2 : 1
                            border.color: Agent.errorMessage.length > 0
                                ? Theme.error
                                : (secretInput.activeFocus ? Theme.primary : Theme.outlineVariant)

                            RowLayout {
                                anchors.fill: parent
                                anchors.leftMargin: Tokens.spaceMedium
                                anchors.rightMargin: 6
                                spacing: 4

                                TextInput {
                                    id: secretInput

                                    Layout.fillWidth: true
                                    Layout.fillHeight: true
                                    verticalAlignment: TextInput.AlignVCenter
                                    echoMode: (Agent.echoOn || root.revealPassword) ? TextInput.Normal : TextInput.Password
                                    enabled: !Agent.authenticating
                                    focus: true
                                    activeFocusOnTab: true
                                    color: Theme.ink
                                    font.family: Tokens.fontSans
                                    font.pointSize: Tokens.pointBodySmall
                                    selectByMouse: true
                                    Keys.onPressed: event => {
                                        if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
                                            Agent.submitResponse(secretInput.text);
                                            event.accepted = true;
                                        } else if (event.key === Qt.Key_Escape) {
                                            Agent.cancel();
                                            event.accepted = true;
                                        }
                                    }
                                }

                                VeyraIconButton {
                                    visible: !Agent.echoOn
                                    icon: root.revealPassword ? "visibility_off" : "visibility"
                                    size: 30
                                    onClicked: {
                                        root.revealPassword = !root.revealPassword;
                                        secretInput.forceActiveFocus();
                                    }
                                }
                            }
                        }
                    }

                    VeyraText {
                        visible: Agent.errorMessage.length > 0
                        Layout.fillWidth: true
                        text: Agent.errorMessage
                        color: Theme.error
                        font.pointSize: Tokens.pointLabelSmall
                        wrapMode: Text.Wrap
                    }

                    // Collapsible Polkit details
                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 4

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 4

                            MouseArea {
                                Layout.preferredWidth: detailsToggleRow.implicitWidth
                                Layout.preferredHeight: 24
                                cursorShape: Qt.PointingHandCursor
                                onClicked: root.showDetails = !root.showDetails

                                RowLayout {
                                    id: detailsToggleRow

                                    anchors.verticalCenter: parent.verticalCenter
                                    spacing: 4

                                    VeyraIcon {
                                        text: root.showDetails ? "expand_more" : "chevron_right"
                                        font.pointSize: 16
                                        color: Theme.inkMuted
                                    }

                                    VeyraText {
                                        text: AppBridge.trBi("Details", "详情")
                                        font.pointSize: Tokens.pointLabelSmall
                                        color: Theme.inkMuted
                                    }
                                }
                            }

                            Item { Layout.fillWidth: true }
                        }

                        StyledRect {
                            visible: root.showDetails
                            Layout.fillWidth: true
                            implicitHeight: Math.min(132, Math.ceil(detailsCol.implicitHeight) + 16)
                            Layout.preferredHeight: implicitHeight
                            radius: Tokens.radiusSmall
                            color: Theme.surfaceContainer
                            clip: true

                            ScrollView {
                                id: detailsScroll

                                anchors.fill: parent
                                anchors.margins: 8
                                contentWidth: availableWidth
                                clip: true

                                ColumnLayout {
                                    id: detailsCol

                                    width: detailsScroll.availableWidth
                                    spacing: 3

                                    Repeater {
                                        model: Agent.detailRows

                                        delegate: RowLayout {
                                            required property var modelData

                                            Layout.fillWidth: true
                                            spacing: 8

                                            VeyraText {
                                                text: modelData.key + ":"
                                                font.pointSize: Tokens.pointLabelSmall
                                                color: Theme.inkMuted
                                            }

                                            VeyraText {
                                                Layout.fillWidth: true
                                                text: modelData.value
                                                font.pointSize: Tokens.pointLabelSmall
                                                font.family: Tokens.fontMono
                                                color: Theme.ink
                                                elide: Text.ElideMiddle
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        // Actions
        RowLayout {
            Layout.fillWidth: true
            spacing: Tokens.spaceSmall

            Item { Layout.fillWidth: true }

            VeyraButton {
                text: AppBridge.trBi("Cancel", "取消")
                variant: "outlined"
                enabled: !Agent.authenticating
                onClicked: Agent.cancel()
            }

            VeyraButton {
                icon: "verified_user"
                text: Agent.authenticating
                    ? AppBridge.trBi("Authenticating...", "正在验证...")
                    : AppBridge.trBi("Authenticate", "授权")
                variant: "filled"
                enabled: !Agent.authenticating && !Agent.waitingForPrompt
                onClicked: Agent.submitResponse(secretInput.text)
            }
        }
    }
}
