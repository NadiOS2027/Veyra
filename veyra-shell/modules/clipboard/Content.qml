pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Quickshell
import Caelestia
import Caelestia.Config
import Caelestia.I18n
import Caelestia.Services
import qs.components
import qs.components.containers
import qs.components.controls
import qs.services

Item {
    id: root

    required property ShellScreen screen
    required property ScreenState screenState
    required property real maxHeight

    property string filterKind: "all" // "all" | "text" | "image" | "pinned"

    readonly property int padding: Tokens.padding.large
    readonly property int panelWidth: Math.min(640, Math.max(460, screen.width - Config.border.thickness * 2 - Tokens.padding.extraLarge * 2))
    readonly property bool historyEnabled: Boolean(VeyraServices.config?.services?.clipboard_history_enabled ?? true)

    readonly property var rawEntries: {
        const list = VeyraServices.clipboardHistory;
        if (!list || typeof list.length !== "number")
            return [];
        const out = [];
        for (let i = 0; i < list.length; ++i)
            out.push(list[i]);
        return out;
    }

    readonly property var filteredEntries: {
        const q = search.text.trim().toLowerCase();
        const fk = root.filterKind;
        const out = [];
        for (let i = 0; i < root.rawEntries.length; ++i) {
            const e = root.rawEntries[i];
            if (!e)
                continue;
            const kind = String(e.kind ?? "");
            const pinned = Boolean(e.pinned);
            if (fk === "text" && kind !== "text")
                continue;
            if (fk === "image" && kind !== "image")
                continue;
            if (fk === "pinned" && !pinned)
                continue;
            if (q.length > 0) {
                const hay = (String(e.text ?? "") + " " + String(e.preview ?? "") + " " + String(e.mime_type ?? "")).toLowerCase();
                if (!hay.includes(q))
                    continue;
            }
            out.push(e);
        }
        return out;
    }

    readonly property bool hasUnpinned: rawEntries.some(e => e && !e.pinned)

    function formatBytes(bytes: int): string {
        const b = Number(bytes) || 0;
        if (b < 1024)
            return `${b} B`;
        if (b < 1024 * 1024)
            return `${(b / 1024).toFixed(1)} KiB`;
        return `${(b / (1024 * 1024)).toFixed(2)} MiB`;
    }

    function formatRelativeTime(ms: real): string {
        const ts = Number(ms) || 0;
        if (ts <= 0)
            return "";
        const diffSec = Math.max(0, Math.floor((Date.now() - ts) / 1000));
        if (diffSec < 60)
            return Tr.tr("Just now");
        const diffMin = Math.floor(diffSec / 60);
        if (diffMin < 60)
            return Tr.tr("%1 min ago").arg(diffMin);
        const diffHr = Math.floor(diffMin / 60);
        if (diffHr < 24)
            return Tr.tr("%1 hr ago").arg(diffHr);
        const diffDay = Math.floor(diffHr / 24);
        return Tr.tr("%1 d ago").arg(diffDay);
    }

    function mimeTag(mime: string): string {
        const m = String(mime || "").toLowerCase();
        if (m.includes("png"))
            return "PNG";
        if (m.includes("webp"))
            return "WEBP";
        if (m.includes("jpeg") || m.includes("jpg"))
            return "JPEG";
        if (m.includes("bmp"))
            return "BMP";
        return Tr.tr("Image");
    }

    function activateEntry(entry: var): void {
        if (!entry || !entry.id)
            return;
        const ok = VeyraServices.copyClipboardEntry(String(entry.id));
        if (ok) {
            root.screenState.clipboard = false;
            Toaster.toast(Tr.tr("Clipboard"), Tr.tr("Copied to clipboard"), "content_paste", Toast.Success, 2000);
        } else {
            Toaster.toast(Tr.tr("Clipboard"), Tr.tr("Failed copying clipboard entry"), "error", Toast.Error, 3000);
        }
    }

    function deleteCurrent(): void {
        const item = listView.currentItem;
        const entry = item?.modelData ?? null;
        if (entry && entry.id)
            VeyraServices.deleteClipboardEntry(String(entry.id));
    }

    readonly property real desiredListHeight: {
        const contentH = listView.count > 0 ? Math.min(420, Math.max(120, listView.contentHeight)) : 168;
        const upperLimit = Math.max(180, root.maxHeight - headerCol.implicitHeight - search.implicitHeight - padding * 4);
        return Math.min(contentH, upperLimit);
    }

    implicitWidth: root.panelWidth
    implicitHeight: headerCol.implicitHeight + desiredListHeight + search.implicitHeight + padding * 3 + search.anchors.bottomMargin

    ColumnLayout {
        id: headerCol

        anchors.top: parent.top
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.topMargin: root.padding
        anchors.leftMargin: root.padding
        anchors.rightMargin: root.padding
        spacing: Tokens.spacing.small

        RowLayout {
            Layout.fillWidth: true
            spacing: Tokens.spacing.small

            StyledRect {
                implicitWidth: 34
                implicitHeight: 34
                radius: Tokens.rounding.full
                color: Colours.palette.m3primaryContainer

                MaterialIcon {
                    anchors.centerIn: parent
                    text: "content_paste"
                    fill: 1
                    color: Colours.palette.m3onPrimaryContainer
                    fontStyle: Tokens.font.icon.medium
                }
            }

            StyledText {
                text: Tr.tr("Clipboard History")
                font: Tokens.font.title.medium
            }

            StyledRect {
                implicitWidth: countTxt.implicitWidth + Tokens.padding.medium * 2
                implicitHeight: 24
                radius: Tokens.rounding.full
                color: Colours.palette.m3surfaceContainerHigh

                StyledText {
                    id: countTxt

                    anchors.centerIn: parent
                    text: String(root.rawEntries.length)
                    color: Colours.palette.m3onSurfaceVariant
                    font: Tokens.font.label.small
                }
            }

            StyledRect {
                visible: !root.historyEnabled
                implicitWidth: pausedRow.implicitWidth + Tokens.padding.medium * 2
                implicitHeight: 24
                radius: Tokens.rounding.full
                color: Colours.palette.m3errorContainer

                RowLayout {
                    id: pausedRow

                    anchors.centerIn: parent
                    spacing: 4

                    MaterialIcon {
                        text: "pause_circle"
                        color: Colours.palette.m3onErrorContainer
                        fontStyle: Tokens.font.icon.small
                    }

                    StyledText {
                        text: Tr.tr("Clipboard history is paused")
                        color: Colours.palette.m3onErrorContainer
                        font: Tokens.font.label.small
                    }
                }
            }

            Item {
                Layout.fillWidth: true
            }

            IconTextButton {
                visible: root.rawEntries.length > 0
                icon: "delete_sweep"
                text: root.hasUnpinned ? Tr.tr("Clear unpinned") : Tr.tr("Clear all")
                type: IconTextButton.Text
                onClicked: VeyraServices.clearClipboardHistory(root.hasUnpinned)
            }
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: Tokens.spacing.small

            Repeater {
                model: [
                    { key: "all", label: Tr.tr("All"), icon: "select_all" },
                    { key: "text", label: Tr.tr("Text"), icon: "notes" },
                    { key: "image", label: Tr.tr("Images"), icon: "image" },
                    { key: "pinned", label: Tr.tr("Pinned"), icon: "keep" }
                ]

                delegate: IconTextButton {
                    required property var modelData

                    isToggle: true
                    checked: root.filterKind === modelData.key
                    type: checked ? IconTextButton.Tonal : IconTextButton.Text
                    icon: modelData.icon
                    text: modelData.label
                    onClicked: root.filterKind = modelData.key
                }
            }
        }
    }

    Item {
        id: listContainer

        anchors.top: headerCol.bottom
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: search.top
        anchors.topMargin: root.padding
        anchors.bottomMargin: root.padding
        anchors.leftMargin: root.padding
        anchors.rightMargin: root.padding

        StyledListView {
            id: listView

            anchors.fill: parent
            clip: true
            spacing: Tokens.spacing.small

            model: ScriptModel {
                values: root.filteredEntries
                onValuesChanged: {
                    if (listView.count > 0 && listView.currentIndex < 0)
                        listView.currentIndex = 0;
                    else if (listView.currentIndex >= listView.count)
                        listView.currentIndex = Math.max(0, listView.count - 1);
                }
            }

            preferredHighlightBegin: 0
            preferredHighlightEnd: height
            highlightRangeMode: ListView.ApplyRange

            highlightFollowsCurrentItem: false
            highlight: StyledRect {
                radius: Tokens.rounding.large
                color: Colours.palette.m3primary
                opacity: 0.12

                y: listView.currentItem?.y ?? 0
                implicitWidth: listView.width
                implicitHeight: listView.currentItem?.implicitHeight ?? 0
                visible: listView.count > 0 && listView.currentItem !== null

                Behavior on y {
                    Anim {}
                }
            }

            delegate: StyledRect {
                id: card

                required property var modelData
                required property int index

                readonly property bool isImage: String(modelData?.kind ?? "") === "image"
                readonly property bool isPinned: Boolean(modelData?.pinned)
                readonly property bool isCurrent: listView.currentIndex === index

                width: listView.width
                implicitHeight: isImage ? Math.max(82, cardRow.implicitHeight + Tokens.padding.medium * 2) : Math.max(66, cardRow.implicitHeight + Tokens.padding.medium * 2)
                radius: Tokens.rounding.large
                color: isCurrent ? Colours.palette.m3surfaceContainerHighest : Colours.tPalette.m3surfaceContainer

                StateLayer {
                    z: -1
                    radius: card.radius
                    onClicked: {
                        listView.currentIndex = card.index;
                        root.activateEntry(card.modelData);
                    }
                }

                RowLayout {
                    id: cardRow

                    anchors.fill: parent
                    anchors.margins: Tokens.padding.medium
                    spacing: Tokens.spacing.medium

                    ClipRect {
                        visible: card.isImage
                        Layout.preferredWidth: 88
                        Layout.preferredHeight: 62
                        radius: Tokens.rounding.small
                        color: Colours.palette.m3surfaceContainerHigh

                        Image {
                            anchors.fill: parent
                            source: card.isImage && card.modelData?.image_path ? ("file://" + String(card.modelData.image_path)) : ""
                            fillMode: Image.PreserveAspectCrop
                            asynchronous: true
                            cache: false
                        }
                    }

                    StyledRect {
                        visible: !card.isImage
                        Layout.preferredWidth: 36
                        Layout.preferredHeight: 36
                        radius: Tokens.rounding.full
                        color: card.isPinned ? Colours.palette.m3secondaryContainer : Colours.palette.m3surfaceContainerHigh

                        MaterialIcon {
                            anchors.centerIn: parent
                            text: card.isPinned ? "keep" : "notes"
                            fill: card.isPinned ? 1 : 0
                            color: card.isPinned ? Colours.palette.m3onSecondaryContainer : Colours.palette.m3onSurfaceVariant
                            fontStyle: Tokens.font.icon.medium
                        }
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 3

                        StyledText {
                            Layout.fillWidth: true
                            text: card.isImage
                                ? (root.mimeTag(card.modelData?.mime_type) + (Number(card.modelData?.width) > 0 ? ` · ${card.modelData.width} × ${card.modelData.height}` : ""))
                                : String(card.modelData?.text ?? card.modelData?.preview ?? "")
                            color: Colours.palette.m3onSurface
                            font: Tokens.font.body.medium
                            maximumLineCount: card.isImage ? 1 : 3
                            wrapMode: Text.WrapAnywhere
                            elide: Text.ElideRight
                        }

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: Tokens.spacing.small

                            StyledRect {
                                visible: card.isPinned
                                implicitWidth: pinChipLbl.implicitWidth + 10
                                implicitHeight: 18
                                radius: Tokens.rounding.full
                                color: Colours.palette.m3secondaryContainer

                                StyledText {
                                    id: pinChipLbl

                                    anchors.centerIn: parent
                                    text: Tr.tr("Pinned")
                                    color: Colours.palette.m3onSecondaryContainer
                                    font: Tokens.font.label.small
                                }
                            }

                            StyledText {
                                Layout.fillWidth: true
                                color: Colours.palette.m3outline
                                font: Tokens.font.label.small
                                elide: Text.ElideRight
                                text: {
                                    const timeStr = root.formatRelativeTime(card.modelData?.updated_at_ms);
                                    if (card.isImage) {
                                        const sz = root.formatBytes(card.modelData?.byte_size);
                                        return timeStr ? `${sz} · ${timeStr}` : sz;
                                    }
                                    const chars = Tr.tr("%1 chars").arg(Number(card.modelData?.char_count) || 0);
                                    const lines = Number(card.modelData?.line_count) || 1;
                                    const meta = lines > 1 ? `${chars} · ${Tr.tr("%1 lines").arg(lines)}` : chars;
                                    return timeStr ? `${meta} · ${timeStr}` : meta;
                                }
                            }
                        }
                    }

                    RowLayout {
                        spacing: 2

                        IconButton {
                            icon: "keep"
                            isToggle: true
                            checked: card.isPinned
                            type: checked ? IconButton.Tonal : IconButton.Text
                            onClicked: VeyraServices.setClipboardEntryPinned(String(card.modelData.id), !card.isPinned)
                        }

                        IconButton {
                            icon: "delete"
                            type: IconButton.Text
                            onClicked: VeyraServices.deleteClipboardEntry(String(card.modelData.id))
                        }
                    }
                }
            }
        }

        // Empty state
        Row {
            anchors.centerIn: parent
            spacing: Tokens.spacing.medium
            visible: listView.count === 0

            MaterialIcon {
                anchors.verticalCenter: parent.verticalCenter
                text: root.rawEntries.length === 0 ? "content_paste_off" : "manage_search"
                color: Colours.palette.m3onSurfaceVariant
                fontStyle: Tokens.font.icon.extraLarge
            }

            Column {
                anchors.verticalCenter: parent.verticalCenter

                StyledText {
                    text: root.rawEntries.length === 0 ? Tr.tr("No clipboard history yet") : Tr.tr("No matching entries")
                    color: Colours.palette.m3onSurfaceVariant
                    font: Tokens.font.body.builders.large.weight(Font.Medium).build()
                }

                StyledText {
                    text: root.rawEntries.length === 0
                        ? Tr.tr("Copy text or images anywhere on the desktop to save them here")
                        : Tr.tr("Try clearing your search or filter")
                    color: Colours.palette.m3onSurfaceVariant
                    font: Tokens.font.body.medium
                }
            }
        }
    }

    SearchBar {
        id: search

        objectName: "clipboardSearch"

        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        anchors.margins: root.padding
        anchors.bottomMargin: CUtils.clamp(root.padding - Config.border.thickness, 0, root.padding)

        topPadding: Math.round((Tokens.padding.medium + Tokens.padding.large) / 2)
        bottomPadding: Math.round((Tokens.padding.medium + Tokens.padding.large) / 2)

        placeholderText: Tr.tr("Search clipboard history…")

        onAccepted: {
            const currentItem = listView.currentItem;
            if (currentItem?.modelData)
                root.activateEntry(currentItem.modelData);
        }

        Keys.onUpPressed: listView.decrementCurrentIndex()
        Keys.onDownPressed: listView.incrementCurrentIndex()

        Keys.onEscapePressed: {
            if (search.text.length > 0)
                search.clear();
            else
                root.screenState.clipboard = false;
        }

        Keys.onDeletePressed: {
            if (search.text.length === 0)
                root.deleteCurrent();
        }

        Component.onCompleted: forceActiveFocus()

        Connections {
            function onClipboardChanged(): void {
                if (root.screenState.clipboard) {
                    VeyraServices.refreshClipboardHistory();
                    if (listView.count > 0)
                        listView.currentIndex = 0;
                    search.forceActiveFocus();
                } else {
                    search.text = "";
                    root.filterKind = "all";
                }
            }

            target: root.screenState
        }
    }

    Behavior on implicitHeight {
        enabled: root.screenState.clipboard

        Anim {}
    }
}
