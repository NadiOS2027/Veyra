pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Veyra.UI

ApplicationWindow {
    id: root

    readonly property bool compactExtractHere: Archive.startupMode === "extract-here"
        && !Archive.passwordRequired
        && Archive.lastError.length === 0

    width: compactExtractHere ? 480 : 1080
    height: compactExtractHere ? 220 : 700
    minimumWidth: compactExtractHere ? 420 : 740
    minimumHeight: compactExtractHere ? 180 : 500
    visible: true
    color: Theme.surfaceLow
    title: {
        if (Archive.startupMode === "compress")
            return t("Compress Archive", "压缩归档") + " — " + AppBridge.appTitle("Archive", "归档管理器");
        if (Archive.currentArchiveName.length > 0)
            return Archive.currentArchiveName + " — " + AppBridge.appTitle("Archive", "归档管理器");
        return AppBridge.appTitle("Archive", "归档管理器");
    }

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

    property bool sidebarOpen: true
    property var selectedEntries: []
    property int currentRow: -1
    property int selectionAnchor: -1

    // Extract sheet state
    property bool extractModalOpen: false
    property string extractDestDir: ""
    property bool extractSmartSubfolder: true
    property string extractOverwriteMode: "overwrite"
    property bool extractOpenAfter: true
    property bool extractSelectedOnly: false
    property string extractPasswordText: ""
    property bool showExtractPassword: false

    // Compress form state
    property string compressArchiveName: "archive"
    property string compressOutputDir: ""
    property string compressFormat: "zip"
    property int compressLevelIndex: 2
    property string compressPasswordText: ""
    property bool compressEncryptHeaders: false
    property bool showCompressPassword: false
    property bool compressDoneState: false
    property string createdArchiveResult: ""

    // Password prompt modal state
    property bool passwordModalOpen: false
    property string promptPasswordText: ""
    property bool showPromptPassword: false

    // Rename/preview/extract flags
    property bool pendingExtractToOnLoad: Archive.startupMode === "extract-to"

    function t(en: string, zh: string): string {
        return AppBridge.trBi(en, zh);
    }

    function isEntrySelected(path: string): bool {
        return path.length > 0 && root.selectedEntries.indexOf(path) >= 0;
    }

    function activeSelectedPaths(fallbackPath: string): var {
        if (root.selectedEntries.length > 0)
            return root.selectedEntries;
        return fallbackPath && fallbackPath.length > 0 ? [fallbackPath] : [];
    }

    function clearSelection(): void {
        root.selectedEntries = [];
        root.currentRow = -1;
        root.selectionAnchor = -1;
    }

    function selectEntryRow(row: int, modifiers: int): void {
        const count = Archive.model.visibleCount;
        if (row < 0 || row >= count) {
            clearSelection();
            return;
        }
        const mods = modifiers === undefined ? 0 : modifiers;
        const entry = Archive.model.entryAt(row);
        const path = String(entry.path || "");
        if ((mods & Qt.ShiftModifier) && root.selectionAnchor >= 0 && root.selectionAnchor < count) {
            const lo = Math.min(root.selectionAnchor, row);
            const hi = Math.max(root.selectionAnchor, row);
            const next = [];
            for (let i = lo; i <= hi; ++i) {
                const ep = String(Archive.model.entryAt(i).path || "");
                if (ep.length > 0)
                    next.push(ep);
            }
            root.selectedEntries = next;
        } else if (mods & Qt.ControlModifier) {
            const copy = root.selectedEntries.slice();
            const pos = copy.indexOf(path);
            if (pos >= 0)
                copy.splice(pos, 1);
            else if (path.length > 0)
                copy.push(path);
            root.selectedEntries = copy;
            root.selectionAnchor = row;
        } else {
            root.selectedEntries = path.length > 0 ? [path] : [];
            root.selectionAnchor = row;
        }
        root.currentRow = row;
    }

    function iconBgForCategory(cat: string, selected: bool): color {
        if (selected)
            return Theme.primary;
        switch (cat) {
        case "folder":
            return Theme.primaryContainer;
        case "archive":
            return Theme.tertiaryContainer;
        case "code":
            return Theme.secondaryContainer;
        case "image":
            return Theme.infoContainer;
        default:
            return Theme.surfaceHigh;
        }
    }

    function iconFgForCategory(cat: string, selected: bool): color {
        if (selected)
            return Theme.primaryInk;
        switch (cat) {
        case "folder":
            return Theme.primaryContainerInk;
        case "archive":
            return Theme.tertiaryContainerInk;
        case "code":
            return Theme.secondaryContainerInk;
        case "image":
            return Theme.info;
        default:
            return Theme.ink;
        }
    }

    function syncCompressDefaultsFromController(): void {
        root.compressArchiveName = Archive.suggestedArchiveNameForSources();
        compressNameInput.setText(root.compressArchiveName);
        root.compressOutputDir = Archive.suggestedOutputDirForSources();
        compressDirInput.setText(root.compressOutputDir);
        root.compressDoneState = false;
        root.createdArchiveResult = "";
    }

    function openExtractSheet(selectedOnly: bool): void {
        if (Archive.currentArchivePath.length === 0)
            return;
        root.extractSelectedOnly = selectedOnly && root.selectedEntries.length > 0;
        root.extractDestDir = Archive.currentArchiveDir;
        extractDestInput.setText(root.extractDestDir);
        root.extractSmartSubfolder = !root.extractSelectedOnly;
        root.extractOverwriteMode = "overwrite";
        root.extractOpenAfter = true;
        root.extractPasswordText = "";
        root.extractModalOpen = true;
    }

    function openNewCompressView(): void {
        root.compressDoneState = false;
        root.createdArchiveResult = "";
        root.compressPasswordText = "";
        if (Archive.compressSources.length === 0 && Archive.currentArchiveDir.length > 0)
            root.compressOutputDir = Archive.currentArchiveDir;
        else
            root.compressOutputDir = Archive.suggestedOutputDirForSources();
        compressDirInput.setText(root.compressOutputDir);
        compressNameInput.setText(Archive.suggestedArchiveNameForSources());
        Archive.switchToCompressMode();
    }

    function requestOpenArchiveDialog(): void {
        AppBridge.openFileChooser("archive_open", {
            mode: "OpenFile",
            title: root.t("Open Archive", "打开归档文件"),
            filters: [
                {
                    label: root.t("Archives (*.zip, *.7z, *.rar, *.tar.*…)", "压缩包 (*.zip, *.7z, *.rar, *.tar.*…)"),
                    patterns: [
                        "*.zip", "*.7z", "*.rar", "*.tar", "*.tgz", "*.tbz2", "*.tbz",
                        "*.txz", "*.tzst", "*.gz", "*.bz2", "*.xz", "*.zst", "*.cab", "*.iso",
                        "*.deb", "*.rpm", "*.cpio", "*.wim", "*.cbz", "*.cbr"
                    ]
                },
                {
                    label: root.t("All Files (*)", "所有文件 (*)"),
                    patterns: ["*"]
                }
            ]
        });
    }

    function requestAddFilesDialog(): void {
        AppBridge.openFileChooser("archive_add_files", {
            mode: "OpenFile",
            multiple: true,
            title: root.t("Add Files to Archive", "添加文件到归档")
        });
    }

    function requestCompressAddFilesDialog(): void {
        AppBridge.openFileChooser("compress_add_files", {
            mode: "OpenFile",
            multiple: true,
            title: root.t("Choose Files to Compress", "选择要压缩的文件")
        });
    }

    function requestCompressAddFolderDialog(): void {
        AppBridge.openFileChooser("compress_add_folder", {
            mode: "OpenFile",
            directory: true,
            title: root.t("Choose Folder to Compress", "选择要压缩的文件夹")
        });
    }

    function requestCompressOutputDirDialog(): void {
        AppBridge.openFileChooser("compress_output_dir", {
            mode: "OpenFile",
            directory: true,
            title: root.t("Choose Output Folder", "选择输出目录"),
            current_folder: root.compressOutputDir
        });
    }

    function requestExtractDestDialog(): void {
        AppBridge.openFileChooser("extract_dest_dir", {
            mode: "OpenFile",
            directory: true,
            title: root.t("Choose Destination Folder", "选择解压目标目录"),
            current_folder: root.extractDestDir
        });
    }

    Component.onCompleted: {
        if (Archive.startupMode === "compress")
            syncCompressDefaultsFromController();
    }

    Connections {
        target: Archive.model

        function onNavigationChanged(): void {
            root.clearSelection();
        }
        function onModelChanged(): void {
            root.clearSelection();
        }
    }

    Connections {
        target: Archive

        function onCompressSourcesChanged(): void {
            if (Archive.startupMode === "compress")
                root.syncCompressDefaultsFromController();
        }

        function onPasswordRequested(reason: string): void {
            root.promptPasswordText = "";
            root.passwordModalOpen = true;
            Qt.callLater(() => promptPasswordInput.forceActiveFocus());
        }

        function onOperationSucceeded(kind: string, outputPath: string): void {
            if (kind === "list" && root.pendingExtractToOnLoad) {
                root.pendingExtractToOnLoad = false;
                root.openExtractSheet(false);
            } else if (kind === "create") {
                root.compressDoneState = true;
                root.createdArchiveResult = outputPath;
            } else if (kind === "extract") {
                root.extractModalOpen = false;
            }
        }
    }

    Connections {
        target: AppBridge

        function onFileChooserFinished(requestId: string, accepted: bool, paths: list<string>): void {
            if (!accepted || paths.length === 0)
                return;
            if (requestId === "archive_open") {
                Archive.switchToBrowseMode();
                Archive.openArchive(paths[0]);
            } else if (requestId === "archive_add_files") {
                Archive.addFilesToOpenArchive(paths);
            } else if (requestId === "compress_add_files" || requestId === "compress_add_folder") {
                Archive.addCompressSources(paths);
            } else if (requestId === "compress_output_dir") {
                root.compressOutputDir = paths[0];
                compressDirInput.setText(paths[0]);
            } else if (requestId === "extract_dest_dir") {
                root.extractDestDir = paths[0];
                extractDestInput.setText(paths[0]);
            }
        }
    }

    Shortcut {
        sequence: "Escape"
        enabled: root.extractModalOpen || root.passwordModalOpen
        onActivated: {
            if (root.passwordModalOpen) {
                root.passwordModalOpen = false;
                Archive.dismissPasswordPrompt();
            } else if (root.extractModalOpen) {
                root.extractModalOpen = false;
            }
        }
    }

    Shortcut {
        sequence: "Backspace"
        enabled: !root.compactExtractHere && Archive.startupMode !== "compress" && !root.extractModalOpen && !root.passwordModalOpen && !searchInput.activeFocus
        onActivated: Archive.model.goUp()
    }

    Shortcut {
        sequence: "Ctrl+O"
        enabled: !root.compactExtractHere
        onActivated: root.requestOpenArchiveDialog()
    }

    // ---------------------------------------------------------------------
    // 1. Compact Floating Progress Window (--extract-here)
    // ---------------------------------------------------------------------
    Item {
        anchors.fill: parent
        visible: root.compactExtractHere

        ColumnLayout {
            anchors.fill: parent
            anchors.margins: Tokens.spaceLargeIncreased
            spacing: Tokens.spaceMedium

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
                        text: "unarchive"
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
                        text: Archive.operationTitle.length > 0
                            ? Archive.operationTitle
                            : root.t("Extracting Archive…", "正在解压归档…")
                        font.pointSize: Tokens.pointTitleMedium
                        font.weight: Font.DemiBold
                        elide: Text.ElideRight
                    }

                    VeyraText {
                        Layout.fillWidth: true
                        text: Archive.operationDetail.length > 0
                            ? Archive.operationDetail
                            : Archive.statusMessage
                        color: Theme.inkMuted
                        font.pointSize: Tokens.pointLabelSmall
                        elide: Text.ElideMiddle
                    }
                }

                VeyraText {
                    visible: Archive.progress >= 0
                    text: Archive.progress + "%"
                    font.family: Tokens.fontMono
                    font.pointSize: Tokens.pointLabelLarge
                    font.weight: Font.Bold
                    color: Theme.primary
                }
            }

            // Progress bar track
            StyledRect {
                Layout.fillWidth: true
                implicitHeight: 8
                radius: Tokens.radiusFull
                color: Theme.surfaceHighest
                clip: true

                StyledRect {
                    visible: Archive.progress >= 0
                    width: parent.width * Math.max(0, Math.min(100, Archive.progress)) / 100.0
                    height: parent.height
                    radius: Tokens.radiusFull
                    color: Theme.primary

                    Behavior on width {
                        VeyraAnim { duration: Tokens.animFastEffects }
                    }
                }

                StyledRect {
                    id: compactIndeterminateBar

                    visible: Archive.busy && Archive.progress < 0
                    width: parent.width * 0.34
                    height: parent.height
                    radius: Tokens.radiusFull
                    color: Theme.primary

                    SequentialAnimation on x {
                        running: compactIndeterminateBar.visible
                        loops: Animation.Infinite
                        NumberAnimation { from: -compactIndeterminateBar.width; to: parent ? parent.width : 400; duration: 1100; easing.type: Easing.InOutQuad }
                    }
                }
            }

            RowLayout {
                Layout.fillWidth: true

                VeyraText {
                    Layout.fillWidth: true
                    text: Archive.busy
                        ? root.t("Working…", "正在处理…")
                        : root.t("Done", "已完成")
                    color: Theme.inkMuted
                    font.pointSize: Tokens.pointLabelSmall
                }

                VeyraButton {
                    visible: Archive.busy
                    icon: "close"
                    text: root.t("Cancel", "取消")
                    variant: "tonal"
                    onClicked: Archive.cancelOperation()
                }
            }
        }
    }

    // ---------------------------------------------------------------------
    // 2. Main Desktop Application (Browse + Compress)
    // ---------------------------------------------------------------------
    RowLayout {
        anchors.fill: parent
        spacing: 0
        visible: !root.compactExtractHere

        // Left Sidebar (Browse Mode)
        Item {
            visible: root.sidebarOpen && Archive.startupMode !== "compress"
            Layout.preferredWidth: 272
            Layout.fillHeight: true

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: Tokens.spaceLarge
                spacing: Tokens.spaceMedium

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Tokens.spaceMedium

                    StyledRect {
                        implicitWidth: 40
                        implicitHeight: 40
                        radius: Tokens.radiusFull
                        color: Theme.primary

                        VeyraIcon {
                            anchors.centerIn: parent
                            text: "folder_zip"
                            fill: 1.0
                            color: Theme.primaryInk
                            font.pointSize: Tokens.pointIconMedium
                            opticalSize: 22
                        }
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 0

                        VeyraText {
                            Layout.fillWidth: true
                            text: AppBridge.appTitle("Archive", "归档管理器")
                            font.pointSize: Tokens.pointTitleMedium
                            font.weight: Font.Bold
                            elide: Text.ElideRight
                        }

                        VeyraText {
                            Layout.fillWidth: true
                            text: Archive.currentArchivePath.length > 0
                                ? `${Archive.archiveFormatLabel} · ${Archive.model.totalFileCount} ${root.t("files", "个文件")}`
                                : root.t("No archive open", "未打开归档")
                            color: Theme.inkMuted
                            font.pointSize: Tokens.pointLabelSmall
                            elide: Text.ElideRight
                        }
                    }
                }

                VeyraButton {
                    Layout.fillWidth: true
                    icon: Archive.currentArchivePath.length > 0 ? "unarchive" : "folder_open"
                    text: Archive.currentArchivePath.length > 0
                        ? root.t("Extract All…", "全部解压…")
                        : root.t("Open Archive…", "打开归档…")
                    variant: "filled"
                    onClicked: {
                        if (Archive.currentArchivePath.length > 0)
                            root.openExtractSheet(false);
                        else
                            root.requestOpenArchiveDialog();
                    }
                }

                VeyraButton {
                    Layout.fillWidth: true
                    icon: "create_new_folder"
                    text: root.t("New Archive…", "新建压缩包…")
                    variant: "tonal"
                    onClicked: root.openNewCompressView()
                }

                Flickable {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    contentHeight: navCol.implicitHeight
                    clip: true

                    ColumnLayout {
                        id: navCol

                        width: parent.width
                        spacing: Tokens.spaceExtraSmall

                        readonly property var actionList: [
                            { id: "open", icon: "folder_open", en: "Open Archive", zh: "打开归档", subEn: "Browse another archive", subZh: "选择其它压缩文件", needArchive: false, needWritable: false, needSelection: false },
                            { id: "extract_here", icon: "download_done", en: "Smart Extract Here", zh: "智能解压到所在目录", subEn: "Auto-folder in parent", subZh: "自动避免重复嵌套目录", needArchive: true, needWritable: false, needSelection: false },
                            { id: "extract_sel", icon: "checklist", en: "Extract Selected", zh: "解压所选项目", subEn: "Only highlighted items", subZh: "仅解压当前选中内容", needArchive: true, needWritable: false, needSelection: true },
                            { id: "add_files", icon: "note_add", en: "Add Files", zh: "向包内添加文件", subEn: "ZIP / 7Z archives", subZh: "支持 ZIP / 7Z 格式", needArchive: true, needWritable: true, needSelection: false },
                            { id: "delete_sel", icon: "delete", en: "Delete Selected", zh: "从包中删除", subEn: "Remove from archive", subZh: "仅支持 ZIP / 7Z 格式", needArchive: true, needWritable: true, needSelection: true },
                            { id: "test", icon: "verified", en: "Test Integrity", zh: "校验完整性", subEn: "Verify archive checksums", subZh: "检查归档是否损坏", needArchive: true, needWritable: false, needSelection: false },
                            { id: "reveal", icon: "folder", en: "Reveal in Files", zh: "在文件管理器中定位", subEn: "Show enclosing folder", subZh: "打开所在目录", needArchive: true, needWritable: false, needSelection: false }
                        ]

                        Repeater {
                            model: navCol.actionList

                            delegate: ConnectedCard {
                                id: actCard

                                required property var modelData
                                required property int index

                                readonly property bool itemReady: !Archive.busy
                                    && (!modelData.needArchive || Archive.currentArchivePath.length > 0)
                                    && (!modelData.needWritable || Archive.isWritable)
                                    && (!modelData.needSelection || root.selectedEntries.length > 0)

                                Layout.fillWidth: true
                                Layout.preferredHeight: 54
                                first: index === 0
                                last: index === navCol.actionList.length - 1
                                enabled: itemReady
                                opacity: itemReady ? 1.0 : 0.44
                                normalColor: Theme.surfaceHigh
                                onClicked: {
                                    switch (modelData.id) {
                                    case "open":
                                        root.requestOpenArchiveDialog();
                                        break;
                                    case "extract_here":
                                        Archive.extractArchive(
                                            Archive.currentArchivePath,
                                            Archive.currentArchiveDir,
                                            true,
                                            "overwrite",
                                            true);
                                        break;
                                    case "extract_sel":
                                        root.openExtractSheet(true);
                                        break;
                                    case "add_files":
                                        root.requestAddFilesDialog();
                                        break;
                                    case "delete_sel":
                                        Archive.deleteEntriesFromOpenArchive(root.selectedEntries);
                                        break;
                                    case "test":
                                        Archive.testArchiveIntegrity();
                                        break;
                                    case "reveal":
                                        Archive.revealPathInFiles(Archive.currentArchivePath);
                                        break;
                                    }
                                }

                                RowLayout {
                                    anchors.fill: parent
                                    anchors.leftMargin: Tokens.spaceMedium
                                    anchors.rightMargin: Tokens.spaceMedium
                                    spacing: Tokens.spaceMedium

                                    StyledRect {
                                        implicitWidth: 34
                                        implicitHeight: 34
                                        radius: Tokens.radiusFull
                                        color: Theme.secondaryContainer

                                        VeyraIcon {
                                            anchors.centerIn: parent
                                            text: actCard.modelData.icon
                                            color: Theme.secondaryContainerInk
                                            font.pointSize: Tokens.pointIconSmall
                                            opticalSize: 20
                                        }
                                    }

                                    ColumnLayout {
                                        Layout.fillWidth: true
                                        spacing: 0

                                        VeyraText {
                                            Layout.fillWidth: true
                                            text: root.t(actCard.modelData.en, actCard.modelData.zh)
                                            font.pointSize: Tokens.pointBodySmall
                                            font.weight: Font.DemiBold
                                            elide: Text.ElideRight
                                        }

                                        VeyraText {
                                            Layout.fillWidth: true
                                            text: root.t(actCard.modelData.subEn, actCard.modelData.subZh)
                                            color: Theme.inkMuted
                                            font.pointSize: Tokens.pointLabelSmall
                                            elide: Text.ElideRight
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                // Bottom Archive Summary Card
                StyledRect {
                    visible: Archive.currentArchivePath.length > 0
                    Layout.fillWidth: true
                    implicitHeight: metaCol.implicitHeight + Tokens.spaceMedium * 2
                    radius: Tokens.radiusLarge
                    color: Theme.surfaceContainer
                    border.width: 1
                    border.color: Theme.outlineVariant

                    ColumnLayout {
                        id: metaCol

                        anchors.fill: parent
                        anchors.margins: Tokens.spaceMedium
                        spacing: Tokens.spaceExtraSmall

                        RowLayout {
                            Layout.fillWidth: true

                            VeyraBadge {
                                text: Archive.archiveFormatLabel
                                tone: "info"
                            }

                            VeyraBadge {
                                visible: Archive.isEncrypted
                                text: root.t("Encrypted", "已加密")
                                tone: "warning"
                            }

                            Item { Layout.fillWidth: true }

                            VeyraText {
                                text: Archive.compressionRatioText
                                font.family: Tokens.fontMono
                                font.pointSize: Tokens.pointLabelSmall
                                color: Theme.inkMuted
                            }
                        }

                        VeyraText {
                            Layout.fillWidth: true
                            text: root.t("Uncompressed: %1", "原始大小：%1").arg(Archive.totalUncompressedText)
                            font.pointSize: Tokens.pointLabelSmall
                            color: Theme.ink
                        }

                        VeyraText {
                            Layout.fillWidth: true
                            text: root.t("Packed: %1", "压缩后：%1").arg(Archive.totalPackedText)
                            font.pointSize: Tokens.pointLabelSmall
                            color: Theme.inkMuted
                        }
                    }
                }
            }
        }

        // Right Main Stage (Either Browse Surface OR Compress View)
        Item {
            Layout.fillWidth: true
            Layout.fillHeight: true

            // -------------------------------------------------------------
            // 2A. Compress Setup & Creation Surface
            // -------------------------------------------------------------
            StyledRect {
                visible: Archive.startupMode === "compress"
                anchors.fill: parent
                anchors.margins: Tokens.spaceMedium
                radius: Tokens.radiusExtraLarge
                color: Theme.surfaceContainer
                border.width: 1
                border.color: Theme.outlineVariant

                Flickable {
                    anchors.fill: parent
                    anchors.margins: Tokens.spaceExtraLarge
                    contentHeight: compressCol.implicitHeight
                    clip: true

                    ColumnLayout {
                        id: compressCol

                        width: Math.min(parent.width, 760)
                        anchors.horizontalCenter: parent.horizontalCenter
                        spacing: Tokens.spaceLarge

                        // Header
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
                                    text: "archive"
                                    fill: 1.0
                                    color: Theme.primaryInk
                                    font.pointSize: Tokens.pointIconMedium
                                    opticalSize: 22
                                }
                            }

                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 2

                                VeyraText {
                                    text: root.t("Create Archive", "创建压缩归档")
                                    font.pointSize: Tokens.pointTitleLarge
                                    font.weight: Font.Bold
                                }

                                VeyraText {
                                    text: root.t(
                                        "Package files and folders using free open-source backends",
                                        "使用自由开源归档引擎打包所选文件与文件夹"
                                    )
                                    color: Theme.inkMuted
                                    font.pointSize: Tokens.pointBodySmall
                                }
                            }

                            VeyraButton {
                                icon: "arrow_back"
                                text: root.t("Browse Mode", "切换到浏览")
                                variant: "outlined"
                                onClicked: Archive.switchToBrowseMode()
                            }
                        }

                        // Success summary card when compress completed
                        StyledRect {
                            visible: root.compressDoneState
                            Layout.fillWidth: true
                            implicitHeight: doneCol.implicitHeight + Tokens.spaceLarge * 2
                            radius: Tokens.radiusLarge
                            color: Theme.successContainer

                            ColumnLayout {
                                id: doneCol

                                anchors.fill: parent
                                anchors.margins: Tokens.spaceLarge
                                spacing: Tokens.spaceMedium

                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: Tokens.spaceMedium

                                    VeyraIcon {
                                        text: "check_circle"
                                        fill: 1.0
                                        color: Theme.successContainerInk
                                        font.pointSize: Tokens.pointIconLarge
                                    }

                                    ColumnLayout {
                                        Layout.fillWidth: true
                                        spacing: 2

                                        VeyraText {
                                            text: root.t("Archive Created", "压缩完成")
                                            color: Theme.successContainerInk
                                            font.pointSize: Tokens.pointTitleSmall
                                            font.weight: Font.Bold
                                        }

                                        VeyraText {
                                            Layout.fillWidth: true
                                            text: root.createdArchiveResult
                                            color: Theme.successContainerInk
                                            font.family: Tokens.fontMono
                                            font.pointSize: Tokens.pointLabelSmall
                                            elide: Text.ElideMiddle
                                        }
                                    }
                                }

                                RowLayout {
                                    spacing: Tokens.spaceSmall

                                    VeyraButton {
                                        icon: "folder_zip"
                                        text: root.t("Inspect Archive", "打开查看")
                                        variant: "filled"
                                        onClicked: {
                                            const created = root.createdArchiveResult;
                                            Archive.switchToBrowseMode();
                                            Archive.openArchive(created);
                                        }
                                    }

                                    VeyraButton {
                                        icon: "folder"
                                        text: root.t("Reveal in Files", "在文件管理器中显示")
                                        variant: "tonal"
                                        onClicked: Archive.revealPathInFiles(root.createdArchiveResult)
                                    }
                                }
                            }
                        }

                        // Source Files Section
                        SectionCard {
                            title: root.t("Items to Compress (%1)", "待压缩内容（%1 项）").arg(Archive.compressSources.length)
                            subtitle: root.t("Files and folders to include in the archive", "添加到归档中的文件与目录")

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: Tokens.spaceSmall

                                VeyraButton {
                                    icon: "note_add"
                                    text: root.t("Add Files…", "添加文件…")
                                    variant: "tonal"
                                    onClicked: root.requestCompressAddFilesDialog()
                                }

                                VeyraButton {
                                    icon: "create_new_folder"
                                    text: root.t("Add Folder…", "添加文件夹…")
                                    variant: "tonal"
                                    onClicked: root.requestCompressAddFolderDialog()
                                }

                                Item { Layout.fillWidth: true }
                            }

                            StyledRect {
                                visible: Archive.compressSources.length === 0
                                Layout.fillWidth: true
                                implicitHeight: 84
                                radius: Tokens.radiusMedium
                                color: Theme.surfaceHigh

                                VeyraText {
                                    anchors.centerIn: parent
                                    text: root.t("No items added yet. Choose files or folders above.", "尚未添加待压缩项，请点击上方按钮选择。")
                                    color: Theme.inkMuted
                                    font.pointSize: Tokens.pointBodySmall
                                }
                            }

                            ColumnLayout {
                                visible: Archive.compressSources.length > 0
                                Layout.fillWidth: true
                                spacing: Tokens.spaceExtraSmall

                                Repeater {
                                    model: Archive.compressSources

                                    delegate: StyledRect {
                                        id: srcCard

                                        required property string modelData
                                        required property int index
                                        readonly property var info: Archive.sourceItemInfo(modelData)

                                        Layout.fillWidth: true
                                        implicitHeight: 46
                                        radius: Tokens.radiusMedium
                                        color: Theme.surfaceHigh

                                        RowLayout {
                                            anchors.fill: parent
                                            anchors.leftMargin: Tokens.spaceMedium
                                            anchors.rightMargin: Tokens.spaceSmall
                                            spacing: Tokens.spaceMedium

                                            VeyraIcon {
                                                text: String(srcCard.info.iconName || "description")
                                                fill: Boolean(srcCard.info.isDir) ? 1.0 : 0.0
                                                color: Boolean(srcCard.info.isDir) ? Theme.primary : Theme.ink
                                                font.pointSize: Tokens.pointIconMedium
                                            }

                                            ColumnLayout {
                                                Layout.fillWidth: true
                                                spacing: 0

                                                VeyraText {
                                                    Layout.fillWidth: true
                                                    text: String(srcCard.info.name || "")
                                                    font.pointSize: Tokens.pointBodySmall
                                                    font.weight: Font.DemiBold
                                                    elide: Text.ElideRight
                                                }

                                                VeyraText {
                                                    Layout.fillWidth: true
                                                    text: String(srcCard.info.path || "")
                                                    color: Theme.inkMuted
                                                    font.family: Tokens.fontMono
                                                    font.pointSize: Tokens.pointLabelSmall
                                                    elide: Text.ElideMiddle
                                                }
                                            }

                                            VeyraText {
                                                text: String(srcCard.info.sizeText || "--")
                                                color: Theme.inkMuted
                                                font.pointSize: Tokens.pointLabelSmall
                                            }

                                            VeyraIconButton {
                                                size: 32
                                                iconSize: Tokens.pointIconSmall
                                                icon: "close"
                                                variant: "text"
                                                onClicked: Archive.removeCompressSourceAt(srcCard.index)
                                            }
                                        }
                                    }
                                }
                            }
                        }

                        // Output Configuration Section
                        SectionCard {
                            title: root.t("Archive Options", "归档参数")

                            VeyraText {
                                text: root.t("Archive Name", "压缩包名称")
                                font.pointSize: Tokens.pointLabelMedium
                                font.weight: Font.DemiBold
                            }

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: Tokens.spaceSmall

                                VeyraTextField {
                                    id: compressNameInput

                                    Layout.fillWidth: true
                                    text: root.compressArchiveName
                                    placeholderText: root.t("Archive file name", "输入压缩包名称")
                                    onCommitted: value => { root.compressArchiveName = value; }
                                }

                                VeyraBadge {
                                    text: "." + root.compressFormat
                                    tone: "info"
                                }
                            }

                            VeyraText {
                                text: root.t("Save Location", "保存位置")
                                font.pointSize: Tokens.pointLabelMedium
                                font.weight: Font.DemiBold
                            }

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: Tokens.spaceSmall

                                VeyraTextField {
                                    id: compressDirInput

                                    Layout.fillWidth: true
                                    text: root.compressOutputDir
                                    monospace: true
                                    placeholderText: "/home/..."
                                    onCommitted: value => { root.compressOutputDir = value; }
                                }

                                VeyraButton {
                                    icon: "folder_open"
                                    text: root.t("Browse…", "浏览…")
                                    variant: "tonal"
                                    onClicked: root.requestCompressOutputDirDialog()
                                }
                            }

                            VeyraText {
                                text: root.t("Format", "格式")
                                font.pointSize: Tokens.pointLabelMedium
                                font.weight: Font.DemiBold
                            }

                            VeyraSelect {
                                Layout.fillWidth: true
                                currentValue: root.compressFormat
                                model: [
                                    { label: "ZIP (.zip)", value: "zip" },
                                    { label: "7-Zip (.7z)", value: "7z" },
                                    { label: "TAR.ZST (.tar.zst)", value: "tar.zst" },
                                    { label: "TAR.GZ (.tar.gz)", value: "tar.gz" },
                                    { label: "TAR.XZ (.tar.xz)", value: "tar.xz" },
                                    { label: "TAR.BZ2 (.tar.bz2)", value: "tar.bz2" },
                                    { label: "TAR (.tar)", value: "tar" }
                                ]
                                onSelected: value => { root.compressFormat = String(value); }
                            }

                            VeyraText {
                                text: root.t("Compression Level", "压缩等级")
                                font.pointSize: Tokens.pointLabelMedium
                                font.weight: Font.DemiBold
                            }

                            VeyraSelect {
                                Layout.fillWidth: true
                                enabled: root.compressFormat !== "tar"
                                currentValue: root.compressLevelIndex
                                model: [
                                    { label: root.t("Store (Fastest)", "仅存储（最快）"), value: 0 },
                                    { label: root.t("Fast", "快速"), value: 1 },
                                    { label: root.t("Normal", "标准"), value: 2 },
                                    { label: root.t("Ultra", "极限"), value: 3 }
                                ]
                                onSelected: value => { root.compressLevelIndex = Number(value); }
                            }

                            ColumnLayout {
                                visible: root.compressFormat === "zip" || root.compressFormat === "7z"
                                Layout.fillWidth: true
                                spacing: Tokens.spaceSmall

                                VeyraText {
                                    text: root.t("Password Protection (Optional)", "密码保护（可选）")
                                    font.pointSize: Tokens.pointLabelMedium
                                    font.weight: Font.DemiBold
                                }

                                StyledRect {
                                    Layout.fillWidth: true
                                    implicitHeight: 40
                                    radius: Tokens.radiusSmall
                                    color: Theme.surfaceLowest
                                    border.width: compressPwInput.activeFocus ? 2 : 1
                                    border.color: compressPwInput.activeFocus ? Theme.primary : Theme.outlineVariant

                                    RowLayout {
                                        anchors.fill: parent
                                        anchors.leftMargin: Tokens.spaceMedium
                                        anchors.rightMargin: Tokens.spaceExtraSmall
                                        spacing: Tokens.spaceExtraSmall

                                        TextInput {
                                            id: compressPwInput

                                            Layout.fillWidth: true
                                            color: Theme.ink
                                            font.family: Tokens.fontSans
                                            font.pointSize: Tokens.pointBodySmall
                                            echoMode: root.showCompressPassword ? TextInput.Normal : TextInput.Password
                                            clip: true
                                            selectByMouse: true
                                            onTextChanged: root.compressPasswordText = text

                                            VeyraText {
                                                anchors.fill: parent
                                                verticalAlignment: Text.AlignVCenter
                                                text: root.t("Leave empty for no encryption", "留空则不加密（使用 AES-256 加密）")
                                                color: Theme.inkMuted
                                                font: compressPwInput.font
                                                visible: compressPwInput.text.length === 0 && !compressPwInput.activeFocus
                                            }
                                        }

                                        VeyraIconButton {
                                            size: 30
                                            iconSize: Tokens.pointIconSmall
                                            icon: root.showCompressPassword ? "visibility_off" : "visibility"
                                            variant: "text"
                                            onClicked: root.showCompressPassword = !root.showCompressPassword
                                        }
                                    }
                                }

                                RowLayout {
                                    visible: root.compressFormat === "7z" && root.compressPasswordText.length > 0
                                    Layout.fillWidth: true
                                    spacing: Tokens.spaceMedium

                                    ColumnLayout {
                                        Layout.fillWidth: true
                                        spacing: 0

                                        VeyraText {
                                            text: root.t("Encrypt File Names", "加密文件名列表")
                                            font.pointSize: Tokens.pointBodySmall
                                            font.weight: Font.DemiBold
                                        }

                                        VeyraText {
                                            text: root.t("Hide archive structure without the password (-mhe)", "未输入密码前隐藏压缩包内文件名结构")
                                            color: Theme.inkMuted
                                            font.pointSize: Tokens.pointLabelSmall
                                        }
                                    }

                                    VeyraSwitch {
                                        checked: root.compressEncryptHeaders
                                        onToggled: checked => { root.compressEncryptHeaders = checked; }
                                    }
                                }
                            }
                        }

                        // Error & Action Row
                        VeyraText {
                            visible: Archive.lastError.length > 0
                            Layout.fillWidth: true
                            text: Archive.lastError
                            color: Theme.error
                            font.pointSize: Tokens.pointBodySmall
                            wrapMode: Text.WordWrap
                        }

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: Tokens.spaceSmall

                            Item { Layout.fillWidth: true }

                            VeyraButton {
                                icon: "archive"
                                text: root.t("Create Archive", "开始压缩")
                                variant: "filled"
                                enabled: Archive.compressSources.length > 0 && !Archive.busy
                                onClicked: {
                                    Archive.createArchive(
                                        Archive.compressSources,
                                        compressDirInput.currentText,
                                        compressNameInput.currentText,
                                        root.compressFormat,
                                        root.compressLevelIndex,
                                        root.compressPasswordText,
                                        root.compressEncryptHeaders);
                                }
                            }
                        }
                    }
                }
            }

            // -------------------------------------------------------------
            // 2B. Browse & Inspect Surface
            // -------------------------------------------------------------
            ColumnLayout {
                visible: Archive.startupMode !== "compress"
                anchors.fill: parent
                anchors.margins: Tokens.spaceMedium
                spacing: Tokens.spaceMedium

                // Top Toolbar
                RowLayout {
                    Layout.fillWidth: true
                    spacing: Tokens.spaceSmall

                    VeyraIconButton {
                        size: 38
                        iconSize: Tokens.pointIconSmall
                        icon: root.sidebarOpen ? "left_panel_close" : "left_panel_open"
                        variant: "surface"
                        onClicked: root.sidebarOpen = !root.sidebarOpen
                    }

                    VeyraIconButton {
                        size: 38
                        iconSize: Tokens.pointIconSmall
                        icon: "arrow_upward"
                        variant: "surface"
                        enabled: Archive.model.canGoUp
                        onClicked: Archive.model.goUp()
                    }

                    // Breadcrumb Pill Strip
                    StyledRect {
                        Layout.fillWidth: true
                        implicitHeight: 40
                        radius: Tokens.radiusFull
                        color: Theme.surfaceContainer
                        border.width: 1
                        border.color: Theme.outlineVariant
                        clip: true

                        Flickable {
                            anchors.fill: parent
                            anchors.leftMargin: Tokens.spaceMedium
                            anchors.rightMargin: Tokens.spaceMedium
                            contentWidth: crumbRow.implicitWidth
                            clip: true

                            RowLayout {
                                id: crumbRow

                                height: parent.height
                                spacing: 2

                                Repeater {
                                    model: Archive.currentArchivePath.length > 0 ? Archive.model.breadcrumbs : []

                                    delegate: RowLayout {
                                        required property var modelData
                                        required property int index
                                        readonly property bool isLast: index === Archive.model.breadcrumbs.length - 1

                                        spacing: 2

                                        VeyraIcon {
                                            visible: index > 0
                                            text: "chevron_right"
                                            color: Theme.inkMuted
                                            font.pointSize: Tokens.pointIconSmall
                                        }

                                        StyledRect {
                                            implicitWidth: crumbLabel.implicitWidth + Tokens.spaceMedium * 2
                                            implicitHeight: 28
                                            radius: Tokens.radiusFull
                                            color: isLast ? Theme.secondaryContainer : "transparent"

                                            VeyraText {
                                                id: crumbLabel

                                                anchors.centerIn: parent
                                                text: String(modelData.label === "/" ? Archive.currentArchiveName : modelData.label)
                                                color: isLast ? Theme.secondaryContainerInk : Theme.ink
                                                font.pointSize: Tokens.pointBodySmall
                                                font.weight: isLast ? Font.DemiBold : Font.Normal
                                            }

                                            StateLayer {
                                                radius: parent.radius
                                                color: isLast ? Theme.secondaryContainerInk : Theme.ink
                                                onClicked: Archive.model.navigateBreadcrumb(String(modelData.subPath || ""))
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    // Search Pill Input
                    StyledRect {
                        Layout.preferredWidth: 220
                        implicitHeight: 40
                        radius: Tokens.radiusFull
                        color: Theme.surfaceLowest
                        border.width: searchInput.activeFocus ? 2 : 1
                        border.color: searchInput.activeFocus ? Theme.primary : Theme.outlineVariant

                        RowLayout {
                            anchors.fill: parent
                            anchors.leftMargin: Tokens.spaceMedium
                            anchors.rightMargin: Tokens.spaceSmall
                            spacing: Tokens.spaceExtraSmall

                            VeyraIcon {
                                text: "search"
                                color: Theme.inkMuted
                                font.pointSize: Tokens.pointIconSmall
                            }

                            TextInput {
                                id: searchInput

                                Layout.fillWidth: true
                                color: Theme.ink
                                font.family: Tokens.fontSans
                                font.pointSize: Tokens.pointBodySmall
                                clip: true
                                selectByMouse: true
                                onTextChanged: Archive.model.filterText = text

                                VeyraText {
                                    anchors.fill: parent
                                    verticalAlignment: Text.AlignVCenter
                                    text: root.t("Search archive…", "搜索归档内容…")
                                    color: Theme.inkMuted
                                    font: searchInput.font
                                    visible: searchInput.text.length === 0 && !searchInput.activeFocus
                                }
                            }

                            VeyraIconButton {
                                visible: searchInput.text.length > 0
                                size: 24
                                iconSize: 12
                                icon: "close"
                                variant: "text"
                                onClicked: {
                                    searchInput.text = "";
                                    Archive.model.filterText = "";
                                }
                            }
                        }
                    }

                    VeyraButton {
                        icon: "sort"
                        text: Archive.model.sortField === "size"
                            ? root.t("Size", "大小")
                            : (Archive.model.sortField === "modified" ? root.t("Modified", "修改时间") : root.t("Name", "名称"))
                        variant: "tonal"
                        onClicked: Archive.model.cycleSortField()
                    }
                }

                // Entries Stage
                StyledRect {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    radius: Tokens.radiusExtraLarge
                    color: Theme.surfaceContainer
                    border.width: dropArea.containsDrag ? 2 : 1
                    border.color: dropArea.containsDrag ? Theme.primary : Theme.outlineVariant
                    clip: true

                    DropArea {
                        id: dropArea

                        anchors.fill: parent
                        onDropped: drop => {
                            if (!drop.hasUrls || drop.urls.length === 0)
                                return;
                            const paths = [];
                            for (let i = 0; i < drop.urls.length; ++i) {
                                let p = String(drop.urls[i]);
                                if (p.startsWith("file://"))
                                    p = decodeURIComponent(p.slice(7));
                                if (p.length > 0)
                                    paths.push(p);
                            }
                            if (paths.length === 0)
                                return;
                            if (paths.length === 1 && Archive.checkArchiveFile(paths[0])) {
                                Archive.switchToBrowseMode();
                                Archive.openArchive(paths[0]);
                            } else {
                                Archive.setCompressSources(paths);
                                Archive.switchToCompressMode();
                            }
                        }
                    }

                    // Empty / Welcome State
                    ColumnLayout {
                        visible: Archive.currentArchivePath.length === 0
                        anchors.centerIn: parent
                        width: Math.min(parent.width - 64, 460)
                        spacing: Tokens.spaceMedium

                        StyledRect {
                            Layout.alignment: Qt.AlignHCenter
                            implicitWidth: 72
                            implicitHeight: 72
                            radius: Tokens.radiusFull
                            color: Theme.primaryContainer

                            VeyraIcon {
                                anchors.centerIn: parent
                                text: "folder_zip"
                                fill: 1.0
                                color: Theme.primaryContainerInk
                                font.pointSize: Tokens.pointIconExtraLarge
                                opticalSize: 36
                            }
                        }

                        VeyraText {
                            Layout.fillWidth: true
                            horizontalAlignment: Text.AlignHCenter
                            text: AppBridge.appTitle("Archive", "归档管理器")
                            font.pointSize: Tokens.pointTitleLarge
                            font.weight: Font.Bold
                        }

                        VeyraText {
                            Layout.fillWidth: true
                            horizontalAlignment: Text.AlignHCenter
                            wrapMode: Text.WordWrap
                            color: Theme.inkMuted
                            font.pointSize: Tokens.pointBodyMedium
                            text: root.t(
                                "Drop an archive to browse or extract, or drop files to compress.\nSupports ZIP, 7Z, RAR, TAR.ZST, TAR.GZ, TAR.XZ, TAR.BZ2, ISO & more.",
                                "拖放压缩包到此以浏览或解压，或拖入文件与文件夹直接打包。\n支持 ZIP、7Z、RAR、TAR.ZST、TAR.GZ、TAR.XZ、TAR.BZ2、ISO 等主流格式。"
                            )
                        }

                        RowLayout {
                            Layout.alignment: Qt.AlignHCenter
                            spacing: Tokens.spaceSmall

                            VeyraButton {
                                icon: "folder_open"
                                text: root.t("Open Archive…", "打开归档…")
                                variant: "filled"
                                onClicked: root.requestOpenArchiveDialog()
                            }

                            VeyraButton {
                                icon: "create_new_folder"
                                text: root.t("Create Archive…", "新建压缩包…")
                                variant: "tonal"
                                onClicked: root.openNewCompressView()
                            }
                        }
                    }

                    // Directory Empty Search Result
                    ColumnLayout {
                        visible: Archive.currentArchivePath.length > 0 && Archive.model.visibleCount === 0 && !Archive.busy
                        anchors.centerIn: parent
                        spacing: Tokens.spaceSmall

                        VeyraIcon {
                            Layout.alignment: Qt.AlignHCenter
                            text: "inbox"
                            color: Theme.inkMuted
                            font.pointSize: Tokens.pointIconExtraLarge
                        }

                        VeyraText {
                            text: searchInput.text.length > 0
                                ? root.t("No matching entries", "没有匹配的归档项目")
                                : root.t("This folder is empty", "当前归档目录为空")
                            color: Theme.inkMuted
                            font.pointSize: Tokens.pointBodyMedium
                        }
                    }

                    // Entry ListView
                    ListView {
                        id: archiveListView

                        visible: Archive.currentArchivePath.length > 0 && Archive.model.visibleCount > 0
                        anchors.fill: parent
                        anchors.margins: Tokens.spaceMedium
                        spacing: Tokens.spaceExtraSmall
                        clip: true
                        model: Archive.model

                        ScrollBar.vertical: ScrollBar {
                            policy: ScrollBar.AsNeeded
                        }

                        delegate: ConnectedCard {
                            id: entryRow

                            required property int index
                            required property string name
                            required property string path
                            required property bool isDir
                            required property string sizeText
                            required property string packedSizeText
                            required property string modifiedText
                            required property bool encrypted
                            required property string iconName
                            required property string iconCategory

                            readonly property bool isSelected: root.isEntrySelected(path)

                            width: ListView.view.width
                            height: 56
                            first: index === 0
                            last: index === Archive.model.visibleCount - 1
                            selected: isSelected
                            normalColor: Theme.surfaceHigh
                            selectedColor: Theme.primaryContainer
                            rippleColor: isSelected ? Theme.primaryContainerInk : Theme.ink

                            onClicked: root.selectEntryRow(index, Archive.currentModifiers())
                            onDoubleClicked: {
                                if (isDir)
                                    Archive.model.enterFolder(path);
                                else
                                    Archive.previewEntry(path);
                            }
                            onContextMenuRequested: (mx, my) => {
                                if (!root.isEntrySelected(path))
                                    root.selectEntryRow(index, 0);
                                root.openArchiveEntryMenu(entryRow, mx, my, {
                                    name: entryRow.name,
                                    path: entryRow.path,
                                    isDir: entryRow.isDir
                                });
                            }

                            RowLayout {
                                anchors.fill: parent
                                anchors.leftMargin: Tokens.spaceMedium
                                anchors.rightMargin: Tokens.spaceMedium
                                spacing: Tokens.spaceMedium

                                StyledRect {
                                    implicitWidth: 36
                                    implicitHeight: 36
                                    radius: Tokens.radiusFull
                                    color: root.iconBgForCategory(entryRow.iconCategory, entryRow.isSelected)

                                    VeyraIcon {
                                        anchors.centerIn: parent
                                        text: entryRow.iconName
                                        fill: entryRow.isDir ? 1.0 : 0.0
                                        color: root.iconFgForCategory(entryRow.iconCategory, entryRow.isSelected)
                                        font.pointSize: Tokens.pointIconMedium
                                        opticalSize: 22
                                    }
                                }

                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 0

                                    RowLayout {
                                        Layout.fillWidth: true
                                        spacing: Tokens.spaceExtraSmall

                                        VeyraText {
                                            Layout.fillWidth: true
                                            text: entryRow.name
                                            color: entryRow.isSelected ? Theme.primaryContainerInk : Theme.ink
                                            font.pointSize: Tokens.pointBodyMedium
                                            font.weight: entryRow.isDir ? Font.DemiBold : Font.Normal
                                            elide: Text.ElideRight
                                        }

                                        VeyraIcon {
                                            visible: entryRow.encrypted
                                            text: "lock"
                                            color: entryRow.isSelected ? Theme.primaryContainerInk : Theme.tertiary
                                            font.pointSize: Tokens.pointIconSmall
                                        }
                                    }

                                    VeyraText {
                                        visible: searchInput.text.length > 0
                                        Layout.fillWidth: true
                                        text: entryRow.path
                                        color: entryRow.isSelected ? Theme.primaryContainerInk : Theme.inkMuted
                                        font.family: Tokens.fontMono
                                        font.pointSize: Tokens.pointLabelSmall
                                        elide: Text.ElideMiddle
                                    }
                                }

                                VeyraText {
                                    Layout.preferredWidth: 132
                                    horizontalAlignment: Text.AlignRight
                                    text: entryRow.modifiedText
                                    color: entryRow.isSelected ? Theme.primaryContainerInk : Theme.inkMuted
                                    font.family: Tokens.fontMono
                                    font.pointSize: Tokens.pointLabelSmall
                                }

                                VeyraText {
                                    Layout.preferredWidth: 88
                                    horizontalAlignment: Text.AlignRight
                                    text: entryRow.sizeText
                                    color: entryRow.isSelected ? Theme.primaryContainerInk : Theme.ink
                                    font.family: Tokens.fontMono
                                    font.pointSize: Tokens.pointLabelSmall
                                }
                            }
                        }
                    }
                }

                // Bottom Status Row
                VeyraText {
                    Layout.fillWidth: true
                    text: Archive.lastError.length > 0 ? Archive.lastError : Archive.statusMessage
                    color: Archive.lastError.length > 0 ? Theme.error : Theme.inkMuted
                    font.pointSize: Tokens.pointLabelSmall
                    elide: Text.ElideRight
                }
            }
        }
    }

    function openArchiveEntryMenu(anchor: Item, mx: real, my: real, entry: var): void {
        const p = String(entry.path || "");
        const isDir = Boolean(entry.isDir);
        const targets = root.activeSelectedPaths(p);
        const items = [
            {
                id: "entry_open",
                icon: isDir ? "folder_open" : "visibility",
                text: isDir ? root.t("Open Folder", "打开目录") : root.t("Preview File", "预览文件"),
                data: entry
            },
            {
                id: "entry_extract",
                icon: "unarchive",
                text: targets.length > 1
                    ? root.t("Extract %1 Selected…", "解压所选 %1 项…").arg(targets.length)
                    : root.t("Extract Selected…", "解压此项…"),
                data: entry
            },
            ...(Archive.isWritable ? [
                { type: "separator" },
                {
                    id: "entry_delete",
                    icon: "delete",
                    text: root.t("Delete from Archive", "从压缩包中删除"),
                    destructive: true,
                    data: entry
                }
            ] : [])
        ];
        entryContextMenu.openAt(anchor, mx, my, items);
    }

    VeyraContextMenu {
        id: entryContextMenu

        onTriggered: (actionId, itemData) => {
            const p = String(itemData?.path || "");
            const isDir = Boolean(itemData?.isDir);
            if (actionId === "entry_open") {
                if (isDir)
                    Archive.model.enterFolder(p);
                else
                    Archive.previewEntry(p);
            } else if (actionId === "entry_extract") {
                if (!root.isEntrySelected(p) && p.length > 0)
                    root.selectedEntries = [p];
                root.openExtractSheet(true);
            } else if (actionId === "entry_delete") {
                const targets = root.activeSelectedPaths(p);
                if (targets.length > 0)
                    Archive.deleteEntriesFromOpenArchive(targets);
            }
        }
    }

    // ---------------------------------------------------------------------
    // 3. Extract Options Modal Overlay
    // ---------------------------------------------------------------------
    Rectangle {
        anchors.fill: parent
        z: 100
        visible: root.extractModalOpen
        color: Theme.withAlpha(Theme.scrim, 0.52)

        MouseArea {
            anchors.fill: parent
            onClicked: root.extractModalOpen = false
        }

        StyledRect {
            anchors.centerIn: parent
            width: Math.min(parent.width - 48, 540)
            height: Math.min(parent.height - 48, extractFlick.contentHeight + Tokens.spaceLarge * 2)
            radius: Tokens.radiusExtraLarge
            color: Theme.surfaceHigh
            border.width: 1
            border.color: Theme.outlineVariant

            MouseArea {
                anchors.fill: parent
            }

            Flickable {
                id: extractFlick

                anchors.fill: parent
                anchors.margins: Tokens.spaceLarge
                contentHeight: extractCol.implicitHeight
                clip: true

                ColumnLayout {
                    id: extractCol

                    width: parent.width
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
                                text: "unarchive"
                                fill: 1.0
                                color: Theme.primaryContainerInk
                                font.pointSize: Tokens.pointIconMedium
                            }
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 0

                            VeyraText {
                                text: root.extractSelectedOnly
                                    ? root.t("Extract Selected (%1)", "解压选中项（%1 个）").arg(root.selectedEntries.length)
                                    : root.t("Extract Archive", "解压归档文件")
                                font.pointSize: Tokens.pointTitleMedium
                                font.weight: Font.Bold
                            }

                            VeyraText {
                                Layout.fillWidth: true
                                text: Archive.currentArchiveName
                                color: Theme.inkMuted
                                font.pointSize: Tokens.pointLabelSmall
                                elide: Text.ElideMiddle
                            }
                        }
                    }

                    VeyraText {
                        text: root.t("Destination Folder", "目标路径")
                        font.pointSize: Tokens.pointLabelMedium
                        font.weight: Font.DemiBold
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: Tokens.spaceSmall

                        VeyraTextField {
                            id: extractDestInput

                            Layout.fillWidth: true
                            text: root.extractDestDir
                            monospace: true
                            onCommitted: value => { root.extractDestDir = value; }
                        }

                        VeyraButton {
                            icon: "folder_open"
                            text: root.t("Browse…", "选择…")
                            variant: "tonal"
                            onClicked: root.requestExtractDestDialog()
                        }
                    }

                    RowLayout {
                        visible: !root.extractSelectedOnly
                        Layout.fillWidth: true
                        spacing: Tokens.spaceMedium

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 0

                            VeyraText {
                                text: root.t("Smart Subfolder", "智能创建子目录")
                                font.pointSize: Tokens.pointBodySmall
                                font.weight: Font.DemiBold
                            }

                            VeyraText {
                                Layout.fillWidth: true
                                text: root.t(
                                    "Extract directly if archive has a single root folder, otherwise create one",
                                    "若包内仅含单个根目录则直接展开，否则自动放入同名目录"
                                )
                                color: Theme.inkMuted
                                font.pointSize: Tokens.pointLabelSmall
                                wrapMode: Text.WordWrap
                            }
                        }

                        VeyraSwitch {
                            checked: root.extractSmartSubfolder
                            onToggled: checked => { root.extractSmartSubfolder = checked; }
                        }
                    }

                    VeyraText {
                        text: root.t("When File Exists", "遇到同名文件时")
                        font.pointSize: Tokens.pointLabelMedium
                        font.weight: Font.DemiBold
                    }

                    VeyraSelect {
                        Layout.fillWidth: true
                        currentValue: root.extractOverwriteMode
                        model: [
                            { label: root.t("Overwrite", "覆盖替换"), value: "overwrite" },
                            { label: root.t("Skip Existing", "跳过已存在"), value: "skip" },
                            { label: root.t("Auto Rename", "自动重命名"), value: "rename" }
                        ]
                        onSelected: value => { root.extractOverwriteMode = String(value); }
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: Tokens.spaceMedium

                        VeyraText {
                            Layout.fillWidth: true
                            text: root.t("Open Destination Folder When Done", "完成后在文件管理器中打开")
                            font.pointSize: Tokens.pointBodySmall
                            font.weight: Font.DemiBold
                        }

                        VeyraSwitch {
                            checked: root.extractOpenAfter
                            onToggled: checked => { root.extractOpenAfter = checked; }
                        }
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: Tokens.spaceSmall

                        Item { Layout.fillWidth: true }

                        VeyraButton {
                            text: root.t("Cancel", "取消")
                            variant: "outlined"
                            onClicked: root.extractModalOpen = false
                        }

                        VeyraButton {
                            icon: "unarchive"
                            text: root.t("Extract", "开始解压")
                            variant: "filled"
                            onClicked: {
                                const entries = root.extractSelectedOnly ? root.selectedEntries : [];
                                Archive.extractArchive(
                                    Archive.currentArchivePath,
                                    extractDestInput.currentText,
                                    root.extractSmartSubfolder,
                                    root.extractOverwriteMode,
                                    root.extractOpenAfter,
                                    root.extractPasswordText,
                                    entries);
                            }
                        }
                    }
                }
            }
        }
    }

    // ---------------------------------------------------------------------
    // 4. Password Prompt Modal Overlay
    // ---------------------------------------------------------------------
    Rectangle {
        anchors.fill: parent
        z: 110
        visible: root.passwordModalOpen
        color: Theme.withAlpha(Theme.scrim, 0.56)

        MouseArea {
            anchors.fill: parent
        }

        StyledRect {
            anchors.centerIn: parent
            width: Math.min(parent.width - 48, 420)
            height: pwCol.implicitHeight + Tokens.spaceLarge * 2
            radius: Tokens.radiusExtraLarge
            color: Theme.surfaceHigh
            border.width: 1
            border.color: Theme.outlineVariant

            ColumnLayout {
                id: pwCol

                anchors.fill: parent
                anchors.margins: Tokens.spaceLarge
                spacing: Tokens.spaceMedium

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Tokens.spaceMedium

                    StyledRect {
                        implicitWidth: 40
                        implicitHeight: 40
                        radius: Tokens.radiusFull
                        color: Theme.tertiaryContainer

                        VeyraIcon {
                            anchors.centerIn: parent
                            text: "lock"
                            fill: 1.0
                            color: Theme.tertiaryContainerInk
                            font.pointSize: Tokens.pointIconMedium
                        }
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 0

                        VeyraText {
                            text: root.t("Password Required", "需要归档密码")
                            font.pointSize: Tokens.pointTitleMedium
                            font.weight: Font.Bold
                        }

                        VeyraText {
                            Layout.fillWidth: true
                            text: Archive.passwordPromptReason.length > 0
                                ? Archive.passwordPromptReason
                                : root.t("Enter password to unlock this archive.", "请输入密码以解锁此加密归档。")
                            color: Theme.inkMuted
                            font.pointSize: Tokens.pointLabelSmall
                            wrapMode: Text.WordWrap
                        }
                    }
                }

                StyledRect {
                    Layout.fillWidth: true
                    implicitHeight: 42
                    radius: Tokens.radiusSmall
                    color: Theme.surfaceLowest
                    border.width: promptPasswordInput.activeFocus ? 2 : 1
                    border.color: promptPasswordInput.activeFocus ? Theme.primary : Theme.outlineVariant

                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: Tokens.spaceMedium
                        anchors.rightMargin: Tokens.spaceExtraSmall
                        spacing: Tokens.spaceExtraSmall

                        TextInput {
                            id: promptPasswordInput

                            Layout.fillWidth: true
                            color: Theme.ink
                            font.family: Tokens.fontSans
                            font.pointSize: Tokens.pointBodyMedium
                            echoMode: root.showPromptPassword ? TextInput.Normal : TextInput.Password
                            text: root.promptPasswordText
                            clip: true
                            selectByMouse: true
                            onTextChanged: root.promptPasswordText = text
                            onAccepted: {
                                root.passwordModalOpen = false;
                                Archive.submitPassword(promptPasswordInput.text);
                            }
                        }

                        VeyraIconButton {
                            size: 32
                            iconSize: Tokens.pointIconSmall
                            icon: root.showPromptPassword ? "visibility_off" : "visibility"
                            variant: "text"
                            onClicked: root.showPromptPassword = !root.showPromptPassword
                        }
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Tokens.spaceSmall

                    Item { Layout.fillWidth: true }

                    VeyraButton {
                        text: root.t("Cancel", "取消")
                        variant: "outlined"
                        onClicked: {
                            root.passwordModalOpen = false;
                            Archive.dismissPasswordPrompt();
                        }
                    }

                    VeyraButton {
                        icon: "lock_open"
                        text: root.t("Unlock", "解锁")
                        variant: "filled"
                        onClicked: {
                            root.passwordModalOpen = false;
                            Archive.submitPassword(promptPasswordInput.text);
                        }
                    }
                }
            }
        }
    }

    // ---------------------------------------------------------------------
    // 5. Fullscreen Busy Modal Progress Overlay (non-compact mode)
    // ---------------------------------------------------------------------
    Rectangle {
        anchors.fill: parent
        z: 120
        visible: !root.compactExtractHere && Archive.busy
        color: Theme.withAlpha(Theme.scrim, 0.45)

        MouseArea {
            anchors.fill: parent
        }

        StyledRect {
            anchors.centerIn: parent
            width: Math.min(parent.width - 48, 440)
            height: busyCol.implicitHeight + Tokens.spaceLarge * 2
            radius: Tokens.radiusExtraLarge
            color: Theme.surfaceHigh
            border.width: 1
            border.color: Theme.outlineVariant

            ColumnLayout {
                id: busyCol

                anchors.fill: parent
                anchors.margins: Tokens.spaceLarge
                spacing: Tokens.spaceMedium

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Tokens.spaceMedium

                    VeyraText {
                        Layout.fillWidth: true
                        text: Archive.operationTitle
                        font.pointSize: Tokens.pointTitleMedium
                        font.weight: Font.Bold
                        elide: Text.ElideRight
                    }

                    VeyraText {
                        visible: Archive.progress >= 0
                        text: Archive.progress + "%"
                        font.family: Tokens.fontMono
                        font.pointSize: Tokens.pointBodyMedium
                        font.weight: Font.Bold
                        color: Theme.primary
                    }
                }

                VeyraText {
                    visible: Archive.operationDetail.length > 0
                    Layout.fillWidth: true
                    text: Archive.operationDetail
                    color: Theme.inkMuted
                    font.pointSize: Tokens.pointLabelSmall
                    elide: Text.ElideMiddle
                }

                StyledRect {
                    Layout.fillWidth: true
                    implicitHeight: 8
                    radius: Tokens.radiusFull
                    color: Theme.surfaceHighest
                    clip: true

                    StyledRect {
                        visible: Archive.progress >= 0
                        width: parent.width * Math.max(0, Math.min(100, Archive.progress)) / 100.0
                        height: parent.height
                        radius: Tokens.radiusFull
                        color: Theme.primary
                    }

                    StyledRect {
                        id: modalIndeterminateBar

                        visible: Archive.progress < 0
                        width: parent.width * 0.34
                        height: parent.height
                        radius: Tokens.radiusFull
                        color: Theme.primary

                        SequentialAnimation on x {
                            running: modalIndeterminateBar.visible
                            loops: Animation.Infinite
                            NumberAnimation { from: -modalIndeterminateBar.width; to: parent ? parent.width : 380; duration: 1100; easing.type: Easing.InOutQuad }
                        }
                    }
                }

                RowLayout {
                    Layout.fillWidth: true

                    Item { Layout.fillWidth: true }

                    VeyraButton {
                        icon: "close"
                        text: root.t("Cancel", "取消")
                        variant: "tonal"
                        onClicked: Archive.cancelOperation()
                    }
                }
            }
        }
    }
}
