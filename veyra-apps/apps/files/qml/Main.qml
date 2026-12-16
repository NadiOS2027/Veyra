pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Effects
import QtQuick.Layouts
import Veyra.UI

ApplicationWindow {
    id: root

    width: 1200
    height: 780
    minimumWidth: 420
    minimumHeight: 420
    visible: true
    color: Theme.surfaceLow
    title: AppBridge.appTitle("Files", "文件") + " — " + Files.currentPath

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

    readonly property string viewMode: Files.viewMode
    readonly property bool gridView: root.viewMode === "grid"
    readonly property bool previewView: root.viewMode === "preview"
    property bool compactSidebarOpen: false
    readonly property bool compactLayout: root.width < 760
    property bool inspectorOpen: false
    property bool pathEditMode: false
    property int currentRow: -1
    property int selectionAnchor: -1
    property var selectedPaths: []
    property string modalMode: "" // "" | "mkdir" | "rename"
    property string lastModalMode: "mkdir"
    property string modalInitialText: ""
    property string modalTargetPath: ""
    property bool modalTargetIsDir: false
    readonly property bool modalOpen: root.modalMode.length > 0
    property string modalError: ""

    property string confirmMode: "" // "" | "empty_trash" | "delete_perm"
    property var confirmPaths: []
    readonly property bool confirmModalOpen: root.confirmMode.length > 0

    property bool sendToDeviceOpen: false
    property var sendToDevicePaths: []
    property var sendToDevicePeers: []

    readonly property bool isTextInputFocused: (root.pathEditMode && pathEditInput.activeFocus)
        || searchInput.activeFocus
        || (root.modalOpen && modalInput.inputFocused)

    function openSendToDeviceModal(paths: var): void {
        root.sendToDevicePaths = (paths || []).slice();
        root.sendToDevicePeers = Files.onlineLinkPeers();
        root.sendToDeviceOpen = true;
    }

    function openConfirmModal(mode: string, paths: var): void {
        root.confirmMode = mode;
        root.confirmPaths = (paths || []).slice();
    }

    function executeConfirmModal(): void {
        const mode = root.confirmMode;
        const paths = root.confirmPaths.slice();
        root.confirmMode = "";
        root.confirmPaths = [];
        if (mode === "empty_trash")
            Files.emptyTrash();
        else if (mode === "delete_perm" && paths.length > 0)
            Files.deleteItemsPermanently(paths);
    }

    function focusCanvas(): void {
        canvasArea.forceActiveFocus();
    }

    Component.onCompleted: root.focusCanvas()
    Connections {
        target: Files
        function onFloatingModeChanged(): void {
            root.compactSidebarOpen = false;
        }
    }
    onPathEditModeChanged: {
        if (!root.pathEditMode)
            root.focusCanvas();
    }
    onModalOpenChanged: {
        if (!root.modalOpen)
            root.focusCanvas();
    }
    onConfirmModalOpenChanged: {
        if (!root.confirmModalOpen)
            root.focusCanvas();
    }
    onSendToDeviceOpenChanged: {
        if (!root.sendToDeviceOpen)
            root.focusCanvas();
    }

    // Drag-and-drop state
    property bool dragActive: false
    property string dragKind: "" // "file" | "pin_reorder"
    property var dragPaths: []
    property bool dragSingleDir: false
    property string dragLabel: ""
    property string dragIcon: "description"
    property string dragCategory: "other"
    property int dragPinFromIndex: -1
    property real dragSceneX: 0
    property real dragSceneY: 0
    property string dragTargetType: "" // "" | "folder" | "pin_move" | "pin_add" | "crumb" | "pin_reorder"
    property string dragTargetPath: ""
    property string dragTargetLabel: ""
    property int dragPinTargetIndex: -1
    property bool dragCopyMode: false

    // Rubber-band marquee selection state
    property bool marqueePressed: false
    property bool marqueeActive: false
    property bool marqueeAdditive: false
    property var marqueeBasePaths: []
    property real marqueeAnchorContentX: 0
    property real marqueeAnchorContentY: 0
    property real marqueeCurContentX: 0
    property real marqueeCurContentY: 0
    property real marqueePointerViewX: 0
    property real marqueePointerViewY: 0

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

    function openModal(mode: string, initialText: string, targetPath: string, isDir: bool): void {
        root.pathEditMode = false;
        root.lastModalMode = mode;
        root.modalInitialText = initialText || "";
        root.modalTargetPath = targetPath || "";
        root.modalTargetIsDir = Boolean(isDir);
        root.modalMode = mode;
        root.modalError = "";
        modalInput.setText(root.modalInitialText);
        Qt.callLater(() => {
            if (mode === "rename") {
                if (!root.modalTargetIsDir) {
                    const dot = root.modalInitialText.lastIndexOf(".");
                    if (dot > 0) {
                        modalInput.focusInputRange(0, dot);
                        return;
                    }
                }
                modalInput.focusInput(true);
            } else {
                modalInput.focusInput(false);
            }
        });
    }

    function confirmModal(): void {
        if (root.modalMode.length === 0)
            return;
        const value = modalInput.currentText;
        let ok = false;
        if (root.modalMode === "mkdir")
            ok = Files.createFolder(value);
        else if (root.modalMode === "rename")
            ok = Files.renameItem(root.modalTargetPath.length > 0 ? root.modalTargetPath : Files.selectedPath, value);

        if (ok) {
            root.modalMode = "";
            root.modalTargetPath = "";
            root.modalTargetIsDir = false;
        } else {
            root.modalError = Files.lastError;
        }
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

    function isPathSelected(path: string): bool {
        return path.length > 0 && root.selectedPaths.indexOf(path) >= 0;
    }

    function activeTargetPaths(fallbackPath: string): var {
        if (root.selectedPaths.length > 0)
            return root.selectedPaths;
        const p = fallbackPath && fallbackPath.length > 0 ? fallbackPath : Files.selectedPath;
        return p.length > 0 ? [p] : [];
    }

    function selectRow(row: int, modifiers: int): void {
        root.focusCanvas();
        const count = Files.model.visibleCount;
        if (row < 0 || row >= count) {
            root.currentRow = -1;
            root.selectionAnchor = -1;
            root.selectedPaths = [];
            Files.selectedPath = "";
            return;
        }
        const mods = modifiers === undefined ? 0 : modifiers;
        const entry = Files.model.entryAt(row);
        const path = String(entry.path || "");
        let nextPrimary = path;
        if ((mods & Qt.ShiftModifier) && root.selectionAnchor >= 0 && root.selectionAnchor < count) {
            const lo = Math.min(root.selectionAnchor, row);
            const hi = Math.max(root.selectionAnchor, row);
            const next = [];
            for (let i = lo; i <= hi; ++i) {
                const ep = String(Files.model.entryAt(i).path || "");
                if (ep.length > 0)
                    next.push(ep);
            }
            root.selectedPaths = next;
        } else if (mods & Qt.ControlModifier) {
            const copy = root.selectedPaths.slice();
            const pos = copy.indexOf(path);
            if (pos >= 0) {
                copy.splice(pos, 1);
                nextPrimary = copy.length > 0 ? copy[copy.length - 1] : "";
            } else if (path.length > 0) {
                copy.push(path);
            }
            root.selectedPaths = copy;
            root.selectionAnchor = row;
        } else {
            root.selectedPaths = path.length > 0 ? [path] : [];
            root.selectionAnchor = row;
        }
        root.currentRow = nextPrimary.length > 0 ? Files.model.indexOfPath(nextPrimary) : -1;
        Files.selectedPath = nextPrimary;
        if (root.currentRow >= 0) {
            if (root.gridView)
                filesGridView.positionViewAtIndex(root.currentRow, GridView.Contain);
            else if (root.previewView)
                filesPreviewListView.positionViewAtIndex(root.currentRow, ListView.Contain);
            else
                filesListView.positionViewAtIndex(root.currentRow, ListView.Contain);
        }
    }

    function selectAll(): void {
        const count = Files.model.visibleCount;
        if (count <= 0)
            return;
        const all = [];
        for (let i = 0; i < count; ++i) {
            const p = String(Files.model.entryAt(i).path || "");
            if (p.length > 0)
                all.push(p);
        }
        root.selectedPaths = all;
        if (root.currentRow < 0 || root.currentRow >= count) {
            root.currentRow = 0;
            root.selectionAnchor = 0;
            Files.selectedPath = all.length > 0 ? all[0] : "";
        }
    }

    function gridColumnCount(): int {
        return Math.max(1, Math.floor(filesGridView.width / filesGridView.cellWidth));
    }

    function moveSelectionBy(delta: int, modifiers: int): void {
        const mods = modifiers === undefined ? 0 : modifiers;
        const count = Files.model.visibleCount;
        if (count <= 0)
            return;
        if (root.currentRow < 0) {
            root.selectRow(delta < 0 ? count - 1 : 0, mods);
            return;
        }
        const next = Math.max(0, Math.min(count - 1, root.currentRow + delta));
        root.selectRow(next, mods);
    }

    function activeFilesView(): var {
        if (root.gridView)
            return filesGridView;
        if (root.previewView)
            return filesPreviewListView;
        return filesListView;
    }

    function resetMarqueeState(): void {
        root.marqueePressed = false;
        root.marqueeActive = false;
        root.marqueeAdditive = false;
        root.marqueeBasePaths = [];
    }

    function startMarqueePress(viewX: real, viewY: real): void {
        root.focusCanvas();
        if (root.pathEditMode)
            root.pathEditMode = false;
        const view = root.activeFilesView();
        const additive = (Files.currentModifiers() & Qt.ControlModifier) !== 0;
        root.marqueePressed = true;
        root.marqueeActive = false;
        root.marqueeAdditive = additive;
        root.marqueeBasePaths = additive ? root.selectedPaths.slice() : [];
        root.marqueeAnchorContentX = viewX + view.contentX;
        root.marqueeAnchorContentY = viewY + view.contentY;
        root.marqueeCurContentX = root.marqueeAnchorContentX;
        root.marqueeCurContentY = root.marqueeAnchorContentY;
        root.marqueePointerViewX = viewX;
        root.marqueePointerViewY = viewY;
    }

    function updateMarqueeMove(viewX: real, viewY: real): void {
        if (!root.marqueePressed)
            return;
        const view = root.activeFilesView();
        const vx = Math.max(0, Math.min(view.width, viewX));
        const vy = Math.max(0, Math.min(view.height, viewY));
        root.marqueePointerViewX = vx;
        root.marqueePointerViewY = vy;
        root.marqueeCurContentX = vx + view.contentX;
        root.marqueeCurContentY = vy + view.contentY;
        if (!root.marqueeActive
            && Math.hypot(root.marqueeCurContentX - root.marqueeAnchorContentX,
                          root.marqueeCurContentY - root.marqueeAnchorContentY) >= 4) {
            root.marqueeActive = true;
        }
        if (root.marqueeActive)
            root.applyMarqueeSelection();
    }

    function applyMarqueeSelection(): void {
        const count = Files.model.visibleCount;
        const left = Math.min(root.marqueeAnchorContentX, root.marqueeCurContentX);
        const right = Math.max(root.marqueeAnchorContentX, root.marqueeCurContentX);
        const top = Math.min(root.marqueeAnchorContentY, root.marqueeCurContentY);
        const bottom = Math.max(root.marqueeAnchorContentY, root.marqueeCurContentY);

        const hitPaths = [];
        if (count > 0) {
            if (root.gridView) {
                const cols = root.gridColumnCount();
                const cellW = filesGridView.cellWidth;
                const cellH = filesGridView.cellHeight;
                const maxRow = Math.floor((count - 1) / cols);
                const rStart = Math.max(0, Math.floor(top / cellH));
                const rEnd = Math.min(maxRow, Math.floor(bottom / cellH));
                for (let r = rStart; r <= rEnd; ++r) {
                    for (let c = 0; c < cols; ++c) {
                        const idx = r * cols + c;
                        if (idx >= count)
                            break;
                        const ix = c * cellW;
                        const iy = r * cellH;
                        if (ix + 160 >= left && ix <= right && iy + 150 >= top && iy <= bottom) {
                            const p = String(Files.model.entryAt(idx).path || "");
                            if (p.length > 0)
                                hitPaths.push(p);
                        }
                    }
                }
            } else {
                const listView = root.previewView ? filesPreviewListView : filesListView;
                const rowH = root.previewView ? 54 : 58;
                const stride = rowH + Tokens.spaceExtraSmall;
                const rStart = Math.max(0, Math.floor(top / stride));
                const rEnd = Math.min(count - 1, Math.floor(bottom / stride));
                for (let i = rStart; i <= rEnd; ++i) {
                    const iy = i * stride;
                    if (0 <= right && listView.width >= left && iy + rowH >= top && iy <= bottom) {
                        const p = String(Files.model.entryAt(i).path || "");
                        if (p.length > 0)
                            hitPaths.push(p);
                    }
                }
            }
        }

        const next = root.marqueeAdditive ? root.marqueeBasePaths.slice() : [];
        for (let i = 0; i < hitPaths.length; ++i) {
            if (next.indexOf(hitPaths[i]) < 0)
                next.push(hitPaths[i]);
        }
        root.selectedPaths = next;
        const primary = next.length > 0 ? next[next.length - 1] : "";
        const primaryIdx = primary.length > 0 ? Files.model.indexOfPath(primary) : -1;
        root.currentRow = primaryIdx;
        root.selectionAnchor = primaryIdx;
        Files.selectedPath = primary;
    }

    function finishMarqueePress(wasClick: bool): void {
        if (!root.marqueePressed)
            return;
        const wasActive = root.marqueeActive;
        const additive = root.marqueeAdditive;
        root.resetMarqueeState();
        if (!wasActive && wasClick && !additive)
            root.selectRow(-1, 0);
    }

    function canPinDroppedDir(): bool {
        return root.dragKind === "file"
            && root.dragSingleDir
            && root.dragPaths.length === 1
            && !Files.isPinned(root.dragPaths[0]);
    }

    function clearDragTarget(): void {
        root.dragTargetType = "";
        root.dragTargetPath = "";
        root.dragTargetLabel = "";
        root.dragPinTargetIndex = -1;
    }

    function resetDragState(): void {
        root.dragActive = false;
        root.dragKind = "";
        root.dragPaths = [];
        root.dragSingleDir = false;
        root.dragLabel = "";
        root.dragIcon = "description";
        root.dragCategory = "other";
        root.dragPinFromIndex = -1;
        root.dragCopyMode = false;
        root.clearDragTarget();
    }

    function startFileDrag(path: string, name: string, isDir: bool, iconName: string, iconCategory: string, row: int, scenePos: point): void {
        let paths = [];
        if (root.isPathSelected(path) && root.selectedPaths.length > 1) {
            paths = root.selectedPaths.slice();
        } else {
            root.selectRow(row, 0);
            paths = [path];
        }
        if (Files.floatingMode) {
            root.resetDragState();
            Files.startExternalFileDrag(paths);
            return;
        }
        root.dragKind = "file";
        root.dragPaths = paths;
        root.dragSingleDir = paths.length === 1 && isDir;
        root.dragLabel = paths.length > 1
            ? root.t("%1 items", "%1 个项目").arg(paths.length)
            : name;
        root.dragIcon = iconName;
        root.dragCategory = iconCategory;
        root.dragPinFromIndex = -1;
        root.dragSceneX = scenePos.x;
        root.dragSceneY = scenePos.y;
        root.dragActive = true;
        root.updateDrag(scenePos);
    }

    function startPinReorderDrag(pinIndex: int, name: string, iconName: string, scenePos: point): void {
        root.dragKind = "pin_reorder";
        root.dragPaths = [];
        root.dragSingleDir = false;
        root.dragLabel = name;
        root.dragIcon = iconName;
        root.dragCategory = "folder";
        root.dragPinFromIndex = pinIndex;
        root.dragSceneX = scenePos.x;
        root.dragSceneY = scenePos.y;
        root.dragActive = true;
        root.updateDrag(scenePos);
    }

    function updateDrag(scenePos: point): void {
        if (!root.dragActive)
            return;
        root.dragSceneX = scenePos.x;
        root.dragSceneY = scenePos.y;
        root.dragCopyMode = root.dragKind === "file" && Files.isCtrlModifierActive();
        root.clearDragTarget();

        if (root.dragKind === "pin_reorder") {
            const pPos = placesList.mapFromItem(null, scenePos.x, scenePos.y);
            if (pPos.x >= 0 && pPos.x <= placesList.width && pPos.y >= 0 && pPos.y <= placesList.height) {
                const hit = placesList.itemAt(pPos.x, pPos.y + placesList.contentY);
                if (hit && hit.index !== undefined && hit.index !== root.dragPinFromIndex) {
                    root.dragTargetType = "pin_reorder";
                    root.dragPinTargetIndex = hit.index;
                    root.dragTargetLabel = root.t(hit.modelData.en, hit.modelData.zh);
                }
            }
            return;
        }

        // 1. Check sidebar pinned directory cards + Favorites pin drop zone
        const pPos = placesList.mapFromItem(null, scenePos.x, scenePos.y);
        if (pPos.x >= 0 && pPos.x <= placesList.width && pPos.y >= 0 && pPos.y <= placesList.height) {
            const pHit = placesList.itemAt(pPos.x, pPos.y + placesList.contentY);
            if (pHit && pHit.modelData) {
                const targetPath = String(pHit.modelData.path || "");
                if (targetPath.length > 0 && root.dragPaths.indexOf(targetPath) < 0) {
                    root.dragTargetType = "pin_move";
                    root.dragTargetPath = targetPath;
                    root.dragTargetLabel = root.t(String(pHit.modelData.en || ""), String(pHit.modelData.zh || ""));
                    return;
                }
            }
            if (root.canPinDroppedDir()) {
                root.dragTargetType = "pin_add";
                root.dragTargetPath = "__pin_zone__";
                root.dragTargetLabel = root.t("Favorites", "常用目录");
                return;
            }
        }

        const hdrPos = favoritesHeaderRow.mapFromItem(null, scenePos.x, scenePos.y);
        if (hdrPos.x >= 0 && hdrPos.x <= favoritesHeaderRow.width && hdrPos.y >= 0 && hdrPos.y <= favoritesHeaderRow.height) {
            if (root.canPinDroppedDir()) {
                root.dragTargetType = "pin_add";
                root.dragTargetPath = "__pin_zone__";
                root.dragTargetLabel = root.t("Favorites", "常用目录");
                return;
            }
        }

        // 1b. Check sidebar Trash card drop target
        if (!Files.isInTrash) {
            const tPos = trashSidebarCard.mapFromItem(null, scenePos.x, scenePos.y);
            if (tPos.x >= 0 && tPos.x <= trashSidebarCard.width && tPos.y >= 0 && tPos.y <= trashSidebarCard.height) {
                root.dragTargetType = "trash";
                root.dragTargetPath = Files.trashPath;
                root.dragTargetLabel = root.t("Trash", "回收站");
                return;
            }
        }

        // 2. Check address bar breadcrumbs
        if (!root.pathEditMode) {
            for (let i = 0; i < crumbRepeater.count; ++i) {
                const rowItem = crumbRepeater.itemAt(i);
                if (!rowItem || !rowItem.pillItem)
                    continue;
                const cp = rowItem.pillItem.mapFromItem(null, scenePos.x, scenePos.y);
                if (cp.x >= 0 && cp.x <= rowItem.pillItem.width && cp.y >= 0 && cp.y <= rowItem.pillItem.height) {
                    const cPath = String(rowItem.crumbData.path || "");
                    if (cPath.length > 0 && cPath !== Files.currentPath && root.dragPaths.indexOf(cPath) < 0) {
                        root.dragTargetType = "crumb";
                        root.dragTargetPath = cPath;
                        root.dragTargetLabel = String(rowItem.crumbData.name || "/");
                    }
                    return;
                }
            }
        }

        // 3. Check folders inside active view (GridView / Preview ListView / ListView)
        if (root.gridView) {
            const gp = filesGridView.mapFromItem(null, scenePos.x, scenePos.y);
            if (gp.x >= 0 && gp.x <= filesGridView.width && gp.y >= 0 && gp.y <= filesGridView.height) {
                const gHit = filesGridView.itemAt(gp.x + filesGridView.contentX, gp.y + filesGridView.contentY);
                if (gHit && gHit.isDir && root.dragPaths.indexOf(gHit.path) < 0) {
                    root.dragTargetType = "folder";
                    root.dragTargetPath = gHit.path;
                    root.dragTargetLabel = gHit.name;
                }
            }
        } else {
            const listTargetView = root.previewView ? filesPreviewListView : filesListView;
            const lp = listTargetView.mapFromItem(null, scenePos.x, scenePos.y);
            if (lp.x >= 0 && lp.x <= listTargetView.width && lp.y >= 0 && lp.y <= listTargetView.height) {
                const lHit = listTargetView.itemAt(lp.x + listTargetView.contentX, lp.y + listTargetView.contentY);
                if (lHit && lHit.isDir && root.dragPaths.indexOf(lHit.path) < 0) {
                    root.dragTargetType = "folder";
                    root.dragTargetPath = lHit.path;
                    root.dragTargetLabel = lHit.name;
                }
            }
        }
    }

    function finishDrag(scenePos: point): void {
        if (!root.dragActive)
            return;
        root.updateDrag(scenePos);
        const targetType = root.dragTargetType;
        const targetPath = root.dragTargetPath;
        const paths = root.dragPaths.slice();
        const copyMode = root.dragCopyMode;
        const pinFrom = root.dragPinFromIndex;
        const pinTo = root.dragPinTargetIndex;
        root.resetDragState();

        if (targetType === "trash" && paths.length > 0) {
            Files.trashItems(paths);
        } else if (targetType === "pin_add" && paths.length === 1) {
            Files.pinDirectory(paths[0]);
        } else if ((targetType === "folder" || targetType === "pin_move" || targetType === "crumb") && targetPath.length > 0 && paths.length > 0) {
            if (copyMode)
                Files.copyItemsToDirectory(paths, targetPath);
            else
                Files.moveItemsToDirectory(paths, targetPath);
        } else if (targetType === "pin_reorder" && pinFrom >= 0 && pinTo >= 0) {
            Files.movePinned(pinFrom, pinTo);
        }
    }

    function openItemMenu(anchor: Item, mx: real, my: real, entry: var): void {
        const p = String(entry.path || "");
        const isDir = Boolean(entry.isDir);
        const targets = root.activeTargetPaths(p);

        if (Files.isInTrash) {
            const trashItems = Files.isTrashRoot ? [
                {
                    id: "restore_trash",
                    icon: "restore_from_trash",
                    text: targets.length > 1
                        ? root.t("Restore %1 Items", "还原所选 %1 项").arg(targets.length)
                        : root.t("Restore", "还原"),
                    data: entry
                },
                { type: "separator" },
                {
                    id: "delete_perm_confirm",
                    icon: "delete_forever",
                    text: root.t("Delete Permanently", "永久删除"),
                    shortcut: "Del",
                    destructive: true,
                    data: entry
                },
                { id: "properties", icon: "info", text: root.t("Properties", "属性"), shortcut: "Ctrl+I", data: entry }
            ] : [
                ...(isDir ? [{ id: "open", icon: "open_in_new", text: root.t("Open", "打开"), shortcut: "Enter", data: entry }] : []),
                { id: "properties", icon: "info", text: root.t("Properties", "属性"), shortcut: "Ctrl+I", data: entry }
            ];
            contextMenu.openAt(anchor, mx, my, trashItems);
            return;
        }

        const alreadyPinned = isDir && Files.isPinned(p);
        const singleArchive = targets.length === 1 && !isDir && Files.isArchiveFile(p);
        const archiveStem = singleArchive ? Files.archiveStemName(p) : "";
        const items = [
            { id: "open", icon: "open_in_new", text: root.t("Open", "打开"), shortcut: "Enter", data: entry },
            ...(isDir ? [
                { id: "terminal_dir", icon: "terminal", text: root.t("Open Terminal Here", "在此处打开终端"), data: { path: p } },
                {
                    id: alreadyPinned ? "unpin_dir" : "pin_dir",
                    icon: alreadyPinned ? "keep_off" : "keep",
                    text: alreadyPinned ? root.t("Remove from Sidebar", "从左侧边栏移除") : root.t("Pin to Sidebar", "固定到左侧边栏"),
                    data: { path: p }
                }
            ] : []),
            ...(singleArchive ? [
                { id: "open_archive_mgr", icon: "folder_zip", text: root.t("Browse Archive", "浏览压缩包内容"), data: { path: p } }
            ] : []),
            { type: "separator" },
            ...(singleArchive ? [
                { id: "extract_smart", icon: "unarchive", text: root.t("Extract to \"%1/\"", "解压到「%1/」").arg(archiveStem), data: { path: p } },
                { id: "extract_here", icon: "folder_open", text: root.t("Extract Here", "直接解压到当前目录"), data: { path: p } },
                { id: "extract_to", icon: "drive_file_move", text: root.t("Extract to…", "解压到…"), data: { path: p } }
            ] : []),
            {
                id: "compress_items",
                icon: "archive",
                text: targets.length > 1
                    ? root.t("Compress %1 items…", "压缩所选 %1 项…").arg(targets.length)
                    : root.t("Compress…", "压缩…"),
                data: { path: p }
            },
            ...((!isDir || targets.length > 1) ? [
                {
                    id: "send_to_device",
                    icon: "send_to_mobile",
                    text: targets.length > 1
                        ? root.t("Send %1 items to Device…", "发送所选 %1 项到设备…").arg(targets.length)
                        : root.t("Send to Device…", "发送到设备…"),
                    data: { path: p }
                }
            ] : []),
            { type: "separator" },
            { id: "copy", icon: "content_copy", text: root.t("Copy", "复制"), shortcut: "Ctrl+C", data: entry },
            { id: "cut", icon: "content_cut", text: root.t("Cut", "剪切"), shortcut: "Ctrl+X", data: entry },
            ...(Files.hasClipboardItem ? [
                { id: "paste", icon: "content_paste", text: root.t("Paste Here", "粘贴到当前目录"), shortcut: "Ctrl+V" }
            ] : []),
            { id: "rename", icon: "edit", text: root.t("Rename", "重命名"), shortcut: "F2", data: entry },
            { id: "copy_path", icon: "link", text: root.t("Copy Path", "复制路径"), shortcut: "Ctrl+Alt+C", data: entry },
            { type: "separator" },
            { id: "trash", icon: "delete", text: root.t("Move to Trash", "移入回收站"), shortcut: "Del", destructive: true, data: entry },
            { id: "delete_perm", icon: "delete_forever", text: root.t("Delete Permanently", "永久删除"), shortcut: "Shift+Del", destructive: true, data: entry },
            { id: "properties", icon: "info", text: root.t("Properties", "属性"), shortcut: "Ctrl+I", data: entry }
        ];
        contextMenu.openAt(anchor, mx, my, items);
    }

    function openFolderMenu(anchor: Item, mx: real, my: real): void {
        if (Files.isInTrash) {
            const trashFolderItems = [
                { id: "toggle_hidden", icon: "visibility", text: root.t("Show Hidden Files", "显示隐藏文件"), shortcut: "Ctrl+H", checked: Files.model.showHidden },
                { id: "refresh", icon: "refresh", text: root.t("Refresh", "刷新"), shortcut: "F5" },
                ...(Files.trashItemCount > 0 ? [
                    { type: "separator" },
                    { id: "empty_trash_confirm", icon: "delete_forever", text: root.t("Empty Trash…", "清空回收站…"), destructive: true }
                ] : [])
            ];
            contextMenu.openAt(anchor, mx, my, trashFolderItems);
            return;
        }
        const cur = Files.currentPath;
        const pinned = Files.isPinned(cur);
        const items = [
            { id: "mkdir", icon: "create_new_folder", text: root.t("New Folder", "新建文件夹"), shortcut: "Ctrl+Shift+N" },
            ...(Files.hasClipboardItem ? [
                { id: "paste", icon: "content_paste", text: root.t("Paste", "粘贴"), shortcut: "Ctrl+V" }
            ] : []),
            { id: "terminal_cur", icon: "terminal", text: root.t("Open Terminal Here", "在此处打开终端"), shortcut: "F4" },
            { id: "copy_cur_path", icon: "link", text: root.t("Copy Current Path", "复制当前路径"), shortcut: "Ctrl+Alt+C" },
            {
                id: pinned ? "unpin_dir" : "pin_dir",
                icon: pinned ? "keep_off" : "keep",
                text: pinned ? root.t("Remove Current Folder from Sidebar", "从左侧边栏移除当前目录") : root.t("Pin Current Folder", "固定当前目录到边栏"),
                shortcut: "Ctrl+D",
                data: { path: cur }
            },
            { type: "separator" },
            { id: "toggle_hidden", icon: "visibility", text: root.t("Show Hidden Files", "显示隐藏文件"), shortcut: "Ctrl+H", checked: Files.model.showHidden },
            { id: "refresh", icon: "refresh", text: root.t("Refresh", "刷新"), shortcut: "F5" },
            { id: "properties_cur", icon: "info", text: root.t("Folder Properties", "目录属性"), shortcut: "Ctrl+I" }
        ];
        contextMenu.openAt(anchor, mx, my, items);
    }

    function openSidebarMenu(anchor: Item, mx: real, my: real, dirPath: string, rowIdx: int, totalRows: int): void {
        const items = [
            { id: "nav_dir", icon: "folder_open", text: root.t("Open", "打开目录"), data: { path: dirPath } },
            { id: "terminal_dir", icon: "terminal", text: root.t("Open Terminal Here", "在此处打开终端"), data: { path: dirPath } },
            { type: "separator" },
            ...(rowIdx > 0 ? [{ id: "move_up", icon: "arrow_upward", text: root.t("Move Up", "上移"), data: { index: rowIdx } }] : []),
            ...(rowIdx < totalRows - 1 ? [{ id: "move_down", icon: "arrow_downward", text: root.t("Move Down", "下移"), data: { index: rowIdx } }] : []),
            { id: "unpin_dir", icon: "keep_off", text: root.t("Remove from Sidebar", "从左侧边栏移除"), destructive: true, data: { path: dirPath } }
        ];
        contextMenu.openAt(anchor, mx, my, items);
    }

    function openTrashSidebarMenu(anchor: Item, mx: real, my: real): void {
        const items = [
            { id: "open_trash", icon: "delete", text: root.t("Open Trash", "打开回收站") },
            ...(Files.trashItemCount > 0 ? [
                { type: "separator" },
                { id: "empty_trash_confirm", icon: "delete_forever", text: root.t("Empty Trash…", "清空回收站…"), destructive: true }
            ] : [])
        ];
        contextMenu.openAt(anchor, mx, my, items);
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
        if (items.length === 0) {
            items.push({
                id: "noop",
                icon: "check_circle",
                text: root.t("All recommended folders pinned", "所有推荐目录均已固定"),
                enabled: false
            });
        }
        contextMenu.openAt(anchor, 0, anchor.height + 6, items);
    }

    Connections {
        target: Files

        function onActivationRequested(): void {
            root.raise();
            root.requestActivate();
            const idx = Files.model.indexOfPath(Files.selectedPath);
            if (idx >= 0)
                root.currentRow = idx;
        }

        function onPropertiesRequested(path: string): void {
            root.inspectorOpen = true;
            Files.selectedPath = path;
        }

        function onCurrentPathChanged(): void {
            root.currentRow = -1;
            root.selectionAnchor = -1;
            root.selectedPaths = [];
            root.pathEditMode = false;
            root.resetMarqueeState();
        }

        function onViewModeChanged(): void {
            root.resetMarqueeState();
        }

        function onSelectedPathChanged(): void {
            const p = Files.selectedPath;
            if (p.length === 0) {
                root.selectedPaths = [];
                root.currentRow = -1;
                root.selectionAnchor = -1;
            } else if (!root.isPathSelected(p)) {
                root.selectedPaths = [p];
                const idx = Files.model.indexOfPath(p);
                root.currentRow = idx;
                root.selectionAnchor = idx;
            }
        }
    }

    Shortcut {
        sequence: "Escape"
        context: Qt.WindowShortcut
        enabled: root.confirmModalOpen || root.modalOpen || root.pathEditMode || searchInput.activeFocus || Files.clipboardIsCut || root.selectedPaths.length > 0
        onActivated: {
            if (root.confirmModalOpen) {
                root.confirmMode = "";
                root.confirmPaths = [];
                root.focusCanvas();
            } else if (root.modalOpen) {
                root.modalMode = "";
                root.focusCanvas();
            } else if (root.pathEditMode) {
                root.pathEditMode = false;
                root.focusCanvas();
            } else if (searchInput.activeFocus) {
                root.focusCanvas();
            } else if (Files.clipboardIsCut) {
                Files.clearClipboard();
            } else {
                root.selectRow(-1, 0);
            }
        }
    }
    Shortcut {
        sequence: "Ctrl+L"
        context: Qt.WindowShortcut
        enabled: !root.modalOpen && !root.confirmModalOpen
        onActivated: root.beginPathEdit()
    }
    Shortcut {
        sequence: "Ctrl+F"
        context: Qt.WindowShortcut
        enabled: !root.modalOpen && !root.confirmModalOpen
        onActivated: {
            searchInput.forceActiveFocus();
            searchInput.selectAll();
        }
    }
    Shortcut {
        sequences: ["F5", "Ctrl+R"]
        context: Qt.WindowShortcut
        enabled: !root.modalOpen && !root.confirmModalOpen
        onActivated: Files.refresh()
    }
    Shortcut {
        sequence: "Ctrl+H"
        context: Qt.WindowShortcut
        enabled: !root.modalOpen && !root.confirmModalOpen && !root.isTextInputFocused && !contextMenu.visible
        onActivated: Files.model.showHidden = !Files.model.showHidden
    }
    Shortcut {
        sequence: "Ctrl+1"
        context: Qt.WindowShortcut
        enabled: !root.modalOpen && !root.confirmModalOpen && !root.isTextInputFocused && !contextMenu.visible
        onActivated: Files.viewMode = "list"
    }
    Shortcut {
        sequence: "Ctrl+2"
        context: Qt.WindowShortcut
        enabled: !root.modalOpen && !root.confirmModalOpen && !root.isTextInputFocused && !contextMenu.visible
        onActivated: Files.viewMode = "grid"
    }
    Shortcut {
        sequence: "Ctrl+3"
        context: Qt.WindowShortcut
        enabled: !root.modalOpen && !root.confirmModalOpen && !root.isTextInputFocused && !contextMenu.visible
        onActivated: Files.viewMode = "preview"
    }
    Shortcut {
        sequences: ["Ctrl+I", "Alt+Return"]
        context: Qt.WindowShortcut
        enabled: !root.modalOpen && !root.confirmModalOpen && !root.isTextInputFocused && !contextMenu.visible
        onActivated: root.inspectorOpen = !root.inspectorOpen
    }
    Shortcut {
        sequence: "Ctrl+D"
        context: Qt.WindowShortcut
        enabled: !root.modalOpen && !root.confirmModalOpen && !root.isTextInputFocused && !contextMenu.visible && !Files.isInTrash
        onActivated: {
            if (Files.isPinned(Files.currentPath))
                Files.unpinDirectory(Files.currentPath);
            else
                Files.pinDirectory(Files.currentPath);
        }
    }
    Shortcut {
        sequence: "Ctrl+Alt+C"
        context: Qt.WindowShortcut
        enabled: !root.modalOpen && !root.confirmModalOpen && !root.isTextInputFocused && !contextMenu.visible
        onActivated: Files.copyPathToClipboard(Files.selectedPath.length > 0 ? Files.selectedPath : Files.currentPath)
    }
    Shortcut {
        sequences: ["F4", "Ctrl+Shift+T"]
        context: Qt.WindowShortcut
        enabled: !root.modalOpen && !root.confirmModalOpen && !root.isTextInputFocused && !contextMenu.visible
        onActivated: Files.openTerminalHere(AppBridge.defaultTerminal)
    }
    Shortcut {
        sequence: "Ctrl+Shift+N"
        context: Qt.WindowShortcut
        enabled: !root.modalOpen && !root.confirmModalOpen && !root.isTextInputFocused && !contextMenu.visible && !Files.isInTrash
        onActivated: root.openModal("mkdir", "")
    }
    Shortcut {
        sequence: "F2"
        context: Qt.WindowShortcut
        enabled: !root.modalOpen && !root.confirmModalOpen && !root.isTextInputFocused && !contextMenu.visible && !Files.isInTrash
        onActivated: {
            if (Files.selectedPath.length > 0) {
                const info = Files.selectedInfo;
                root.openModal("rename", String(info.name || ""), String(info.path || Files.selectedPath), Boolean(info.isDir));
            }
        }
    }
    Shortcut {
        sequence: "Ctrl+A"
        context: Qt.WindowShortcut
        enabled: !root.modalOpen && !root.confirmModalOpen && !root.isTextInputFocused && !contextMenu.visible
        onActivated: root.selectAll()
    }
    Shortcut {
        sequence: "Ctrl+C"
        context: Qt.WindowShortcut
        enabled: !root.modalOpen && !root.confirmModalOpen && !root.isTextInputFocused && !contextMenu.visible
        onActivated: {
            const targets = root.activeTargetPaths("");
            if (targets.length > 0)
                Files.copyItems(targets);
        }
    }
    Shortcut {
        sequence: "Ctrl+X"
        context: Qt.WindowShortcut
        enabled: !root.modalOpen && !root.confirmModalOpen && !root.isTextInputFocused && !contextMenu.visible && !Files.isInTrash
        onActivated: {
            const targets = root.activeTargetPaths("");
            if (targets.length > 0)
                Files.cutItems(targets);
        }
    }
    Shortcut {
        sequence: "Ctrl+V"
        context: Qt.WindowShortcut
        enabled: !root.modalOpen && !root.confirmModalOpen && !root.isTextInputFocused && !contextMenu.visible && !Files.isInTrash
        onActivated: Files.pasteHere()
    }
    Shortcut {
        sequence: "Delete"
        context: Qt.WindowShortcut
        enabled: !root.modalOpen && !root.confirmModalOpen && !root.isTextInputFocused && !contextMenu.visible
        onActivated: {
            const targets = root.activeTargetPaths("");
            if (targets.length === 0)
                return;
            if (Files.isInTrash) {
                if (Files.isTrashRoot)
                    root.openConfirmModal("delete_perm", targets);
            } else {
                Files.trashItems(targets);
            }
        }
    }
    Shortcut {
        sequence: "Shift+Delete"
        context: Qt.WindowShortcut
        enabled: !root.modalOpen && !root.confirmModalOpen && !root.isTextInputFocused && !contextMenu.visible
        onActivated: {
            const targets = root.activeTargetPaths("");
            if (targets.length === 0)
                return;
            if (Files.isInTrash) {
                if (Files.isTrashRoot)
                    root.openConfirmModal("delete_perm", targets);
            } else {
                Files.deleteItemsPermanently(targets);
            }
        }
    }
    Shortcut {
        sequence: "Alt+Left"
        context: Qt.WindowShortcut
        enabled: !root.modalOpen && !root.isTextInputFocused && !contextMenu.visible
        onActivated: Files.goBack()
    }
    Shortcut {
        sequence: "Alt+Right"
        context: Qt.WindowShortcut
        enabled: !root.modalOpen && !root.isTextInputFocused && !contextMenu.visible
        onActivated: Files.goForward()
    }
    Shortcut {
        sequences: ["Alt+Up", "Backspace"]
        context: Qt.WindowShortcut
        enabled: !root.modalOpen && !root.isTextInputFocused && !contextMenu.visible
        onActivated: Files.goUp()
    }
    Shortcut {
        sequence: "Up"
        context: Qt.WindowShortcut
        enabled: !root.modalOpen && !root.isTextInputFocused && !contextMenu.visible
        onActivated: root.moveSelectionBy(root.gridView ? -root.gridColumnCount() : -1, 0)
    }
    Shortcut {
        sequence: "Shift+Up"
        context: Qt.WindowShortcut
        enabled: !root.modalOpen && !root.isTextInputFocused && !contextMenu.visible
        onActivated: root.moveSelectionBy(root.gridView ? -root.gridColumnCount() : -1, Qt.ShiftModifier)
    }
    Shortcut {
        sequence: "Down"
        context: Qt.WindowShortcut
        enabled: !root.modalOpen && !root.isTextInputFocused && !contextMenu.visible
        onActivated: root.moveSelectionBy(root.gridView ? root.gridColumnCount() : 1, 0)
    }
    Shortcut {
        sequence: "Shift+Down"
        context: Qt.WindowShortcut
        enabled: !root.modalOpen && !root.isTextInputFocused && !contextMenu.visible
        onActivated: root.moveSelectionBy(root.gridView ? root.gridColumnCount() : 1, Qt.ShiftModifier)
    }
    Shortcut {
        sequence: "Left"
        context: Qt.WindowShortcut
        enabled: !root.modalOpen && !root.isTextInputFocused && !contextMenu.visible
        onActivated: root.moveSelectionBy(-1, 0)
    }
    Shortcut {
        sequence: "Shift+Left"
        context: Qt.WindowShortcut
        enabled: !root.modalOpen && !root.isTextInputFocused && !contextMenu.visible
        onActivated: root.moveSelectionBy(-1, Qt.ShiftModifier)
    }
    Shortcut {
        sequence: "Right"
        context: Qt.WindowShortcut
        enabled: !root.modalOpen && !root.isTextInputFocused && !contextMenu.visible
        onActivated: root.moveSelectionBy(1, 0)
    }
    Shortcut {
        sequence: "Shift+Right"
        context: Qt.WindowShortcut
        enabled: !root.modalOpen && !root.isTextInputFocused && !contextMenu.visible
        onActivated: root.moveSelectionBy(1, Qt.ShiftModifier)
    }
    Shortcut {
        sequence: "Home"
        context: Qt.WindowShortcut
        enabled: !root.modalOpen && !root.isTextInputFocused && !contextMenu.visible
        onActivated: root.selectRow(0, 0)
    }
    Shortcut {
        sequence: "End"
        context: Qt.WindowShortcut
        enabled: !root.modalOpen && !root.isTextInputFocused && !contextMenu.visible
        onActivated: root.selectRow(Files.model.visibleCount - 1, 0)
    }
    Shortcut {
        sequences: ["Return", "Enter"]
        context: Qt.WindowShortcut
        enabled: !root.modalOpen && !root.isTextInputFocused && !contextMenu.visible
        onActivated: {
            if (Files.selectedPath.length > 0)
                Files.openItem(Files.selectedPath);
        }
    }

    VeyraContextMenu {
        id: contextMenu

        onClosed: {
            if (root.modalOpen) {
                Qt.callLater(() => {
                    if (root.modalOpen && !modalInput.inputFocused) {
                        if (root.modalMode === "rename" && modalInput.currentText === root.modalInitialText) {
                            if (!root.modalTargetIsDir) {
                                const dot = root.modalInitialText.lastIndexOf(".");
                                if (dot > 0) {
                                    modalInput.focusInputRange(0, dot);
                                    return;
                                }
                            }
                            modalInput.focusInput(true);
                        } else {
                            modalInput.focusInput(false);
                        }
                    }
                });
            } else if (!root.pathEditMode) {
                root.focusCanvas();
            }
        }

        onTriggered: (actionId, itemData) => {
            const targetPath = String(itemData?.path || Files.selectedPath || "");
            switch (actionId) {
            case "open":
                if (targetPath.length > 0)
                    Files.openItem(targetPath);
                break;
            case "open_archive_mgr":
                if (targetPath.length > 0)
                    Files.openInArchiveManager(targetPath);
                break;
            case "extract_smart":
                if (targetPath.length > 0)
                    Files.extractArchiveHere(targetPath, true);
                break;
            case "extract_here":
                if (targetPath.length > 0)
                    Files.extractArchiveHere(targetPath, false);
                break;
            case "extract_to":
                if (targetPath.length > 0)
                    Files.extractArchiveTo(targetPath);
                break;
            case "compress_items": {
                const targets = root.activeTargetPaths(targetPath);
                if (targets.length > 0)
                    Files.compressItems(targets);
                break;
            }
            case "send_to_device": {
                const targets = root.activeTargetPaths(targetPath);
                if (targets.length > 0)
                    root.openSendToDeviceModal(targets);
                break;
            }
            case "nav_dir":
                if (targetPath.length > 0)
                    Files.navigateTo(targetPath);
                break;
            case "terminal_dir":
                Files.openTerminalAt(targetPath, AppBridge.defaultTerminal);
                break;
            case "terminal_cur":
                Files.openTerminalHere(AppBridge.defaultTerminal);
                break;
            case "pin_dir":
                if (targetPath.length > 0)
                    Files.pinDirectory(targetPath);
                break;
            case "unpin_dir":
                if (targetPath.length > 0)
                    Files.unpinDirectory(targetPath);
                break;
            case "move_up":
                if (itemData && itemData.index !== undefined)
                    Files.movePinned(Number(itemData.index), Number(itemData.index) - 1);
                break;
            case "move_down":
                if (itemData && itemData.index !== undefined)
                    Files.movePinned(Number(itemData.index), Number(itemData.index) + 1);
                break;
            case "copy":
                if (targetPath.length > 0)
                    Files.copyItems(root.activeTargetPaths(targetPath));
                break;
            case "cut":
                if (targetPath.length > 0)
                    Files.cutItems(root.activeTargetPaths(targetPath));
                break;
            case "paste":
                Files.pasteHere();
                break;
            case "rename":
                if (targetPath.length > 0)
                    root.openModal("rename", String(itemData?.name || Files.selectedInfo.name || ""), targetPath, Boolean(itemData?.isDir));
                break;
            case "copy_path":
                if (targetPath.length > 0)
                    Files.copyPathToClipboard(targetPath);
                break;
            case "copy_cur_path":
                Files.copyPathToClipboard(Files.currentPath);
                break;
            case "trash":
                if (targetPath.length > 0)
                    Files.trashItems(root.activeTargetPaths(targetPath));
                break;
            case "delete_perm":
                if (targetPath.length > 0)
                    Files.deleteItemsPermanently(root.activeTargetPaths(targetPath));
                break;
            case "delete_perm_confirm":
                if (targetPath.length > 0)
                    root.openConfirmModal("delete_perm", root.activeTargetPaths(targetPath));
                break;
            case "restore_trash":
                if (targetPath.length > 0)
                    Files.restoreTrashItems(root.activeTargetPaths(targetPath));
                break;
            case "open_trash":
                Files.openTrash();
                break;
            case "empty_trash_confirm":
                root.openConfirmModal("empty_trash", []);
                break;
            case "properties":
                if (targetPath.length > 0)
                    Files.selectedPath = targetPath;
                root.inspectorOpen = true;
                break;
            case "properties_cur":
                Files.selectedPath = "";
                root.inspectorOpen = true;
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

        // Left Nexus Sidebar (100% user-controlled folders + on-demand recommended picker + Disk Capacity)
        Item {
            id: leftSidebar

            visible: !root.compactLayout || root.compactSidebarOpen
            Layout.preferredWidth: visible ? (root.compactLayout ? 236 : 312) : 0
            Layout.fillHeight: true

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: Tokens.spaceLarge
                spacing: Tokens.spaceMedium

                // Identity header
                RowLayout {
                    Layout.fillWidth: true
                    spacing: Tokens.spaceMedium

                    StyledRect {
                        implicitWidth: 44
                        implicitHeight: 44
                        radius: Tokens.radiusFull
                        color: Theme.primary

                        VeyraIcon {
                            anchors.centerIn: parent
                            text: "folder"
                            fill: 1.0
                            color: Theme.primaryInk
                            font.pointSize: Tokens.pointIconMedium
                            opticalSize: 24
                        }
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 0

                        VeyraText {
                            Layout.fillWidth: true
                            text: AppBridge.appTitle("Files", "文件")
                            font.pointSize: Tokens.pointTitleMedium
                            font.weight: Font.Bold
                            elide: Text.ElideRight
                        }

                        VeyraText {
                            Layout.fillWidth: true
                            text: root.t("%1 items", "%1 个项目").arg(Files.model.visibleCount)
                            color: Theme.inkMuted
                            font.pointSize: Tokens.pointLabelSmall
                            elide: Text.ElideRight
                        }
                    }
                }

                // Nexus pill search bar
                StyledRect {
                    Layout.fillWidth: true
                    implicitHeight: 46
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
                            color: searchInput.activeFocus ? Theme.primary : Theme.inkMuted
                            font.pointSize: Tokens.pointIconSmall
                            opticalSize: 20
                        }

                        TextInput {
                            id: searchInput

                            Layout.fillWidth: true
                            color: Theme.ink
                            selectionColor: Theme.primaryContainer
                            selectedTextColor: Theme.primaryContainerInk
                            font.family: Tokens.fontSans
                            font.pointSize: Tokens.pointBodySmall
                            verticalAlignment: TextInput.AlignVCenter
                            clip: true
                            text: Files.model.filterText
                            onTextChanged: Files.model.filterText = text
                            onActiveFocusChanged: {
                                if (activeFocus && root.pathEditMode)
                                    root.pathEditMode = false;
                            }
                            Keys.onEscapePressed: event => {
                                root.focusCanvas();
                                event.accepted = true;
                            }
                            onAccepted: {
                                root.focusCanvas();
                                if (root.selectedPaths.length === 0 && Files.model.visibleCount > 0)
                                    root.selectRow(0, 0);
                            }

                            Text {
                                anchors.fill: parent
                                verticalAlignment: Text.AlignVCenter
                                text: root.t("Filter current folder", "搜索当前目录")
                                color: Theme.inkMuted
                                font: searchInput.font
                                visible: searchInput.text.length === 0
                            }
                        }

                        VeyraIconButton {
                            visible: searchInput.text.length > 0
                            size: 32
                            iconSize: Tokens.pointIconSmall
                            icon: "close"
                            variant: "text"
                            onClicked: {
                                searchInput.text = "";
                                Files.model.filterText = "";
                            }
                        }
                    }
                }

                // Pinned Section Header + Add/Recommended Menu Button
                RowLayout {
                    id: favoritesHeaderRow

                    Layout.fillWidth: true

                    VeyraText {
                        Layout.fillWidth: true
                        text: root.t("Favorites", "常用目录")
                        color: Theme.inkMuted
                        font.pointSize: Tokens.pointLabelSmall
                        font.weight: Font.DemiBold
                    }

                    VeyraIconButton {
                        id: addPinBtn

                        size: 34
                        iconSize: Tokens.pointIconSmall
                        icon: "add"
                        variant: "surface"
                        onClicked: root.openRecommendedMenu(addPinBtn)
                    }
                }

                // 100% User-Controlled Favorites List
                Component {
                    id: emptyPlacesHeader

                    ConnectedCard {
                        width: placesList.width
                        height: 62
                        first: true
                        last: true
                        normalColor: Theme.surfaceContainer
                        onClicked: root.openRecommendedMenu(addPinBtn)

                        RowLayout {
                            anchors.fill: parent
                            anchors.leftMargin: Tokens.spaceMedium
                            anchors.rightMargin: Tokens.spaceMedium
                            spacing: Tokens.spaceMedium

                            VeyraIcon {
                                text: "add_circle_outline"
                                color: Theme.primary
                                font.pointSize: Tokens.pointIconMedium
                                opticalSize: 24
                            }

                            VeyraText {
                                Layout.fillWidth: true
                                text: root.t("Add folders from + menu", "点击 + 添加或固定常用目录")
                                color: Theme.inkMuted
                                font.pointSize: Tokens.pointBodySmall
                            }
                        }
                    }
                }

                ListView {
                    id: placesList

                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    spacing: Tokens.spaceExtraSmall
                    clip: true
                    interactive: !root.dragActive
                    model: Files.pinnedPlaces

                    header: Files.pinnedPlaces.length === 0 ? emptyPlacesHeader : null

                    delegate: ConnectedCard {
                        id: pinCard

                        required property var modelData
                        required property int index

                        readonly property bool isCurrent: Files.currentPath === modelData.path
                        readonly property bool showUnpin: pinHover.hovered || pinCard.hovered || unpinBtn.hovered
                        readonly property bool isDropTarget: (root.dragTargetType === "pin_move" && root.dragTargetPath === modelData.path)
                            || (root.dragTargetType === "pin_reorder" && root.dragPinTargetIndex === index)

                        width: placesList.width
                        height: 60
                        first: index === 0
                        last: index === placesList.count - 1
                        selected: isCurrent || isDropTarget
                        dragEnabled: true
                        normalColor: Theme.surfaceHigh
                        selectedColor: isDropTarget ? Theme.primaryContainer : Theme.secondaryContainer
                        border.width: isDropTarget ? 2 : 0
                        border.color: isDropTarget ? Theme.primary : "transparent"
                        onClicked: {
                            root.focusCanvas();
                            Files.navigateTo(modelData.path);
                        }
                        onContextMenuRequested: (mx, my) => root.openSidebarMenu(
                            pinCard, mx, my, modelData.path, index, placesList.count)
                        onDragStarted: (sx, sy) => root.startPinReorderDrag(
                            pinCard.index,
                            root.t(pinCard.modelData.en, pinCard.modelData.zh),
                            String(pinCard.modelData.icon || "folder"),
                            Qt.point(sx, sy)
                        )
                        onDragMoved: (sx, sy) => root.updateDrag(Qt.point(sx, sy))
                        onDragFinished: (sx, sy) => root.finishDrag(Qt.point(sx, sy))

                        HoverHandler {
                            id: pinHover
                        }

                        RowLayout {
                            anchors.fill: parent
                            anchors.leftMargin: Tokens.spaceMedium
                            anchors.rightMargin: Tokens.spaceSmall
                            spacing: Tokens.spaceMedium

                            StyledRect {
                                implicitWidth: 38
                                implicitHeight: 38
                                radius: Tokens.radiusFull
                                color: pinCard.isCurrent ? Theme.primary : Theme.secondaryContainer

                                VeyraIcon {
                                    anchors.centerIn: parent
                                    text: pinCard.modelData.icon
                                    fill: pinCard.isCurrent ? 1.0 : 0.0
                                    color: pinCard.isCurrent ? Theme.primaryInk : Theme.secondaryContainerInk
                                    font.pointSize: Tokens.pointIconSmall
                                    opticalSize: 20
                                }
                            }

                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 1

                                VeyraText {
                                    Layout.fillWidth: true
                                    text: root.t(pinCard.modelData.en, pinCard.modelData.zh)
                                    color: pinCard.isCurrent ? Theme.secondaryContainerInk : Theme.ink
                                    font.pointSize: Tokens.pointBodyMedium
                                    font.weight: pinCard.isCurrent ? Font.DemiBold : Font.Normal
                                    elide: Text.ElideRight
                                }

                                VeyraText {
                                    Layout.fillWidth: true
                                    text: pinCard.modelData.path
                                    color: pinCard.isCurrent
                                        ? Theme.withAlpha(Theme.secondaryContainerInk, 0.78)
                                        : Theme.inkMuted
                                    font.pointSize: Tokens.pointLabelSmall
                                    elide: Text.ElideMiddle
                                }
                            }

                            VeyraIconButton {
                                id: unpinBtn

                                size: 32
                                iconSize: Tokens.pointIconSmall
                                icon: "close"
                                variant: "text"
                                opacity: pinCard.showUnpin ? 1.0 : 0.0
                                enabled: pinCard.showUnpin
                                onClicked: Files.unpinDirectory(pinCard.modelData.path)

                                Behavior on opacity {
                                    VeyraAnim {
                                        duration: Tokens.animFastEffects
                                        easing.bezierCurve: Tokens.curveExpressiveFastEffects
                                    }
                                }
                            }
                        }
                    }

                    // Pin-drop hint banner at bottom of Favorites zone when dragging an unpinned folder
                    StyledRect {
                        visible: root.dragActive && root.canPinDroppedDir()
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.bottom: parent.bottom
                        height: 48
                        radius: Tokens.radiusLargeIncreased
                        color: root.dragTargetType === "pin_add" ? Theme.primaryContainer : Theme.withAlpha(Theme.surfaceContainer, 0.92)
                        border.width: root.dragTargetType === "pin_add" ? 2 : 1
                        border.color: root.dragTargetType === "pin_add" ? Theme.primary : Theme.outlineVariant

                        RowLayout {
                            anchors.fill: parent
                            anchors.leftMargin: Tokens.spaceMedium
                            anchors.rightMargin: Tokens.spaceMedium
                            spacing: Tokens.spaceSmall

                            VeyraIcon {
                                text: "keep"
                                color: root.dragTargetType === "pin_add" ? Theme.primary : Theme.inkMuted
                                font.pointSize: Tokens.pointIconSmall
                                opticalSize: 20
                            }

                            VeyraText {
                                Layout.fillWidth: true
                                text: root.t("Drop here to pin to Favorites", "拖到此处以固定到常用目录")
                                color: root.dragTargetType === "pin_add" ? Theme.primaryContainerInk : Theme.inkMuted
                                font.pointSize: Tokens.pointBodySmall
                                font.weight: root.dragTargetType === "pin_add" ? Font.DemiBold : Font.Normal
                                elide: Text.ElideRight
                            }
                        }
                    }
                }

                // External / USB Removable Drives
                VeyraText {
                    visible: Files.removableDevices.length > 0
                    Layout.fillWidth: true
                    text: root.t("External Drives", "外接设备")
                    color: Theme.inkMuted
                    font.pointSize: Tokens.pointLabelSmall
                    font.weight: Font.DemiBold
                }

                ListView {
                    id: removableList

                    visible: Files.removableDevices.length > 0
                    Layout.fillWidth: true
                    Layout.preferredHeight: Math.min(184, count * 60 + Math.max(0, count - 1) * spacing)
                    spacing: Tokens.spaceExtraSmall
                    clip: true
                    interactive: contentHeight > height
                    model: Files.removableDevices

                    delegate: ConnectedCard {
                        id: driveCard

                        required property var modelData
                        required property int index

                        readonly property bool isMounted: Boolean(modelData.mounted)
                        readonly property string mountPath: String(modelData.mountPath || "")
                        readonly property string objectPath: String(modelData.objectPath || "")
                        readonly property bool isCurrent: isMounted && mountPath.length > 0
                            && (Files.currentPath === mountPath || Files.currentPath.startsWith(mountPath + "/"))

                        width: removableList.width
                        height: 60
                        first: index === 0
                        last: index === removableList.count - 1
                        selected: isCurrent
                        normalColor: Theme.surfaceHigh
                        selectedColor: Theme.secondaryContainer
                        onClicked: {
                            root.focusCanvas();
                            Files.openOrMountDevice(driveCard.objectPath, driveCard.mountPath);
                        }

                        RowLayout {
                            anchors.fill: parent
                            anchors.leftMargin: Tokens.spaceMedium
                            anchors.rightMargin: Tokens.spaceSmall
                            spacing: Tokens.spaceMedium

                            StyledRect {
                                implicitWidth: 38
                                implicitHeight: 38
                                radius: Tokens.radiusFull
                                color: driveCard.isCurrent ? Theme.primary : Theme.secondaryContainer

                                VeyraIcon {
                                    anchors.centerIn: parent
                                    text: String(driveCard.modelData.icon || "usb")
                                    fill: driveCard.isCurrent ? 1.0 : 0.0
                                    color: driveCard.isCurrent ? Theme.primaryInk : Theme.secondaryContainerInk
                                    font.pointSize: Tokens.pointIconSmall
                                    opticalSize: 20
                                }
                            }

                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 1

                                VeyraText {
                                    Layout.fillWidth: true
                                    text: String(driveCard.modelData.name || "USB")
                                    color: driveCard.isCurrent ? Theme.secondaryContainerInk : Theme.ink
                                    font.pointSize: Tokens.pointBodyMedium
                                    font.weight: driveCard.isCurrent ? Font.DemiBold : Font.Normal
                                    elide: Text.ElideRight
                                }

                                VeyraText {
                                    Layout.fillWidth: true
                                    text: driveCard.isMounted
                                        ? root.t("%1 free / %2", "可用 %1 / %2")
                                            .arg(String(driveCard.modelData.freeText || "-"))
                                            .arg(String(driveCard.modelData.totalText || "-"))
                                        : root.t("Click to mount · %1", "点击挂载 · %1")
                                            .arg(String(driveCard.modelData.sizeText || "-"))
                                    color: driveCard.isCurrent
                                        ? Theme.withAlpha(Theme.secondaryContainerInk, 0.78)
                                        : Theme.inkMuted
                                    font.pointSize: Tokens.pointLabelSmall
                                    elide: Text.ElideRight
                                }
                            }

                            VeyraIconButton {
                                visible: driveCard.isMounted && driveCard.objectPath.length > 0
                                size: 32
                                iconSize: Tokens.pointIconSmall
                                icon: "eject"
                                variant: "text"
                                onClicked: Files.ejectDevice(driveCard.objectPath, driveCard.mountPath)
                            }
                        }
                    }
                }

                // Dedicated Sidebar Trash Card (supports click & drag-to-trash)
                ConnectedCard {
                    id: trashSidebarCard

                    readonly property bool isCurrent: Files.isInTrash
                    readonly property bool isDropTarget: root.dragTargetType === "trash"

                    Layout.fillWidth: true
                    Layout.preferredHeight: 58
                    first: true
                    last: true
                    selected: isCurrent || isDropTarget
                    normalColor: Theme.surfaceHigh
                    selectedColor: isDropTarget ? Theme.errorContainer : Theme.secondaryContainer
                    border.width: isDropTarget ? 2 : 0
                    border.color: isDropTarget ? Theme.error : "transparent"
                    onClicked: {
                        root.focusCanvas();
                        Files.openTrash();
                    }
                    onContextMenuRequested: (mx, my) => root.openTrashSidebarMenu(trashSidebarCard, mx, my)

                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: Tokens.spaceMedium
                        anchors.rightMargin: Tokens.spaceSmall
                        spacing: Tokens.spaceMedium

                        StyledRect {
                            implicitWidth: 38
                            implicitHeight: 38
                            radius: Tokens.radiusFull
                            color: trashSidebarCard.isDropTarget
                                ? Theme.error
                                : (trashSidebarCard.isCurrent ? Theme.primary : Theme.secondaryContainer)

                            VeyraIcon {
                                anchors.centerIn: parent
                                text: "delete"
                                fill: (trashSidebarCard.isCurrent || Files.trashItemCount > 0) ? 1.0 : 0.0
                                color: trashSidebarCard.isDropTarget
                                    ? Theme.errorInk
                                    : (trashSidebarCard.isCurrent ? Theme.primaryInk : Theme.secondaryContainerInk)
                                font.pointSize: Tokens.pointIconSmall
                                opticalSize: 20
                            }
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 1

                            VeyraText {
                                Layout.fillWidth: true
                                text: root.t("Trash", "回收站")
                                color: trashSidebarCard.isDropTarget
                                    ? Theme.errorContainerInk
                                    : (trashSidebarCard.isCurrent ? Theme.secondaryContainerInk : Theme.ink)
                                font.pointSize: Tokens.pointBodyMedium
                                font.weight: (trashSidebarCard.isCurrent || trashSidebarCard.isDropTarget) ? Font.DemiBold : Font.Normal
                                elide: Text.ElideRight
                            }

                            VeyraText {
                                Layout.fillWidth: true
                                text: Files.trashItemCount > 0
                                    ? root.t("%1 items", "%1 个项目").arg(Files.trashItemCount)
                                    : root.t("Empty", "已清空")
                                color: trashSidebarCard.isCurrent
                                    ? Theme.withAlpha(Theme.secondaryContainerInk, 0.78)
                                    : Theme.inkMuted
                                font.pointSize: Tokens.pointLabelSmall
                                elide: Text.ElideRight
                            }
                        }

                        VeyraBadge {
                            visible: Files.trashItemCount > 0
                            text: String(Files.trashItemCount)
                            tone: trashSidebarCard.isDropTarget ? "error" : "neutral"
                        }
                    }
                }

                // Bottom-left Physical Disk Capacity Card
                StyledRect {
                    Layout.fillWidth: true
                    implicitHeight: diskCol.implicitHeight + Tokens.spaceMedium * 2
                    radius: Tokens.radiusLargeIncreased
                    color: Theme.surfaceContainer

                    ColumnLayout {
                        id: diskCol

                        anchors.fill: parent
                        anchors.margins: Tokens.spaceMedium
                        spacing: Tokens.spaceSmall

                        readonly property var st: Files.storageInfo
                        readonly property real ratio: Number(st.usedRatio ?? 0)

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: Tokens.spaceSmall

                            VeyraIcon {
                                text: "hard_drive"
                                color: Theme.primary
                                font.pointSize: Tokens.pointIconSmall
                                opticalSize: 20
                            }

                            VeyraText {
                                Layout.fillWidth: true
                                text: String(diskCol.st.displayName || "/")
                                font.pointSize: Tokens.pointLabelSmall
                                font.weight: Font.DemiBold
                                elide: Text.ElideRight
                            }

                            VeyraText {
                                text: Math.round(diskCol.ratio * 100) + "%"
                                color: Theme.inkMuted
                                font.family: Tokens.fontMono
                                font.pointSize: Tokens.pointLabelSmall
                            }
                        }

                        StyledRect {
                            Layout.fillWidth: true
                            implicitHeight: 6
                            radius: Tokens.radiusFull
                            color: Theme.surfaceHigh

                            StyledRect {
                                width: Math.max(6, parent.width * diskCol.ratio)
                                height: parent.height
                                radius: Tokens.radiusFull
                                color: diskCol.ratio > 0.95
                                    ? Theme.error
                                    : (diskCol.ratio > 0.85 ? Theme.warning : Theme.primary)
                            }
                        }

                        VeyraText {
                            Layout.fillWidth: true
                            text: diskCol.st.valid
                                ? root.t("%1 free of %2", "可用 %1 / 共 %2").arg(diskCol.st.freeText).arg(diskCol.st.totalText)
                                : root.t("Storage info unavailable", "容量信息不可用")
                            color: Theme.inkMuted
                            font.pointSize: Tokens.pointLabelSmall
                            elide: Text.ElideRight
                        }
                    }
                }
            }
        }

        // Right Inset Rounded Content Stage
        StyledRect {
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.topMargin: 12
            Layout.leftMargin: leftSidebar.visible ? 0 : 12
            Layout.rightMargin: 12
            Layout.bottomMargin: 12
            radius: Tokens.radiusExtraLarge
            color: Theme.surface

            Behavior on color {
                VeyraColorAnim {}
            }

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: root.compactLayout ? Tokens.spaceMedium : Tokens.spaceLarge
                spacing: Tokens.spaceMedium

                // Header navigation + editable address bar + view controls
                RowLayout {
                    Layout.fillWidth: true
                    spacing: Tokens.spaceSmall

                    VeyraIconButton {
                        id: sidebarToggleBtn

                        visible: root.compactLayout
                        size: 38
                        icon: root.compactSidebarOpen ? "left_panel_close" : "left_panel_open"
                        variant: root.compactSidebarOpen ? "tonal" : "surface"
                        onClicked: {
                            root.focusCanvas();
                            root.compactSidebarOpen = !root.compactSidebarOpen;
                        }
                        ToolTip.visible: sidebarToggleBtn.hovered
                        ToolTip.delay: 450
                        ToolTip.text: root.t("Toggle Sidebar", "展开/收起侧栏")
                    }

                    VeyraIconButton {
                        id: backBtn

                        size: 40
                        icon: "arrow_back"
                        variant: "surface"
                        enabled: Files.canGoBack
                        onClicked: {
                            root.focusCanvas();
                            Files.goBack();
                        }
                        ToolTip.visible: backBtn.hovered
                        ToolTip.delay: 450
                        ToolTip.text: root.t("Back (Alt+Left)", "后退 (Alt+←)")
                    }

                    VeyraIconButton {
                        id: forwardBtn

                        visible: !root.compactLayout
                        size: 40
                        icon: "arrow_forward"
                        variant: "surface"
                        enabled: Files.canGoForward
                        onClicked: {
                            root.focusCanvas();
                            Files.goForward();
                        }
                        ToolTip.visible: forwardBtn.hovered
                        ToolTip.delay: 450
                        ToolTip.text: root.t("Forward (Alt+Right)", "前进 (Alt+→)")
                    }

                    VeyraIconButton {
                        id: upBtn

                        size: 40
                        icon: "arrow_upward"
                        variant: "surface"
                        enabled: Files.canGoUp
                        onClicked: {
                            root.focusCanvas();
                            Files.goUp();
                        }
                        ToolTip.visible: upBtn.hovered
                        ToolTip.delay: 450
                        ToolTip.text: root.t("Up (Alt+Up / Backspace)", "上一级 (Alt+↑ / Backspace)")
                    }

                    // Dual-mode Address Bar: Breadcrumbs <-> Editable Absolute Path Input
                    StyledRect {
                        id: addressBar

                        Layout.fillWidth: true
                        Layout.minimumWidth: 110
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
                            spacing: Tokens.spaceExtraSmall

                            Item {
                                Layout.fillWidth: true
                                Layout.fillHeight: true

                                Flickable {
                                    id: crumbFlick

                                    visible: !root.pathEditMode
                                    anchors.fill: parent
                                    clip: true
                                    contentWidth: Math.max(width, crumbRow.implicitWidth)
                                    contentHeight: height
                                    flickableDirection: Flickable.HorizontalFlick
                                    interactive: crumbRow.implicitWidth > width
                                    boundsBehavior: Flickable.StopAtBounds

                                    MouseArea {
                                        x: 0
                                        y: 0
                                        z: 0
                                        width: crumbFlick.contentWidth
                                        height: crumbFlick.height
                                        cursorShape: Qt.IBeamCursor
                                        onClicked: mouse => {
                                            if (mouse.button === Qt.LeftButton)
                                                root.beginPathEdit();
                                        }
                                    }

                                    Row {
                                        id: crumbRow

                                        z: 1
                                        height: crumbFlick.height
                                        spacing: 2

                                        Repeater {
                                            id: crumbRepeater

                                            model: Files.breadcrumbs

                                            delegate: Row {
                                                required property var modelData
                                                required property int index
                                                readonly property alias pillItem: crumbPill
                                                readonly property var crumbData: modelData
                                                readonly property bool isDropTarget: root.dragTargetType === "crumb"
                                                    && root.dragTargetPath === modelData.path

                                                height: crumbRow.height
                                                spacing: 2

                                                VeyraIcon {
                                                    anchors.verticalCenter: parent.verticalCenter
                                                    visible: index > 0
                                                    text: "chevron_right"
                                                    color: Theme.inkMuted
                                                    font.pointSize: Tokens.pointIconSmall
                                                    opticalSize: 20
                                                }

                                                StyledRect {
                                                    id: crumbPill

                                                    anchors.verticalCenter: parent.verticalCenter
                                                    implicitWidth: crumbPillRow.implicitWidth + Tokens.spaceMedium
                                                    implicitHeight: 32
                                                    radius: Tokens.radiusFull
                                                    color: isDropTarget ? Theme.primaryContainer : "transparent"
                                                    border.width: isDropTarget ? 2 : 0
                                                    border.color: isDropTarget ? Theme.primary : "transparent"

                                                    Row {
                                                        id: crumbPillRow

                                                        anchors.centerIn: parent
                                                        spacing: 4

                                                        VeyraIcon {
                                                            visible: Boolean(modelData.isTrash)
                                                            anchors.verticalCenter: parent.verticalCenter
                                                            text: "delete"
                                                            fill: 1.0
                                                            color: isDropTarget ? Theme.primaryContainerInk : Theme.primary
                                                            font.pointSize: Tokens.pointIconSmall
                                                            opticalSize: 18
                                                        }

                                                        VeyraText {
                                                            id: crumbTxt

                                                            anchors.verticalCenter: parent.verticalCenter
                                                            text: Boolean(modelData.isTrash) ? root.t("Trash", "回收站") : modelData.name
                                                            color: isDropTarget ? Theme.primaryContainerInk : Theme.ink
                                                            font.pointSize: Tokens.pointBodySmall
                                                            font.weight: Font.Medium
                                                        }
                                                    }

                                                    StateLayer {
                                                        radius: crumbPill.radius
                                                        onClicked: mouse => {
                                                            if (mouse.button === Qt.LeftButton) {
                                                                root.focusCanvas();
                                                                Files.navigateTo(modelData.path);
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }

                                TextInput {
                                    id: pathEditInput

                                    visible: root.pathEditMode
                                    anchors.fill: parent
                                    color: Theme.ink
                                    selectionColor: Theme.primaryContainer
                                    selectedTextColor: Theme.primaryContainerInk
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
                        id: mkdirBtn

                        size: 40
                        icon: "create_new_folder"
                        variant: "surface"
                        enabled: !Files.isInTrash
                        onClicked: root.openModal("mkdir", "")
                        ToolTip.visible: mkdirBtn.hovered
                        ToolTip.delay: 450
                        ToolTip.text: root.t("New Folder (Ctrl+Shift+N)", "新建文件夹 (Ctrl+Shift+N)")
                    }

                    VeyraButton {
                        id: sortBtn

                        visible: !root.compactLayout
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
                        id: hiddenBtn

                        visible: !root.compactLayout
                        size: 40
                        icon: Files.model.showHidden ? "visibility" : "visibility_off"
                        variant: Files.model.showHidden ? "tonal" : "surface"
                        onClicked: {
                            root.focusCanvas();
                            Files.model.showHidden = !Files.model.showHidden;
                        }
                        ToolTip.visible: hiddenBtn.hovered
                        ToolTip.delay: 450
                        ToolTip.text: root.t("Show/Hide Hidden Files (Ctrl+H)", "显示/隐藏文件 (Ctrl+H)")
                    }

                    StyledRect {
                        implicitHeight: 40
                        radius: Tokens.radiusFull
                        color: Theme.surfaceContainer
                        border.width: 1
                        border.color: Theme.outlineVariant
                        implicitWidth: viewSwitchRow.implicitWidth + 6

                        RowLayout {
                            id: viewSwitchRow

                            anchors.centerIn: parent
                            spacing: 2

                            VeyraIconButton {
                                id: listViewBtn

                                size: 34
                                iconSize: Tokens.pointIconSmall
                                icon: "view_list"
                                variant: root.viewMode === "list" ? "tonal" : "text"
                                onClicked: {
                                    root.focusCanvas();
                                    Files.viewMode = "list";
                                }
                                ToolTip.visible: listViewBtn.hovered
                                ToolTip.delay: 450
                                ToolTip.text: root.t("List View (Ctrl+1)", "列表视图 (Ctrl+1)")
                            }

                            VeyraIconButton {
                                id: gridViewBtn

                                size: 34
                                iconSize: Tokens.pointIconSmall
                                icon: "grid_view"
                                variant: root.viewMode === "grid" ? "tonal" : "text"
                                onClicked: {
                                    root.focusCanvas();
                                    Files.viewMode = "grid";
                                }
                                ToolTip.visible: gridViewBtn.hovered
                                ToolTip.delay: 450
                                ToolTip.text: root.t("Grid View (Ctrl+2)", "图标视图 (Ctrl+2)")
                            }

                            VeyraIconButton {
                                id: previewViewBtn

                                size: 34
                                iconSize: Tokens.pointIconSmall
                                icon: "vertical_split"
                                variant: root.viewMode === "preview" ? "tonal" : "text"
                                onClicked: {
                                    root.focusCanvas();
                                    Files.viewMode = "preview";
                                }
                                ToolTip.visible: previewViewBtn.hovered
                                ToolTip.delay: 450
                                ToolTip.text: root.t("Preview View (Ctrl+3)", "预览视图 (Ctrl+3)")
                            }
                        }
                    }

                    VeyraIconButton {
                        id: infoBtn

                        visible: !root.compactLayout
                        size: 40
                        icon: "info"
                        iconFill: root.inspectorOpen ? 1.0 : 0.0
                        variant: root.inspectorOpen ? "tonal" : "surface"
                        onClicked: {
                            root.focusCanvas();
                            root.inspectorOpen = !root.inspectorOpen;
                        }
                        ToolTip.visible: infoBtn.hovered
                        ToolTip.delay: 450
                        ToolTip.text: root.t("Properties (Ctrl+I)", "属性面板 (Ctrl+I)")
                    }
                }

                // Floating Drag-to-Open Banner (visible when compositor marks window floating)
                StyledRect {
                    visible: Files.floatingMode
                    Layout.fillWidth: true
                    implicitHeight: floatingDropRow.implicitHeight + Tokens.spaceSmall * 2
                    radius: Tokens.radiusLarge
                    color: Theme.secondaryContainer

                    RowLayout {
                        id: floatingDropRow

                        anchors.fill: parent
                        anchors.margins: Tokens.spaceSmall
                        anchors.leftMargin: Tokens.spaceMedium
                        anchors.rightMargin: Tokens.spaceMedium
                        spacing: Tokens.spaceSmall

                        VeyraIcon {
                            text: "open_with"
                            color: Theme.secondaryContainerInk
                            font.pointSize: Tokens.pointIconSmall
                            opticalSize: 20
                        }

                        VeyraText {
                            Layout.fillWidth: true
                            text: root.t(
                                "Floating drop mode — drag files onto any app window to open",
                                "浮动拖拽模式 — 拖拽文件到任意窗口以该应用打开"
                            )
                            color: Theme.secondaryContainerInk
                            font.pointSize: Tokens.pointLabelSmall
                            font.weight: Font.Medium
                            elide: Text.ElideRight
                        }
                    }
                }

                // Trash Banner Action Bar (visible when browsing Trash)
                StyledRect {
                    visible: Files.isInTrash
                    Layout.fillWidth: true
                    implicitHeight: trashBarRow.implicitHeight + Tokens.spaceMedium * 2
                    radius: Tokens.radiusLarge
                    color: Theme.surfaceHigh
                    border.width: 1
                    border.color: Theme.outlineVariant

                    RowLayout {
                        id: trashBarRow

                        anchors.fill: parent
                        anchors.margins: Tokens.spaceMedium
                        spacing: Tokens.spaceMedium

                        StyledRect {
                            implicitWidth: 36
                            implicitHeight: 36
                            radius: Tokens.radiusFull
                            color: Theme.secondaryContainer

                            VeyraIcon {
                                anchors.centerIn: parent
                                text: "delete_sweep"
                                fill: 1.0
                                color: Theme.secondaryContainerInk
                                font.pointSize: Tokens.pointIconMedium
                            }
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 0

                            VeyraText {
                                Layout.fillWidth: true
                                text: Files.isTrashRoot
                                    ? root.t("Trash", "回收站")
                                    : root.t("Trash Subfolder (Restore from Trash root)", "回收站子目录（请返回回收站根目录执行还原或删除）")
                                font.pointSize: Tokens.pointBodyMedium
                                font.weight: Font.DemiBold
                                elide: Text.ElideRight
                            }

                            VeyraText {
                                Layout.fillWidth: true
                                text: Files.trashItemCount > 0
                                    ? root.t("%1 item(s) in Trash", "回收站共有 %1 个项目").arg(Files.trashItemCount)
                                    : root.t("Trash is empty", "回收站为空")
                                color: Theme.inkMuted
                                font.pointSize: Tokens.pointLabelSmall
                                elide: Text.ElideRight
                            }
                        }

                        VeyraButton {
                            visible: Files.isTrashRoot && root.selectedPaths.length > 0
                            icon: "restore_from_trash"
                            text: root.selectedPaths.length > 1
                                ? root.t("Restore (%1)", "还原 (%1)").arg(root.selectedPaths.length)
                                : root.t("Restore", "还原")
                            variant: "tonal"
                            onClicked: Files.restoreTrashItems(root.selectedPaths)
                        }

                        VeyraButton {
                            visible: Files.isTrashRoot && root.selectedPaths.length > 0
                            icon: "delete_forever"
                            text: root.t("Delete Permanently", "永久删除")
                            variant: "outlined"
                            onClicked: root.openConfirmModal("delete_perm", root.selectedPaths)
                        }

                        VeyraButton {
                            icon: "delete_forever"
                            text: root.t("Empty Trash…", "清空回收站…")
                            variant: "filled"
                            enabled: Files.trashItemCount > 0
                            onClicked: root.openConfirmModal("empty_trash", [])
                        }
                    }
                }

                // File canvas + optional right inspector
                RowLayout {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    spacing: Tokens.spaceLarge

                    Item {
                        id: canvasArea

                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        focus: true
                        clip: true

                        MouseArea {
                            anchors.fill: parent
                            visible: Files.model.visibleCount === 0
                            acceptedButtons: Qt.LeftButton | Qt.RightButton
                            onClicked: mouse => {
                                root.focusCanvas();
                                if (mouse.button === Qt.LeftButton) {
                                    root.selectRow(-1, 0);
                                    if (root.pathEditMode)
                                        root.pathEditMode = false;
                                } else if (mouse.button === Qt.RightButton) {
                                    root.selectRow(-1, 0);
                                    root.openFolderMenu(canvasArea, mouse.x, mouse.y);
                                }
                            }
                        }

                        component MarqueeBackgroundArea: MouseArea {
                            z: 0
                            anchors.fill: parent
                            acceptedButtons: Qt.LeftButton | Qt.RightButton
                            onPressed: mouse => {
                                if (mouse.button === Qt.LeftButton) {
                                    preventStealing = true;
                                    root.startMarqueePress(mouse.x, mouse.y);
                                }
                            }
                            onPositionChanged: mouse => {
                                if (mouse.buttons & Qt.LeftButton)
                                    root.updateMarqueeMove(mouse.x, mouse.y);
                            }
                            onReleased: mouse => {
                                preventStealing = false;
                                if (mouse.button === Qt.LeftButton)
                                    root.finishMarqueePress(true);
                            }
                            onCanceled: {
                                preventStealing = false;
                                root.finishMarqueePress(false);
                            }
                            onClicked: mouse => {
                                if (mouse.button === Qt.RightButton) {
                                    root.focusCanvas();
                                    root.selectRow(-1, 0);
                                    root.openFolderMenu(canvasArea, mouse.x, mouse.y);
                                }
                            }
                        }

                        Timer {
                            id: marqueeScrollTimer

                            interval: 16
                            repeat: true
                            running: root.marqueeActive
                            onTriggered: {
                                const view = root.activeFilesView();
                                const maxY = Math.max(0, view.contentHeight - view.height);
                                if (maxY <= 0)
                                    return;
                                let dy = 0;
                                if (root.marqueePointerViewY < 28)
                                    dy = -Math.max(4, (28 - root.marqueePointerViewY) * 0.45);
                                else if (root.marqueePointerViewY > view.height - 28)
                                    dy = Math.max(4, (root.marqueePointerViewY - (view.height - 28)) * 0.45);
                                if (dy === 0)
                                    return;
                                const nextY = Math.max(0, Math.min(maxY, view.contentY + dy));
                                if (nextY !== view.contentY) {
                                    view.contentY = nextY;
                                    root.marqueeCurContentY = root.marqueePointerViewY + view.contentY;
                                    root.applyMarqueeSelection();
                                }
                            }
                        }

                        component FileThumbBadge: StyledRect {
                            id: thumbBadge

                            property string path: ""
                            property real modifiedMs: 0
                            property string iconName: "file_present"
                            property string iconCategory: "other"
                            property bool isDir: false
                            property bool selected: false
                            property int badgeRadius: Tokens.radiusFull
                            property int iconPointSize: Tokens.pointIconSmall
                            property int iconOpticalSize: 20
                            property int thumbMaxPx: 128
                            property int playBadgeSize: 16
                            property bool centerPlayBadge: false

                            readonly property bool isMedia: iconCategory === "image" || iconCategory === "video"
                            readonly property string thumbUrl: isMedia && path.length > 0
                                ? Files.thumbnailUrl(path, modifiedMs, iconCategory, thumbMaxPx)
                                : ""
                            readonly property bool hasThumb: thumbUrl.length > 0 && thumbImg.status === Image.Ready

                            radius: badgeRadius
                            color: hasThumb ? Theme.surfaceHigh : root.iconBadgeBg(iconCategory, selected)

                            VeyraIcon {
                                anchors.centerIn: parent
                                visible: !thumbBadge.hasThumb
                                text: thumbBadge.iconName
                                fill: thumbBadge.isDir ? 1.0 : 0.0
                                color: root.iconBadgeFg(thumbBadge.iconCategory, thumbBadge.selected)
                                font.pointSize: thumbBadge.iconPointSize
                                opticalSize: thumbBadge.iconOpticalSize
                            }

                            Item {
                                anchors.fill: parent
                                visible: thumbBadge.thumbUrl.length > 0
                                opacity: thumbBadge.hasThumb ? 1.0 : 0.0
                                layer.enabled: thumbBadge.hasThumb
                                layer.effect: MultiEffect {
                                    maskEnabled: true
                                    maskSource: thumbMaskRect
                                }

                                Rectangle {
                                    id: thumbMaskRect

                                    anchors.fill: parent
                                    radius: thumbBadge.badgeRadius
                                    visible: false
                                    layer.enabled: true
                                }

                                Image {
                                    id: thumbImg

                                    anchors.fill: parent
                                    source: thumbBadge.thumbUrl
                                    asynchronous: true
                                    cache: true
                                    fillMode: Image.PreserveAspectCrop
                                    sourceSize.width: thumbBadge.thumbMaxPx
                                    sourceSize.height: thumbBadge.thumbMaxPx
                                }
                            }

                            StyledRect {
                                visible: thumbBadge.hasThumb && thumbBadge.iconCategory === "video"
                                anchors.centerIn: thumbBadge.centerPlayBadge ? parent : undefined
                                anchors.right: thumbBadge.centerPlayBadge ? undefined : parent.right
                                anchors.bottom: thumbBadge.centerPlayBadge ? undefined : parent.bottom
                                anchors.rightMargin: thumbBadge.centerPlayBadge ? 0 : 2
                                anchors.bottomMargin: thumbBadge.centerPlayBadge ? 0 : 2
                                width: thumbBadge.playBadgeSize
                                height: thumbBadge.playBadgeSize
                                radius: Tokens.radiusFull
                                color: Theme.withAlpha(Theme.scrim, 0.72)

                                VeyraIcon {
                                    anchors.centerIn: parent
                                    text: "play_arrow"
                                    fill: 1.0
                                    color: "#FFFFFF"
                                    font.pointSize: Math.max(9, Math.round(thumbBadge.playBadgeSize * 0.56))
                                    opticalSize: 18
                                }
                            }
                        }

                        ListView {
                            id: filesListView

                            visible: root.viewMode === "list" && Files.model.visibleCount > 0
                            anchors.fill: parent
                            spacing: Tokens.spaceExtraSmall
                            clip: true
                            interactive: !root.dragActive && !root.marqueeActive
                            model: Files.model
                            Component.onCompleted: contentItem.z = 2

                            MarqueeBackgroundArea {}

                            delegate: ConnectedCard {
                                id: fileRowCard

                                required property int index
                                required property string name
                                required property string path
                                required property bool isDir
                                required property real modifiedMs
                                required property string sizeText
                                required property string modifiedText
                                required property string iconName
                                required property string iconCategory

                                readonly property bool isRowSelected: root.isPathSelected(path) || Files.selectedPath === path || root.currentRow === index
                                readonly property bool isDropTarget: root.dragTargetType === "folder" && root.dragTargetPath === path
                                readonly property bool isCutPending: Files.clipboardIsCut && Files.clipboardPaths.indexOf(path) >= 0

                                width: filesListView.width
                                height: 58
                                first: index === 0
                                last: index === Files.model.visibleCount - 1
                                selected: isRowSelected || isDropTarget
                                dragEnabled: true
                                normalColor: Theme.surfaceContainer
                                selectedColor: Theme.primaryContainer
                                border.width: isDropTarget ? 2 : 0
                                border.color: isDropTarget ? Theme.primary : "transparent"
                                opacity: isCutPending ? 0.52 : 1.0
                                rippleColor: isRowSelected ? Theme.primaryContainerInk : Theme.ink
                                ToolTip.visible: fileRowCard.hovered && rowNameText.truncated
                                ToolTip.delay: 450
                                ToolTip.text: fileRowCard.name
                                onClicked: root.selectRow(index, Files.currentModifiers())
                                onDoubleClicked: Files.openItem(path)
                                onContextMenuRequested: (mx, my) => {
                                    if (!root.isPathSelected(path))
                                        root.selectRow(index, 0);
                                    root.openItemMenu(fileRowCard, mx, my, {
                                        name: fileRowCard.name,
                                        path: fileRowCard.path,
                                        isDir: fileRowCard.isDir
                                    });
                                }
                                onDragStarted: (sx, sy) => root.startFileDrag(
                                    fileRowCard.path,
                                    fileRowCard.name,
                                    fileRowCard.isDir,
                                    fileRowCard.iconName,
                                    fileRowCard.iconCategory,
                                    fileRowCard.index,
                                    Qt.point(sx, sy)
                                )
                                onDragMoved: (sx, sy) => root.updateDrag(Qt.point(sx, sy))
                                onDragFinished: (sx, sy) => root.finishDrag(Qt.point(sx, sy))

                                RowLayout {
                                    anchors.fill: parent
                                    anchors.leftMargin: Tokens.spaceMedium
                                    anchors.rightMargin: Tokens.spaceLarge
                                    spacing: Tokens.spaceMedium

                                    FileThumbBadge {
                                        implicitWidth: 38
                                        implicitHeight: 38
                                        path: fileRowCard.path
                                        modifiedMs: fileRowCard.modifiedMs
                                        iconName: fileRowCard.iconName
                                        iconCategory: fileRowCard.iconCategory
                                        isDir: fileRowCard.isDir
                                        selected: fileRowCard.isRowSelected
                                        badgeRadius: (fileRowCard.iconCategory === "image" || fileRowCard.iconCategory === "video")
                                            ? Tokens.radiusSmall
                                            : Tokens.radiusFull
                                        thumbMaxPx: 128
                                        playBadgeSize: 16
                                    }

                                    VeyraText {
                                        id: rowNameText

                                        Layout.fillWidth: true
                                        text: fileRowCard.name
                                        color: fileRowCard.isRowSelected ? Theme.primaryContainerInk : Theme.ink
                                        font.pointSize: Tokens.pointBodyMedium
                                        font.weight: fileRowCard.isRowSelected ? Font.DemiBold : Font.Normal
                                        elide: Text.ElideRight
                                    }

                                    VeyraText {
                                        Layout.preferredWidth: 108
                                        horizontalAlignment: Text.AlignRight
                                        text: fileRowCard.sizeText
                                        color: fileRowCard.isRowSelected
                                            ? Theme.withAlpha(Theme.primaryContainerInk, 0.82)
                                            : Theme.inkMuted
                                        font.pointSize: Tokens.pointLabelSmall
                                    }

                                    VeyraText {
                                        visible: root.width >= 580
                                        Layout.preferredWidth: 164
                                        horizontalAlignment: Text.AlignRight
                                        text: fileRowCard.modifiedText
                                        color: fileRowCard.isRowSelected
                                            ? Theme.withAlpha(Theme.primaryContainerInk, 0.82)
                                            : Theme.inkMuted
                                        font.pointSize: Tokens.pointLabelSmall
                                    }
                                }
                            }
                        }

                        GridView {
                            id: filesGridView

                            visible: root.gridView && Files.model.visibleCount > 0
                            anchors.fill: parent
                            cellWidth: 172
                            cellHeight: 162
                            clip: true
                            interactive: !root.dragActive && !root.marqueeActive
                            model: Files.model
                            Component.onCompleted: contentItem.z = 2

                            MarqueeBackgroundArea {}

                            delegate: ConnectedCard {
                                id: fileGridCard

                                required property int index
                                required property string name
                                required property string path
                                required property bool isDir
                                required property real modifiedMs
                                required property string iconName
                                required property string iconCategory

                                readonly property bool isTileSelected: root.isPathSelected(path) || Files.selectedPath === path || root.currentRow === index
                                readonly property bool isDropTarget: root.dragTargetType === "folder" && root.dragTargetPath === path
                                readonly property bool isCutPending: Files.clipboardIsCut && Files.clipboardPaths.indexOf(path) >= 0
                                readonly property bool isMedia: iconCategory === "image" || iconCategory === "video"

                                width: 160
                                height: 150
                                first: true
                                last: true
                                selected: isTileSelected || isDropTarget
                                dragEnabled: true
                                normalColor: Theme.surfaceContainer
                                selectedColor: Theme.primaryContainer
                                border.width: isDropTarget ? 2 : 0
                                border.color: isDropTarget ? Theme.primary : "transparent"
                                opacity: isCutPending ? 0.52 : 1.0
                                rippleColor: isTileSelected ? Theme.primaryContainerInk : Theme.ink
                                ToolTip.visible: fileGridCard.hovered && gridNameText.truncated
                                ToolTip.delay: 450
                                ToolTip.text: fileGridCard.name
                                onClicked: root.selectRow(index, Files.currentModifiers())
                                onDoubleClicked: Files.openItem(path)
                                onContextMenuRequested: (mx, my) => {
                                    if (!root.isPathSelected(path))
                                        root.selectRow(index, 0);
                                    root.openItemMenu(fileGridCard, mx, my, {
                                        name: fileGridCard.name,
                                        path: fileGridCard.path,
                                        isDir: fileGridCard.isDir
                                    });
                                }
                                onDragStarted: (sx, sy) => root.startFileDrag(
                                    fileGridCard.path,
                                    fileGridCard.name,
                                    fileGridCard.isDir,
                                    fileGridCard.iconName,
                                    fileGridCard.iconCategory,
                                    fileGridCard.index,
                                    Qt.point(sx, sy)
                                )
                                onDragMoved: (sx, sy) => root.updateDrag(Qt.point(sx, sy))
                                onDragFinished: (sx, sy) => root.finishDrag(Qt.point(sx, sy))

                                ColumnLayout {
                                    anchors.fill: parent
                                    anchors.margins: Tokens.spaceSmall
                                    spacing: Tokens.spaceSmall

                                    Item {
                                        Layout.fillWidth: true
                                        implicitHeight: 84

                                        FileThumbBadge {
                                            anchors.centerIn: parent
                                            width: fileGridCard.isMedia ? parent.width : 54
                                            height: fileGridCard.isMedia ? parent.height : 54
                                            path: fileGridCard.path
                                            modifiedMs: fileGridCard.modifiedMs
                                            iconName: fileGridCard.iconName
                                            iconCategory: fileGridCard.iconCategory
                                            isDir: fileGridCard.isDir
                                            selected: fileGridCard.isTileSelected
                                            badgeRadius: fileGridCard.isMedia ? Tokens.radiusMedium : Tokens.radiusFull
                                            iconPointSize: Tokens.pointIconMedium
                                            iconOpticalSize: 24
                                            thumbMaxPx: 256
                                            playBadgeSize: 28
                                            centerPlayBadge: true
                                        }
                                    }

                                    VeyraText {
                                        id: gridNameText

                                        Layout.fillWidth: true
                                        horizontalAlignment: Text.AlignHCenter
                                        text: fileGridCard.name
                                        color: fileGridCard.isTileSelected ? Theme.primaryContainerInk : Theme.ink
                                        font.pointSize: Tokens.pointBodySmall
                                        maximumLineCount: 2
                                        wrapMode: Text.WrapAnywhere
                                        elide: Text.ElideRight
                                    }
                                }
                            }
                        }

                        // Dedicated 3rd View: Split Preview View (left file list + right large live preview)
                        RowLayout {
                            id: previewSplitRow

                            visible: root.previewView && Files.model.visibleCount > 0
                            anchors.fill: parent
                            spacing: Tokens.spaceMedium

                            ListView {
                                id: filesPreviewListView

                                Layout.fillWidth: previewSplitRow.width < 560
                                Layout.preferredWidth: previewSplitRow.width < 560
                                    ? -1
                                    : Math.min(400, Math.max(260, Math.round(canvasArea.width * 0.36)))
                                Layout.fillHeight: true
                                spacing: Tokens.spaceExtraSmall
                                clip: true
                                interactive: !root.dragActive && !root.marqueeActive
                                model: Files.model
                                Component.onCompleted: contentItem.z = 2

                                MarqueeBackgroundArea {}

                                delegate: ConnectedCard {
                                    id: previewRowCard

                                    required property int index
                                    required property string name
                                    required property string path
                                    required property bool isDir
                                    required property real modifiedMs
                                    required property string sizeText
                                    required property string iconName
                                    required property string iconCategory

                                    readonly property bool isRowSelected: root.isPathSelected(path) || Files.selectedPath === path || root.currentRow === index
                                    readonly property bool isDropTarget: root.dragTargetType === "folder" && root.dragTargetPath === path
                                    readonly property bool isCutPending: Files.clipboardIsCut && Files.clipboardPaths.indexOf(path) >= 0

                                    width: filesPreviewListView.width
                                    height: 54
                                    first: index === 0
                                    last: index === Files.model.visibleCount - 1
                                    selected: isRowSelected || isDropTarget
                                    dragEnabled: true
                                    normalColor: Theme.surfaceContainer
                                    selectedColor: Theme.primaryContainer
                                    border.width: isDropTarget ? 2 : 0
                                    border.color: isDropTarget ? Theme.primary : "transparent"
                                    opacity: isCutPending ? 0.52 : 1.0
                                    rippleColor: isRowSelected ? Theme.primaryContainerInk : Theme.ink
                                    ToolTip.visible: previewRowCard.hovered && previewRowNameText.truncated
                                    ToolTip.delay: 450
                                    ToolTip.text: previewRowCard.name
                                    onClicked: root.selectRow(index, Files.currentModifiers())
                                    onDoubleClicked: Files.openItem(path)
                                    onContextMenuRequested: (mx, my) => {
                                        if (!root.isPathSelected(path))
                                            root.selectRow(index, 0);
                                        root.openItemMenu(previewRowCard, mx, my, {
                                            name: previewRowCard.name,
                                            path: previewRowCard.path,
                                            isDir: previewRowCard.isDir
                                        });
                                    }
                                    onDragStarted: (sx, sy) => root.startFileDrag(
                                        previewRowCard.path,
                                        previewRowCard.name,
                                        previewRowCard.isDir,
                                        previewRowCard.iconName,
                                        previewRowCard.iconCategory,
                                        previewRowCard.index,
                                        Qt.point(sx, sy)
                                    )
                                    onDragMoved: (sx, sy) => root.updateDrag(Qt.point(sx, sy))
                                    onDragFinished: (sx, sy) => root.finishDrag(Qt.point(sx, sy))

                                    RowLayout {
                                        anchors.fill: parent
                                        anchors.leftMargin: Tokens.spaceSmall
                                        anchors.rightMargin: Tokens.spaceMedium
                                        spacing: Tokens.spaceSmall

                                        FileThumbBadge {
                                            implicitWidth: 36
                                            implicitHeight: 36
                                            path: previewRowCard.path
                                            modifiedMs: previewRowCard.modifiedMs
                                            iconName: previewRowCard.iconName
                                            iconCategory: previewRowCard.iconCategory
                                            isDir: previewRowCard.isDir
                                            selected: previewRowCard.isRowSelected
                                            badgeRadius: (previewRowCard.iconCategory === "image" || previewRowCard.iconCategory === "video")
                                                ? Tokens.radiusSmall
                                                : Tokens.radiusFull
                                            thumbMaxPx: 128
                                            playBadgeSize: 14
                                        }

                                        VeyraText {
                                            id: previewRowNameText

                                            Layout.fillWidth: true
                                            text: previewRowCard.name
                                            color: previewRowCard.isRowSelected ? Theme.primaryContainerInk : Theme.ink
                                            font.pointSize: Tokens.pointBodySmall
                                            font.weight: previewRowCard.isRowSelected ? Font.DemiBold : Font.Normal
                                            elide: Text.ElideRight
                                        }

                                        VeyraText {
                                            text: previewRowCard.sizeText
                                            color: previewRowCard.isRowSelected
                                                ? Theme.withAlpha(Theme.primaryContainerInk, 0.82)
                                                : Theme.inkMuted
                                            font.pointSize: Tokens.pointLabelSmall
                                        }
                                    }
                                }
                            }

                            StyledRect {
                                id: previewPane

                                visible: previewSplitRow.width >= 560
                                readonly property bool hasSelection: Files.selectedPath.length > 0
                                readonly property var info: Files.selectedInfo
                                readonly property string cat: String(info.iconCategory || "other")
                                readonly property bool isMedia: hasSelection && !Boolean(info.isDir) && (cat === "image" || cat === "video")
                                readonly property string previewThumbUrl: isMedia
                                    ? Files.thumbnailUrl(String(info.path || ""), Number(info.modifiedMs || 0), cat, 1024)
                                    : ""
                                readonly property string textPreview: (hasSelection && !Boolean(info.isDir) && !isMedia)
                                    ? Files.readTextPreview(String(info.path || ""), 8192)
                                    : ""

                                Layout.fillWidth: true
                                Layout.fillHeight: true
                                radius: Tokens.radiusLargeIncreased
                                color: Theme.surfaceContainer
                                border.width: 1
                                border.color: Theme.outlineVariant

                                ColumnLayout {
                                    visible: !previewPane.hasSelection
                                    anchors.centerIn: parent
                                    spacing: Tokens.spaceMedium

                                    StyledRect {
                                        Layout.alignment: Qt.AlignHCenter
                                        implicitWidth: 68
                                        implicitHeight: 68
                                        radius: Tokens.radiusFull
                                        color: Theme.surfaceHigh

                                        VeyraIcon {
                                            anchors.centerIn: parent
                                            text: "preview"
                                            color: Theme.primary
                                            font.pointSize: Tokens.pointIconLarge
                                            opticalSize: 32
                                        }
                                    }

                                    VeyraText {
                                        Layout.alignment: Qt.AlignHCenter
                                        text: root.t("Select a file to preview", "选择左侧文件以预览内容与完整文件名")
                                        color: Theme.inkMuted
                                        font.pointSize: Tokens.pointBodyMedium
                                    }
                                }

                                ColumnLayout {
                                    visible: previewPane.hasSelection
                                    anchors.fill: parent
                                    anchors.margins: Tokens.spaceLarge
                                    spacing: Tokens.spaceMedium

                                    // Preview header with full unwrapped filename + quick actions
                                    RowLayout {
                                        Layout.fillWidth: true
                                        spacing: Tokens.spaceMedium

                                        ColumnLayout {
                                            Layout.fillWidth: true
                                            spacing: 4

                                            VeyraText {
                                                Layout.fillWidth: true
                                                text: String(previewPane.info.name || "")
                                                font.pointSize: Tokens.pointTitleSmall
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
                                                    if (previewPane.info.isDir)
                                                        parts.push(root.t("%1 items", "%1 个项目").arg(Number(previewPane.info.childCount ?? 0)));
                                                    else if (previewPane.info.sizeText)
                                                        parts.push(String(previewPane.info.sizeText));
                                                    if (previewPane.info.imageDimensions)
                                                        parts.push(String(previewPane.info.imageDimensions));
                                                    if (previewPane.info.mimeType)
                                                        parts.push(String(previewPane.info.mimeType));
                                                    if (previewPane.info.modifiedText)
                                                        parts.push(String(previewPane.info.modifiedText));
                                                    return parts.join(" · ");
                                                }
                                            }
                                        }

                                        VeyraIconButton {
                                            id: previewRenameBtn

                                            size: 36
                                            iconSize: Tokens.pointIconSmall
                                            icon: "edit"
                                            variant: "surface"
                                            visible: !Files.isInTrash
                                            onClicked: root.openModal(
                                                "rename",
                                                String(previewPane.info.name || ""),
                                                String(previewPane.info.path || ""),
                                                Boolean(previewPane.info.isDir)
                                            )
                                            ToolTip.visible: previewRenameBtn.hovered
                                            ToolTip.delay: 450
                                            ToolTip.text: root.t("Rename (F2)", "重命名 (F2)")
                                        }

                                        VeyraButton {
                                            icon: "open_in_new"
                                            text: root.t("Open", "打开")
                                            variant: "tonal"
                                            onClicked: Files.openItem(String(previewPane.info.path || ""))
                                        }
                                    }

                                    // Visual Preview Area (Image / Video / Text / Fallback Info)
                                    StyledRect {
                                        Layout.fillWidth: true
                                        Layout.fillHeight: true
                                        radius: Tokens.radiusLarge
                                        color: Theme.surfaceLow
                                        clip: true

                                        // Image & Video large preview
                                        Item {
                                            anchors.fill: parent
                                            anchors.margins: Tokens.spaceMedium
                                            visible: previewPane.isMedia

                                            Image {
                                                id: largePreviewImg

                                                anchors.fill: parent
                                                source: previewPane.previewThumbUrl
                                                asynchronous: true
                                                cache: true
                                                fillMode: Image.PreserveAspectFit
                                                sourceSize.width: 1024
                                                sourceSize.height: 1024
                                            }

                                            ColumnLayout {
                                                anchors.centerIn: parent
                                                visible: largePreviewImg.status !== Image.Ready
                                                spacing: Tokens.spaceSmall

                                                VeyraIcon {
                                                    Layout.alignment: Qt.AlignHCenter
                                                    text: String(previewPane.info.iconName || "image")
                                                    color: Theme.inkMuted
                                                    font.pointSize: Tokens.pointIconLarge
                                                    opticalSize: 40
                                                }

                                                VeyraText {
                                                    Layout.alignment: Qt.AlignHCenter
                                                    text: largePreviewImg.status === Image.Loading
                                                        ? root.t("Generating preview…", "正在生成预览…")
                                                        : root.t("Preview unavailable", "暂无可用画面预览")
                                                    color: Theme.inkMuted
                                                    font.pointSize: Tokens.pointBodySmall
                                                }
                                            }

                                            MouseArea {
                                                anchors.fill: parent
                                                cursorShape: Qt.PointingHandCursor
                                                onClicked: Files.openItem(String(previewPane.info.path || ""))
                                            }

                                            StyledRect {
                                                visible: previewPane.cat === "video" && largePreviewImg.status === Image.Ready
                                                anchors.centerIn: parent
                                                width: 60
                                                height: 60
                                                radius: Tokens.radiusFull
                                                color: Theme.withAlpha(Theme.scrim, 0.68)

                                                VeyraIcon {
                                                    anchors.centerIn: parent
                                                    text: "play_arrow"
                                                    fill: 1.0
                                                    color: "#FFFFFF"
                                                    font.pointSize: Tokens.pointIconLarge
                                                    opticalSize: 32
                                                }
                                            }
                                        }

                                        // Text / Code / Config preview
                                        Flickable {
                                            anchors.fill: parent
                                            anchors.margins: Tokens.spaceLarge
                                            visible: !previewPane.isMedia && previewPane.textPreview.length > 0
                                            contentWidth: width
                                            contentHeight: textPreviewItem.implicitHeight
                                            clip: true
                                            boundsBehavior: Flickable.StopAtBounds

                                            TextEdit {
                                                id: textPreviewItem

                                                width: parent.width
                                                readOnly: true
                                                selectByMouse: true
                                                wrapMode: TextEdit.WrapAnywhere
                                                color: Theme.ink
                                                selectionColor: Theme.primaryContainer
                                                selectedTextColor: Theme.primaryContainerInk
                                                font.family: Tokens.fontMono
                                                font.pointSize: Tokens.pointBodySmall
                                                text: previewPane.textPreview
                                            }
                                        }

                                        // Generic file / folder fallback summary
                                        ColumnLayout {
                                            anchors.centerIn: parent
                                            width: Math.min(parent.width - Tokens.spaceExtraLarge * 2, 360)
                                            visible: !previewPane.isMedia && previewPane.textPreview.length === 0
                                            spacing: Tokens.spaceMedium

                                            StyledRect {
                                                Layout.alignment: Qt.AlignHCenter
                                                implicitWidth: 76
                                                implicitHeight: 76
                                                radius: Tokens.radiusFull
                                                color: root.iconBadgeBg(previewPane.cat, false)

                                                VeyraIcon {
                                                    anchors.centerIn: parent
                                                    text: String(previewPane.info.iconName || "file_present")
                                                    fill: Boolean(previewPane.info.isDir) ? 1.0 : 0.0
                                                    color: root.iconBadgeFg(previewPane.cat, false)
                                                    font.pointSize: Tokens.pointIconLarge
                                                    opticalSize: 36
                                                }
                                            }

                                            VeyraText {
                                                Layout.fillWidth: true
                                                horizontalAlignment: Text.AlignHCenter
                                                text: String(previewPane.info.name || "")
                                                font.pointSize: Tokens.pointBodyMedium
                                                font.weight: Font.DemiBold
                                                wrapMode: Text.WrapAnywhere
                                            }

                                            VeyraText {
                                                Layout.fillWidth: true
                                                horizontalAlignment: Text.AlignHCenter
                                                color: Theme.inkMuted
                                                font.pointSize: Tokens.pointLabelSmall
                                                wrapMode: Text.WrapAnywhere
                                                text: (previewPane.info.permissions || "-") + " · " + (previewPane.info.modifiedText || "-")
                                            }
                                        }
                                    }
                                }
                            }
                        }

                        // Empty state
                        ColumnLayout {
                            anchors.centerIn: parent
                            visible: Files.model.visibleCount === 0
                            spacing: Tokens.spaceMedium

                            StyledRect {
                                Layout.alignment: Qt.AlignHCenter
                                implicitWidth: 72
                                implicitHeight: 72
                                radius: Tokens.radiusFull
                                color: Theme.surfaceHigh

                                VeyraIcon {
                                    anchors.centerIn: parent
                                    text: "folder_open"
                                    color: Theme.primary
                                    font.pointSize: Tokens.pointIconLarge
                                    opticalSize: 32
                                }
                            }

                            VeyraText {
                                Layout.alignment: Qt.AlignHCenter
                                text: root.t("This folder is empty", "此文件夹为空")
                                color: Theme.inkMuted
                                font.pointSize: Tokens.pointBodyMedium
                            }
                        }

                        // Rubber-band M3 marquee selection rectangle
                        Rectangle {
                            id: marqueeRect

                            readonly property var activeView: root.activeFilesView()
                            readonly property real leftView: Math.min(root.marqueeAnchorContentX, root.marqueeCurContentX) - activeView.contentX
                            readonly property real rightView: Math.max(root.marqueeAnchorContentX, root.marqueeCurContentX) - activeView.contentX
                            readonly property real topView: Math.min(root.marqueeAnchorContentY, root.marqueeCurContentY) - activeView.contentY
                            readonly property real bottomView: Math.max(root.marqueeAnchorContentY, root.marqueeCurContentY) - activeView.contentY

                            z: 20
                            visible: root.marqueeActive
                            x: Math.max(0, leftView)
                            y: Math.max(0, topView)
                            width: Math.max(1, Math.min(canvasArea.width, rightView) - x)
                            height: Math.max(1, Math.min(canvasArea.height, bottomView) - y)
                            radius: Tokens.radiusSmall
                            color: Theme.withAlpha(Theme.primary, Theme.darkMode ? 0.22 : 0.16)
                            border.width: 1.5
                            border.color: Theme.primary
                        }
                    }

                    // Collapsible M3 Inspector Card
                    StyledRect {
                        visible: root.inspectorOpen
                        Layout.preferredWidth: 296
                        Layout.fillHeight: true
                        radius: Tokens.radiusLargeIncreased
                        color: Theme.surfaceLow

                        ColumnLayout {
                            id: inspectorCol

                            anchors.fill: parent
                            anchors.margins: Tokens.spaceLarge
                            spacing: Tokens.spaceSmall

                            readonly property var info: Files.selectedInfo

                            VeyraText {
                                text: root.t("Properties", "属性详情")
                                font.pointSize: Tokens.pointTitleMedium
                                font.weight: Font.Bold
                            }

                            VeyraText {
                                Layout.fillWidth: true
                                text: inspectorCol.info.name || root.t("Current folder", "当前目录")
                                color: Theme.primary
                                font.pointSize: Tokens.pointBodyMedium
                                font.weight: Font.DemiBold
                                wrapMode: Text.WrapAnywhere
                            }

                            ConnectedCard {
                                Layout.fillWidth: true
                                implicitHeight: mimeCol.implicitHeight + Tokens.spaceMedium * 2
                                first: true
                                interactive: false
                                normalColor: Theme.surfaceContainer

                                ColumnLayout {
                                    id: mimeCol

                                    anchors.fill: parent
                                    anchors.margins: Tokens.spaceMedium
                                    spacing: 2

                                    VeyraText {
                                        text: root.t("Type", "类型")
                                        color: Theme.inkMuted
                                        font.pointSize: Tokens.pointLabelSmall
                                    }
                                    VeyraText {
                                        Layout.fillWidth: true
                                        text: inspectorCol.info.mimeType || "-"
                                        font.pointSize: Tokens.pointBodySmall
                                        wrapMode: Text.WrapAnywhere
                                    }
                                }
                            }

                            ConnectedCard {
                                Layout.fillWidth: true
                                implicitHeight: sizeCol.implicitHeight + Tokens.spaceMedium * 2
                                interactive: false
                                normalColor: Theme.surfaceContainer

                                ColumnLayout {
                                    id: sizeCol

                                    anchors.fill: parent
                                    anchors.margins: Tokens.spaceMedium
                                    spacing: 2

                                    VeyraText {
                                        text: inspectorCol.info.isDir ? root.t("Items", "包含项") : root.t("Size", "大小")
                                        color: Theme.inkMuted
                                        font.pointSize: Tokens.pointLabelSmall
                                    }
                                    VeyraText {
                                        Layout.fillWidth: true
                                        text: inspectorCol.info.isDir
                                            ? String(inspectorCol.info.childCount ?? 0)
                                            : (String(inspectorCol.info.size ?? 0) + " B")
                                        font.pointSize: Tokens.pointBodySmall
                                    }
                                }
                            }

                            ConnectedCard {
                                Layout.fillWidth: true
                                implicitHeight: modCol.implicitHeight + Tokens.spaceMedium * 2
                                last: !Boolean(inspectorCol.info.originalPath)
                                interactive: false
                                normalColor: Theme.surfaceContainer

                                ColumnLayout {
                                    id: modCol

                                    anchors.fill: parent
                                    anchors.margins: Tokens.spaceMedium
                                    spacing: 2

                                    VeyraText {
                                        text: root.t("Permissions & Modified", "权限与修改时间")
                                        color: Theme.inkMuted
                                        font.pointSize: Tokens.pointLabelSmall
                                    }
                                    VeyraText {
                                        Layout.fillWidth: true
                                        text: (inspectorCol.info.permissions || "-") + " · " + (inspectorCol.info.modifiedText || "-")
                                        font.pointSize: Tokens.pointBodySmall
                                        wrapMode: Text.WrapAnywhere
                                    }
                                }
                            }

                            ConnectedCard {
                                visible: Boolean(inspectorCol.info.originalPath)
                                Layout.fillWidth: true
                                implicitHeight: trashOrigCol.implicitHeight + Tokens.spaceMedium * 2
                                interactive: false
                                normalColor: Theme.surfaceContainer

                                ColumnLayout {
                                    id: trashOrigCol

                                    anchors.fill: parent
                                    anchors.margins: Tokens.spaceMedium
                                    spacing: 2

                                    VeyraText {
                                        text: root.t("Original Location", "原位置")
                                        color: Theme.inkMuted
                                        font.pointSize: Tokens.pointLabelSmall
                                    }
                                    VeyraText {
                                        Layout.fillWidth: true
                                        text: String(inspectorCol.info.originalPath || "")
                                        font.family: Tokens.fontMono
                                        font.pointSize: Tokens.pointLabelSmall
                                        wrapMode: Text.WrapAnywhere
                                    }
                                }
                            }

                            ConnectedCard {
                                visible: Boolean(inspectorCol.info.deletionDate)
                                Layout.fillWidth: true
                                implicitHeight: trashDateCol.implicitHeight + Tokens.spaceMedium * 2
                                last: true
                                interactive: false
                                normalColor: Theme.surfaceContainer

                                ColumnLayout {
                                    id: trashDateCol

                                    anchors.fill: parent
                                    anchors.margins: Tokens.spaceMedium
                                    spacing: 2

                                    VeyraText {
                                        text: root.t("Deleted On", "删除时间")
                                        color: Theme.inkMuted
                                        font.pointSize: Tokens.pointLabelSmall
                                    }
                                    VeyraText {
                                        Layout.fillWidth: true
                                        text: String(inspectorCol.info.deletionDate || "")
                                        font.pointSize: Tokens.pointBodySmall
                                        wrapMode: Text.WrapAnywhere
                                    }
                                }
                            }

                            Item {
                                Layout.fillHeight: true
                            }

                            VeyraButton {
                                visible: Files.isTrashRoot && Boolean(inspectorCol.info.originalPath)
                                Layout.fillWidth: true
                                icon: "restore_from_trash"
                                text: root.t("Restore Item", "还原此项目")
                                variant: "filled"
                                onClicked: Files.restoreTrashItems([String(inspectorCol.info.path || "")])
                            }

                            VeyraButton {
                                Layout.fillWidth: true
                                icon: "content_copy"
                                text: root.t("Copy Path", "复制路径")
                                variant: "tonal"
                                onClicked: Files.copyPathToClipboard(inspectorCol.info.path || Files.currentPath)
                            }
                        }
                    }
                }

                // Selected full filename + status bar
                StyledRect {
                    id: selectionStatusStrip

                    readonly property bool hasSelection: Files.selectedPath.length > 0 || root.selectedPaths.length > 0
                    readonly property var selInfo: Files.selectedInfo

                    Layout.fillWidth: true
                    implicitHeight: Math.max(36, selStatusRow.implicitHeight + 12)
                    radius: Tokens.radiusLarge
                    color: hasSelection ? Theme.surfaceContainer : "transparent"

                    RowLayout {
                        id: selStatusRow

                        anchors.fill: parent
                        anchors.leftMargin: selectionStatusStrip.hasSelection ? Tokens.spaceMedium : 0
                        anchors.rightMargin: selectionStatusStrip.hasSelection ? Tokens.spaceSmall : 0
                        spacing: Tokens.spaceSmall

                        VeyraIcon {
                            visible: selectionStatusStrip.hasSelection
                            text: String(selectionStatusStrip.selInfo.iconName || "file_present")
                            fill: Boolean(selectionStatusStrip.selInfo.isDir) ? 1.0 : 0.0
                            color: Theme.primary
                            font.pointSize: Tokens.pointIconSmall
                            opticalSize: 18
                        }

                        VeyraText {
                            Layout.fillWidth: true
                            Layout.minimumWidth: 120
                            text: {
                                if (!selectionStatusStrip.hasSelection) {
                                    return Files.lastError.length > 0
                                        ? Files.lastError
                                        : (Files.statusMessage.length > 0 ? Files.statusMessage : Files.currentPath);
                                }
                                const fullName = String(selectionStatusStrip.selInfo.name || "");
                                if (root.selectedPaths.length > 1)
                                    return root.t("%1 items selected · %2", "已选 %1 项 · %2").arg(root.selectedPaths.length).arg(fullName);
                                return fullName;
                            }
                            color: (!selectionStatusStrip.hasSelection && Files.lastError.length > 0) ? Theme.error : Theme.ink
                            font.pointSize: selectionStatusStrip.hasSelection ? Tokens.pointBodySmall : Tokens.pointLabelSmall
                            font.weight: selectionStatusStrip.hasSelection ? Font.Medium : Font.Normal
                            wrapMode: selectionStatusStrip.hasSelection ? Text.WrapAnywhere : Text.NoWrap
                            maximumLineCount: selectionStatusStrip.hasSelection ? 3 : 1
                            elide: selectionStatusStrip.hasSelection ? Text.ElideNone : Text.ElideMiddle
                        }

                        VeyraText {
                            visible: selectionStatusStrip.hasSelection && (Files.lastError.length > 0 || Files.statusMessage.length > 0 || String(selectionStatusStrip.selInfo.sizeText || "").length > 0)
                            Layout.maximumWidth: Math.max(140, Math.round(selectionStatusStrip.width * 0.45))
                            elide: Text.ElideRight
                            color: Files.lastError.length > 0 ? Theme.error : Theme.inkMuted
                            font.pointSize: Tokens.pointLabelSmall
                            text: {
                                if (Files.lastError.length > 0)
                                    return Files.lastError;
                                if (Files.statusMessage.length > 0)
                                    return Files.statusMessage;
                                const meta = [];
                                if (selectionStatusStrip.selInfo.sizeText && !Boolean(selectionStatusStrip.selInfo.isDir))
                                    meta.push(String(selectionStatusStrip.selInfo.sizeText));
                                if (selectionStatusStrip.selInfo.imageDimensions)
                                    meta.push(String(selectionStatusStrip.selInfo.imageDimensions));
                                if (selectionStatusStrip.selInfo.modifiedText)
                                    meta.push(String(selectionStatusStrip.selInfo.modifiedText));
                                return meta.join(" · ");
                            }
                        }

                        VeyraIconButton {
                            id: copyFullNameBtn

                            visible: selectionStatusStrip.hasSelection && String(selectionStatusStrip.selInfo.name || "").length > 0
                            size: 28
                            iconSize: 16
                            icon: "content_copy"
                            variant: "text"
                            onClicked: Files.copyPathToClipboard(String(selectionStatusStrip.selInfo.name || ""))
                            ToolTip.visible: copyFullNameBtn.hovered
                            ToolTip.delay: 450
                            ToolTip.text: root.t("Copy Full Name", "复制完整文件名")
                        }
                    }
                }
            }
        }
    }

    // Modal overlay for New Folder / Rename
    Item {
        id: modalOverlay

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
            height: modalCol.implicitHeight + Tokens.spaceExtraLarge * 2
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
                id: modalCol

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
                    id: modalInput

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

    // Confirmation modal overlay for Empty Trash / Permanent Delete
    Item {
        id: confirmOverlay

        z: 85
        anchors.fill: parent
        visible: root.confirmModalOpen || opacity > 0.005
        opacity: root.confirmModalOpen ? 1.0 : 0.0

        Behavior on opacity {
            VeyraAnim {
                duration: Tokens.animDefaultEffects
                easing.bezierCurve: Tokens.curveExpressiveDefaultEffects
            }
        }

        Rectangle {
            anchors.fill: parent
            color: Theme.withAlpha(Theme.scrim, 0.52)
        }

        MouseArea {
            anchors.fill: parent
            enabled: root.confirmModalOpen
            onClicked: {
                root.confirmMode = "";
                root.confirmPaths = [];
            }
        }

        StyledRect {
            anchors.centerIn: parent
            width: 440
            height: confirmCol.implicitHeight + Tokens.spaceExtraLarge * 2
            radius: Tokens.radiusExtraLarge
            color: Theme.surfaceHigh
            scale: root.confirmModalOpen ? 1.0 : 0.92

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
                id: confirmCol

                z: 1
                anchors.fill: parent
                anchors.margins: Tokens.spaceExtraLarge
                spacing: Tokens.spaceMedium

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Tokens.spaceMedium

                    StyledRect {
                        implicitWidth: 40
                        implicitHeight: 40
                        radius: Tokens.radiusFull
                        color: Theme.errorContainer

                        VeyraIcon {
                            anchors.centerIn: parent
                            text: "delete_forever"
                            fill: 1.0
                            color: Theme.errorContainerInk
                            font.pointSize: Tokens.pointIconMedium
                        }
                    }

                    VeyraText {
                        Layout.fillWidth: true
                        text: root.confirmMode === "empty_trash"
                            ? root.t("Empty Trash?", "清空回收站？")
                            : root.t("Delete Permanently?", "永久删除所选项目？")
                        font.pointSize: Tokens.pointTitleMedium
                        font.weight: Font.Bold
                    }
                }

                VeyraText {
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    color: Theme.inkMuted
                    font.pointSize: Tokens.pointBodySmall
                    text: root.confirmMode === "empty_trash"
                        ? root.t(
                            "All %1 item(s) currently in the Trash will be permanently deleted and cannot be recovered.",
                            "回收站中的全部 %1 个项目将被永久删除，此操作无法撤销。"
                        ).arg(Files.trashItemCount)
                        : root.t(
                            "%1 selected item(s) will be permanently deleted from Trash and cannot be recovered.",
                            "所选 %1 个项目将从回收站永久删除，此操作无法撤销。"
                        ).arg(root.confirmPaths.length)
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Tokens.spaceSmall

                    Item { Layout.fillWidth: true }

                    VeyraButton {
                        text: root.t("Cancel", "取消")
                        variant: "text"
                        onClicked: {
                            root.confirmMode = "";
                            root.confirmPaths = [];
                        }
                    }

                    VeyraButton {
                        icon: "delete_forever"
                        text: root.confirmMode === "empty_trash"
                            ? root.t("Empty Trash", "确认清空")
                            : root.t("Delete Forever", "永久删除")
                        variant: "filled"
                        onClicked: root.executeConfirmModal()
                    }
                }
            }
        }
    }

    // M3 Send to Device Modal (Link to Nadi OS)
    Item {
        id: sendToDeviceModal

        z: 92
        anchors.fill: parent
        visible: root.sendToDeviceOpen || opacity > 0.005
        opacity: root.sendToDeviceOpen ? 1.0 : 0.0

        Behavior on opacity {
            VeyraAnim {
                duration: Tokens.animDefaultEffects
                easing.bezierCurve: Tokens.curveExpressiveDefaultEffects
            }
        }

        Rectangle {
            anchors.fill: parent
            color: Theme.withAlpha(Theme.scrim, 0.52)
        }

        MouseArea {
            anchors.fill: parent
            enabled: root.sendToDeviceOpen
            onClicked: root.sendToDeviceOpen = false
        }

        StyledRect {
            anchors.centerIn: parent
            width: 460
            height: Math.min(540, sendCol.implicitHeight + Tokens.spaceExtraLarge * 2)
            radius: Tokens.radiusExtraLarge
            color: Theme.surfaceHigh
            scale: root.sendToDeviceOpen ? 1.0 : 0.92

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
                id: sendCol

                z: 1
                anchors.fill: parent
                anchors.margins: Tokens.spaceExtraLarge
                spacing: Tokens.spaceMedium

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Tokens.spaceMedium

                    StyledRect {
                        implicitWidth: 40
                        implicitHeight: 40
                        radius: Tokens.radiusFull
                        color: Theme.primaryContainer

                        VeyraIcon {
                            anchors.centerIn: parent
                            text: "send_to_mobile"
                            fill: 1.0
                            color: Theme.primaryContainerInk
                            font.pointSize: Tokens.pointIconMedium
                        }
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 2

                        VeyraText {
                            Layout.fillWidth: true
                            text: root.t("Send to Device", "发送到设备")
                            font.pointSize: Tokens.pointTitleMedium
                            font.weight: Font.Bold
                        }

                        VeyraText {
                            Layout.fillWidth: true
                            text: root.t("%1 item(s) selected", "已选择 %1 个项目").arg(root.sendToDevicePaths.length)
                            color: Theme.inkMuted
                            font.pointSize: Tokens.pointLabelSmall
                        }
                    }
                }

                StyledRect {
                    visible: root.sendToDevicePeers.length === 0
                    Layout.fillWidth: true
                    implicitHeight: emptySendCol.implicitHeight + Tokens.spaceLarge * 2
                    radius: Tokens.radiusLarge
                    color: Theme.surfaceContainer

                    ColumnLayout {
                        id: emptySendCol

                        anchors.fill: parent
                        anchors.margins: Tokens.spaceLarge
                        spacing: Tokens.spaceSmall

                        VeyraText {
                            Layout.fillWidth: true
                            text: root.t("No paired devices found", "未检测到已配对设备")
                            font.pointSize: Tokens.pointBodyMedium
                            font.weight: Font.DemiBold
                        }

                        VeyraText {
                            Layout.fillWidth: true
                            wrapMode: Text.WordWrap
                            color: Theme.inkMuted
                            font.pointSize: Tokens.pointBodySmall
                            text: root.t(
                                "Open Settings → Link to Nadi OS to pair a phone or another Nadi computer.",
                                "请先在「设置 → 连接到 Nadi OS」中配对手机或其他设备。"
                            )
                        }
                    }
                }

                ColumnLayout {
                    visible: root.sendToDevicePeers.length > 0
                    Layout.fillWidth: true
                    spacing: Tokens.spaceSmall

                    Repeater {
                        model: root.sendToDevicePeers

                        StyledRect {
                            id: deviceRowCard

                            required property var modelData
                            readonly property bool isOnline: Boolean(modelData.online)

                            Layout.fillWidth: true
                            implicitHeight: deviceRowInner.implicitHeight + Tokens.spaceMedium * 2
                            radius: Tokens.radiusLarge
                            color: Theme.surfaceContainer

                            RowLayout {
                                id: deviceRowInner

                                anchors.fill: parent
                                anchors.margins: Tokens.spaceMedium
                                spacing: Tokens.spaceMedium

                                StyledRect {
                                    implicitWidth: 34
                                    implicitHeight: 34
                                    radius: Tokens.radiusFull
                                    color: deviceRowCard.isOnline ? Theme.primaryContainer : Theme.surfaceHighest

                                    VeyraIcon {
                                        anchors.centerIn: parent
                                        text: String(deviceRowCard.modelData.platform || "") === "android" ? "smartphone" : "computer"
                                        color: deviceRowCard.isOnline ? Theme.primaryContainerInk : Theme.inkMuted
                                        font.pointSize: Tokens.pointIconSmall
                                    }
                                }

                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 1

                                    VeyraText {
                                        Layout.fillWidth: true
                                        text: String(deviceRowCard.modelData.name || deviceRowCard.modelData.device_id || "")
                                        font.pointSize: Tokens.pointBodyMedium
                                        font.weight: Font.DemiBold
                                        elide: Text.ElideRight
                                    }

                                    VeyraText {
                                        Layout.fillWidth: true
                                        text: deviceRowCard.isOnline
                                            ? (deviceRowCard.modelData.address
                                                ? root.t("Online • %1", "在线 • %1").arg(deviceRowCard.modelData.address)
                                                : root.t("Online", "在线"))
                                            : root.t("Offline", "离线")
                                        color: deviceRowCard.isOnline ? Theme.primary : Theme.inkMuted
                                        font.pointSize: Tokens.pointLabelSmall
                                        elide: Text.ElideRight
                                    }
                                }

                                VeyraButton {
                                    text: root.t("Send", "发送")
                                    icon: "send"
                                    variant: "filled"
                                    enabled: deviceRowCard.isOnline
                                    onClicked: {
                                        Files.sendFilesToLinkPeer(String(deviceRowCard.modelData.device_id || ""), root.sendToDevicePaths);
                                        root.sendToDeviceOpen = false;
                                    }
                                }
                            }
                        }
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Tokens.spaceSmall

                    VeyraButton {
                        text: root.t("Refresh", "刷新")
                        icon: "refresh"
                        variant: "text"
                        onClicked: root.sendToDevicePeers = Files.onlineLinkPeers()
                    }

                    Item { Layout.fillWidth: true }

                    VeyraButton {
                        text: root.t("Close", "关闭")
                        variant: "text"
                        onClicked: root.sendToDeviceOpen = false
                    }
                }
            }
        }
    }

    // Floating M3 Drag-and-Drop Ghost Feedback Pill
    StyledRect {
        id: dragGhost

        z: 95
        visible: root.dragActive
        x: Math.min(root.width - width - 12, Math.max(12, root.dragSceneX + 14))
        y: Math.min(root.height - height - 12, Math.max(12, root.dragSceneY + 14))
        width: ghostRow.implicitWidth + Tokens.spaceMedium * 2
        height: 44
        radius: Tokens.radiusFull
        color: Theme.surfaceHighest
        border.width: root.dragTargetType.length > 0 ? 2 : 1
        border.color: root.dragTargetType.length > 0 ? Theme.primary : Theme.outlineVariant
        opacity: 0.96

        RowLayout {
            id: ghostRow

            anchors.fill: parent
            anchors.leftMargin: Tokens.spaceMedium
            anchors.rightMargin: Tokens.spaceMedium
            spacing: Tokens.spaceSmall

            StyledRect {
                implicitWidth: 28
                implicitHeight: 28
                radius: Tokens.radiusFull
                color: root.iconBadgeBg(root.dragCategory, false)

                VeyraIcon {
                    anchors.centerIn: parent
                    text: root.dragIcon
                    fill: root.dragCategory === "folder" ? 1.0 : 0.0
                    color: root.iconBadgeFg(root.dragCategory, false)
                    font.pointSize: Tokens.pointIconSmall
                    opticalSize: 20
                }
            }

            VeyraText {
                text: root.dragLabel
                font.pointSize: Tokens.pointBodySmall
                font.weight: Font.Medium
                Layout.maximumWidth: 200
                elide: Text.ElideRight
            }

            StyledRect {
                visible: root.dragTargetType.length > 0
                implicitWidth: actionLbl.implicitWidth + Tokens.spaceSmall * 2
                implicitHeight: 24
                radius: Tokens.radiusFull
                color: Theme.primaryContainer

                VeyraText {
                    id: actionLbl

                    anchors.centerIn: parent
                    color: Theme.primaryContainerInk
                    font.pointSize: Tokens.pointLabelSmall
                    font.weight: Font.DemiBold
                    text: {
                        if (root.dragTargetType === "trash")
                            return root.t("Move to Trash", "移入回收站");
                        if (root.dragTargetType === "pin_add")
                            return root.t("Pin to Favorites", "固定到常用目录");
                        if (root.dragTargetType === "pin_reorder")
                            return root.t("Reorder", "调整顺序");
                        if (root.dragCopyMode)
                            return root.t("Copy to %1", "复制到 %1").arg(root.dragTargetLabel);
                        return root.t("Move to %1", "移动到 %1").arg(root.dragTargetLabel);
                    }
                }
            }
        }
    }
}
