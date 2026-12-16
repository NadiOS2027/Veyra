// Added for Veyra (2026-12-11): Nexus Monet Settings page for Link to Nadi OS (org.nadios.Link1).
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Caelestia.Config
import Caelestia.I18n
import Caelestia.Services
import qs.components
import qs.components.controls
import qs.components.filedialog
import qs.services
import qs.modules.nexus.common

PageBase {
    id: root

    property string sendTargetDeviceId: ""
    property string sendTargetDeviceName: ""
    property string rootTargetDeviceId: ""

    function tierLabel(tier: string): string {
        switch (String(tier || "")) {
        case "color_os":
            return "ColorOS";
        case "root":
            return Tr.tr("Android (Root)");
        case "standard":
            return "Android";
        case "desktop":
            return Tr.tr("Desktop");
        default:
            return Tr.tr("Device");
        }
    }

    function platformIcon(platform: string): string {
        switch (String(platform || "")) {
        case "android":
            return "smartphone";
        case "nadi":
        case "linux":
            return "computer";
        default:
            return "devices";
        }
    }

    function hasCapability(caps: var, cap: string): bool {
        if (!caps || typeof caps.length !== "number")
            return false;
        for (let i = 0; i < caps.length; i++) {
            if (String(caps[i]) === cap)
                return true;
        }
        return false;
    }

    function formatBytes(bytes: real): string {
        const n = Math.max(0, Number(bytes || 0));
        if (n < 1024)
            return `${Math.round(n)} B`;
        if (n < 1024 * 1024)
            return `${(n / 1024).toFixed(1)} KB`;
        if (n < 1024 * 1024 * 1024)
            return `${(n / (1024 * 1024)).toFixed(1)} MB`;
        return `${(n / (1024 * 1024 * 1024)).toFixed(2)} GB`;
    }

    function transferStateLabel(state: string): string {
        switch (String(state || "")) {
        case "transferring":
            return Tr.tr("Transferring");
        case "completed":
            return Tr.tr("Completed");
        case "failed":
            return Tr.tr("Failed");
        case "cancelled":
            return Tr.tr("Cancelled");
        default:
            return state || "";
        }
    }

    title: Tr.tr("Link to Nadi OS")

    ColumnLayout {
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.top: parent.top
        width: root.cappedWidth
        spacing: Tokens.spacing.extraSmall / 2

        FileDialog {
            id: sendFileDialog

            title: root.sendTargetDeviceName
                ? Tr.tr("Send file to %1").arg(root.sendTargetDeviceName)
                : Tr.tr("Select file to send")
            filterLabel: Tr.tr("All files")
            filters: ["*"]
            onAccepted: path => {
                if (root.sendTargetDeviceId && path)
                    NadiLink.sendFiles(root.sendTargetDeviceId, [path]);
            }
        }

        // 1. Service & Controls
        SectionHeader {
            first: true
            text: Tr.tr("Service & Device Identity")
        }

        InfoRow {
            first: true
            icon: NadiLink.available ? "link" : "link_off"
            iconColour: NadiLink.available ? Colours.palette.m3primary : Colours.palette.m3error
            label: Tr.tr("Link daemon")
            value: NadiLink.available
                ? Tr.tr("Connected (org.nadios.Link1)")
                : Tr.tr("Unavailable")
            subtext: NadiLink.lastError
                ? NadiLink.lastError
                : (NadiLink.fingerprint
                    ? `${Tr.tr("Fingerprint")}: ${NadiLink.fingerprint.slice(0, 23)}`
                    : Tr.tr("mTLS cross-device discovery, clipboard & file transfer daemon"))
        }

        ToggleRow {
            id: linkEnabledRow

            text: Tr.tr("Enable Link to Nadi OS")
            subtext: Tr.tr("Advertise this PC on the local network and accept paired transfers")
            disabled: !NadiLink.available
            onToggled: NadiLink.setEnabled(checked)
        }

        Binding {
            target: linkEnabledRow
            property: "checked"
            value: NadiLink.enabled
        }

        ToggleRow {
            id: syncPausedRow

            text: Tr.tr("Pause clipboard sync")
            subtext: Tr.tr("Temporarily stop sending or applying remote clipboard updates")
            disabled: !NadiLink.available || !NadiLink.enabled
            onToggled: NadiLink.setSyncPaused(checked)
        }

        Binding {
            target: syncPausedRow
            property: "checked"
            value: NadiLink.syncPaused
        }

        // Device name editor
        ConnectedRect {
            Layout.fillWidth: true
            implicitHeight: nameLayout.implicitHeight + nameLayout.anchors.margins * 2

            RowLayout {
                id: nameLayout

                anchors.fill: parent
                anchors.margins: Tokens.padding.medium
                anchors.leftMargin: Tokens.padding.largeIncreased
                anchors.rightMargin: Tokens.padding.largeIncreased
                spacing: Tokens.spacing.medium

                StyledTextField {
                    id: deviceNameField

                    Layout.fillWidth: true
                    placeholderText: Tr.tr("Device name")
                    leadingIcon: "badge"
                    enabled: NadiLink.available
                    text: NadiLink.deviceName
                    onAccepted: NadiLink.setDeviceName(text)
                }

                TextButton {
                    text: Tr.tr("Save")
                    type: TextButton.Tonal
                    disabled: !NadiLink.available || deviceNameField.text.trim().length === 0
                    onClicked: NadiLink.setDeviceName(deviceNameField.text)
                }
            }
        }

        // Download folder row
        ConnectedRect {
            last: true
            Layout.fillWidth: true
            implicitHeight: dirLayout.implicitHeight + dirLayout.anchors.margins * 2

            RowLayout {
                id: dirLayout

                anchors.fill: parent
                anchors.margins: Tokens.padding.medium
                anchors.leftMargin: Tokens.padding.largeIncreased
                anchors.rightMargin: Tokens.padding.largeIncreased
                spacing: Tokens.spacing.medium

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 0

                    StyledText {
                        Layout.fillWidth: true
                        text: Tr.tr("Download folder")
                        font: Tokens.font.body.small
                        elide: Text.ElideRight
                    }

                    StyledText {
                        Layout.fillWidth: true
                        text: NadiLink.receiveDir || "~/Downloads/Nadi Link"
                        color: Colours.palette.m3outline
                        font: Tokens.font.label.small
                        elide: Text.ElideMiddle
                    }
                }

                TextButton {
                    text: Tr.tr("Open folder")
                    type: TextButton.Tonal
                    disabled: !NadiLink.available || !NadiLink.receiveDir
                    onClicked: NadiLink.openReceiveDir()
                }
            }
        }

        // 2. Quick Pairing (QR Code & Direct IP)
        SectionHeader {
            text: Tr.tr("Pair Device")
        }

        ConnectedRect {
            first: true
            Layout.fillWidth: true
            implicitHeight: qrRow.implicitHeight + qrRow.anchors.margins * 2

            RowLayout {
                id: qrRow

                anchors.fill: parent
                anchors.margins: Tokens.padding.large
                spacing: Tokens.spacing.large

                StyledRect {
                    implicitWidth: 164
                    implicitHeight: 164
                    radius: Tokens.rounding.medium
                    color: "#FFFFFF"
                    border.width: 1
                    border.color: Colours.palette.m3outlineVariant

                    Canvas {
                        id: qrCanvas

                        readonly property int qrSize: NadiLink.qrSize
                        readonly property var qrModules: NadiLink.qrModules
                        readonly property int rev: NadiLink.revision

                        anchors.fill: parent
                        anchors.margins: Tokens.padding.small
                        onRevChanged: requestPaint()
                        onQrSizeChanged: requestPaint()
                        onQrModulesChanged: requestPaint()
                        Component.onCompleted: requestPaint()

                        onPaint: {
                            const ctx = getContext("2d");
                            ctx.fillStyle = "#FFFFFF";
                            ctx.fillRect(0, 0, width, height);

                            const n = qrSize;
                            const mods = qrModules;
                            if (!n || !mods || mods.length < n * n)
                                return;

                            const quiet = 2;
                            const total = n + quiet * 2;
                            const cell = Math.floor(Math.min(width, height) / total);
                            if (cell <= 0)
                                return;

                            const offsetX = Math.floor((width - cell * total) / 2);
                            const offsetY = Math.floor((height - cell * total) / 2);
                            ctx.fillStyle = "#111111";

                            for (let r = 0; r < n; r++) {
                                for (let c = 0; c < n; c++) {
                                    if (Number(mods[r * n + c]) > 0) {
                                        ctx.fillRect(offsetX + (c + quiet) * cell, offsetY + (r + quiet) * cell, cell, cell);
                                    }
                                }
                            }
                        }
                    }

                    StyledText {
                        anchors.centerIn: parent
                        visible: NadiLink.qrSize <= 0
                        text: NadiLink.available ? Tr.tr("No QR") : Tr.tr("Offline")
                        color: "#555555"
                        font: Tokens.font.label.small
                    }
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: Tokens.spacing.small

                    StyledText {
                        Layout.fillWidth: true
                        text: Tr.tr("Scan QR code from Nadi Link on Android")
                        font: Tokens.font.body.medium
                        wrapMode: Text.WordWrap
                    }

                    StyledText {
                        Layout.fillWidth: true
                        text: NadiLink.lanIps.length > 0
                            ? `${Tr.tr("LAN address")}: ${NadiLink.lanIps.join(", ")}:${NadiLink.tlsPort}`
                            : `${Tr.tr("Listening port")}: ${NadiLink.tlsPort}`
                        color: Colours.palette.m3onSurfaceVariant
                        font: Tokens.font.label.small
                        wrapMode: Text.WordWrap
                    }

                    StyledText {
                        Layout.fillWidth: true
                        text: Tr.tr("Verify the 6-digit SAS code on both screens before approving.")
                        color: Colours.palette.m3outline
                        font: Tokens.font.label.small
                        wrapMode: Text.WordWrap
                    }
                }
            }
        }

        // Manual IP pairing
        ConnectedRect {
            last: true
            Layout.fillWidth: true
            implicitHeight: directPairRow.implicitHeight + directPairRow.anchors.margins * 2

            RowLayout {
                id: directPairRow

                anchors.fill: parent
                anchors.margins: Tokens.padding.medium
                anchors.leftMargin: Tokens.padding.largeIncreased
                anchors.rightMargin: Tokens.padding.largeIncreased
                spacing: Tokens.spacing.small

                StyledTextField {
                    id: directIpField

                    Layout.fillWidth: true
                    placeholderText: Tr.tr("Peer IP address (e.g. 192.168.1.42)")
                    leadingIcon: "lan"
                    enabled: NadiLink.available
                    inputMethodHints: Qt.ImhNoAutoUppercase | Qt.ImhNoPredictiveText
                }

                StyledTextField {
                    id: directPortField

                    Layout.preferredWidth: 108
                    placeholderText: Tr.tr("Port")
                    text: "45887"
                    enabled: NadiLink.available
                    inputMethodHints: Qt.ImhDigitsOnly
                }

                TextButton {
                    text: Tr.tr("Pair")
                    type: TextButton.Filled
                    disabled: !NadiLink.available || directIpField.text.trim().length === 0
                    onClicked: {
                        const port = parseInt(directPortField.text, 10) || 45887;
                        NadiLink.startPairDirect(directIpField.text, port);
                    }
                }
            }
        }

        // 3. Pending Pairing Requests
        SectionHeader {
            visible: NadiLink.pendingPairs.length > 0
            text: Tr.tr("Pairing Requests")
        }

        Repeater {
            model: NadiLink.pendingPairs

            ConnectedRect {
                id: pairCard

                required property var modelData
                required property int index

                first: index === 0
                last: index === NadiLink.pendingPairs.length - 1
                Layout.fillWidth: true
                implicitHeight: pairCol.implicitHeight + pairCol.anchors.margins * 2

                ColumnLayout {
                    id: pairCol

                    anchors.fill: parent
                    anchors.margins: Tokens.padding.medium
                    anchors.leftMargin: Tokens.padding.largeIncreased
                    anchors.rightMargin: Tokens.padding.largeIncreased
                    spacing: Tokens.spacing.small

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: Tokens.spacing.medium

                        MaterialIcon {
                            text: "verified_user"
                            color: Colours.palette.m3primary
                            fontStyle: Tokens.font.icon.medium
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 0

                            StyledText {
                                Layout.fillWidth: true
                                text: String(pairCard.modelData.peer_name || pairCard.modelData.peer_id || "")
                                font: Tokens.font.body.medium
                                elide: Text.ElideRight
                            }

                            StyledText {
                                Layout.fillWidth: true
                                text: `${root.tierLabel(pairCard.modelData.peer_tier)} • ${pairCard.modelData.peer_ip}:${pairCard.modelData.peer_tls_port}`
                                color: Colours.palette.m3outline
                                font: Tokens.font.label.small
                                elide: Text.ElideRight
                            }
                        }

                        StyledRect {
                            implicitWidth: sasLabel.implicitWidth + Tokens.padding.large * 2
                            implicitHeight: sasLabel.implicitHeight + Tokens.padding.small * 2
                            radius: Tokens.rounding.medium
                            color: Colours.palette.m3primaryContainer

                            StyledText {
                                id: sasLabel

                                anchors.centerIn: parent
                                text: String(pairCard.modelData.sas_code || "------")
                                color: Colours.palette.m3onPrimaryContainer
                                font: Tokens.font.title.medium
                            }
                        }
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: Tokens.spacing.small

                        Item { Layout.fillWidth: true }

                        TextButton {
                            text: Tr.tr("Reject")
                            type: TextButton.Tonal
                            onClicked: NadiLink.rejectPair(String(pairCard.modelData.session_id || ""))
                        }

                        TextButton {
                            text: Tr.tr("Approve")
                            type: TextButton.Filled
                            onClicked: NadiLink.approvePair(String(pairCard.modelData.session_id || ""))
                        }
                    }
                }
            }
        }

        // 4. Nearby Discovered Devices
        RowLayout {
            Layout.fillWidth: true
            Layout.topMargin: Tokens.spacing.largeIncreased - Tokens.spacing.extraSmall / 2
            Layout.bottomMargin: Tokens.spacing.extraSmall

            StyledText {
                Layout.fillWidth: true
                Layout.leftMargin: Tokens.padding.small
                text: Tr.tr("Nearby Devices")
                color: Colours.palette.m3onSurfaceVariant
                font: Tokens.font.label.medium
            }

            TextButton {
                text: Tr.tr("Rescan")
                type: TextButton.Text
                disabled: !NadiLink.available
                onClicked: NadiLink.triggerRescan()
            }
        }

        InfoRow {
            visible: NadiLink.discoveredPeers.length === 0
            first: true
            last: true
            icon: "radar"
            label: Tr.tr("No nearby unpaired devices")
            value: NadiLink.available ? Tr.tr("Listening") : Tr.tr("Offline")
            subtext: Tr.tr("Ensure both devices are on the same LAN or pair via IP above.")
        }

        Repeater {
            model: NadiLink.discoveredPeers

            ConnectedRect {
                id: discCard

                required property var modelData
                required property int index

                first: index === 0
                last: index === NadiLink.discoveredPeers.length - 1
                Layout.fillWidth: true
                implicitHeight: discRow.implicitHeight + discRow.anchors.margins * 2

                RowLayout {
                    id: discRow

                    anchors.fill: parent
                    anchors.margins: Tokens.padding.medium
                    anchors.leftMargin: Tokens.padding.largeIncreased
                    anchors.rightMargin: Tokens.padding.largeIncreased
                    spacing: Tokens.spacing.medium

                    StyledRect {
                        implicitWidth: implicitHeight
                        implicitHeight: discIcon.implicitHeight + Tokens.padding.small * 2
                        radius: Tokens.rounding.full
                        color: Colours.palette.m3secondaryContainer

                        MaterialIcon {
                            id: discIcon

                            anchors.centerIn: parent
                            text: root.platformIcon(discCard.modelData.platform)
                            color: Colours.palette.m3onSecondaryContainer
                            fontStyle: Tokens.font.icon.medium
                        }
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 0

                        StyledText {
                            Layout.fillWidth: true
                            text: String(discCard.modelData.device_name || discCard.modelData.device_id || "")
                            font: Tokens.font.body.small
                            elide: Text.ElideRight
                        }

                        StyledText {
                            Layout.fillWidth: true
                            text: `${root.tierLabel(discCard.modelData.tier)} • ${discCard.modelData.ip}:${discCard.modelData.tls_port}`
                            color: Colours.palette.m3outline
                            font: Tokens.font.label.small
                            elide: Text.ElideRight
                        }
                    }

                    TextButton {
                        text: Tr.tr("Pair")
                        type: TextButton.Tonal
                        disabled: !NadiLink.available
                        onClicked: NadiLink.startPair(String(discCard.modelData.device_id || ""))
                    }
                }
            }
        }

        // 5. Paired Devices
        SectionHeader {
            text: Tr.tr("Paired Devices")
        }

        InfoRow {
            visible: NadiLink.pairedPeers.length === 0
            first: true
            last: true
            icon: "devices"
            label: Tr.tr("No paired devices yet")
            value: ""
            subtext: Tr.tr("Scan the QR code above or click Pair on a nearby device.")
        }

        Repeater {
            model: NadiLink.pairedPeers

            ConnectedRect {
                id: peerCard

                required property var modelData
                required property int index

                readonly property string peerId: String(modelData.device_id || "")
                readonly property string peerName: String(modelData.device_name || peerId)
                readonly property bool isOnline: Boolean(modelData.connected)
                readonly property bool supportsRootShell: root.hasCapability(modelData.capabilities, "root_shell")

                first: index === 0
                last: index === NadiLink.pairedPeers.length - 1
                Layout.fillWidth: true
                implicitHeight: peerCol.implicitHeight + peerCol.anchors.margins * 2

                ColumnLayout {
                    id: peerCol

                    anchors.fill: parent
                    anchors.margins: Tokens.padding.medium
                    anchors.leftMargin: Tokens.padding.largeIncreased
                    anchors.rightMargin: Tokens.padding.largeIncreased
                    spacing: Tokens.spacing.small

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: Tokens.spacing.medium

                        StyledRect {
                            implicitWidth: implicitHeight
                            implicitHeight: peerIcon.implicitHeight + Tokens.padding.small * 2
                            radius: Tokens.rounding.full
                            color: peerCard.isOnline ? Colours.palette.m3primary : Colours.palette.m3secondaryContainer

                            MaterialIcon {
                                id: peerIcon

                                anchors.centerIn: parent
                                text: root.platformIcon(peerCard.modelData.platform)
                                color: peerCard.isOnline ? Colours.palette.m3onPrimary : Colours.palette.m3onSecondaryContainer
                                fontStyle: Tokens.font.icon.medium
                            }
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 0

                            StyledText {
                                Layout.fillWidth: true
                                text: peerCard.peerName
                                font: Tokens.font.body.small
                                elide: Text.ElideRight
                            }

                            StyledText {
                                Layout.fillWidth: true
                                text: {
                                    const tier = root.tierLabel(peerCard.modelData.tier);
                                    const addr = peerCard.modelData.ip ? `${peerCard.modelData.ip}:${peerCard.modelData.tls_port}` : Tr.tr("No IP");
                                    const stateStr = peerCard.isOnline
                                        ? (peerCard.modelData.rtt_ms !== undefined && peerCard.modelData.rtt_ms !== null
                                            ? `${Tr.tr("Online")} (${peerCard.modelData.rtt_ms} ms)`
                                            : Tr.tr("Online"))
                                        : Tr.tr("Offline");
                                    return `${tier} • ${stateStr} • ${addr}`;
                                }
                                color: peerCard.isOnline ? Colours.palette.m3primary : Colours.palette.m3outline
                                font: Tokens.font.label.small
                                elide: Text.ElideRight
                            }
                        }

                        TextButton {
                            text: Tr.tr("Send File")
                            type: TextButton.Tonal
                            disabled: !NadiLink.available || !peerCard.isOnline
                            onClicked: {
                                root.sendTargetDeviceId = peerCard.peerId;
                                root.sendTargetDeviceName = peerCard.peerName;
                                sendFileDialog.open();
                            }
                        }

                        TextButton {
                            text: Tr.tr("Unpair")
                            type: TextButton.Text
                            disabled: !NadiLink.available
                            onClicked: NadiLink.unpair(peerCard.peerId)
                        }
                    }

                    // Per-device clipboard toggle
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: Tokens.spacing.medium

                        StyledText {
                            Layout.fillWidth: true
                            text: Tr.tr("Clipboard sync with this device")
                            color: Colours.palette.m3onSurfaceVariant
                            font: Tokens.font.label.small
                        }

                        StyledSwitch {
                            id: peerClipSwitch

                            disabled: !NadiLink.available
                            onToggled: NadiLink.setPeerClipboardEnabled(peerCard.peerId, checked)
                        }

                        Binding {
                            target: peerClipSwitch
                            property: "checked"
                            value: Boolean(peerCard.modelData.clipboard_enabled ?? true)
                        }
                    }

                    // Conditional Root Shell runner (Root / ColorOS devices advertising "root_shell")
                    ColumnLayout {
                        visible: peerCard.supportsRootShell
                        Layout.fillWidth: true
                        spacing: Tokens.spacing.extraSmall

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: Tokens.spacing.small

                            StyledTextField {
                                id: rootCmdField

                                Layout.fillWidth: true
                                placeholderText: Tr.tr("Remote root shell command (e.g. id)")
                                leadingIcon: "terminal"
                                enabled: NadiLink.available && peerCard.isOnline && !NadiLink.rootExecBusy
                                onAccepted: {
                                    root.rootTargetDeviceId = peerCard.peerId;
                                    NadiLink.execRootCommand(peerCard.peerId, text);
                                }
                            }

                            TextButton {
                                text: NadiLink.rootExecBusy ? Tr.tr("Running…") : Tr.tr("Run")
                                type: TextButton.Filled
                                disabled: !NadiLink.available || !peerCard.isOnline || NadiLink.rootExecBusy || rootCmdField.text.trim().length === 0
                                onClicked: {
                                    root.rootTargetDeviceId = peerCard.peerId;
                                    NadiLink.execRootCommand(peerCard.peerId, rootCmdField.text);
                                }
                            }
                        }

                        StyledRect {
                            visible: root.rootTargetDeviceId === peerCard.peerId
                                && (Boolean(NadiLink.lastRootExecResult.stdout) || Boolean(NadiLink.lastRootExecResult.stderr) || NadiLink.lastRootExecResult.exit_code !== undefined)
                            Layout.fillWidth: true
                            implicitHeight: rootOutText.implicitHeight + Tokens.padding.small * 2
                            radius: Tokens.rounding.small
                            color: Colours.tPalette.m3surfaceContainerHigh

                            StyledText {
                                id: rootOutText

                                anchors.fill: parent
                                anchors.margins: Tokens.padding.small
                                text: {
                                    const r = NadiLink.lastRootExecResult;
                                    const code = r.exit_code !== undefined ? `[exit ${r.exit_code}] ` : "";
                                    const body = (r.stdout || r.stderr || "").trim();
                                    return body ? `${code}\n${body}` : `${code}(no output)`;
                                }
                                color: Colours.palette.m3onSurfaceVariant
                                font: Tokens.font.label.small
                                wrapMode: Text.WrapAnywhere
                            }
                        }
                    }
                }
            }
        }

        // 6. Recent Transfers
        RowLayout {
            Layout.fillWidth: true
            Layout.topMargin: Tokens.spacing.largeIncreased - Tokens.spacing.extraSmall / 2
            Layout.bottomMargin: Tokens.spacing.extraSmall

            StyledText {
                Layout.fillWidth: true
                Layout.leftMargin: Tokens.padding.small
                text: Tr.tr("Recent Transfers")
                color: Colours.palette.m3onSurfaceVariant
                font: Tokens.font.label.medium
            }

            TextButton {
                visible: NadiLink.transfers.length > 0
                text: Tr.tr("Clear history")
                type: TextButton.Text
                disabled: !NadiLink.available
                onClicked: NadiLink.clearTransfers()
            }
        }

        InfoRow {
            visible: NadiLink.transfers.length === 0
            first: true
            last: true
            icon: "swap_horiz"
            label: Tr.tr("No file transfers yet")
            value: ""
            subtext: Tr.tr("Send files from here or right-click any file in Files → Send to Device…")
        }

        Repeater {
            model: NadiLink.transfers

            ConnectedRect {
                id: xferCard

                required property var modelData
                required property int index

                readonly property real progressRatio: Number(modelData.total_bytes || 0) > 0
                    ? Math.min(1.0, Number(modelData.bytes_transferred || 0) / Number(modelData.total_bytes || 1))
                    : 0.0
                readonly property string stateKey: String(modelData.state || "")

                first: index === 0
                last: index === NadiLink.transfers.length - 1
                Layout.fillWidth: true
                implicitHeight: xferCol.implicitHeight + xferCol.anchors.margins * 2

                ColumnLayout {
                    id: xferCol

                    anchors.fill: parent
                    anchors.margins: Tokens.padding.medium
                    anchors.leftMargin: Tokens.padding.largeIncreased
                    anchors.rightMargin: Tokens.padding.largeIncreased
                    spacing: Tokens.spacing.extraSmall

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: Tokens.spacing.medium

                        MaterialIcon {
                            text: xferCard.modelData.direction === "send" ? "upload" : "download"
                            color: xferCard.stateKey === "failed" ? Colours.palette.m3error : Colours.palette.m3primary
                            fontStyle: Tokens.font.icon.medium
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 0

                            StyledText {
                                Layout.fillWidth: true
                                text: String(xferCard.modelData.summary || "")
                                font: Tokens.font.body.small
                                elide: Text.ElideRight
                            }

                            StyledText {
                                Layout.fillWidth: true
                                text: {
                                    const dirLabel = xferCard.modelData.direction === "send" ? Tr.tr("To") : Tr.tr("From");
                                    const bytes = `${root.formatBytes(xferCard.modelData.bytes_transferred)} / ${root.formatBytes(xferCard.modelData.total_bytes)}`;
                                    const base = `${dirLabel} ${xferCard.modelData.peer_name} • ${root.transferStateLabel(xferCard.stateKey)} • ${bytes}`;
                                    return xferCard.modelData.error_message ? `${base} (${xferCard.modelData.error_message})` : base;
                                }
                                color: xferCard.stateKey === "failed" ? Colours.palette.m3error : Colours.palette.m3outline
                                font: Tokens.font.label.small
                                elide: Text.ElideRight
                            }
                        }

                        TextButton {
                            visible: xferCard.stateKey === "transferring"
                            text: Tr.tr("Cancel")
                            type: TextButton.Tonal
                            onClicked: NadiLink.cancelTransfer(String(xferCard.modelData.id || ""))
                        }
                    }

                    StyledRect {
                        visible: xferCard.stateKey === "transferring"
                        Layout.fillWidth: true
                        implicitHeight: 4
                        radius: Tokens.rounding.full
                        color: Colours.tPalette.m3surfaceContainerHighest

                        StyledRect {
                            width: Math.max(0, Math.round(parent.width * xferCard.progressRatio))
                            height: parent.height
                            radius: Tokens.rounding.full
                            color: Colours.palette.m3primary
                        }
                    }
                }
            }
        }
    }
}
