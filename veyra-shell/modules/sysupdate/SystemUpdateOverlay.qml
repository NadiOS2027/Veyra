// Modified for Veyra (2026-12-05): Fullscreen input-locking NixOS system generation rebuild/rollback progress overlay driven by NadiSystem (org.nadios.System1).
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Quickshell
import Quickshell.Wayland
import Caelestia.Config
import Caelestia.I18n
import Caelestia.Services
import qs.components
import qs.components.containers
import qs.components.controls
import qs.services

Scope {
    id: root

    readonly property var osJob: NadiSystem.job ?? ({})
    readonly property int jobId: Number(osJob.job_id ?? 0)
    readonly property string jobStatus: String(osJob.status ?? "idle")
    readonly property string operation: String(osJob.operation ?? "apply")
    readonly property int progressPercent: Math.max(0, Math.min(100, Number(osJob.progress_percent ?? 0)))
    readonly property string stage: String(osJob.stage ?? "idle")
    readonly property var logLines: {
        const raw = osJob.log_lines;
        if (!raw || typeof raw.length !== "number")
            return [];
        const out = [];
        for (let i = 0; i < raw.length; i++)
            out.push(String(raw[i]));
        return out;
    }

    property int dismissedJobId: 0
    property string callErrorMessage: ""

    readonly property bool isRunning: jobStatus === "running"
    readonly property bool isFailed: jobStatus === "failed" || callErrorMessage.length > 0
    readonly property bool isSucceeded: jobStatus === "succeeded" && callErrorMessage.length === 0
    readonly property bool isFinished: (jobStatus === "succeeded" || jobStatus === "failed") && jobId > 0 && jobId !== dismissedJobId
    readonly property bool active: isRunning || isFinished || callErrorMessage.length > 0

    onIsRunningChanged: {
        if (isRunning)
            callErrorMessage = "";
    }

    Connections {
        target: NadiSystem

        function onCallFailed(error: string): void {
            root.callErrorMessage = error;
        }
    }

    function stageText(): string {
        if (root.callErrorMessage.length > 0)
            return Tr.tr("Authorization or D-Bus request failed");
        switch (root.stage) {
        case "preparing":
            return Tr.tr("Preparing Nadi OS configuration...");
        case "evaluating":
            return Tr.tr("Evaluating system configuration...");
        case "building":
            return Tr.tr("Building system derivations...");
        case "activating":
            return Tr.tr("Activating new system generation...");
        case "rolling_back":
            return Tr.tr("Switching system generation profile...");
        case "done":
            return Tr.tr("System generation activated");
        case "failed":
            return Tr.tr("Transaction failed; previous configuration restored");
        default:
            return Tr.tr("Working...");
        }
    }

    function headerTitle(): string {
        if (root.isFailed)
            return Tr.tr("System generation update failed");
        if (root.isSucceeded)
            return Tr.tr("System generation updated");
        if (root.operation === "rollback")
            return Tr.tr("Rolling back Nadi OS system generation");
        return Tr.tr("Updating Nadi OS system generation");
    }

    function logPreview(): string {
        if (root.callErrorMessage.length > 0)
            return root.callErrorMessage;
        const lines = root.logLines.slice(-20);
        if (root.osJob.last_error && lines.indexOf(String(root.osJob.last_error)) === -1)
            lines.push(String(root.osJob.last_error));
        return lines.join("\n");
    }

    LazyLoader {
        active: ShellState.confirmSystemRebuild && !root.active

        Variants {
            model: Screens.screens

            StyledWindow {
                id: confirmWin

                required property ShellScreen modelData
                readonly property bool isPrimaryScreen: Screens.screens.length === 0 || modelData === Screens.screens[0]

                screen: modelData
                name: "system-update-confirm"
                WlrLayershell.exclusionMode: ExclusionMode.Ignore
                WlrLayershell.layer: WlrLayer.Overlay
                WlrLayershell.keyboardFocus: WlrKeyboardFocus.Exclusive

                anchors.top: true
                anchors.bottom: true
                anchors.left: true
                anchors.right: true

                Item {
                    anchors.fill: parent
                    focus: confirmWin.isPrimaryScreen

                    Keys.onEscapePressed: ShellState.confirmSystemRebuild = false
                    Keys.onReturnPressed: {
                        if (NadiSystem.available && !NadiSystem.busy) {
                            ShellState.confirmSystemRebuild = false;
                            NadiSystem.rebuild("switch");
                        }
                    }
                    Keys.onEnterPressed: {
                        if (NadiSystem.available && !NadiSystem.busy) {
                            ShellState.confirmSystemRebuild = false;
                            NadiSystem.rebuild("switch");
                        }
                    }

                    Rectangle {
                        anchors.fill: parent
                        color: Qt.rgba(0.04, 0.04, 0.06, 0.78)
                    }

                    MouseArea {
                        anchors.fill: parent
                        onClicked: ShellState.confirmSystemRebuild = false
                    }

                    StyledRect {
                        visible: confirmWin.isPrimaryScreen
                        anchors.centerIn: parent
                        width: Math.min(parent.width - Tokens.padding.extraLarge * 2, 480)
                        implicitHeight: confirmCol.implicitHeight + Tokens.padding.extraLarge * 2
                        radius: Tokens.rounding.extraLarge
                        color: Colours.palette.m3surfaceContainerHigh
                        border.width: 1
                        border.color: Qt.alpha(Colours.palette.m3outlineVariant, 0.45)

                        MouseArea {
                            anchors.fill: parent
                            onClicked: {}
                        }

                        ColumnLayout {
                            id: confirmCol

                            anchors.fill: parent
                            anchors.margins: Tokens.padding.extraLarge
                            spacing: Tokens.spacing.medium

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: Tokens.spacing.medium

                                MaterialIcon {
                                    text: "downloading"
                                    color: Colours.palette.m3primary
                                    fontStyle: Tokens.font.icon.large
                                }

                                StyledText {
                                    Layout.fillWidth: true
                                    text: Tr.tr("Update system generation?")
                                    font: Tokens.font.title.medium
                                    wrapMode: Text.WordWrap
                                }

                                StyledRect {
                                    visible: NadiSystem.activeGeneration > 0
                                    radius: Tokens.rounding.full
                                    color: Colours.palette.m3surfaceContainerHighest
                                    implicitWidth: genPillText.implicitWidth + Tokens.padding.medium * 2
                                    implicitHeight: genPillText.implicitHeight + Tokens.padding.extraSmall * 2

                                    StyledText {
                                        id: genPillText

                                        anchors.centerIn: parent
                                        text: `#${NadiSystem.activeGeneration}`
                                        color: Colours.palette.m3onSurfaceVariant
                                        font: Tokens.font.label.medium
                                    }
                                }
                            }

                            StyledText {
                                Layout.fillWidth: true
                                text: NadiSystem.available
                                    ? Tr.tr("Rebuild and activate a new Nadi OS system generation from /etc/nadi. Administrator authentication will be required, and system input will be locked while applying.")
                                    : Tr.tr("System daemon (org.nadios.System1) is currently unavailable.")
                                color: Colours.palette.m3onSurfaceVariant
                                font: Tokens.font.body.small
                                wrapMode: Text.WordWrap
                            }

                            RowLayout {
                                Layout.fillWidth: true
                                Layout.topMargin: Tokens.spacing.extraSmall
                                spacing: Tokens.spacing.small

                                Item {
                                    Layout.fillWidth: true
                                }

                                TextButton {
                                    type: TextButton.Text
                                    isRound: true
                                    horizontalPadding: Tokens.padding.large
                                    verticalPadding: Tokens.padding.small
                                    text: Tr.tr("Cancel", "button")
                                    onClicked: ShellState.confirmSystemRebuild = false
                                }

                                IconTextButton {
                                    text: Tr.tr("Update now")
                                    icon: "downloading"
                                    type: IconTextButton.Filled
                                    disabled: !NadiSystem.available || NadiSystem.busy
                                    onClicked: {
                                        ShellState.confirmSystemRebuild = false;
                                        NadiSystem.rebuild("switch");
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    LazyLoader {
        active: root.active

        Variants {
            model: Screens.screens

            StyledWindow {
                id: win

                required property ShellScreen modelData
                readonly property bool isPrimaryScreen: Screens.screens.length === 0 || modelData === Screens.screens[0]

                screen: modelData
                name: "system-update"
                WlrLayershell.exclusionMode: ExclusionMode.Ignore
                WlrLayershell.layer: WlrLayer.Overlay
                WlrLayershell.keyboardFocus: WlrKeyboardFocus.Exclusive

                anchors.top: true
                anchors.bottom: true
                anchors.left: true
                anchors.right: true

                Item {
                    anchors.fill: parent
                    focus: win.isPrimaryScreen

                    Keys.onPressed: event => {
                        event.accepted = true;
                    }
                    Keys.onReleased: event => {
                        event.accepted = true;
                    }

                    Rectangle {
                        anchors.fill: parent
                        color: Qt.rgba(0.04, 0.04, 0.06, 0.78)
                    }

                    MouseArea {
                        anchors.fill: parent
                        hoverEnabled: true
                        acceptedButtons: Qt.AllButtons
                        onPressed: mouse => mouse.accepted = true
                        onReleased: mouse => mouse.accepted = true
                        onClicked: mouse => mouse.accepted = true
                        onWheel: event => event.accepted = true
                    }

                    StyledRect {
                        visible: win.isPrimaryScreen
                        anchors.centerIn: parent
                        width: Math.min(parent.width - Tokens.padding.extraLarge * 2, 540)
                        implicitHeight: cardCol.implicitHeight + Tokens.padding.extraLarge * 2
                        radius: Tokens.rounding.extraLarge
                        color: Colours.palette.m3surfaceContainerHigh
                        border.width: 1
                        border.color: Qt.alpha(Colours.palette.m3outlineVariant, 0.45)

                        MouseArea {
                            anchors.fill: parent
                            onClicked: {}
                        }

                        ColumnLayout {
                            id: cardCol

                            anchors.fill: parent
                            anchors.margins: Tokens.padding.extraLarge
                            spacing: Tokens.spacing.medium

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: Tokens.spacing.medium

                                MaterialIcon {
                                    id: statusIcon

                                    text: root.isFailed ? "error" : (root.isSucceeded ? "check_circle" : "sync")
                                    color: root.isFailed ? Colours.palette.m3error : Colours.palette.m3primary
                                    fontStyle: Tokens.font.icon.large

                                    RotationAnimation on rotation {
                                        from: 0
                                        to: 360
                                        duration: 1400
                                        loops: Animation.Infinite
                                        running: root.isRunning
                                        onRunningChanged: {
                                            if (!running)
                                                statusIcon.rotation = 0;
                                        }
                                    }
                                }

                                StyledText {
                                    Layout.fillWidth: true
                                    text: root.headerTitle()
                                    font: Tokens.font.title.medium
                                    wrapMode: Text.WordWrap
                                }

                                StyledText {
                                    visible: root.callErrorMessage.length === 0
                                    text: `${root.progressPercent}%`
                                    color: root.isFailed ? Colours.palette.m3error : Colours.palette.m3primary
                                    font: Tokens.font.title.small
                                }
                            }

                            StyledText {
                                Layout.fillWidth: true
                                text: {
                                    if (root.isRunning)
                                        return Tr.tr("Please wait while the new system generation is built and activated. System input is locked until the update completes.");
                                    if (root.isSucceeded) {
                                        return root.osJob.requires_reboot
                                            ? Tr.tr("The new generation is ready, and a reboot is recommended for kernel/driver changes to take effect.")
                                            : Tr.tr("The new generation has been activated across Nadi OS.");
                                    }
                                    return Tr.tr("No permanent changes were left broken. Review the transaction log below for details.");
                                }
                                color: Colours.palette.m3onSurfaceVariant
                                font: Tokens.font.body.small
                                wrapMode: Text.WordWrap
                            }

                            ColumnLayout {
                                visible: root.callErrorMessage.length === 0
                                Layout.fillWidth: true
                                spacing: Tokens.spacing.small

                                StyledRect {
                                    id: progressTrack

                                    Layout.fillWidth: true
                                    implicitHeight: 8
                                    radius: Tokens.rounding.full
                                    color: Colours.palette.m3surfaceContainerHighest

                                    StyledRect {
                                        anchors.left: parent.left
                                        anchors.top: parent.top
                                        anchors.bottom: parent.bottom
                                        radius: parent.radius
                                        width: Math.max(progressTrack.height, progressTrack.width * (root.progressPercent / 100.0))
                                        color: root.isFailed ? Colours.palette.m3error : Colours.palette.m3primary

                                        Behavior on width {
                                            NumberAnimation {
                                                duration: 220
                                                easing.type: Easing.OutCubic
                                            }
                                        }
                                    }
                                }

                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: Tokens.spacing.small

                                    StyledText {
                                        Layout.fillWidth: true
                                        text: root.stageText()
                                        color: Colours.palette.m3onSurface
                                        font: Tokens.font.label.medium
                                        elide: Text.ElideRight
                                    }

                                    StyledText {
                                        visible: Number(root.osJob.target_generation ?? 0) > 0
                                        text: `${Tr.tr("Generation")} #${Number(root.osJob.target_generation ?? 0)}`
                                        color: Colours.palette.m3primary
                                        font: Tokens.font.label.medium
                                    }
                                }
                            }

                            StyledRect {
                                visible: root.logPreview().length > 0
                                Layout.fillWidth: true
                                implicitHeight: Math.min(logText.implicitHeight + Tokens.padding.medium * 2, 180)
                                radius: Tokens.rounding.medium
                                color: Colours.palette.m3surfaceContainer
                                clip: true

                                Flickable {
                                    id: logFlick

                                    anchors.fill: parent
                                    anchors.margins: Tokens.padding.medium
                                    clip: true
                                    contentWidth: width
                                    contentHeight: logText.implicitHeight
                                    boundsBehavior: Flickable.StopAtBounds

                                    function scrollToBottom(): void {
                                        contentY = Math.max(0, contentHeight - height);
                                    }

                                    onContentHeightChanged: scrollToBottom()
                                    onHeightChanged: scrollToBottom()

                                    StyledText {
                                        id: logText

                                        width: parent.width
                                        text: root.logPreview()
                                        color: root.isFailed ? Colours.palette.m3error : Colours.palette.m3onSurfaceVariant
                                        font: Tokens.font.label.small
                                        wrapMode: Text.WrapAnywhere
                                    }
                                }
                            }

                            RowLayout {
                                visible: !root.isRunning
                                Layout.fillWidth: true
                                Layout.topMargin: Tokens.spacing.extraSmall
                                spacing: Tokens.spacing.small

                                Item {
                                    Layout.fillWidth: true
                                }

                                TextButton {
                                    visible: root.isSucceeded && Boolean(root.osJob.requires_reboot)
                                    type: TextButton.Text
                                    isRound: true
                                    horizontalPadding: Tokens.padding.large
                                    verticalPadding: Tokens.padding.small
                                    text: Tr.tr("Reboot now")
                                    onClicked: Quickshell.execDetached(["systemctl", "reboot"])
                                }

                                IconTextButton {
                                    text: root.isFailed ? Tr.tr("Close") : Tr.tr("Done")
                                    icon: root.isFailed ? "close" : "check"
                                    type: IconTextButton.Filled
                                    onClicked: {
                                        root.dismissedJobId = root.jobId;
                                        root.callErrorMessage = "";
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
