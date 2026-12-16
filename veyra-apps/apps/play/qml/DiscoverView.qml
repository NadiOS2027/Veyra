pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Veyra.UI

ScrollView {
    id: root

    property var nadiApps: []
    property var welcomeLinyaps: []
    property var dualSourceApps: []
    property var popularFlatpakApps: []
    property var updateRows: []

    signal openApp(string canonicalKey)
    signal browseCategory(string categoryId)
    signal browseSource(string sourceFilter)
    signal openUpdatesPage()
    signal addNadiRemoteRequested()

    function t(en: string, zh: string): string {
        return AppBridge.trBi(en, zh);
    }

    function refreshShelves(): void {
        nadiApps = Store.catalogModel.querySubset("nadi", "all", false, false, 12);
        welcomeLinyaps = Store.catalogModel.querySubset("linyaps", "all", false, false, 12);
        dualSourceApps = Store.catalogModel.querySubset("dual", "all", false, false, 12);
        popularFlatpakApps = Store.catalogModel.querySubset("flatpak", "all", false, false, 12);
        updateRows = Store.updateOfferRows();
    }

    Connections {
        target: Store
        function onCatalogUpdated(): void {
            root.refreshShelves();
        }
    }

    Component.onCompleted: refreshShelves()

    contentWidth: availableWidth
    clip: true

    ColumnLayout {
        width: root.availableWidth
        spacing: Tokens.spaceLarge

        // Hero Banner
        StyledRect {
            Layout.fillWidth: true
            Layout.topMargin: Tokens.spaceSmall
            radius: Tokens.radiusExtraLarge
            color: Theme.surfaceContainer
            border.width: 1
            border.color: Theme.withAlpha(Theme.primary, 0.35)
            implicitHeight: heroCol.implicitHeight + Tokens.spaceExtraLarge * 2

            Rectangle {
                anchors.fill: parent
                radius: parent.radius
                gradient: Gradient {
                    orientation: Gradient.Horizontal
                    GradientStop { position: 0.0; color: Theme.withAlpha(Theme.primaryContainer, 0.55) }
                    GradientStop { position: 0.6; color: Theme.withAlpha(Theme.secondaryContainer, 0.25) }
                    GradientStop { position: 1.0; color: "transparent" }
                }
            }

            ColumnLayout {
                id: heroCol
                anchors.fill: parent
                anchors.margins: Tokens.spaceExtraLarge
                spacing: Tokens.spaceMedium

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Tokens.spaceLarge

                    ColumnLayout {
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        spacing: Tokens.spaceSmall

                        RowLayout {
                            spacing: Tokens.spaceSmall
                            VeyraBadge {
                                text: "Nadi Play"
                                tone: "info"
                            }
                            VeyraBadge {
                                text: root.t("Flatpak + Linyaps", "Flatpak + 如意玲珑")
                                tone: "success"
                            }
                        }

                        VeyraText {
                            Layout.fillWidth: true
                            text: root.t("All Nadi OS apps, unified in one place", "汇聚 Flatpak 与如意玲珑的 Nadi OS 应用市场")
                            color: Theme.ink
                            font.pointSize: Tokens.pointTitleLarge
                            font.weight: Font.Bold
                            wrapMode: Text.WordWrap
                        }

                        VeyraText {
                            Layout.fillWidth: true
                            text: root.t(
                                "Browse global Flatpak repositories alongside native Chinese Linyaps apps, switch sources freely on every app page, and manage updates together.",
                                "同时浏览全球 Flatpak 源与国内如意玲珑生态应用；同一款软件支持在详情页自由切换来源、对比版本并统一安装更新。"
                            )
                            color: Theme.inkMuted
                            font.pointSize: Tokens.pointBodyMedium
                            wrapMode: Text.WordWrap
                        }

                        Flow {
                            Layout.fillWidth: true
                            Layout.topMargin: Tokens.spaceSmall
                            spacing: Tokens.spaceSmall

                            VeyraButton {
                                text: root.t("Nadi Picks", "专为 Nadi OS 优化")
                                    + (Store.nadiAppCount > 0 ? (" (" + Store.nadiAppCount + ")") : "")
                                icon: "auto_awesome"
                                variant: "filled"
                                onClicked: root.browseSource("nadi")
                            }

                            VeyraButton {
                                text: root.t("Linyaps Apps", "如意玲珑") + " (" + Store.linyapsAppCount + ")"
                                icon: "deployed_code"
                                variant: "tonal"
                                onClicked: root.browseSource("linyaps")
                            }

                            VeyraButton {
                                text: root.t("Dual-Source Apps", "双源共存应用") + " (" + Store.dualSourceAppCount + ")"
                                icon: "compare_arrows"
                                variant: "tonal"
                                visible: Store.dualSourceAppCount > 0
                                onClicked: root.browseSource("dual")
                            }

                            VeyraButton {
                                text: root.t("Check Updates", "待更新") + " (" + Store.updateCount + ")"
                                icon: "system_update_alt"
                                variant: "outlined"
                                visible: Store.updateCount > 0
                                onClicked: root.openUpdatesPage()
                            }
                        }
                    }

                    // Live summary counters
                    StyledRect {
                        Layout.preferredWidth: 230
                        Layout.alignment: Qt.AlignVCenter
                        visible: root.availableWidth >= 820
                        radius: Tokens.radiusLarge
                        color: Theme.withAlpha(Theme.surfaceLowest, 0.85)
                        border.width: 1
                        border.color: Theme.outlineVariant
                        implicitHeight: statsCol.implicitHeight + Tokens.spaceLarge * 2

                        ColumnLayout {
                            id: statsCol
                            anchors.fill: parent
                            anchors.margins: Tokens.spaceLarge
                            spacing: Tokens.spaceSmall

                            VeyraText {
                                text: root.t("Catalog Overview", "源聚合统计")
                                color: Theme.inkMuted
                                font.pointSize: Tokens.pointLabelMedium
                                font.weight: Font.DemiBold
                            }

                            RowLayout {
                                Layout.fillWidth: true
                                VeyraText { text: root.t("Total Apps", "聚合应用"); color: Theme.inkMuted; font.pointSize: Tokens.pointBodySmall; Layout.fillWidth: true }
                                VeyraText { text: String(Store.totalAppCount); color: Theme.ink; font.pointSize: Tokens.pointTitleSmall; font.weight: Font.Bold }
                            }
                            RowLayout {
                                Layout.fillWidth: true
                                VeyraText { text: "Flatpak"; color: Theme.inkMuted; font.pointSize: Tokens.pointBodySmall; Layout.fillWidth: true }
                                VeyraText { text: String(Store.flatpakAppCount); color: Theme.info; font.pointSize: Tokens.pointTitleSmall; font.weight: Font.DemiBold }
                            }
                            RowLayout {
                                Layout.fillWidth: true
                                VeyraText { text: root.t("Linyaps", "如意玲珑"); color: Theme.inkMuted; font.pointSize: Tokens.pointBodySmall; Layout.fillWidth: true }
                                VeyraText { text: String(Store.linyapsAppCount); color: Theme.primary; font.pointSize: Tokens.pointTitleSmall; font.weight: Font.DemiBold }
                            }
                            RowLayout {
                                Layout.fillWidth: true
                                VeyraText { text: root.t("Nadi Picks", "Nadi 优化"); color: Theme.inkMuted; font.pointSize: Tokens.pointBodySmall; Layout.fillWidth: true }
                                VeyraText { text: String(Store.nadiAppCount); color: Theme.success; font.pointSize: Tokens.pointTitleSmall; font.weight: Font.Bold }
                            }
                            RowLayout {
                                Layout.fillWidth: true
                                VeyraText { text: root.t("Installed", "已安装"); color: Theme.inkMuted; font.pointSize: Tokens.pointBodySmall; Layout.fillWidth: true }
                                VeyraText { text: String(Store.installedCount); color: Theme.success; font.pointSize: Tokens.pointTitleSmall; font.weight: Font.DemiBold }
                            }
                        }
                    }
                }
            }
        }

        // Pending updates banner
        StyledRect {
            visible: root.updateRows.length > 0
            Layout.fillWidth: true
            radius: Tokens.radiusLarge
            color: Theme.withAlpha(Theme.warningContainer, 0.6)
            border.width: 1
            border.color: Theme.withAlpha(Theme.warning, 0.45)
            implicitHeight: updBannerRow.implicitHeight + Tokens.spaceMedium * 2

            RowLayout {
                id: updBannerRow
                anchors.fill: parent
                anchors.margins: Tokens.spaceMedium
                spacing: Tokens.spaceMedium

                VeyraIcon {
                    text: "upgrade"
                    color: Theme.warning
                    font.pointSize: Tokens.pointIconLarge
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    spacing: 2
                    VeyraText {
                        Layout.fillWidth: true
                        text: root.t("Updates Ready", "发现可用应用更新") + " · " + root.updateRows.length
                        color: Theme.ink
                        font.pointSize: Tokens.pointTitleSmall
                        font.weight: Font.DemiBold
                        wrapMode: Text.WordWrap
                    }
                    VeyraText {
                        Layout.fillWidth: true
                        text: root.t("Review pending Flatpak and Linyaps updates and apply them with one click.", "可一键更新所有待升级的 Flatpak 与如意玲珑应用。")
                        color: Theme.inkMuted
                        font.pointSize: Tokens.pointBodySmall
                        wrapMode: Text.WordWrap
                    }
                }

                VeyraButton {
                    text: root.t("View Updates", "前往更新")
                    variant: "filled"
                    onClicked: root.openUpdatesPage()
                }
            }
        }

        // Quick Categories strip
        ColumnLayout {
            Layout.fillWidth: true
            spacing: Tokens.spaceSmall

            VeyraText {
                text: root.t("Categories", "分类探索")
                color: Theme.ink
                font.pointSize: Tokens.pointTitleMedium
                font.weight: Font.DemiBold
            }

            Flow {
                Layout.fillWidth: true
                spacing: Tokens.spaceSmall

                Repeater {
                    model: Store.categoryList()

                    delegate: StyledRect {
                        id: catChip
                        required property var modelData
                        visible: modelData.id !== "all"

                        implicitWidth: catRow.implicitWidth + Tokens.spaceLarge * 1.5
                        implicitHeight: 38
                        radius: Tokens.radiusFull
                        color: Theme.surfaceContainer
                        border.width: 1
                        border.color: Theme.outlineVariant

                        RowLayout {
                            id: catRow
                            anchors.centerIn: parent
                            spacing: Tokens.spaceSmall
                            VeyraIcon {
                                text: catChip.modelData.icon
                                font.pointSize: Tokens.pointIconSmall
                                color: Theme.primary
                            }
                            VeyraText {
                                text: AppBridge.isChinese ? catChip.modelData.zh : catChip.modelData.en
                                color: Theme.ink
                                font.pointSize: Tokens.pointBodySmall
                                font.weight: Font.Medium
                            }
                        }

                        StateLayer {
                            radius: catChip.radius
                            color: Theme.primary
                            onClicked: mouse => {
                                if (mouse.button === Qt.LeftButton)
                                    root.browseCategory(catChip.modelData.id);
                            }
                        }
                    }
                }
            }
        }

        // Shelf 0: Optimized for Nadi OS Zone
        ColumnLayout {
            Layout.fillWidth: true
            spacing: Tokens.spaceSmall

            RowLayout {
                Layout.fillWidth: true
                RowLayout {
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    spacing: Tokens.spaceSmall
                    VeyraIcon {
                        text: "auto_awesome"
                        color: Theme.success
                        font.pointSize: Tokens.pointIconMedium
                    }
                    VeyraText {
                        Layout.minimumWidth: 0
                        text: root.t("Optimized for Nadi OS", "专为 Nadi OS 优化")
                        color: Theme.ink
                        font.pointSize: Tokens.pointTitleMedium
                        font.weight: Font.DemiBold
                        elide: Text.ElideRight
                        maximumLineCount: 1
                    }
                    VeyraBadge {
                        Layout.fillWidth: false
                        text: root.t("First-Class Tuning", "深度适配专区")
                        tone: "success"
                    }
                }
                VeyraButton {
                    visible: root.nadiApps.length > 0
                    text: root.t("See all", "查看全部")
                    variant: "text"
                    onClicked: root.browseSource("nadi")
                }
            }

            GridLayout {
                visible: root.nadiApps.length > 0
                Layout.fillWidth: true
                columns: Math.max(2, Math.min(4, Math.floor((root.availableWidth + Tokens.spaceMedium) / 340)))
                columnSpacing: Tokens.spaceMedium
                rowSpacing: Tokens.spaceMedium

                Repeater {
                    model: root.nadiApps
                    delegate: AppCard {
                        required property var modelData
                        Layout.fillWidth: true
                        canonicalKey: modelData.canonicalKey
                        appName: modelData.appName
                        appSummary: modelData.appSummary
                        iconSource: modelData.iconSource
                        fallbackIconName: modelData.fallbackIconName
                        primaryOriginLabel: modelData.primaryOriginLabel
                        primaryVersion: modelData.primaryVersion
                        hasFlatpak: modelData.hasFlatpak
                        hasLinyaps: modelData.hasLinyaps
                        isMultiSource: modelData.isMultiSource
                        nadiOptimized: Boolean(modelData.nadiOptimized)
                        isInstalled: modelData.isInstalled
                        hasUpdate: modelData.hasUpdate
                        compact: true
                        onActivated: key => root.openApp(key)
                    }
                }
            }

            StyledRect {
                visible: root.nadiApps.length === 0
                Layout.fillWidth: true
                radius: Tokens.radiusLarge
                color: Theme.surfaceContainer
                border.width: 1
                border.color: Theme.withAlpha(Theme.success, 0.4)
                implicitHeight: mEmptyRow.implicitHeight + Tokens.spaceLarge * 2

                RowLayout {
                    id: mEmptyRow
                    anchors.fill: parent
                    anchors.margins: Tokens.spaceLarge
                    spacing: Tokens.spaceMedium

                    VeyraIcon {
                        Layout.alignment: Qt.AlignVCenter
                        text: "tune"
                        color: Theme.success
                        font.pointSize: Tokens.pointIconLarge
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 3
                        VeyraText {
                            text: Store.hasNadiRemote
                                ? root.t("Nadi repository connected — no apps indexed yet", "已接入 Nadi 优化源（当前仓库尚无已发布应用）")
                                : root.t("Connect your Nadi Optimized Flatpak repository", "接入专属「Nadi 优化」Flatpak 软件源")
                            color: Theme.ink
                            font.pointSize: Tokens.pointTitleSmall
                            font.weight: Font.DemiBold
                        }
                        VeyraText {
                            Layout.fillWidth: true
                            text: root.t(
                                "Tuned for native Wayland, fcitx5 text-input-v3, HiDPI scaling, and custom tray/icons.",
                                "专门收录针对 Nadi OS 注入原生 Wayland、fcitx5 输入法、HiDPI 缩放与托盘图标修复的封装应用。"
                            )
                            color: Theme.inkMuted
                            font.pointSize: Tokens.pointBodySmall
                            wrapMode: Text.WordWrap
                        }
                    }

                    VeyraButton {
                        Layout.alignment: Qt.AlignVCenter
                        text: Store.hasNadiRemote ? root.t("Refresh", "立即刷新") : root.t("Add Nadi Repo", "添加优化源")
                        icon: Store.hasNadiRemote ? "refresh" : "add"
                        variant: "filled"
                        onClicked: {
                            if (Store.hasNadiRemote)
                                Store.refreshCatalog(true);
                            else
                                root.addNadiRemoteRequested();
                        }
                    }
                }
            }
        }

        // Shelf 1: Popular Linyaps Apps
        ColumnLayout {
            Layout.fillWidth: true
            spacing: Tokens.spaceSmall
            visible: root.welcomeLinyaps.length > 0

            RowLayout {
                Layout.fillWidth: true
                VeyraText {
                    text: root.t("Popular on Linyaps", "如意玲珑精选与常用软件")
                    color: Theme.ink
                    font.pointSize: Tokens.pointTitleMedium
                    font.weight: Font.DemiBold
                    Layout.fillWidth: true
                }
                VeyraButton {
                    text: root.t("See all", "查看全部")
                    variant: "text"
                    onClicked: root.browseSource("linyaps")
                }
            }

            GridLayout {
                Layout.fillWidth: true
                columns: Math.max(2, Math.min(4, Math.floor((root.availableWidth + Tokens.spaceMedium) / 340)))
                columnSpacing: Tokens.spaceMedium
                rowSpacing: Tokens.spaceMedium

                Repeater {
                    model: root.welcomeLinyaps
                    delegate: AppCard {
                        required property var modelData
                        Layout.fillWidth: true
                        canonicalKey: modelData.canonicalKey
                        appName: modelData.appName
                        appSummary: modelData.appSummary
                        iconSource: modelData.iconSource
                        fallbackIconName: modelData.fallbackIconName
                        primaryOriginLabel: modelData.primaryOriginLabel
                        primaryVersion: modelData.primaryVersion
                        hasFlatpak: modelData.hasFlatpak
                        hasLinyaps: modelData.hasLinyaps
                        isMultiSource: modelData.isMultiSource
                        nadiOptimized: Boolean(modelData.nadiOptimized)
                        isInstalled: modelData.isInstalled
                        hasUpdate: modelData.hasUpdate
                        compact: true
                        onActivated: key => root.openApp(key)
                    }
                }
            }
        }

        // Shelf 2: Dual-Source Apps (Flatpak + Linyaps)
        ColumnLayout {
            Layout.fillWidth: true
            spacing: Tokens.spaceSmall
            visible: root.dualSourceApps.length > 0

            RowLayout {
                Layout.fillWidth: true
                VeyraText {
                    text: root.t("Available on Both Flatpak & Linyaps", "双源可用（支持在详情页切换来源）")
                    color: Theme.ink
                    font.pointSize: Tokens.pointTitleMedium
                    font.weight: Font.DemiBold
                    Layout.fillWidth: true
                }
                VeyraButton {
                    text: root.t("See all", "查看全部")
                    variant: "text"
                    onClicked: root.browseSource("dual")
                }
            }

            GridLayout {
                Layout.fillWidth: true
                columns: Math.max(2, Math.min(4, Math.floor((root.availableWidth + Tokens.spaceMedium) / 340)))
                columnSpacing: Tokens.spaceMedium
                rowSpacing: Tokens.spaceMedium

                Repeater {
                    model: root.dualSourceApps
                    delegate: AppCard {
                        required property var modelData
                        Layout.fillWidth: true
                        canonicalKey: modelData.canonicalKey
                        appName: modelData.appName
                        appSummary: modelData.appSummary
                        iconSource: modelData.iconSource
                        fallbackIconName: modelData.fallbackIconName
                        primaryOriginLabel: modelData.primaryOriginLabel
                        primaryVersion: modelData.primaryVersion
                        hasFlatpak: modelData.hasFlatpak
                        hasLinyaps: modelData.hasLinyaps
                        isMultiSource: modelData.isMultiSource
                        nadiOptimized: Boolean(modelData.nadiOptimized)
                        isInstalled: modelData.isInstalled
                        hasUpdate: modelData.hasUpdate
                        compact: true
                        onActivated: key => root.openApp(key)
                    }
                }
            }
        }

        // Shelf 3: Featured Flatpak Apps
        ColumnLayout {
            Layout.fillWidth: true
            spacing: Tokens.spaceSmall
            visible: root.popularFlatpakApps.length > 0

            RowLayout {
                Layout.fillWidth: true
                VeyraText {
                    text: root.t("Featured Flatpak Picks", "Flatpak 精选生态")
                    color: Theme.ink
                    font.pointSize: Tokens.pointTitleMedium
                    font.weight: Font.DemiBold
                    Layout.fillWidth: true
                }
                VeyraButton {
                    text: root.t("See all", "查看全部")
                    variant: "text"
                    onClicked: root.browseSource("flatpak")
                }
            }

            GridLayout {
                Layout.fillWidth: true
                columns: Math.max(2, Math.min(4, Math.floor((root.availableWidth + Tokens.spaceMedium) / 340)))
                columnSpacing: Tokens.spaceMedium
                rowSpacing: Tokens.spaceMedium

                Repeater {
                    model: root.popularFlatpakApps
                    delegate: AppCard {
                        required property var modelData
                        Layout.fillWidth: true
                        canonicalKey: modelData.canonicalKey
                        appName: modelData.appName
                        appSummary: modelData.appSummary
                        iconSource: modelData.iconSource
                        fallbackIconName: modelData.fallbackIconName
                        primaryOriginLabel: modelData.primaryOriginLabel
                        primaryVersion: modelData.primaryVersion
                        hasFlatpak: modelData.hasFlatpak
                        hasLinyaps: modelData.hasLinyaps
                        isMultiSource: modelData.isMultiSource
                        nadiOptimized: Boolean(modelData.nadiOptimized)
                        isInstalled: modelData.isInstalled
                        hasUpdate: modelData.hasUpdate
                        compact: true
                        onActivated: key => root.openApp(key)
                    }
                }
            }
        }

        Item { height: Tokens.spaceLarge }
    }
}
