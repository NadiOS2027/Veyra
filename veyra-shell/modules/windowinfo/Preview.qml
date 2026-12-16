// Modified for Veyra (2026-12-02, updated 2026-12-06): Drive window preview from compositor offscreen capture via Hypr IPC.
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Quickshell
import Quickshell.Widgets
import Caelestia.Config
import Caelestia.I18n
import Caelestia.Models
import qs.components
import qs.services
import qs.utils

Item {
    id: root

    required property ShellScreen screen
    required property var client

    readonly property string clientClass: root.client?.lastIpcObject?.class ?? ""
    readonly property var clientEntry: clientClass.length > 0
        ? (DesktopAppRegistry.heuristicLookup(clientClass) ?? DesktopEntries.heuristicLookup(clientClass))
        : null

    readonly property string clientAddress: String(root.client?.address ?? "")
    readonly property int captureW: Math.max(240, Math.min(960, Math.round(preview.implicitWidth * 2)))
    readonly property int captureH: Math.max(160, Math.min(720, Math.round(preview.height * 2)))
    property bool showB: false
    property bool hasFrame: false
    property string loadedAddress: ""
    property string lastQueuedSource: ""

    function syncPreviewSource(): void {
        const addr = root.clientAddress;
        if (addr.length === 0 || addr !== root.loadedAddress) {
            root.hasFrame = false;
            root.loadedAddress = addr;
            root.lastQueuedSource = "";
            bufA.source = "";
            bufB.source = "";
        }
        if (addr.length > 0 && Hypr.previewWindowId === addr && Hypr.previewImageSource.length > 0 && Hypr.previewImageSource !== root.lastQueuedSource) {
            root.lastQueuedSource = Hypr.previewImageSource;
            if (root.showB)
                bufA.source = Hypr.previewImageSource;
            else
                bufB.source = Hypr.previewImageSource;
        }
    }

    function refreshPreview(): void {
        if (root.visible && root.clientAddress.length > 0)
            Hypr.requestFocusedPreview(root.captureW, root.captureH);
    }

    Layout.preferredWidth: preview.implicitWidth + Tokens.padding.extraLargeIncreased
    Layout.fillHeight: true

    Component.onCompleted: {
        syncPreviewSource();
        refreshPreview();
    }
    onClientAddressChanged: {
        syncPreviewSource();
        refreshPreview();
    }
    onVisibleChanged: {
        if (visible) {
            syncPreviewSource();
            refreshPreview();
        }
    }

    Connections {
        target: Hypr

        function onPreviewWindowIdChanged(): void {
            root.syncPreviewSource();
        }

        function onPreviewImageSourceChanged(): void {
            root.syncPreviewSource();
        }
    }

    Timer {
        interval: 750
        repeat: true
        running: root.visible && root.clientAddress.length > 0
        onTriggered: root.refreshPreview()
    }

    ClipRect {
        id: preview

        anchors.horizontalCenter: parent.horizontalCenter
        anchors.top: parent.top
        anchors.bottom: label.top
        anchors.topMargin: Tokens.padding.large
        anchors.bottomMargin: Tokens.spacing.medium

        implicitWidth: {
            const sz = root.client?.lastIpcObject?.size;
            const ratio = (sz && sz[1] > 0) ? (sz[0] / sz[1]) : (root.screen.width / Math.max(1, root.screen.height));
            return Math.max(180, height * Math.min(root.screen.width / Math.max(1, root.screen.height), ratio));
        }

        color: Colours.tPalette.m3surfaceContainer
        radius: Tokens.rounding.medium

        Loader {
            asynchronous: true
            anchors.centerIn: parent
            active: !root.client

            sourceComponent: ColumnLayout {
                spacing: 0

                MaterialIcon {
                    Layout.alignment: Qt.AlignHCenter
                    text: "web_asset_off"
                    color: Colours.palette.m3outline
                    fontStyle: Tokens.font.icon.builders.extraLarge.scale(3).build()
                }

                StyledText {
                    Layout.alignment: Qt.AlignHCenter
                    text: Tr.tr("No active client")
                    color: Colours.palette.m3outline
                    font: Tokens.font.body.builders.large.size(28).weight(Font.Medium).build()
                }

                StyledText {
                    Layout.alignment: Qt.AlignHCenter
                    text: Tr.tr("Try switching to a window")
                    color: Colours.palette.m3outline
                    font: Tokens.font.body.large
                }
            }
        }

        Image {
            id: bufA

            anchors.fill: parent
            z: !root.showB ? 2 : 1
            visible: Boolean(root.client)
            opacity: root.hasFrame && !root.showB ? 1 : 0
            cache: false
            asynchronous: true
            smooth: true
            fillMode: Image.PreserveAspectFit
            onStatusChanged: {
                if (status === Image.Ready && String(source).length > 0) {
                    root.showB = false;
                    root.hasFrame = true;
                }
            }
        }

        Image {
            id: bufB

            anchors.fill: parent
            z: root.showB ? 2 : 1
            visible: Boolean(root.client)
            opacity: root.hasFrame && root.showB ? 1 : 0
            cache: false
            asynchronous: true
            smooth: true
            fillMode: Image.PreserveAspectFit
            onStatusChanged: {
                if (status === Image.Ready && String(source).length > 0) {
                    root.showB = true;
                    root.hasFrame = true;
                }
            }
        }

        PapirusAppIcon {
            anchors.centerIn: parent
            z: 3
            implicitSize: 48
            visible: Boolean(root.client) && !root.hasFrame
            iconName: root.clientEntry?.icon ?? ""
            appId: root.clientEntry?.id ?? root.clientClass
            startupClass: root.clientClass
            fallbackLabel: root.clientEntry?.name || root.client?.title || root.clientClass
        }
    }

    StyledText {
        id: label

        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: parent.bottom
        anchors.bottomMargin: Tokens.padding.large

        animate: true
        text: {
            const client = root.client;
            if (!client)
                return Tr.tr("No active client");

            const mon = client.monitor;
            const at = client.lastIpcObject?.at ?? [0, 0];
            // TRANSLATORS: %1 = window title, %2 = monitor name, %3/%4 = x/y position in pixels
            return Tr.tr("%1 on monitor %2 at %3, %4").arg(client.title).arg(mon?.name ?? "").arg(at[0]).arg(at[1]);
        }
    }
}
