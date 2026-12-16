pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Effects
import QtQuick.Layouts
import Veyra.UI

Window {
    id: root

    visible: true
    visibility: Window.FullScreen
    flags: Qt.FramelessWindowHint
    color: "#11111b"
    title: Greeter.osName + " — " + Greeter.trBi("Sign In", "登录")

    property date currentNow: new Date()
    property bool manualUserEntry: Greeter.users.length === 0

    Timer {
        interval: 1000
        running: true
        repeat: true
        onTriggered: root.currentNow = new Date()
    }

    function submitLogin(): void {
        if (Greeter.authenticating || Greeter.handoffPending)
            return;
        const user = root.manualUserEntry ? manualUserField.text.trim() : Greeter.selectedUser;
        Greeter.authenticate(user, passwordInput.text);
    }

    Component.onCompleted: {
        Theme.darkMode = true;
        Qt.callLater(() => passwordInput.forceActiveFocus());
    }

    onActiveChanged: {
        if (active && !Greeter.handoffPending)
            Qt.callLater(() => passwordInput.forceActiveFocus());
    }

    Connections {
        target: Greeter

        function onAuthenticated(): void {
            dissolveAnim.start();
        }

        function onAuthFailed(message: string): void {
            passwordInput.text = "";
            Qt.callLater(() => passwordInput.forceActiveFocus());
        }
    }

    SequentialAnimation {
        id: dissolveAnim

        ParallelAnimation {
            NumberAnimation {
                target: cardContainer
                property: "opacity"
                to: 0.0
                duration: 180
                easing.type: Easing.OutCubic
            }
            NumberAnimation {
                target: cardContainer
                property: "scale"
                to: 0.94
                duration: 180
                easing.type: Easing.OutCubic
            }
            NumberAnimation {
                target: footerRow
                property: "opacity"
                to: 0.0
                duration: 140
                easing.type: Easing.OutCubic
            }
        }
        PauseAnimation {
            duration: 40
        }
        ScriptAction {
            script: Greeter.completeHandoff()
        }
    }

    // Pure frosted wallpaper backdrop matching Background.qml (blur=1.0, scale=1.04)
    Item {
        id: backdropLayer

        anchors.fill: parent
        scale: 1.04

        Rectangle {
            anchors.fill: parent
            color: "#11111b"
        }

        Image {
            id: wallpaperImage

            anchors.fill: parent
            fillMode: Image.PreserveAspectCrop
            source: Greeter.wallpaperPath.length > 0 ? ("file://" + Greeter.wallpaperPath) : ""
            asynchronous: false
            smooth: true
            visible: status === Image.Ready
        }

        layer.enabled: true
        layer.effect: MultiEffect {
            autoPaddingEnabled: false
            blurEnabled: true
            blur: 1.0
            blurMax: 64
            blurMultiplier: 1
        }
    }

    // Subtle dark scrim to preserve contrast on bright wallpapers
    Rectangle {
        anchors.fill: parent
        color: "#38090910"
    }

    // Centered glassmorphic sign-in card
    Item {
        id: cardContainer

        anchors.centerIn: parent
        width: Math.min(parent.width - 48, 430)
        implicitHeight: cardColumn.implicitHeight + 56

        StyledRect {
            anchors.fill: parent
            radius: 28
            color: Qt.rgba(0.09, 0.10, 0.14, 0.78)
            border.width: 1
            border.color: Qt.rgba(1, 1, 1, 0.14)
        }

        ColumnLayout {
            id: cardColumn

            anchors.fill: parent
            anchors.margins: 28
            spacing: Tokens.spaceMedium

            RowLayout {
                Layout.fillWidth: true
                spacing: Tokens.spaceSmall

                VeyraBadge {
                    text: Greeter.osName
                    tone: "info"
                }

                Item {
                    Layout.fillWidth: true
                }

                VeyraText {
                    text: Qt.formatDateTime(root.currentNow, "HH:mm")
                    font.pointSize: Tokens.pointTitleMedium
                    font.weight: Font.DemiBold
                    color: "#f5e0dc"
                }
            }

            VeyraText {
                Layout.fillWidth: true
                text: Qt.formatDateTime(root.currentNow, Greeter.isChinese ? "yyyy年M月d日 dddd" : "dddd, MMMM d")
                font.pointSize: Tokens.pointBodySmall
                color: Qt.rgba(0.88, 0.90, 0.96, 0.72)
            }

            // Multi-user switcher chips
            Flow {
                id: userChips

                Layout.fillWidth: true
                spacing: Tokens.spaceSmall
                visible: Greeter.users.length > 0 && !root.manualUserEntry

                Repeater {
                    model: Greeter.users

                    delegate: VeyraButton {
                        required property var modelData
                        readonly property string uname: String(modelData.username || "")
                        readonly property bool isCurrent: uname === Greeter.selectedUser

                        text: String(modelData.displayName || uname)
                        icon: isCurrent ? "person" : "account_circle"
                        variant: isCurrent ? "filled" : "tonal"
                        enabled: !Greeter.authenticating && !Greeter.handoffPending
                        onClicked: {
                            Greeter.setSelectedUser(uname);
                            Greeter.clearError();
                            passwordInput.forceActiveFocus();
                        }
                    }
                }
            }

            VeyraTextField {
                id: manualUserField

                Layout.fillWidth: true
                visible: root.manualUserEntry
                placeholderText: Greeter.trBi("Username", "用户名")
                text: Greeter.selectedUser
                enabled: !Greeter.authenticating && !Greeter.handoffPending
                onCommitted: val => Greeter.setSelectedUser(val)
            }

            // Password field (clean-room StyledRect + echoMode: TextInput.Password)
            StyledRect {
                id: passwordBox

                Layout.fillWidth: true
                implicitHeight: 46
                radius: Tokens.radiusMedium
                color: Qt.rgba(0.05, 0.06, 0.09, 0.85)
                border.width: passwordInput.activeFocus ? 2 : 1
                border.color: Greeter.errorMessage.length > 0
                    ? Theme.error
                    : (passwordInput.activeFocus ? Theme.primary : Qt.rgba(1, 1, 1, 0.16))

                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: Tokens.spaceMedium
                    anchors.rightMargin: Tokens.spaceSmall
                    spacing: Tokens.spaceSmall

                    VeyraIcon {
                        text: "lock"
                        color: passwordInput.activeFocus ? Theme.primary : Qt.rgba(1, 1, 1, 0.55)
                        font.pointSize: Tokens.pointIconSmall
                    }

                    TextInput {
                        id: passwordInput

                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        verticalAlignment: TextInput.AlignVCenter
                        echoMode: TextInput.Password
                        color: "#f5f5fa"
                        selectionColor: Theme.primaryContainer
                        selectedTextColor: Theme.primaryContainerInk
                        font.family: Tokens.fontSans
                        font.pointSize: Tokens.pointBodyMedium
                        clip: true
                        enabled: !Greeter.authenticating && !Greeter.handoffPending
                        activeFocusOnTab: true
                        Accessible.role: Accessible.EditableText
                        Accessible.name: Greeter.trBi("Password", "密码")

                        onAccepted: root.submitLogin()
                        onTextEdited: Greeter.clearError()

                        VeyraText {
                            anchors.fill: parent
                            verticalAlignment: Text.AlignVCenter
                            text: Greeter.trBi("Enter password", "输入密码")
                            color: Qt.rgba(1, 1, 1, 0.42)
                            font: passwordInput.font
                            visible: passwordInput.text.length === 0
                        }
                    }

                    VeyraIconButton {
                        icon: "arrow_forward"
                        Accessible.name: Greeter.trBi("Sign In", "登录")
                        variant: "filled"
                        enabled: !Greeter.authenticating && !Greeter.handoffPending
                        onClicked: root.submitLogin()
                    }
                }
            }

            VeyraText {
                Layout.fillWidth: true
                visible: Greeter.errorMessage.length > 0 || Greeter.statusMessage.length > 0
                text: Greeter.errorMessage.length > 0 ? Greeter.errorMessage : Greeter.statusMessage
                color: Greeter.errorMessage.length > 0 ? Theme.error : Theme.primary
                font.pointSize: Tokens.pointBodySmall
                wrapMode: Text.WordWrap
            }
        }
    }

    // Bottom power controls row
    RowLayout {
        id: footerRow

        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: parent.bottom
        anchors.bottomMargin: 28
        spacing: Tokens.spaceSmall

        VeyraButton {
            text: Greeter.trBi("Sleep", "睡眠")
            icon: "bedtime"
            variant: "tonal"
            enabled: !Greeter.handoffPending
            onClicked: Greeter.powerAction("suspend")
        }

        VeyraButton {
            text: Greeter.trBi("Restart", "重启")
            icon: "restart_alt"
            variant: "tonal"
            enabled: !Greeter.handoffPending
            onClicked: Greeter.powerAction("reboot")
        }

        VeyraButton {
            text: Greeter.trBi("Shut Down", "关机")
            icon: "power_settings_new"
            variant: "tonal"
            enabled: !Greeter.handoffPending
            onClicked: Greeter.powerAction("poweroff")
        }
    }
}
