pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Veyra.UI

ApplicationWindow {
    id: root

    width: 1180
    height: 760
    minimumWidth: 820
    minimumHeight: 540
    visible: true
    color: Theme.surfaceLow
    title: "Nadi Play"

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

    property string currentSection: "discover" // discover | browse | installed | updates | tasks | sources
    property string selectedAppKey: ""
    property bool bannerVisible: false

    function t(en: string, zh: string): string {
        return AppBridge.trBi(en, zh);
    }

    function openApp(canonicalKey: string): void {
        selectedAppKey = canonicalKey;
    }

    function navigateTo(section: string): void {
        selectedAppKey = "";
        currentSection = section;
        if (section === "nadi") {
            Store.catalogModel.categoryFilter = "all";
            Store.catalogModel.sourceFilter = "nadi";
            Store.catalogModel.viewMode = "catalog";
        } else if (section === "browse") {
            if (Store.catalogModel.sourceFilter === "nadi")
                Store.catalogModel.sourceFilter = "all";
            Store.catalogModel.viewMode = "catalog";
        }
    }

    function browseCategory(categoryId: string): void {
        selectedAppKey = "";
        Store.catalogModel.sourceFilter = "all";
        Store.catalogModel.categoryFilter = categoryId;
        Store.catalogModel.viewMode = "catalog";
        currentSection = "browse";
    }

    function browseSource(sourceFilter: string): void {
        selectedAppKey = "";
        Store.catalogModel.categoryFilter = "all";
        Store.catalogModel.sourceFilter = sourceFilter;
        Store.catalogModel.viewMode = "catalog";
        currentSection = (sourceFilter === "nadi") ? "nadi" : "browse";
    }

    function openAddNadiRemote(): void {
        navigateTo("sources");
        sourcesView.openAddNadiRemote();
    }

    Connections {
        target: Store
        function onBannerChanged(): void {
            if (Store.lastBannerMessage.length > 0) {
                root.bannerVisible = true;
                bannerHideTimer.restart();
            }
        }
    }

    Timer {
        id: bannerHideTimer
        interval: 4500
        onTriggered: root.bannerVisible = false
    }

    Shortcut {
        sequences: [StandardKey.Find]
        onActivated: searchField.focusInput(true)
    }

    Shortcut {
        sequence: "Escape"
        onActivated: {
            if (root.selectedAppKey.length > 0) {
                root.selectedAppKey = "";
            } else if (searchField.currentText.length > 0) {
                searchField.setText("");
                Store.catalogModel.searchQuery = "";
            }
        }
    }

    RowLayout {
        anchors.fill: parent
        spacing: 0

        // Left Navigation Rail
        StyledRect {
            Layout.fillHeight: true
            Layout.preferredWidth: 244
            Layout.minimumWidth: 236
            color: Theme.surfaceContainer
            border.width: 0

            Rectangle {
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.bottom: parent.bottom
                width: 1
                color: Theme.outlineVariant
            }

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: Tokens.spaceMedium
                spacing: Tokens.spaceSmall

                // Store Header Brand
                RowLayout {
                    Layout.fillWidth: true
                    Layout.bottomMargin: Tokens.spaceSmall
                    spacing: Tokens.spaceSmall

                    StyledRect {
                        width: 38
                        height: 38
                        radius: Tokens.radiusMedium
                        color: Theme.primaryContainer
                        VeyraIcon {
                            anchors.centerIn: parent
                            text: "storefront"
                            color: Theme.primaryContainerInk
                            font.pointSize: Tokens.pointIconMedium
                        }
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 0
                        VeyraText {
                            text: "Nadi Play"
                            color: Theme.ink
                            font.pointSize: Tokens.pointTitleSmall
                            font.weight: Font.Bold
                        }
                        VeyraText {
                            text: root.t("App Store", "应用商店")
                            color: Theme.inkMuted
                            font.pointSize: Tokens.pointLabelSmall
                        }
                    }
                }

                // Nav items
                Repeater {
                    model: [
                        { id: "discover", icon: "explore", en: "Discover", zh: "探索推荐", badge: 0 },
                        { id: "nadi", icon: "auto_awesome", en: "Nadi Picks", zh: "Nadi 优化", badge: Store.nadiAppCount },
                        { id: "browse", icon: "apps", en: "All Apps", zh: "全部应用", badge: 0 },
                        { id: "installed", icon: "inventory", en: "Installed", zh: "已安装", badge: Store.installedCount },
                        { id: "updates", icon: "system_update_alt", en: "Updates", zh: "更新", badge: Store.updateCount },
                        { id: "tasks", icon: "downloading", en: "Tasks", zh: "任务队列", badge: Store.activeTaskCount },
                        { id: "sources", icon: "dns", en: "Sources", zh: "源与维护", badge: 0 }
                    ]

                    delegate: StyledRect {
                        id: navBtn
                        required property var modelData
                        readonly property bool active: root.selectedAppKey.length === 0 && root.currentSection === modelData.id

                        Layout.fillWidth: true
                        implicitHeight: 42
                        radius: Tokens.radiusFull
                        color: active ? Theme.primaryContainer : "transparent"

                        RowLayout {
                            anchors.fill: parent
                            anchors.leftMargin: Tokens.spaceMedium
                            anchors.rightMargin: Tokens.spaceSmall + 4
                            spacing: Tokens.spaceSmall + 2

                            VeyraIcon {
                                Layout.alignment: Qt.AlignVCenter
                                text: navBtn.modelData.icon
                                fill: navBtn.active ? 1.0 : 0.0
                                color: navBtn.active ? Theme.primaryContainerInk : Theme.inkMuted
                                font.pointSize: Tokens.pointIconMedium
                            }

                            VeyraText {
                                Layout.fillWidth: true
                                Layout.minimumWidth: 0
                                Layout.alignment: Qt.AlignVCenter
                                verticalAlignment: Text.AlignVCenter
                                text: AppBridge.isChinese ? navBtn.modelData.zh : navBtn.modelData.en
                                color: navBtn.active ? Theme.primaryContainerInk : Theme.ink
                                font.pointSize: Tokens.pointBodySmall
                                font.weight: navBtn.active ? Font.DemiBold : Font.Medium
                                elide: Text.ElideRight
                                maximumLineCount: 1
                            }

                            VeyraBadge {
                                Layout.alignment: Qt.AlignVCenter
                                Layout.fillWidth: false
                                visible: Number(navBtn.modelData.badge) > 0
                                text: String(navBtn.modelData.badge)
                                tone: navBtn.modelData.id === "updates" ? "warning"
                                    : (navBtn.modelData.id === "tasks" ? "info" : "neutral")
                            }
                        }

                        StateLayer {
                            radius: navBtn.radius
                            color: navBtn.active ? Theme.primaryContainerInk : Theme.ink
                            onClicked: mouse => {
                                if (mouse.button === Qt.LeftButton)
                                    root.navigateTo(navBtn.modelData.id);
                            }
                        }
                    }
                }

                Item { Layout.fillHeight: true }

                // Background syncing status pill
                StyledRect {
                    visible: Store.loadingCatalog || Store.syncingRemoteMetadata || Store.checkingUpdates
                    Layout.fillWidth: true
                    radius: Tokens.radiusMedium
                    color: Theme.surfaceHigh
                    implicitHeight: 36

                    RowLayout {
                        anchors.fill: parent
                        anchors.margins: Tokens.spaceSmall
                        spacing: Tokens.spaceSmall

                        VeyraIcon {
                            Layout.alignment: Qt.AlignVCenter
                            text: "sync"
                            font.pointSize: Tokens.pointIconSmall
                            color: Theme.primary
                        }
                        VeyraText {
                            Layout.fillWidth: true
                            Layout.alignment: Qt.AlignVCenter
                            verticalAlignment: Text.AlignVCenter
                            text: Store.loadingCatalog
                                ? root.t("Loading...", "索引中…")
                                : (Store.checkingUpdates ? root.t("Checking updates...", "检查更新…") : root.t("Syncing icons...", "同步元数据…"))
                            color: Theme.inkMuted
                            font.pointSize: Tokens.pointLabelSmall
                            elide: Text.ElideRight
                        }
                    }
                }
            }
        }

        // Main Workspace Area
        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 0

            // Top Search & Quick Controls Bar
            StyledRect {
                Layout.fillWidth: true
                implicitHeight: 64
                color: Theme.surfaceLow

                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: Tokens.spaceLarge
                    anchors.rightMargin: Tokens.spaceLarge
                    spacing: Tokens.spaceMedium

                    VeyraTextField {
                        id: searchField
                        Layout.fillWidth: true
                        Layout.maximumWidth: 540
                        placeholderText: root.t("Search Flatpak & Linyaps apps, package IDs... (Ctrl+F)", "搜索 Flatpak 与如意玲珑应用、包名 ID… (Ctrl+F)")

                        onCurrentTextChanged: {
                            Store.catalogModel.searchQuery = currentText;
                            if (currentText.trim().length > 0 && (root.currentSection === "discover" || root.selectedAppKey.length > 0)) {
                                root.selectedAppKey = "";
                                root.currentSection = "browse";
                            }
                        }
                        onAccepted: value => {
                            Store.catalogModel.searchQuery = value;
                            root.selectedAppKey = "";
                            root.currentSection = "browse";
                        }
                    }

                    VeyraIconButton {
                        visible: searchField.currentText.length > 0
                        icon: "close"
                        variant: "outlined"
                        Accessible.name: root.t("Clear search", "清空搜索")
                        ToolTip.visible: hovered
                        ToolTip.text: root.t("Clear search", "清空搜索")
                        onClicked: {
                            searchField.setText("");
                            Store.catalogModel.searchQuery = "";
                        }
                    }

                    Item { Layout.fillWidth: true }

                    VeyraIconButton {
                        icon: "refresh"
                        variant: "tonal"
                        Accessible.name: root.t("Refresh Catalog", "刷新目录与更新")
                        ToolTip.visible: hovered
                        ToolTip.text: root.t("Refresh Catalog", "刷新目录与更新")
                        onClicked: Store.refreshCatalog(true)
                    }
                }
            }

            // Active Content Area
            Item {
                Layout.fillWidth: true
                Layout.fillHeight: true

                StackLayout {
                    anchors.fill: parent
                    anchors.leftMargin: Tokens.spaceLarge
                    anchors.rightMargin: Tokens.spaceLarge
                    anchors.bottomMargin: Tokens.spaceMedium
                    visible: root.selectedAppKey.length === 0
                    currentIndex: {
                        switch (root.currentSection) {
                        case "discover": return 0;
                        case "nadi":
                        case "browse": return 1;
                        case "installed": return 2;
                        case "updates": return 3;
                        case "tasks": return 4;
                        case "sources": return 5;
                        default: return 0;
                        }
                    }

                    DiscoverView {
                        onOpenApp: key => root.openApp(key)
                        onBrowseCategory: catId => root.browseCategory(catId)
                        onBrowseSource: src => root.browseSource(src)
                        onOpenUpdatesPage: root.navigateTo("updates")
                        onAddNadiRemoteRequested: root.openAddNadiRemote()
                    }

                    CatalogGridView {
                        onOpenApp: key => root.openApp(key)
                        onAddNadiRemoteRequested: root.openAddNadiRemote()
                    }

                    InstalledView {
                        onOpenApp: key => root.openApp(key)
                    }

                    UpdatesView {
                        onOpenApp: key => root.openApp(key)
                    }

                    TasksView {}

                    SourcesView {
                        id: sourcesView
                    }
                }

                AppDetailView {
                    anchors.fill: parent
                    anchors.leftMargin: Tokens.spaceLarge
                    anchors.rightMargin: Tokens.spaceLarge
                    anchors.bottomMargin: Tokens.spaceMedium
                    visible: root.selectedAppKey.length > 0
                    canonicalKey: root.selectedAppKey
                    onBackRequested: root.selectedAppKey = ""
                }

                // Bottom active task / feedback pill
                StyledRect {
                    visible: Store.activeTaskCount > 0 || root.bannerVisible
                    anchors.right: parent.right
                    anchors.bottom: parent.bottom
                    anchors.margins: Tokens.spaceLarge
                    width: Math.min(440, parent.width - Tokens.spaceLarge * 2)
                    implicitHeight: Math.max(52, toastRow.implicitHeight + Tokens.spaceSmall * 2)
                    radius: Tokens.radiusLarge
                    color: Theme.surfaceHighest
                    border.width: 1
                    border.color: Theme.primary
                    z: 25

                    RowLayout {
                        id: toastRow
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.verticalCenter: parent.verticalCenter
                        anchors.leftMargin: Tokens.spaceMedium
                        anchors.rightMargin: Tokens.spaceSmall
                        spacing: Tokens.spaceSmall

                        VeyraIcon {
                            Layout.alignment: Qt.AlignVCenter
                            text: Store.activeTaskCount > 0 ? "downloading" : "info"
                            color: Theme.primary
                            font.pointSize: Tokens.pointIconMedium
                        }

                        VeyraText {
                            Layout.fillWidth: true
                            Layout.alignment: Qt.AlignVCenter
                            verticalAlignment: Text.AlignVCenter
                            text: Store.activeTaskCount > 0 && Store.currentTask.appName
                                ? (Store.currentTask.appName + (Store.currentTask.progress >= 0 ? (" · " + Store.currentTask.progress + "%") : ""))
                                : Store.lastBannerMessage
                            color: Theme.ink
                            font.pointSize: Tokens.pointBodySmall
                            elide: Text.ElideRight
                        }

                        VeyraButton {
                            Layout.alignment: Qt.AlignVCenter
                            visible: Store.activeTaskCount > 0
                            text: root.t("Queue", "队列")
                            variant: "text"
                            onClicked: root.navigateTo("tasks")
                        }
                    }
                }
            }
        }
    }

    Component.onCompleted: Store.initialize()
}
