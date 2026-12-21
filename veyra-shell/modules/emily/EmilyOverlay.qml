// Modified for Veyra (2026-12-18): Siri-style Emily orb that morphs directly into the text dialog (single continuous shape), with 15s idle auto-dismiss.
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Quickshell
import Quickshell.Wayland
import Caelestia.Config
import Caelestia.I18n
import Caelestia.Services
import Caelestia.Shaders
import qs.components
import qs.components.containers
import qs.components.controls
import qs.services
import qs.modules.nexus

Scope {
    id: root

    property bool panelMounted: ShellState.emilyOpen

    readonly property bool isTextMode: ShellState.emilyMode === "text"
    readonly property var approvalReq: NadiEmily.pendingApproval ?? ({})
    readonly property string approvalRequestId: String(approvalReq.request_id ?? "")
    readonly property bool hasPendingApproval: approvalRequestId.length > 0

    // Geometry of the single morphing shape (orb <-> dialog)
    readonly property int orbSize: 98
    readonly property int dialogWidth: 484
    readonly property int headerOrbSize: 44
    readonly property int contentMargin: 16
    readonly property int idleTimeoutMs: 15000

    Timer {
        id: closeUnmountTimer

        interval: 300
        onTriggered: {
            if (!ShellState.emilyOpen)
                root.panelMounted = false;
        }
    }

    Connections {
        target: ShellState

        function onEmilyOpenChanged(): void {
            if (ShellState.emilyOpen) {
                closeUnmountTimer.stop();
                root.panelMounted = true;
            } else {
                closeUnmountTimer.restart();
            }
        }
    }

    Connections {
        target: NadiEmily

        function onWakeDetected(keyword: string): void {
            const hasFs = Hypr.focusedWorkspace?.toplevels.values.some(t => t.lastIpcObject.fullscreen > 1) ?? false;
            if (!hasFs && !ShellState.emilyOpen)
                ShellState.openEmily("orb");
        }
    }

    function statusText(): string {
        if (!NadiEmily.available)
            return Tr.tr("Emily service is offline");
        switch (NadiEmily.state) {
        case "disabled":
            return Tr.tr("Standby · Enable in Settings → Emily AI");
        case "listening":
            return Tr.tr("Listening...");
        case "verifying":
            return Tr.tr("Verifying voiceprint...");
        case "transcribing":
            return Tr.tr("Transcribing...");
        case "thinking":
            return Tr.tr("Thinking...");
        case "speaking":
            return Tr.tr("Speaking...");
        case "awaiting_approval":
            return Tr.tr("Waiting for approval");
        case "error":
            return NadiEmily.lastError.length > 0 ? NadiEmily.lastError : Tr.tr("Error");
        default:
            if (NadiEmily.micMuted)
                return Tr.tr("Ready (Mic muted)");
            if (NadiEmily.wakeActive)
                return Tr.tr("Ready · Voice wake active");
            return Tr.tr("Ready");
        }
    }

    LazyLoader {
        active: root.panelMounted

        Variants {
            model: Screens.screens

            StyledWindow {
                id: emilyWin

                required property ShellScreen modelData
                readonly property bool isPrimaryScreen: Screens.screens.length === 0 || modelData === Screens.screens[0]

                property bool entered: false
                property real borderShaderTime: 0.0

                screen: modelData
                name: "nadi-emily-capsule"
                WlrLayershell.exclusionMode: ExclusionMode.Ignore
                WlrLayershell.layer: WlrLayer.Overlay
                WlrLayershell.keyboardFocus: isPrimaryScreen && root.isTextMode ? WlrKeyboardFocus.OnDemand : WlrKeyboardFocus.None

                anchors.bottom: true
                anchors.right: true
                margins.bottom: 14
                margins.right: 14

                // Fixed surface size: never resized during the morph (resizing a layer surface per-frame causes jitter).
                // Input is restricted to the visible shape through the mask below.
                implicitWidth: isPrimaryScreen ? root.dialogWidth + 36 : 1
                implicitHeight: isPrimaryScreen ? 560 : 1
                visible: isPrimaryScreen

                mask: Region {
                    x: Math.max(0, emilyWin.width - 16 - morphBox.width)
                    y: Math.max(0, emilyWin.height - 16 - morphBox.height)
                    width: morphBox.width
                    height: morphBox.height
                }

                Timer {
                    id: mountEnterTimer

                    interval: 16
                    running: emilyWin.isPrimaryScreen && ShellState.emilyOpen
                    onTriggered: emilyWin.entered = true
                }

                FrameAnimation {
                    running: emilyWin.isPrimaryScreen && root.panelMounted && morphBox.p > 0.01
                    onTriggered: {
                        const next = emilyWin.borderShaderTime + frameTime * (NadiEmily.busy ? 1.8 : 1.0);
                        emilyWin.borderShaderTime = next > 6283.185 ? next - 6283.185 : next;
                    }
                }

                // 15s without interaction in orb mode: stop listening, then dismiss the orb.
                Timer {
                    id: orbIdleTimer

                    interval: root.idleTimeoutMs
                    repeat: false
                    running: emilyWin.isPrimaryScreen
                        && ShellState.emilyOpen
                        && !root.isTextMode
                        && !orbHover.hovered
                        && !NadiEmily.busy
                        && !["thinking", "transcribing", "speaking", "awaiting_approval"].includes(NadiEmily.state)
                    onTriggered: {
                        if (NadiEmily.micActive)
                            NadiEmily.stopListening();
                        else
                            ShellState.emilyOpen = false;
                    }
                }

                Connections {
                    target: NadiEmily

                    function onStatusChanged(): void {
                        if (orbIdleTimer.running)
                            orbIdleTimer.restart();
                    }

                    function onMessagesChanged(): void {
                        if (orbIdleTimer.running)
                            orbIdleTimer.restart();
                    }

                    function onWakeDetected(): void {
                        if (orbIdleTimer.running)
                            orbIdleTimer.restart();
                    }
                }

                Connections {
                    target: ShellState

                    function onEmilyOpenChanged(): void {
                        if (ShellState.emilyOpen) {
                            if (emilyWin.isPrimaryScreen)
                                mountEnterTimer.restart();
                        } else {
                            mountEnterTimer.stop();
                            emilyWin.entered = false;
                        }
                    }
                }

                Item {
                    id: stageItem

                    anchors.fill: parent
                    focus: root.isTextMode

                    Keys.onEscapePressed: ShellState.emilyOpen = false

                    // Entrance: spring scale out of the bottom-right corner
                    Item {
                        id: motionRoot

                        property real enterP: emilyWin.entered ? 1.0 : 0.0

                        Behavior on enterP {
                            NumberAnimation {
                                duration: emilyWin.entered ? 520 : 240
                                easing.type: emilyWin.entered ? Easing.OutBack : Easing.InCubic
                                easing.overshoot: 1.25
                            }
                        }

                        anchors.fill: parent
                        transformOrigin: Item.BottomRight
                        scale: 0.1 + 0.9 * enterP
                        opacity: Math.max(0.0, Math.min(1.0, enterP * 1.6))

                        // One continuous shape. Everything (size, radius, orb position, chrome, content) is derived from p.
                        Item {
                            id: morphBox

                            property real p: root.isTextMode ? 1.0 : 0.0

                            Behavior on p {
                                NumberAnimation {
                                    duration: root.isTextMode ? 560 : 420
                                    easing.type: root.isTextMode ? Easing.OutQuint : Easing.InOutCubic
                                }
                            }

                            readonly property real expandedHeight: Math.min(520, Math.max(150, contentCol.implicitHeight + root.contentMargin * 2))
                            property real smoothExpandedHeight: expandedHeight

                            Behavior on smoothExpandedHeight {
                                NumberAnimation {
                                    duration: 260
                                    easing.type: Easing.OutCubic
                                }
                            }

                            readonly property real chromeOpacity: Math.min(1.0, p * 2.6)
                            readonly property real contentOpacity: Math.max(0.0, Math.min(1.0, (p - 0.55) / 0.45))
                            readonly property real radius: Math.min(height / 2, root.orbSize / 2 + (26 - root.orbSize / 2) * p)

                            anchors.right: parent.right
                            anchors.bottom: parent.bottom
                            anchors.rightMargin: 16
                            anchors.bottomMargin: 16
                            width: root.orbSize + (root.dialogWidth - root.orbSize) * p
                            height: root.orbSize + (smoothExpandedHeight - root.orbSize) * p

                            // Flowing iridescent rim (grows with the shape)
                            ShaderEffect {
                                anchors.fill: parent
                                anchors.margins: -10
                                blending: true
                                visible: morphBox.p > 0.02
                                opacity: morphBox.chromeOpacity

                                property real uTime: emilyWin.borderShaderTime
                                property real uWidth: width
                                property real uHeight: height
                                property real uRadius: morphBox.radius
                                property real uEnergy: NadiEmily.busy ? 1.0 : Math.min(1.0, 0.65 + NadiEmily.audioLevel * 0.35)

                                vertexShader: Shaders.passthrough
                                fragmentShader: Shaders.emilyBorder
                            }

                            // Frosted glass body; content is laid out at final size and revealed by the growing clip
                            Rectangle {
                                anchors.fill: parent
                                anchors.margins: 2
                                radius: Math.max(4, morphBox.radius - 2)
                                color: Qt.alpha(Colours.palette.m3surfaceContainerHigh, 0.95)
                                border.width: 1
                                border.color: Qt.rgba(1, 1, 1, 0.12)
                                visible: morphBox.p > 0.02
                                opacity: morphBox.chromeOpacity
                                clip: true

                                Item {
                                    id: contentHost

                                    // Anchored bottom-right so the content stays still on screen while the shape grows around it
                                    anchors.right: parent.right
                                    anchors.bottom: parent.bottom
                                    anchors.rightMargin: -2
                                    anchors.bottomMargin: -2
                                    width: root.dialogWidth
                                    height: morphBox.expandedHeight
                                    opacity: morphBox.contentOpacity
                                    visible: opacity > 0.01
                                    enabled: root.isTextMode

                                    ColumnLayout {
                                        id: contentCol

                                        anchors.left: parent.left
                                        anchors.right: parent.right
                                        anchors.top: parent.top
                                        anchors.margins: root.contentMargin
                                        spacing: Tokens.spacing.medium

                                        Connections {
                                            target: root

                                            function onIsTextModeChanged(): void {
                                                if (root.isTextMode && ShellState.emilyOpen)
                                                    Qt.callLater(() => promptInput.forceActiveFocus());
                                            }
                                        }

                                        Connections {
                                            target: ShellState

                                            function onEmilyOpenChanged(): void {
                                                if (ShellState.emilyOpen && root.isTextMode)
                                                    Qt.callLater(() => promptInput.forceActiveFocus());
                                            }
                                        }

                                        // Header. The left slot is occupied by the orb itself (it flies here during the morph).
                                        RowLayout {
                                            Layout.fillWidth: true
                                            spacing: Tokens.spacing.small

                                            Item {
                                                implicitWidth: root.headerOrbSize
                                                implicitHeight: root.headerOrbSize
                                            }

                                            ColumnLayout {
                                                Layout.fillWidth: true
                                                Layout.minimumWidth: 0
                                                spacing: 1

                                                RowLayout {
                                                    Layout.fillWidth: true
                                                    Layout.minimumWidth: 0
                                                    spacing: Tokens.spacing.small

                                                    StyledText {
                                                        text: Tr.tr("Emily")
                                                        font: Tokens.font.title.medium
                                                    }

                                                    StyledRect {
                                                        visible: String(VeyraServices.config?.emily?.model ?? "").length > 0
                                                        color: Qt.alpha(Colours.palette.m3primaryContainer, 0.72)
                                                        radius: Tokens.rounding.full
                                                        Layout.maximumWidth: 150
                                                        implicitWidth: Math.min(150, modelBadgeText.implicitWidth + Tokens.padding.small * 2)
                                                        implicitHeight: modelBadgeText.implicitHeight + 4

                                                        StyledText {
                                                            id: modelBadgeText

                                                            anchors.centerIn: parent
                                                            width: Math.min(implicitWidth, parent.width - Tokens.padding.small * 2)
                                                            text: String(VeyraServices.config?.emily?.model ?? "")
                                                            color: Colours.palette.m3onPrimaryContainer
                                                            font: Tokens.font.label.small
                                                            elide: Text.ElideRight
                                                        }
                                                    }
                                                }

                                                StyledText {
                                                    Layout.fillWidth: true
                                                    text: root.statusText()
                                                    color: Colours.palette.m3outline
                                                    font: Tokens.font.label.small
                                                    elide: Text.ElideRight
                                                }
                                            }

                                            IconButton {
                                                readonly property bool continuousOn: Boolean(VeyraServices.config?.emily?.continuous_conversation ?? false)

                                                icon: "forum"
                                                type: IconButton.Text
                                                inactiveOnColour: continuousOn ? Colours.palette.m3primary : Colours.palette.m3onSurfaceVariant
                                                disabled: !NadiEmily.available
                                                onClicked: {
                                                    const next = !continuousOn;
                                                    VeyraServices.setValue("emily.continuous_conversation", next);
                                                    if (next && !Boolean(VeyraServices.config?.emily?.wake_word_enabled ?? false))
                                                        VeyraServices.setValue("emily.wake_word_enabled", true);
                                                    NadiEmily.reloadConfig();
                                                }
                                            }

                                            IconButton {
                                                icon: "add_comment"
                                                type: IconButton.Text
                                                disabled: !NadiEmily.available || NadiEmily.busy
                                                onClicked: NadiEmily.createSession("Emily")
                                            }

                                            IconButton {
                                                icon: "tune"
                                                type: IconButton.Text
                                                onClicked: {
                                                    ShellState.emilyOpen = false;
                                                    WindowFactory.create(null, { page: "emily" });
                                                }
                                            }

                                            IconButton {
                                                icon: "close"
                                                type: IconButton.Text
                                                onClicked: ShellState.emilyOpen = false
                                            }
                                        }

                                        // Conversation (only when there is one)
                                        StyledRect {
                                            visible: NadiEmily.messages.length > 0
                                            Layout.fillWidth: true
                                            Layout.preferredHeight: Math.min(270, Math.max(76, msgCol.implicitHeight + Tokens.padding.medium * 2))
                                            radius: Tokens.rounding.large
                                            color: Qt.alpha(Colours.palette.m3surfaceContainer, 0.82)

                                            Flickable {
                                                id: msgScroll

                                                anchors.fill: parent
                                                anchors.margins: Tokens.padding.small
                                                clip: true
                                                contentWidth: width
                                                contentHeight: Math.max(height, msgCol.implicitHeight)

                                                onContentHeightChanged: {
                                                    if (contentHeight > height)
                                                        contentY = contentHeight - height;
                                                }

                                                ColumnLayout {
                                                    id: msgCol

                                                    width: msgScroll.width
                                                    spacing: Tokens.spacing.small

                                                    Repeater {
                                                        model: NadiEmily.messages

                                                        delegate: StyledRect {
                                                            required property var modelData
                                                            readonly property string role: String(modelData.role ?? "assistant")
                                                            readonly property bool isUser: role === "user"
                                                            readonly property bool isErr: role === "error"

                                                            Layout.fillWidth: true
                                                            implicitHeight: msgText.implicitHeight + Tokens.padding.small * 2
                                                            radius: Tokens.rounding.medium
                                                            color: isErr
                                                                ? Colours.tPalette.m3errorContainer
                                                                : isUser
                                                                    ? Qt.alpha(Colours.palette.m3primaryContainer, 0.88)
                                                                    : Qt.alpha(Colours.palette.m3surfaceContainerHighest, 0.85)

                                                            StyledText {
                                                                id: msgText

                                                                anchors.fill: parent
                                                                anchors.margins: Tokens.padding.small
                                                                text: String(modelData.text ?? "")
                                                                color: isErr
                                                                    ? Colours.palette.m3onErrorContainer
                                                                    : isUser
                                                                        ? Colours.palette.m3onPrimaryContainer
                                                                        : Colours.palette.m3onSurface
                                                                font: Tokens.font.body.small
                                                                wrapMode: Text.WordWrap
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }

                                        // Input bar (default Veyra text field height)
                                        RowLayout {
                                            Layout.fillWidth: true
                                            spacing: Tokens.spacing.small

                                            StyledTextField {
                                                id: promptInput

                                                Layout.fillWidth: true
                                                Layout.minimumWidth: 0
                                                Layout.preferredWidth: 0
                                                placeholderText: NadiEmily.state === "disabled"
                                                    ? Tr.tr("Turn on Emily in Settings → Emily AI")
                                                    : Tr.tr("Ask Emily anything...")
                                                enabled: NadiEmily.available && NadiEmily.state !== "disabled" && !NadiEmily.busy
                                                onAccepted: {
                                                    if (text.trim().length > 0 && NadiEmily.sendText(text))
                                                        text = "";
                                                }
                                            }

                                            IconButton {
                                                icon: NadiEmily.micActive ? "stop" : "mic"
                                                type: NadiEmily.micActive ? IconButton.Filled : IconButton.Tonal
                                                disabled: !NadiEmily.available || NadiEmily.state === "disabled" || NadiEmily.micMuted || (NadiEmily.busy && !NadiEmily.micActive)
                                                onClicked: {
                                                    if (NadiEmily.micActive)
                                                        NadiEmily.stopListening();
                                                    else
                                                        NadiEmily.startListening();
                                                }
                                            }

                                            IconButton {
                                                visible: NadiEmily.busy || NadiEmily.state === "speaking"
                                                icon: "cancel"
                                                type: IconButton.Tonal
                                                onClicked: NadiEmily.interrupt()
                                            }

                                            IconButton {
                                                icon: "arrow_upward"
                                                type: IconButton.Filled
                                                disabled: !NadiEmily.available || NadiEmily.state === "disabled" || NadiEmily.busy || promptInput.text.trim().length === 0
                                                onClicked: {
                                                    if (NadiEmily.sendText(promptInput.text))
                                                        promptInput.text = "";
                                                }
                                            }
                                        }
                                    }
                                }
                            }

                            // The orb itself: one instance that shrinks and flies from the full shape to the header slot.
                            IridescentOrb {
                                id: orb

                                readonly property real size: root.orbSize + (root.headerOrbSize - root.orbSize) * morphBox.p
                                readonly property real rightOffset: (root.dialogWidth - root.contentMargin - root.headerOrbSize) * morphBox.p
                                readonly property real bottomOffset: (morphBox.expandedHeight - root.contentMargin - root.headerOrbSize) * morphBox.p

                                x: morphBox.width - size - rightOffset
                                y: morphBox.height - size - bottomOffset
                                width: size
                                height: size
                                active: root.panelMounted
                                state: NadiEmily.available ? NadiEmily.state : "offline"
                                hoverBoost: orbHover.hovered ? 1.0 : 0.0
                                introProgress: Math.max(0.0, Math.min(1.0, motionRoot.enterP))
                                audioLevel: NadiEmily.audioLevel

                                HoverHandler {
                                    id: orbHover

                                    cursorShape: Qt.PointingHandCursor
                                }

                                TapHandler {
                                    acceptedButtons: Qt.LeftButton
                                    onTapped: ShellState.emilyMode = root.isTextMode ? "orb" : "text"
                                }

                                TapHandler {
                                    acceptedButtons: Qt.RightButton
                                    onTapped: {
                                        if (!NadiEmily.available || NadiEmily.state === "disabled" || NadiEmily.micMuted)
                                            return;
                                        if (NadiEmily.micActive)
                                            NadiEmily.stopListening();
                                        else
                                            NadiEmily.startListening();
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // Tier 2 sensitive tool execution approval modal
    LazyLoader {
        active: root.hasPendingApproval

        Variants {
            model: Screens.screens

            StyledWindow {
                id: approvalWin

                required property ShellScreen modelData
                readonly property bool isPrimaryScreen: Screens.screens.length === 0 || modelData === Screens.screens[0]

                screen: modelData
                name: "nadi-emily-approval"
                WlrLayershell.exclusionMode: ExclusionMode.Ignore
                WlrLayershell.layer: WlrLayer.Overlay
                WlrLayershell.keyboardFocus: WlrKeyboardFocus.Exclusive

                anchors.top: true
                anchors.bottom: true
                anchors.left: true
                anchors.right: true

                Item {
                    anchors.fill: parent
                    focus: approvalWin.isPrimaryScreen

                    Keys.onEscapePressed: NadiEmily.resolveApproval(root.approvalRequestId, false)

                    Rectangle {
                        anchors.fill: parent
                        color: Qt.rgba(0.04, 0.04, 0.06, 0.72)
                    }

                    StyledRect {
                        visible: approvalWin.isPrimaryScreen
                        anchors.centerIn: parent
                        width: Math.min(parent.width - Tokens.padding.extraLarge * 2, 500)
                        implicitHeight: approvalCol.implicitHeight + Tokens.padding.extraLarge * 2
                        radius: Tokens.rounding.extraLarge
                        color: Colours.palette.m3surfaceContainerHigh
                        border.width: 2
                        border.color: Qt.alpha("#EC4899", 0.55)

                        ColumnLayout {
                            id: approvalCol

                            anchors.fill: parent
                            anchors.margins: Tokens.padding.extraLarge
                            spacing: Tokens.spacing.medium

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: Tokens.spacing.medium

                                StyledRect {
                                    implicitWidth: 44
                                    implicitHeight: 44
                                    radius: Tokens.rounding.medium
                                    color: Colours.tPalette.m3errorContainer

                                    MaterialIcon {
                                        anchors.centerIn: parent
                                        text: "gpp_maybe"
                                        color: Colours.palette.m3onErrorContainer
                                        fontStyle: Tokens.font.icon.medium
                                    }
                                }

                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 2

                                    StyledText {
                                        Layout.fillWidth: true
                                        text: Tr.tr("Emily requests sensitive action")
                                        font: Tokens.font.title.large
                                        elide: Text.ElideRight
                                    }

                                    StyledText {
                                        Layout.fillWidth: true
                                        text: String(root.approvalReq.tool_name ?? "")
                                        color: Colours.palette.m3outline
                                        font: Tokens.font.label.small
                                        elide: Text.ElideRight
                                    }
                                }
                            }

                            StyledText {
                                Layout.fillWidth: true
                                text: String(root.approvalReq.summary ?? "")
                                font: Tokens.font.body.medium
                                wrapMode: Text.WordWrap
                            }

                            StyledRect {
                                Layout.fillWidth: true
                                implicitHeight: argsText.implicitHeight + Tokens.padding.medium * 2
                                radius: Tokens.rounding.medium
                                color: Colours.palette.m3surfaceContainer

                                StyledText {
                                    id: argsText

                                    anchors.fill: parent
                                    anchors.margins: Tokens.padding.medium
                                    text: String(root.approvalReq.arguments_json ?? "{}")
                                    color: Colours.palette.m3outline
                                    font: Tokens.font.label.small
                                    wrapMode: Text.WrapAnywhere
                                }
                            }

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: Tokens.spacing.small

                                Item {
                                    Layout.fillWidth: true
                                }

                                TextButton {
                                    text: Tr.tr("Deny")
                                    type: TextButton.Tonal
                                    onClicked: NadiEmily.resolveApproval(root.approvalRequestId, false)
                                }

                                IconTextButton {
                                    text: Tr.tr("Allow Once")
                                    icon: "verified_user"
                                    type: IconTextButton.Filled
                                    onClicked: NadiEmily.resolveApproval(root.approvalRequestId, true)
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
