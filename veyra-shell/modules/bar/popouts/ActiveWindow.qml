import QtQuick
import QtQuick.Layouts
import Quickshell
import Quickshell.Widgets
import Caelestia.Config
import Caelestia.Models
import qs.components
import qs.services
import qs.utils

Item {
    id: root

    required property PopoutState popouts

    readonly property string activeClass: Hypr.activeToplevel?.lastIpcObject.class ?? ""
    readonly property var activeEntry: activeClass.length > 0
        ? (DesktopAppRegistry.heuristicLookup(activeClass) ?? DesktopEntries.heuristicLookup(activeClass))
        : null

    readonly property var winSize: Hypr.activeToplevel?.lastIpcObject?.size ?? [Hypr.previewWidth, Hypr.previewHeight]
    readonly property real aspectRatio: {
        const w = Number(winSize?.[0]) || 0;
        const h = Number(winSize?.[1]) || 0;
        return (w > 0 && h > 0) ? Math.max(0.6, Math.min(2.4, w / h)) : (16 / 10);
    }
    readonly property int maxPreviewSize: Math.max(220, Tokens.sizes.bar.windowPreviewSize || 340)
    readonly property int previewBoxWidth: Math.min(maxPreviewSize, Math.max(220, Math.round(maxPreviewSize * Math.min(1.0, aspectRatio))))
    readonly property int previewBoxHeight: Math.min(Math.round(maxPreviewSize * 0.72), Math.max(130, Math.round(previewBoxWidth / aspectRatio)))
    readonly property string activeAddress: String(Hypr.activeToplevel?.address ?? "")
    property bool showB: false
    property bool hasFrame: false
    property string loadedAddress: ""
    property string lastQueuedSource: ""

    function syncPreviewSource(): void {
        const addr = root.activeAddress;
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
        if (root.visible && root.activeAddress.length > 0)
            Hypr.requestFocusedPreview(root.previewBoxWidth * 2, root.previewBoxHeight * 2);
    }

    implicitWidth: Hypr.activeToplevel ? child.implicitWidth : -Tokens.padding.extraLargeIncreased
    implicitHeight: child.implicitHeight

    Component.onCompleted: {
        syncPreviewSource();
        refreshPreview();
    }
    onActiveAddressChanged: {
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

        function onActiveToplevelChanged(): void {
            root.syncPreviewSource();
            root.refreshPreview();
        }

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
        running: root.visible && root.activeAddress.length > 0
        onTriggered: root.refreshPreview()
    }

    Column {
        id: child

        anchors.centerIn: parent
        spacing: Tokens.spacing.medium

        RowLayout {
            id: detailsRow

            anchors.left: parent.left
            anchors.right: parent.right
            spacing: Tokens.spacing.medium

            PapirusAppIcon {
                id: icon

                Layout.alignment: Qt.AlignVCenter
                implicitSize: details.implicitHeight
                iconName: root.activeEntry?.icon ?? ""
                appId: root.activeEntry?.id ?? root.activeClass
                startupClass: root.activeClass
                fallbackLabel: root.activeEntry?.name || Hypr.activeToplevel?.title || root.activeClass
            }

            ColumnLayout {
                id: details

                spacing: 0
                Layout.fillWidth: true

                StyledText {
                    Layout.fillWidth: true
                    text: Hypr.activeToplevel?.title ?? ""
                    font: Tokens.font.body.medium
                    elide: Text.ElideRight
                }

                StyledText {
                    Layout.fillWidth: true
                    text: Hypr.activeToplevel?.lastIpcObject.class ?? ""
                    color: Colours.palette.m3onSurfaceVariant
                    elide: Text.ElideRight
                }
            }

            Item {
                implicitWidth: expandIcon.implicitHeight + Tokens.padding.small
                implicitHeight: expandIcon.implicitHeight + Tokens.padding.small

                Layout.alignment: Qt.AlignVCenter

                StateLayer {
                    radius: Tokens.rounding.large
                    onClicked: root.popouts.detachRequested("winfo")
                }

                MaterialIcon {
                    id: expandIcon

                    anchors.centerIn: parent
                    anchors.horizontalCenterOffset: font.pointSize * 0.05

                    text: "chevron_right"

                    fontStyle: Tokens.font.icon.large
                }
            }
        }

        ClippingWrapperRectangle {
            color: Colours.tPalette.m3surfaceContainer
            radius: Tokens.rounding.medium
            implicitWidth: root.previewBoxWidth
            implicitHeight: root.previewBoxHeight

            Item {
                implicitWidth: root.previewBoxWidth
                implicitHeight: root.previewBoxHeight

                Image {
                    id: bufA

                    anchors.fill: parent
                    z: !root.showB ? 2 : 1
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

                ColumnLayout {
                    anchors.centerIn: parent
                    z: 3
                    spacing: Tokens.spacing.extraSmall
                    visible: !root.hasFrame

                    PapirusAppIcon {
                        Layout.alignment: Qt.AlignHCenter
                        implicitSize: 40
                        iconName: root.activeEntry?.icon ?? ""
                        appId: root.activeEntry?.id ?? root.activeClass
                        startupClass: root.activeClass
                        fallbackLabel: root.activeEntry?.name || Hypr.activeToplevel?.title || root.activeClass
                    }
                }
            }
        }
    }
}
