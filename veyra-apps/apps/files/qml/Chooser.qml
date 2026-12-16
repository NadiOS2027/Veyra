pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Effects
import QtQuick.Layouts
import Veyra.UI

ApplicationWindow {
    id: root

    width: 1080
    height: 720
    minimumWidth: 780
    minimumHeight: 520
    visible: true
    color: Theme.surfaceLow
    title: ChooserBridge.dialogTitle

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

    property bool pathEditMode: false
    property bool previewOpen: false
    property int currentRow: -1
    property int selectionAnchor: -1
    property var selectedPaths: []
    property string selectedPath: ""
    property bool selectedIsDir: false
    property var multiSelection: ({})
    property string modalMode: "" // "" | "mkdir" | "rename"
    property string lastModalMode: "mkdir"
    property string modalInitialText: ""
    property string modalTargetPath: ""
    property bool modalTargetIsDir: false
    readonly property bool modalOpen: root.modalMode.length > 0
    property string modalError: ""
    readonly property bool isTextInputFocused: (root.pathEditMode && pathEditInput.activeFocus)
        || searchInput.activeFocus
        || (ChooserBridge.isSaveMode && saveNameInput.inputFocused)
        || (root.modalOpen && chooserModalInput.inputFocused)

    property int activeFilterIndex: 0

    function t(en: string, zh: string): string {
        return AppBridge.trBi(en, zh);
    }

    function iconBadgeBg(category: string, selected: bool): color {
        if (selected)
            return Theme.primary;
        switch (category) {
        case "folder":
            return Theme.secondaryContainer;
        case "image":
        case "video":
        case "audio":
            return Theme.tertiaryContainer;
        case "code":
        case "data":
            return Theme.infoContainer;
        case "config":
        case "package":
            return Theme.warningContainer;
        case "executable":
            return Theme.successContainer;
        case "pdf":
        case "security":
            return Theme.errorContainer;
        case "archive":
            return Theme.withAlpha(Theme.primary, Theme.darkMode ? 0.24 : 0.14);
        default:
            return Theme.surfaceHigh;
        }
    }

    function iconBadgeFg(category: string, selected: bool): color {
        if (selected)
            return Theme.primaryInk;
        switch (category) {
        case "folder":
            return Theme.secondaryContainerInk;
        case "image":
        case "video":
        case "audio":
            return Theme.tertiaryContainerInk;
        case "code":
        case "data":
            return Theme.info;
        case "config":
        case "package":
            return Theme.warning;
        case "executable":
            return Theme.successContainerInk;
        case "pdf":
        case "security":
            return Theme.errorContainerInk;
        case "archive":
            return Theme.primary;
        default:
            return Theme.inkMuted;
        }
    }

    function applyFilterGroup(idx: int): void {
        activeFilterIndex = idx;
        const groups = ChooserBridge.filterGroups;
        if (!groups || idx < 0 || idx >= groups.length) {
            Files.model.nameFilters = [];
            return;
        }
        Files.model.nameFilters = groups[idx].patterns || [];
    }

    function beginPathEdit(): void {
        root.pathEditMode = true;
        pathEditInput.text = Files.currentPath;
        Qt.callLater(() => {
            pathEditInput.forceActiveFocus();
            pathEditInput.selectAll();
        });
    }

    function commitPathEdit(): void {
        const target = pathEditInput.text.trim();
        root.pathEditMode = false;
        if (target.length > 0)
            Files.navigateTo(target);
    }

    function openRecommendedMenu(anchor: Item): void {
        const cur = Files.currentPath;
        const recs = Files.recommendedPlaces;
        const items = [];
        if (!Files.isPinned(cur)) {
            items.push({
                id: "pin_dir",
                icon: "add_circle",
                text: root.t("Pin Current Folder (%1)", "固定当前目录 (%1)").arg(cur.split("/").pop() || "/"),
                data: { path: cur }
            });
        }
        if (recs && recs.length > 0) {
            if (items.length > 0)
                items.push({ type: "separator" });
            for (let i = 0; i < recs.length; ++i) {
                const r = recs[i];
                items.push({
                    id: "pin_dir",
                    icon: String(r.icon || "folder"),
                    text: root.t("Add %1", "添加 %1").arg(root.t(String(r.en), String(r.zh))),
                    data: { path: String(r.path) }
                });
            }
        }
        chooserMenu.openAt(anchor, 0, anchor.height + 6, items);
    }

    function openModal(mode: string, initialText: string, targetPath: string, isDir: bool): void {
        root.pathEditMode = false;
        root.lastModalMode = mode;
        root.modalInitialText = initialText || "";
        root.modalTargetPath = targetPath || "";
        root.modalTargetIsDir = Boolean(isDir);
        root.modalMode = mode;
        root.modalError = "";
        chooserModalInput.setText(root.modalInitialText);
        Qt.callLater(() => {
            if (mode === "rename") {
                if (!root.modalTargetIsDir) {
                    const dot = root.modalInitialText.lastIndexOf(".");
                    if (dot > 0) {
                        chooserModalInput.focusInputRange(0, dot);
                        return;
                    }
                }
                chooserModalInput.focusInput(true);
            } else {
                chooserModalInput.focusInput(false);
            }
        });
    }

    function confirmModal(): void {
        if (root.modalMode.length === 0)
            return;
        const value = chooserModalInput.currentText;
        let ok = false;
        if (root.modalMode === "mkdir")
            ok = Files.createFolder(value);
        else if (root.modalMode === "rename")
            ok = Files.renameItem(root.modalTargetPath.length > 0 ? root.modalTargetPath : root.selectedPath, value);

        if (ok) {
            root.modalMode = "";
            root.modalTargetPath = "";
            root.modalTargetIsDir = false;
        } else {
            root.modalError = Files.lastError;
        }
    }

    function activeTargetPaths(fallbackPath: string): var {
        if (root.selectedPaths.length > 0)
            return root.selectedPaths;
        const keys = Object.keys(root.multiSelection);
        if (keys.length > 0)
            return keys;
        const p = fallbackPath && fallbackPath.length > 0 ? fallbackPath : root.selectedPath;
        return p.length > 0 ? [p] : [];
    }

    function openItemMenu(anchor: Item, mx: real, my: real, entry: var): void {
        const p = String(entry.path || "");
        const isDir = Boolean(entry.isDir);
        const targets = root.activeTargetPaths(p);
        const items = [
            { id: "open_entry", icon: "open_in_new", text: isDir ? root.t("Open Folder", "打开文件夹") : root.t("Select", "选择"), shortcut: "Enter", data: entry },
            { type: "separator" },
            { id: "copy", icon: "content_copy", text: root.t("Copy", "复制"), shortcut: "Ctrl+C", data: entry },
            { id: "cut", icon: "content_cut", text: root.t("Cut", "剪切"), shortcut: "Ctrl+X", data: entry },
            ...(Files.hasClipboardItem ? [
                { id: "paste", icon: "content_paste", text: root.t("Paste Here", "粘贴到当前目录"), shortcut: "Ctrl+V" }
            ] : []),
            ...(targets.length <= 1 ? [
                { id: "rename", icon: "edit", text: root.t("Rename", "重命名"), shortcut: "F2", data: entry }
            ] : []),
            { id: "copy_path", icon: "link", text: root.t("Copy Path", "复制路径"), shortcut: "Ctrl+Alt+C", data: entry },
            { type: "separator" },
            { id: "trash", icon: "delete", text: root.t("Move to Trash", "移入回收站"), shortcut: "Del", destructive: true, data: entry },
            { id: "delete_perm", icon: "delete_forever", text: root.t("Delete Permanently", "永久删除"), shortcut: "Shift+Del", destructive: true, data: entry }
        ];
        chooserMenu.openAt(anchor, mx, my, items);
    }

    function openFolderMenu(anchor: Item, mx: real, my: real): void {
        const items = [
            { id: "mkdir", icon: "create_new_folder", text: root.t("New Folder", "新建文件夹"), shortcut: "Ctrl+Shift+N" },
            ...(Files.hasClipboardItem ? [
                { id: "paste", icon: "content_paste", text: root.t("Paste", "粘贴"), shortcut: "Ctrl+V" }
            ] : []),
            { id: "copy_cur_path", icon: "link", text: root.t("Copy Current Path", "复制当前路径"), shortcut: "Ctrl+Alt+C" },
            { type: "separator" },
            { id: "toggle_hidden", icon: "visibility", text: root.t("Show Hidden Files", "显示隐藏文件"), shortcut: "Ctrl+H", checked: Files.model.showHidden },
            { id: "refresh", icon: "refresh", text: root.t("Refresh", "刷新"), shortcut: "F5" }
        ];
        chooserMenu.openAt(anchor, mx, my, items);
    }

    function selectEntry(row: int, toggleMulti: bool): void {
        if (row < 0 || row >= Files.model.visibleCount) {
            root.currentRow = -1;
            root.selectionAnchor = -1;
            root.selectedPath = "";
            root.selectedIsDir = false;
            root.selectedPaths = [];
            root.multiSelection = ({});
            Files.selectedPath = "";
            return;
        }
        const entry = Files.model.entryAt(row);
        const p = String(entry.path || "");
        const isDir = Boolean(entry.isDir);
        root.currentRow = row;
        root.selectedPath = p;
        root.selectedIsDir = isDir;
        Files.selectedPath = p;

        if (!ChooserBridge.isSaveMode && ChooserBridge.isMultiple && toggleMulti) {
            const copy = Object.assign({}, root.multiSelection);
            if (copy[p])
                delete copy[p];
            else
                copy[p] = true;
            root.multiSelection = copy;
            root.selectedPaths = Object.keys(copy);
        } else {
            const next = ({});
            next[p] = true;
            root.multiSelection = next;
            root.selectedPaths = p.length > 0 ? [p] : [];
            root.selectionAnchor = row;
        }
        chooserList.positionViewAtIndex(row, ListView.Contain);

        if (ChooserBridge.isSaveMode && !isDir)
            saveNameInput.setText(String(entry.name || ""));
    }

    function canConfirm(): bool {
        if (ChooserBridge.isSaveMode)
            return saveNameInput.text.trim().length > 0;
        if (ChooserBridge.isDirectoryOnly)
            return true;
        if (ChooserBridge.isMultiple && Object.keys(root.multiSelection).length > 0)
            return true;
        return root.selectedPath.length > 0 && !root.selectedIsDir;
    }

    function confirmSelection(): void {
        if (ChooserBridge.isSaveMode) {
            const name = saveNameInput.text.trim();
            if (name.length === 0)
                return;
            const sep = Files.currentPath === "/" ? "" : "/";
            ChooserBridge.accept([Files.currentPath + sep + name]);
            return;
        }
        if (ChooserBridge.isDirectoryOnly) {
            ChooserBridge.accept([root.selectedPath.length > 0 && root.selectedIsDir ? root.selectedPath : Files.currentPath]);
            return;
        }
        if (ChooserBridge.isMultiple) {
            const keys = Object.keys(root.multiSelection);
            if (keys.length > 0) {
                ChooserBridge.accept(keys);
                return;
            }
        }
        if (root.selectedPath.length > 0)
            ChooserBridge.accept([root.selectedPath]);
    }

    onClosing: close => {
        close.accepted = true;
        ChooserBridge.cancel();
    }

    Component.onCompleted: {
        if (ChooserBridge.isSaveMode && ChooserBridge.currentName.length > 0)
            saveNameInput.text = ChooserBridge.currentName;
        applyFilterGroup(0);
    }

    Connections {
        target: Files
        function onCurrentPathChanged(): void {
            root.currentRow = -1;
            root.selectionAnchor = -1;
            root.selectedPath = "";
            root.selectedIsDir = false;
            root.selectedPaths = [];
            root.multiSelection = ({});
            root.pathEditMode = false;
            Files.selectedPath = "";
        }
    }

    Shortcut {
        sequence: "Escape"
        onActivated: {
            if (root.modalOpen)
                root.modalMode = "";
            else if (root.pathEditMode)
                root.pathEditMode = false;
            else if (Files.clipboardIsCut)
                Files.clearClipboard();
            else
                ChooserBridge.cancel();
        }
    }
    Shortcut {
        sequence: "Ctrl+L"
        enabled: !root.modalOpen
        onActivated: root.beginPathEdit()
    }
    Shortcut {
        sequences: [StandardKey.Find]
        enabled: !root.modalOpen
        onActivated: searchInput.forceActiveFocus()
    }
    Shortcut {
        sequence: "Ctrl+Shift+N"
        enabled: !root.modalOpen && !root.isTextInputFocused && !chooserMenu.visible && !Files.isInTrash
        onActivated: root.openModal("mkdir", "")
    }
    Shortcut {
        sequence: "F2"
        enabled: !root.modalOpen && !root.isTextInputFocused && !chooserMenu.visible && !Files.isInTrash
        onActivated: {
            if (root.selectedPath.length > 0) {
                const info = Files.selectedInfo;
                root.openModal("rename", String(info.name || ""), String(info.path || root.selectedPath), Boolean(info.isDir));
            }
        }
    }
    Shortcut {
        sequence: "Ctrl+C"
        enabled: !root.modalOpen && !root.isTextInputFocused && !chooserMenu.visible
        onActivated: {
            const targets = root.activeTargetPaths("");
            if (targets.length > 0)
                Files.copyItems(targets);
        }
    }
    Shortcut {
        sequence: "Ctrl+X"
        enabled: !root.modalOpen && !root.isTextInputFocused && !chooserMenu.visible && !Files.isInTrash
        onActivated: {
            const targets = root.activeTargetPaths("");
            if (targets.length > 0)
                Files.cutItems(targets);
        }
    }
    Shortcut {
        sequence: "Ctrl+V"
        enabled: !root.modalOpen && !root.isTextInputFocused && !chooserMenu.visible && !Files.isInTrash
        onActivated: Files.pasteHere()
    }
    Shortcut {
        sequence: "Delete"
        enabled: !root.modalOpen && !root.isTextInputFocused && !chooserMenu.visible && !Files.isInTrash
        onActivated: {
            const targets = root.activeTargetPaths("");
            if (targets.length > 0)
                Files.trashItems(targets);
        }
    }
    Shortcut {
        sequence: "Shift+Delete"
        enabled: !root.modalOpen && !root.isTextInputFocused && !chooserMenu.visible
        onActivated: {
            const targets = root.activeTargetPaths("");
            if (targets.length > 0)
                Files.deleteItemsPermanently(targets);
        }
    }
    Shortcut {
        sequences: ["F5", "Ctrl+R"]
        enabled: !root.modalOpen && !root.isTextInputFocused && !chooserMenu.visible
        onActivated: Files.refresh()
    }
    Shortcut {
        sequence: "Ctrl+H"
        enabled: !root.modalOpen && !root.isTextInputFocused && !chooserMenu.visible
        onActivated: Files.model.showHidden = !Files.model.showHidden
    }
    Shortcut {
        sequence: "Ctrl+Alt+C"
        enabled: !root.modalOpen && !root.isTextInputFocused && !chooserMenu.visible
        onActivated: Files.copyPathToClipboard(root.selectedPath.length > 0 ? root.selectedPath : Files.currentPath)
    }
    Shortcut {
        sequence: "Up"
        enabled: !root.modalOpen && !root.isTextInputFocused && !chooserMenu.visible
        onActivated: {
            const count = Files.model.visibleCount;
            if (count > 0)
                root.selectEntry(root.currentRow < 0 ? count - 1 : Math.max(0, root.currentRow - 1), false);
        }
    }
    Shortcut {
        sequence: "Down"
        enabled: !root.modalOpen && !root.isTextInputFocused && !chooserMenu.visible
        onActivated: {
            const count = Files.model.visibleCount;
            if (count > 0)
                root.selectEntry(root.currentRow < 0 ? 0 : Math.min(count - 1, root.currentRow + 1), false);
        }
    }
    Shortcut {
        sequence: "Home"
        enabled: !root.modalOpen && !root.isTextInputFocused && !chooserMenu.visible
        onActivated: {
            if (Files.model.visibleCount > 0)
                root.selectEntry(0, false);
        }
    }
    Shortcut {
        sequence: "End"
        enabled: !root.modalOpen && !root.isTextInputFocused && !chooserMenu.visible
        onActivated: {
            if (Files.model.visibleCount > 0)
                root.selectEntry(Files.model.visibleCount - 1, false);
        }
    }
    Shortcut {
        sequences: ["Return", "Enter"]
        enabled: !root.modalOpen && !root.isTextInputFocused && !chooserMenu.visible
        onActivated: {
            if (root.selectedPath.length > 0 && root.selectedIsDir)
                Files.navigateTo(root.selectedPath);
            else if (root.canConfirm())
                root.confirmSelection();
        }
    }

    VeyraContextMenu {
        id: chooserMenu

        onClosed: {
            if (root.modalOpen) {
                Qt.callLater(() => {
                    if (root.modalOpen && !chooserModalInput.inputFocused) {
                        if (root.modalMode === "rename" && chooserModalInput.currentText === root.modalInitialText) {
                            if (!root.modalTargetIsDir) {
                                const dot = root.modalInitialText.lastIndexOf(".");
                                if (dot > 0) {
                                    chooserModalInput.focusInputRange(0, dot);
                                    return;
                                }
                            }
                            chooserModalInput.focusInput(true);
                        } else {
                            chooserModalInput.focusInput(false);
                        }
                    }
                });
            }
        }

        onTriggered: (actionId, itemData) => {
            const p = String(itemData?.path || root.selectedPath || "");
            switch (actionId) {
            case "pin_dir":
                if (p.length > 0)
                    Files.pinDirectory(p);
                break;
            case "unpin_dir":
                if (p.length > 0)
                    Files.unpinDirectory(p);
                break;
            case "nav_dir":
                if (p.length > 0)
                    Files.navigateTo(p);
                break;
            case "open_entry":
                if (Boolean(itemData?.isDir) && p.length > 0)
                    Files.navigateTo(p);
                else if (p.length > 0)
                    root.confirmSelection();
                break;
            case "copy":
                if (p.length > 0)
                    Files.copyItems(root.activeTargetPaths(p));
                break;
            case "cut":
                if (p.length > 0)
                    Files.cutItems(root.activeTargetPaths(p));
                break;
            case "paste":
                Files.pasteHere();
                break;
            case "rename":
                if (p.length > 0)
                    root.openModal("rename", String(itemData?.name || Files.selectedInfo.name || ""), p, Boolean(itemData?.isDir));
                break;
            case "copy_path":
                if (p.length > 0)
                    Files.copyPathToClipboard(p);
                break;
            case "copy_cur_path":
                Files.copyPathToClipboard(Files.currentPath);
                break;
            case "trash":
                if (p.length > 0)
                    Files.trashItems(root.activeTargetPaths(p));
                break;
            case "delete_perm":
                if (p.length > 0)
                    Files.deleteItemsPermanently(root.activeTargetPaths(p));
                break;
            case "mkdir":
                root.openModal("mkdir", "", "", false);
                break;
            case "toggle_hidden":
                Files.model.showHidden = !Files.model.showHidden;
                break;
            case "refresh":
                Files.refresh();
                break;
            }
        }
    }

    MouseArea {
        anchors.fill: parent
        z: 50
        visible: root.pathEditMode
        acceptedButtons: Qt.AllButtons
        onPressed: mouse => {
            const pt = mapToItem(addressBar, mouse.x, mouse.y);
            const inside = pt.x >= 0 && pt.x <= addressBar.width && pt.y >= 0 && pt.y <= addressBar.height;
            if (!inside)
                root.pathEditMode = false;
            mouse.accepted = false;
        }
    }

    RowLayout {
        anchors.fill: parent
        spacing: 0

        // Left 100% User-Controlled Favorites Sidebar
        Item {
            Layout.preferredWidth: 296
            Layout.fillHeight: true

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: Tokens.spaceLarge
                spacing: Tokens.spaceMedium

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Tokens.spaceMedium

                    StyledRect {
                        implicitWidth: 42
                        implicitHeight: 42
                        radius: Tokens.radiusFull
                        color: Theme.primary

                        VeyraIcon {
                            anchors.centerIn: parent
                            text: ChooserBridge.isSaveMode ? "save_as" : (ChooserBridge.isDirectoryOnly ? "folder_open" : "attach_file")
                            fill: 1.0
                            color: Theme.primaryInk
                            font.pointSize: Tokens.pointIconMedium
                            opticalSize: 24
                        }
                    }

                    VeyraText {
                        Layout.fillWidth: true
                        text: ChooserBridge.dialogTitle
                        font.pointSize: Tokens.pointTitleSmall
                        font.weight: Font.Bold
                        wrapMode: Text.WordWrap
                        maximumLineCount: 2
                    }
                }

                // Filter input
                StyledRect {
                    Layout.fillWidth: true
                    implicitHeight: 44
                    radius: Tokens.radiusFull
                    color: Theme.surfaceLowest
                    border.width: 1
                    border.color: searchInput.activeFocus ? Theme.primary : Theme.outlineVariant

                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: Tokens.spaceMedium
                        anchors.rightMargin: Tokens.spaceSmall
                        spacing: Tokens.spaceSmall

                        VeyraIcon {
                            text: "search"
                            color: Theme.inkMuted
                            font.pointSize: Tokens.pointIconSmall
                            opticalSize: 20
                        }

                        TextInput {
                            id: searchInput

                            Layout.fillWidth: true
                            color: Theme.ink
                            font.family: Tokens.fontSans
                            font.pointSize: Tokens.pointBodySmall
                            verticalAlignment: TextInput.AlignVCenter
                            clip: true
                            onTextChanged: Files.model.filterText = text

                            Text {
                                anchors.fill: parent
                                verticalAlignment: Text.AlignVCenter
                                text: root.t("Search…", "搜索…")
                                color: Theme.inkMuted
                                font: searchInput.font
                                visible: searchInput.text.length === 0
                            }
                        }
                    }
                }

                RowLayout {
                    Layout.fillWidth: true

                    VeyraText {
                        Layout.fillWidth: true
                        text: root.t("Favorites", "常用目录")
                        color: Theme.inkMuted
                        font.pointSize: Tokens.pointLabelSmall
                        font.weight: Font.DemiBold
                    }

                    VeyraIconButton {
                        id: addChooserPinBtn

                        size: 32
                        iconSize: Tokens.pointIconSmall
                        icon: "add"
                        variant: "surface"
                        onClicked: root.openRecommendedMenu(addChooserPinBtn)
                    }
                }

                ListView {
                    id: pinList

                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    spacing: Tokens.spaceExtraSmall
                    clip: true
                    model: Files.pinnedPlaces

                    delegate: ConnectedCard {
                        id: cPin

                        required property var modelData
                        required property int index
                        readonly property bool isCur: Files.currentPath === modelData.path
                        readonly property bool showUnpin: chooserPinHover.hovered || cPin.hovered || chooserUnpinBtn.hovered

                        width: pinList.width
                        height: 54
                        first: index === 0
                        last: index === pinList.count - 1
                        selected: isCur
                        normalColor: Theme.surfaceHigh
                        selectedColor: Theme.secondaryContainer
                        onClicked: Files.navigateTo(modelData.path)
                        onContextMenuRequested: (mx, my) => chooserMenu.openAt(cPin, mx, my, [
                            { id: "nav_dir", icon: "folder_open", text: root.t("Open", "打开"), data: { path: modelData.path } },
                            { id: "unpin_dir", icon: "keep_off", text: root.t("Remove from Sidebar", "从左侧边栏移除"), destructive: true, data: { path: modelData.path } }
                        ])

                        HoverHandler {
                            id: chooserPinHover
                        }

                        RowLayout {
                            anchors.fill: parent
                            anchors.leftMargin: Tokens.spaceMedium
                            anchors.rightMargin: Tokens.spaceSmall
                            spacing: Tokens.spaceSmall

                            VeyraIcon {
                                text: cPin.modelData.icon
                                color: cPin.isCur ? Theme.primary : Theme.inkMuted
                                font.pointSize: Tokens.pointIconSmall
                                opticalSize: 20
                            }

                            VeyraText {
                                Layout.fillWidth: true
                                text: root.t(cPin.modelData.en, cPin.modelData.zh)
                                color: cPin.isCur ? Theme.secondaryContainerInk : Theme.ink
                                font.pointSize: Tokens.pointBodyMedium
                                font.weight: cPin.isCur ? Font.DemiBold : Font.Normal
                                elide: Text.ElideRight
                            }

                            VeyraIconButton {
                                id: chooserUnpinBtn

                                size: 32
                                iconSize: Tokens.pointIconSmall
                                icon: "close"
                                variant: "text"
                                opacity: cPin.showUnpin ? 1.0 : 0.0
                                enabled: cPin.showUnpin
                                onClicked: Files.unpinDirectory(cPin.modelData.path)

                                Behavior on opacity {
                                    VeyraAnim {
                                        duration: Tokens.animFastEffects
                                        easing.bezierCurve: Tokens.curveExpressiveFastEffects
                                    }
                                }
                            }
                        }
                    }
                }

                VeyraText {
                    visible: Files.removableDevices.length > 0
                    Layout.fillWidth: true
                    text: root.t("External Drives", "外接设备")
                    color: Theme.inkMuted
                    font.pointSize: Tokens.pointLabelSmall
                    font.weight: Font.DemiBold
                }

                ListView {
                    id: chooserRemovableList

                    visible: Files.removableDevices.length > 0
                    Layout.fillWidth: true
                    Layout.preferredHeight: Math.min(130, count * 52 + Math.max(0, count - 1) * spacing)
                    spacing: Tokens.spaceExtraSmall
                    clip: true
                    interactive: contentHeight > height
                    model: Files.removableDevices

                    delegate: ConnectedCard {
                        id: cDrive

                        required property var modelData
                        required property int index

                        readonly property bool isMounted: Boolean(modelData.mounted)
                        readonly property string mountPath: String(modelData.mountPath || "")
                        readonly property string objectPath: String(modelData.objectPath || "")
                        readonly property bool isCur: isMounted && mountPath.length > 0
                            && (Files.currentPath === mountPath || Files.currentPath.startsWith(mountPath + "/"))

                        width: chooserRemovableList.width
                        height: 52
                        first: index === 0
                        last: index === chooserRemovableList.count - 1
                        selected: isCur
                        normalColor: Theme.surfaceHigh
                        selectedColor: Theme.secondaryContainer
                        onClicked: Files.openOrMountDevice(cDrive.objectPath, cDrive.mountPath)

                        RowLayout {
                            anchors.fill: parent
                            anchors.leftMargin: Tokens.spaceMedium
                            anchors.rightMargin: Tokens.spaceSmall
                            spacing: Tokens.spaceSmall

                            VeyraIcon {
                                text: String(cDrive.modelData.icon || "usb")
                                color: cDrive.isCur ? Theme.primary : Theme.inkMuted
                                font.pointSize: Tokens.pointIconSmall
                                opticalSize: 20
                            }

                            VeyraText {
                                Layout.fillWidth: true
                                text: String(cDrive.modelData.name || "USB")
                                color: cDrive.isCur ? Theme.secondaryContainerInk : Theme.ink
                                font.pointSize: Tokens.pointBodySmall
                                font.weight: cDrive.isCur ? Font.DemiBold : Font.Normal
                                elide: Text.ElideRight
                            }
                        }
                    }
                }
            }
        }

        // Right Inset Rounded File Chooser Stage
        StyledRect {
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.topMargin: 12
            Layout.rightMargin: 12
            Layout.bottomMargin: 12
            radius: Tokens.radiusExtraLarge
            color: Theme.surface

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: Tokens.spaceLarge
                spacing: Tokens.spaceMedium

                // Navigation + Editable Path Bar + Hidden toggle
                RowLayout {
                    Layout.fillWidth: true
                    spacing: Tokens.spaceSmall

                    VeyraIconButton {
                        size: 40
                        icon: "arrow_back"
                        variant: "surface"
                        enabled: Files.canGoBack
                        onClicked: Files.goBack()
                    }

                    VeyraIconButton {
                        size: 40
                        icon: "arrow_upward"
                        variant: "surface"
                        enabled: Files.canGoUp
                        onClicked: Files.goUp()
                    }

                    StyledRect {
                        id: addressBar

                        Layout.fillWidth: true
                        implicitHeight: 44
                        radius: Tokens.radiusFull
                        color: root.pathEditMode ? Theme.surfaceLowest : Theme.surfaceContainer
                        border.width: root.pathEditMode ? 2 : 1
                        border.color: root.pathEditMode ? Theme.primary : Theme.outlineVariant
                        clip: true

                        RowLayout {
                            anchors.fill: parent
                            anchors.leftMargin: Tokens.spaceMedium
                            anchors.rightMargin: Tokens.spaceExtraSmall

                            Item {
                                Layout.fillWidth: true
                                Layout.fillHeight: true

                                MouseArea {
                                    visible: !root.pathEditMode
                                    anchors.fill: parent
                                    cursorShape: Qt.IBeamCursor
                                    onClicked: root.beginPathEdit()
                                }

                                VeyraText {
                                    visible: !root.pathEditMode
                                    anchors.fill: parent
                                    verticalAlignment: Text.AlignVCenter
                                    text: Files.currentPath
                                    font.family: Tokens.fontMono
                                    font.pointSize: Tokens.pointBodySmall
                                    elide: Text.ElideMiddle
                                }

                                TextInput {
                                    id: pathEditInput

                                    visible: root.pathEditMode
                                    anchors.fill: parent
                                    color: Theme.ink
                                    font.family: Tokens.fontMono
                                    font.pointSize: Tokens.pointBodySmall
                                    verticalAlignment: TextInput.AlignVCenter
                                    clip: true
                                    onAccepted: root.commitPathEdit()
                                    Keys.onEscapePressed: root.pathEditMode = false
                                }
                            }

                            VeyraIconButton {
                                size: 34
                                iconSize: Tokens.pointIconSmall
                                icon: root.pathEditMode ? "check" : "edit"
                                variant: root.pathEditMode ? "filled" : "text"
                                onClicked: {
                                    if (root.pathEditMode)
                                        root.commitPathEdit();
                                    else
                                        root.beginPathEdit();
                                }
                            }
                        }
                    }

                    VeyraIconButton {
                        id: chooserMkdirBtn

                        size: 40
                        icon: "create_new_folder"
                        variant: "surface"
                        enabled: !Files.isInTrash
                        onClicked: root.openModal("mkdir", "")
                        ToolTip.visible: chooserMkdirBtn.hovered
                        ToolTip.delay: 450
                        ToolTip.text: root.t("New Folder (Ctrl+Shift+N)", "新建文件夹 (Ctrl+Shift+N)")
                    }

                    VeyraButton {
                        icon: "sort"
                        text: {
                            switch (Files.model.sortField) {
                            case "modified":
                                return root.t("Date", "日期");
                            case "size":
                                return root.t("Size", "大小");
                            case "type":
                                return root.t("Type", "类型");
                            default:
                                return root.t("Name", "名称");
                            }
                        }
                        variant: "text"
                        onClicked: Files.cycleSortField()
                    }

                    VeyraIconButton {
                        id: chooserHiddenBtn

                        size: 40
                        icon: Files.model.showHidden ? "visibility" : "visibility_off"
                        variant: Files.model.showHidden ? "tonal" : "surface"
                        onClicked: Files.model.showHidden = !Files.model.showHidden
                        ToolTip.visible: chooserHiddenBtn.hovered
                        ToolTip.delay: 450
                        ToolTip.text: root.t("Show/Hide Hidden Files (Ctrl+H)", "显示/隐藏文件 (Ctrl+H)")
                    }

                    VeyraIconButton {
                        id: chooserPreviewBtn

                        size: 40
                        icon: "vertical_split"
                        variant: root.previewOpen ? "tonal" : "surface"
                        onClicked: root.previewOpen = !root.previewOpen
                        ToolTip.visible: chooserPreviewBtn.hovered
                        ToolTip.delay: 450
                        ToolTip.text: root.t("Toggle Preview Pane", "切换预览窗格")
                    }
                }

                // Save File filename bar
                StyledRect {
                    visible: ChooserBridge.isSaveMode
                    Layout.fillWidth: true
                    implicitHeight: 56
                    radius: Tokens.radiusLargeIncreased
                    color: Theme.surfaceContainer

                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: Tokens.spaceMedium
                        anchors.rightMargin: Tokens.spaceMedium
                        spacing: Tokens.spaceMedium

                        VeyraText {
                            text: root.t("File name", "文件名")
                            color: Theme.inkMuted
                            font.pointSize: Tokens.pointBodySmall
                            font.weight: Font.Medium
                        }

                        VeyraTextField {
                            id: saveNameInput

                            Layout.fillWidth: true
                            placeholderText: root.t("Enter file name…", "输入保存文件名…")
                            onCommitted: value => {
                                saveNameInput.text = value;
                                root.confirmSelection();
                            }
                        }
                    }
                }

                // Main directory listing + optional right preview pane
                RowLayout {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    spacing: Tokens.spaceMedium

                    Item {
                        id: chooserCanvasArea

                        Layout.fillWidth: true
                        Layout.fillHeight: true

                        MouseArea {
                            anchors.fill: parent
                            z: 0
                            acceptedButtons: Qt.LeftButton | Qt.RightButton
                            onClicked: mouse => {
                                if (mouse.button === Qt.LeftButton) {
                                    root.selectEntry(-1, false);
                                    if (root.pathEditMode)
                                        root.pathEditMode = false;
                                } else if (mouse.button === Qt.RightButton) {
                                    root.selectEntry(-1, false);
                                    root.openFolderMenu(chooserCanvasArea, mouse.x, mouse.y);
                                }
                            }
                        }

                        ListView {
                            id: chooserList

                            z: 1
                            visible: Files.model.visibleCount > 0
                            anchors.fill: parent
                            spacing: Tokens.spaceExtraSmall
                            clip: true
                            model: Files.model

                            delegate: ConnectedCard {
                                id: cRow

                                required property int index
                                required property string name
                                required property string path
                                required property bool isDir
                                required property real modifiedMs
                                required property string sizeText
                                required property string iconName
                                required property string iconCategory

                                readonly property bool isSelected: Boolean(root.multiSelection[path]) || root.currentRow === index
                                readonly property bool isCutPending: Files.clipboardIsCut && Files.clipboardPaths.indexOf(path) >= 0
                                readonly property bool isMedia: iconCategory === "image" || iconCategory === "video"
                                readonly property string thumbUrl: isMedia && path.length > 0
                                    ? Files.thumbnailUrl(path, modifiedMs, iconCategory, 128)
                                    : ""
                                readonly property bool hasThumb: thumbUrl.length > 0 && chooserRowThumbImg.status === Image.Ready

                                width: chooserList.width
                                height: 54
                                first: index === 0
                                last: index === Files.model.visibleCount - 1
                                selected: isSelected
                                normalColor: Theme.surfaceContainer
                                selectedColor: Theme.primaryContainer
                                opacity: isCutPending ? 0.52 : 1.0
                                rippleColor: isSelected ? Theme.primaryContainerInk : Theme.ink
                                ToolTip.visible: cRow.hovered && chooserRowNameText.truncated
                                ToolTip.delay: 450
                                ToolTip.text: cRow.name
                                onClicked: root.selectEntry(index, !ChooserBridge.isSaveMode && ChooserBridge.isMultiple && ((Files.currentModifiers() & Qt.ControlModifier) !== 0))
                                onDoubleClicked: {
                                    if (cRow.isDir) {
                                        Files.navigateTo(cRow.path);
                                    } else {
                                        root.selectEntry(index, false);
                                        root.confirmSelection();
                                    }
                                }
                                onContextMenuRequested: (mx, my) => {
                                    if (!Boolean(root.multiSelection[path]))
                                        root.selectEntry(index, false);
                                    root.openItemMenu(cRow, mx, my, {
                                        name: cRow.name,
                                        path: cRow.path,
                                        isDir: cRow.isDir
                                    });
                                }

                                RowLayout {
                                    anchors.fill: parent
                                    anchors.leftMargin: Tokens.spaceMedium
                                    anchors.rightMargin: Tokens.spaceLarge
                                    spacing: Tokens.spaceMedium

                                    StyledRect {
                                        implicitWidth: 36
                                        implicitHeight: 36
                                        radius: cRow.isMedia ? Tokens.radiusSmall : Tokens.radiusFull
                                        color: cRow.hasThumb ? Theme.surfaceHigh : root.iconBadgeBg(cRow.iconCategory, cRow.isSelected)

                                        VeyraIcon {
                                            anchors.centerIn: parent
                                            visible: !cRow.hasThumb
                                            text: cRow.iconName
                                            fill: cRow.isDir ? 1.0 : 0.0
                                            color: root.iconBadgeFg(cRow.iconCategory, cRow.isSelected)
                                            font.pointSize: Tokens.pointIconSmall
                                            opticalSize: 20
                                        }

                                        Item {
                                            anchors.fill: parent
                                            visible: cRow.thumbUrl.length > 0
                                            opacity: cRow.hasThumb ? 1.0 : 0.0
                                            layer.enabled: cRow.hasThumb
                                            layer.effect: MultiEffect {
                                                maskEnabled: true
                                                maskSource: chooserRowMask
                                            }

                                            Rectangle {
                                                id: chooserRowMask

                                                anchors.fill: parent
                                                radius: Tokens.radiusSmall
                                                visible: false
                                                layer.enabled: true
                                            }

                                            Image {
                                                id: chooserRowThumbImg

                                                anchors.fill: parent
                                                source: cRow.thumbUrl
                                                asynchronous: true
                                                cache: true
                                                fillMode: Image.PreserveAspectCrop
                                                sourceSize.width: 128
                                                sourceSize.height: 128
                                            }
                                        }

                                        StyledRect {
                                            visible: cRow.hasThumb && cRow.iconCategory === "video"
                                            anchors.right: parent.right
                                            anchors.bottom: parent.bottom
                                            anchors.rightMargin: 2
                                            anchors.bottomMargin: 2
                                            width: 14
                                            height: 14
                                            radius: Tokens.radiusFull
                                            color: Theme.withAlpha(Theme.scrim, 0.72)

                                            VeyraIcon {
                                                anchors.centerIn: parent
                                                text: "play_arrow"
                                                fill: 1.0
                                                color: "#FFFFFF"
                                                font.pointSize: 9
                                                opticalSize: 16
                                            }
                                        }
                                    }

                                    VeyraText {
                                        id: chooserRowNameText

                                        Layout.fillWidth: true
                                        text: cRow.name
                                        color: cRow.isSelected ? Theme.primaryContainerInk : Theme.ink
                                        font.pointSize: Tokens.pointBodyMedium
                                        font.weight: cRow.isSelected ? Font.DemiBold : Font.Normal
                                        elide: Text.ElideRight
                                    }

                                    VeyraText {
                                        text: cRow.sizeText
                                        color: cRow.isSelected ? Theme.primaryContainerInk : Theme.inkMuted
                                        font.pointSize: Tokens.pointLabelSmall
                                    }
                                }
                            }
                        }

                        ColumnLayout {
                            anchors.centerIn: parent
                            visible: Files.model.visibleCount === 0
                            spacing: Tokens.spaceSmall

                            VeyraIcon {
                                Layout.alignment: Qt.AlignHCenter
                                text: "folder_open"
                                color: Theme.inkMuted
                                font.pointSize: Tokens.pointIconLarge
                                opticalSize: 32
                            }

                            VeyraText {
                                Layout.alignment: Qt.AlignHCenter
                                text: root.t("This folder is empty", "此文件夹为空")
                                color: Theme.inkMuted
                                font.pointSize: Tokens.pointBodySmall
                            }
                        }
                    }

                    // Collapsible Chooser Preview Pane
                    StyledRect {
                        id: chooserPreviewPane

                        readonly property bool hasSelection: root.selectedPath.length > 0
                        readonly property var info: Files.selectedInfo
                        readonly property string cat: String(info.iconCategory || "other")
                        readonly property bool isMedia: hasSelection && !Boolean(info.isDir) && (cat === "image" || cat === "video")
                        readonly property string previewUrl: isMedia
                            ? Files.thumbnailUrl(String(info.path || ""), Number(info.modifiedMs || 0), cat, 1024)
                            : ""
                        readonly property string textPreview: (hasSelection && !Boolean(info.isDir) && !isMedia)
                            ? Files.readTextPreview(String(info.path || ""), 8192)
                            : ""

                        visible: root.previewOpen
                        Layout.preferredWidth: 320
                        Layout.fillHeight: true
                        radius: Tokens.radiusLargeIncreased
                        color: Theme.surfaceContainer
                        border.width: 1
                        border.color: Theme.outlineVariant

                        VeyraText {
                            visible: !chooserPreviewPane.hasSelection
                            anchors.centerIn: parent
                            width: parent.width - Tokens.spaceExtraLarge
                            horizontalAlignment: Text.AlignHCenter
                            wrapMode: Text.WordWrap
                            color: Theme.inkMuted
                            font.pointSize: Tokens.pointBodySmall
                            text: root.t("Select an item to preview", "选择一个项目以查看预览和完整名称")
                        }

                        ColumnLayout {
                            visible: chooserPreviewPane.hasSelection
                            anchors.fill: parent
                            anchors.margins: Tokens.spaceMedium
                            spacing: Tokens.spaceSmall

                            VeyraText {
                                Layout.fillWidth: true
                                text: String(chooserPreviewPane.info.name || "")
                                font.pointSize: Tokens.pointBodyMedium
                                font.weight: Font.Bold
                                wrapMode: Text.WrapAnywhere
                            }

                            VeyraText {
                                Layout.fillWidth: true
                                color: Theme.inkMuted
                                font.pointSize: Tokens.pointLabelSmall
                                wrapMode: Text.WordWrap
                                text: {
                                    const parts = [];
                                    if (chooserPreviewPane.info.isDir)
                                        parts.push(root.t("%1 items", "%1 个项目").arg(Number(chooserPreviewPane.info.childCount ?? 0)));
                                    else if (chooserPreviewPane.info.sizeText)
                                        parts.push(String(chooserPreviewPane.info.sizeText));
                                    if (chooserPreviewPane.info.imageDimensions)
                                        parts.push(String(chooserPreviewPane.info.imageDimensions));
                                    if (chooserPreviewPane.info.modifiedText)
                                        parts.push(String(chooserPreviewPane.info.modifiedText));
                                    return parts.join(" · ");
                                }
                            }

                            StyledRect {
                                Layout.fillWidth: true
                                Layout.fillHeight: true
                                radius: Tokens.radiusMedium
                                color: Theme.surfaceLow
                                clip: true

                                Item {
                                    anchors.fill: parent
                                    anchors.margins: Tokens.spaceSmall
                                    visible: chooserPreviewPane.isMedia

                                    Image {
                                        id: chooserLargeImg

                                        anchors.fill: parent
                                        source: chooserPreviewPane.previewUrl
                                        asynchronous: true
                                        cache: true
                                        fillMode: Image.PreserveAspectFit
                                        sourceSize.width: 1024
                                        sourceSize.height: 1024
                                    }

                                    VeyraIcon {
                                        anchors.centerIn: parent
                                        visible: chooserLargeImg.status !== Image.Ready
                                        text: String(chooserPreviewPane.info.iconName || "image")
                                        color: Theme.inkMuted
                                        font.pointSize: Tokens.pointIconLarge
                                        opticalSize: 36
                                    }

                                    StyledRect {
                                        visible: chooserPreviewPane.cat === "video" && chooserLargeImg.status === Image.Ready
                                        anchors.centerIn: parent
                                        width: 48
                                        height: 48
                                        radius: Tokens.radiusFull
                                        color: Theme.withAlpha(Theme.scrim, 0.68)

                                        VeyraIcon {
                                            anchors.centerIn: parent
                                            text: "play_arrow"
                                            fill: 1.0
                                            color: "#FFFFFF"
                                            font.pointSize: Tokens.pointIconMedium
                                        }
                                    }
                                }

                                Flickable {
                                    anchors.fill: parent
                                    anchors.margins: Tokens.spaceMedium
                                    visible: !chooserPreviewPane.isMedia && chooserPreviewPane.textPreview.length > 0
                                    contentWidth: width
                                    contentHeight: chooserTextPreview.implicitHeight
                                    clip: true
                                    boundsBehavior: Flickable.StopAtBounds

                                    TextEdit {
                                        id: chooserTextPreview

                                        width: parent.width
                                        readOnly: true
                                        selectByMouse: true
                                        wrapMode: TextEdit.WrapAnywhere
                                        color: Theme.ink
                                        font.family: Tokens.fontMono
                                        font.pointSize: Tokens.pointLabelSmall
                                        text: chooserPreviewPane.textPreview
                                    }
                                }

                                StyledRect {
                                    visible: !chooserPreviewPane.isMedia && chooserPreviewPane.textPreview.length === 0
                                    anchors.centerIn: parent
                                    width: 64
                                    height: 64
                                    radius: Tokens.radiusFull
                                    color: root.iconBadgeBg(chooserPreviewPane.cat, false)

                                    VeyraIcon {
                                        anchors.centerIn: parent
                                        text: String(chooserPreviewPane.info.iconName || "file_present")
                                        fill: Boolean(chooserPreviewPane.info.isDir) ? 1.0 : 0.0
                                        color: root.iconBadgeFg(chooserPreviewPane.cat, false)
                                        font.pointSize: Tokens.pointIconLarge
                                        opticalSize: 32
                                    }
                                }
                            }
                        }
                    }
                }

                // Selected item full filename & status line
                StyledRect {
                    id: chooserStatusStrip

                    readonly property bool hasSelection: root.selectedPath.length > 0
                    readonly property var selInfo: Files.selectedInfo

                    Layout.fillWidth: true
                    implicitHeight: Math.max(32, chooserStatusRow.implicitHeight + 10)
                    radius: Tokens.radiusLarge
                    color: hasSelection ? Theme.surfaceContainer : "transparent"

                    RowLayout {
                        id: chooserStatusRow

                        anchors.fill: parent
                        anchors.leftMargin: chooserStatusStrip.hasSelection ? Tokens.spaceMedium : 0
                        anchors.rightMargin: chooserStatusStrip.hasSelection ? Tokens.spaceSmall : 0
                        spacing: Tokens.spaceSmall

                        VeyraIcon {
                            visible: chooserStatusStrip.hasSelection
                            text: String(chooserStatusStrip.selInfo.iconName || "file_present")
                            fill: Boolean(chooserStatusStrip.selInfo.isDir) ? 1.0 : 0.0
                            color: Theme.primary
                            font.pointSize: Tokens.pointIconSmall
                            opticalSize: 18
                        }

                        VeyraText {
                            Layout.fillWidth: true
                            text: {
                                if (!chooserStatusStrip.hasSelection) {
                                    return Files.lastError.length > 0
                                        ? Files.lastError
                                        : (Files.statusMessage.length > 0 ? Files.statusMessage : Files.currentPath);
                                }
                                const fullName = String(chooserStatusStrip.selInfo.name || "");
                                const multiCount = Object.keys(root.multiSelection).length;
                                if (ChooserBridge.isMultiple && multiCount > 1)
                                    return root.t("%1 items selected · %2", "已选 %1 项 · %2").arg(multiCount).arg(fullName);
                                return fullName;
                            }
                            color: (!chooserStatusStrip.hasSelection && Files.lastError.length > 0) ? Theme.error : Theme.ink
                            font.pointSize: chooserStatusStrip.hasSelection ? Tokens.pointBodySmall : Tokens.pointLabelSmall
                            font.weight: chooserStatusStrip.hasSelection ? Font.Medium : Font.Normal
                            wrapMode: chooserStatusStrip.hasSelection ? Text.WrapAnywhere : Text.NoWrap
                            maximumLineCount: chooserStatusStrip.hasSelection ? 2 : 1
                            elide: chooserStatusStrip.hasSelection ? Text.ElideNone : Text.ElideMiddle
                        }

                        VeyraText {
                            visible: chooserStatusStrip.hasSelection && (Files.lastError.length > 0 || Files.statusMessage.length > 0)
                            color: Files.lastError.length > 0 ? Theme.error : Theme.inkMuted
                            font.pointSize: Tokens.pointLabelSmall
                            text: Files.lastError.length > 0 ? Files.lastError : Files.statusMessage
                        }
                    }
                }

                // Filter pills + Cancel / Accept buttons
                RowLayout {
                    Layout.fillWidth: true
                    spacing: Tokens.spaceSmall

                    Repeater {
                        model: ChooserBridge.filterGroups

                        delegate: VeyraButton {
                            required property var modelData
                            required property int index

                            implicitHeight: 38
                            text: String(modelData.label || "*")
                            variant: root.activeFilterIndex === index ? "tonal" : "text"
                            onClicked: root.applyFilterGroup(index)
                        }
                    }

                    Item {
                        Layout.fillWidth: true
                    }

                    VeyraButton {
                        text: root.t("Cancel", "取消")
                        variant: "text"
                        onClicked: ChooserBridge.cancel()
                    }

                    VeyraButton {
                        icon: ChooserBridge.isSaveMode ? "save" : "check"
                        text: ChooserBridge.isSaveMode
                            ? root.t("Save", "保存")
                            : (ChooserBridge.isDirectoryOnly ? root.t("Select Folder", "选择此目录") : root.t("Open", "打开"))
                        variant: "filled"
                        enabled: root.canConfirm()
                        onClicked: root.confirmSelection()
                    }
                }
            }
        }
    }

    // Modal overlay for New Folder / Rename in File Chooser
    Item {
        id: chooserModalOverlay

        z: 80
        anchors.fill: parent
        visible: root.modalOpen || opacity > 0.005
        opacity: root.modalOpen ? 1.0 : 0.0

        Behavior on opacity {
            VeyraAnim {
                duration: Tokens.animDefaultEffects
                easing.bezierCurve: Tokens.curveExpressiveDefaultEffects
            }
        }

        Rectangle {
            anchors.fill: parent
            color: Theme.withAlpha(Theme.scrim, 0.48)
        }

        MouseArea {
            anchors.fill: parent
            enabled: root.modalOpen
            onClicked: root.modalMode = ""
        }

        StyledRect {
            anchors.centerIn: parent
            anchors.verticalCenterOffset: root.modalOpen ? 0 : 14
            width: 420
            height: chooserModalCol.implicitHeight + Tokens.spaceExtraLarge * 2
            radius: Tokens.radiusExtraLarge
            color: Theme.surfaceHigh
            scale: root.modalOpen ? 1.0 : 0.90

            Behavior on anchors.verticalCenterOffset {
                VeyraAnim {
                    duration: Tokens.animFastSpatial
                    easing.bezierCurve: Tokens.curveExpressiveFastSpatial
                }
            }

            Behavior on scale {
                VeyraAnim {
                    duration: Tokens.animFastSpatial
                    easing.bezierCurve: Tokens.curveExpressiveFastSpatial
                }
            }

            MouseArea {
                z: 0
                anchors.fill: parent
            }

            ColumnLayout {
                id: chooserModalCol

                z: 1
                anchors.fill: parent
                anchors.margins: Tokens.spaceExtraLarge
                spacing: Tokens.spaceMedium

                VeyraText {
                    text: root.lastModalMode === "mkdir"
                        ? root.t("New Folder", "新建文件夹")
                        : root.t("Rename", "重命名")
                    font.pointSize: Tokens.pointTitleMedium
                    font.weight: Font.Bold
                }

                VeyraTextField {
                    id: chooserModalInput

                    Layout.fillWidth: true
                    placeholderText: root.t("Enter name…", "输入名称…")
                    onAccepted: root.confirmModal()
                }

                VeyraText {
                    visible: root.modalError.length > 0
                    Layout.fillWidth: true
                    text: root.modalError
                    color: Theme.error
                    font.pointSize: Tokens.pointLabelSmall
                    wrapMode: Text.Wrap
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Tokens.spaceSmall

                    Item {
                        Layout.fillWidth: true
                    }

                    VeyraButton {
                        text: root.t("Cancel", "取消")
                        variant: "text"
                        onClicked: root.modalMode = ""
                    }

                    VeyraButton {
                        text: root.t("Confirm", "确定")
                        variant: "filled"
                        onClicked: root.confirmModal()
                    }
                }
            }
        }
    }
}
