pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Veyra.UI

ColumnLayout {
    id: root

    signal openApp(string canonicalKey)
    signal addNadiRemoteRequested()

    function t(en: string, zh: string): string {
        return AppBridge.trBi(en, zh);
    }

    spacing: Tokens.spaceMedium

    // Filter controls bar
    ColumnLayout {
        Layout.fillWidth: true
        spacing: Tokens.spaceSmall

        RowLayout {
            Layout.fillWidth: true
            spacing: Tokens.spaceMedium

            VeyraSelect {
                Layout.fillWidth: true
                currentValue: Store.catalogModel.sourceFilter
                model: [
                    { label: root.t("All Sources", "全部来源"), value: "all" },
                    { label: root.t("Nadi Optimized", "Nadi 优化"), value: "nadi" },
                    { label: "Flatpak", value: "flatpak" },
                    { label: root.t("Linyaps", "如意玲珑"), value: "linyaps" },
                    { label: root.t("Dual-Source", "双源可选"), value: "dual" }
                ]
                onSelected: val => {
                    Store.catalogModel.sourceFilter = String(val);
                }
            }

            VeyraSelect {
                currentValue: Store.catalogModel.sortMode
                model: [
                    { label: root.t("Popular", "热度/精选"), value: "popular" },
                    { label: root.t("Name A-Z", "按名称"), value: "name" },
                    { label: root.t("Updates First", "更新优先"), value: "updates" }
                ]
                onSelected: val => {
                    Store.catalogModel.sortMode = String(val);
                }
            }

            VeyraText {
                text: Store.catalogModel.count + " " + root.t("apps", "款应用")
                color: Theme.inkMuted
                font.pointSize: Tokens.pointBodySmall
            }
        }

        // Category filter strip
        Flickable {
            Layout.fillWidth: true
            implicitHeight: 40
            contentWidth: catRow.implicitWidth
            clip: true

            RowLayout {
                id: catRow
                spacing: Tokens.spaceSmall

                Repeater {
                    model: Store.categoryList()
                    delegate: StyledRect {
                        id: chip
                        required property var modelData
                        readonly property bool active: Store.catalogModel.categoryFilter === modelData.id

                        implicitWidth: chipInner.implicitWidth + Tokens.spaceLarge * 1.2
                        implicitHeight: 34
                        radius: Tokens.radiusFull
                        color: active ? Theme.primaryContainer : Theme.surfaceContainer
                        border.width: 1
                        border.color: active ? Theme.primary : Theme.outlineVariant

                        RowLayout {
                            id: chipInner
                            anchors.centerIn: parent
                            spacing: 6
                            VeyraIcon {
                                text: chip.modelData.icon
                                font.pointSize: Tokens.pointIconSmall
                                color: chip.active ? Theme.primaryContainerInk : Theme.inkMuted
                            }
                            VeyraText {
                                text: AppBridge.isChinese ? chip.modelData.zh : chip.modelData.en
                                color: chip.active ? Theme.primaryContainerInk : Theme.ink
                                font.pointSize: Tokens.pointLabelMedium
                                font.weight: chip.active ? Font.DemiBold : Font.Normal
                            }
                        }

                        StateLayer {
                            radius: chip.radius
                            color: chip.active ? Theme.primaryContainerInk : Theme.ink
                            onClicked: mouse => {
                                if (mouse.button === Qt.LeftButton)
                                    Store.catalogModel.categoryFilter = chip.modelData.id;
                            }
                        }
                    }
                }
            }
        }

        // Nadi OS Optimization Zone Banner
        StyledRect {
            visible: Store.catalogModel.sourceFilter === "nadi"
            Layout.fillWidth: true
            radius: Tokens.radiusLarge
            color: Theme.withAlpha(Theme.successContainer, 0.55)
            border.width: 1
            border.color: Theme.withAlpha(Theme.success, 0.45)
            implicitHeight: nadiZoneRow.implicitHeight + Tokens.spaceMedium * 2

            RowLayout {
                id: nadiZoneRow
                anchors.fill: parent
                anchors.margins: Tokens.spaceMedium
                spacing: Tokens.spaceMedium

                VeyraIcon {
                    Layout.alignment: Qt.AlignVCenter
                    text: "auto_awesome"
                    color: Theme.success
                    font.pointSize: Tokens.pointIconLarge
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2
                    VeyraText {
                        text: root.t("Optimized for Nadi OS", "专为Nadi OS优化")
                        color: Theme.ink
                        font.pointSize: Tokens.pointTitleSmall
                        font.weight: Font.DemiBold
                    }
                    VeyraText {
                        Layout.fillWidth: true
                        text: root.t(
                            "The following apps are provided by the dedicated Nadi OS Flatpak repository and tuned specifically for the best experience on Nadi OS.",
                            "以下应用由 Nadi OS 专属 Flatpak 源提供，专为 Nadi OS 优化，在 Nadi OS 上有最佳的体验。"
                        )
                        color: Theme.inkMuted
                        font.pointSize: Tokens.pointBodySmall
                        wrapMode: Text.WordWrap
                    }
                }

                VeyraButton {
                    visible: !Store.hasNadiRemote
                    text: root.t("Add Repo", "添加优化源")
                    icon: "add"
                    variant: "filled"
                    onClicked: root.addNadiRemoteRequested()
                }
            }
        }
    }

    // Virtualized Grid
    Item {
        Layout.fillWidth: true
        Layout.fillHeight: true

        GridView {
            id: grid
            anchors.fill: parent
            clip: true
            model: Store.catalogModel

            readonly property int columns: Math.max(1, Math.floor((width + Tokens.spaceMedium) / 340))
            cellWidth: Math.floor((width + Tokens.spaceMedium) / columns)
            cellHeight: 198

            ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }

            delegate: Item {
                required property string canonicalKey
                required property string appName
                required property string appSummary
                required property string iconSource
                required property string fallbackIconName
                required property string primaryOriginLabel
                required property string primaryVersion
                required property bool hasFlatpak
                required property bool hasLinyaps
                required property bool isMultiSource
                required property bool nadiOptimized
                required property bool isInstalled
                required property bool hasUpdate

                width: grid.cellWidth
                height: grid.cellHeight

                AppCard {
                    anchors.fill: parent
                    anchors.rightMargin: Tokens.spaceMedium
                    anchors.bottomMargin: Tokens.spaceMedium
                    canonicalKey: parent.canonicalKey
                    appName: parent.appName
                    appSummary: parent.appSummary
                    iconSource: parent.iconSource
                    fallbackIconName: parent.fallbackIconName
                    primaryOriginLabel: parent.primaryOriginLabel
                    primaryVersion: parent.primaryVersion
                    hasFlatpak: parent.hasFlatpak
                    hasLinyaps: parent.hasLinyaps
                    isMultiSource: parent.isMultiSource
                    nadiOptimized: parent.nadiOptimized
                    isInstalled: parent.isInstalled
                    hasUpdate: parent.hasUpdate
                    onActivated: key => root.openApp(key)
                }
            }
        }

        // Empty state
        ColumnLayout {
            anchors.centerIn: parent
            spacing: Tokens.spaceMedium
            visible: Store.catalogModel.count === 0

            VeyraIcon {
                Layout.alignment: Qt.AlignHCenter
                text: Store.loadingCatalog ? "sync" : "search_off"
                font.pointSize: Tokens.pointIconExtraLarge
                color: Theme.inkMuted
            }
            VeyraText {
                Layout.alignment: Qt.AlignHCenter
                text: Store.loadingCatalog
                    ? root.t("Loading Flatpak & Linyaps catalogs...", "正在索引 Flatpak 与如意玲珑应用目录…")
                    : (Store.catalogModel.sourceFilter === "nadi" && !Store.hasNadiRemote
                        ? root.t("Nadi Optimized repository is not added yet", "尚未接入 Nadi 优化 Flatpak 软件源")
                        : root.t("No matching applications found", "没有找到符合条件的应用"))
                color: Theme.inkMuted
                font.pointSize: Tokens.pointBodyLarge
            }

            VeyraButton {
                Layout.alignment: Qt.AlignHCenter
                visible: Store.catalogModel.sourceFilter === "nadi" && !Store.hasNadiRemote
                text: root.t("Add Nadi Optimized Repo", "前往添加 Nadi 优化源")
                icon: "add"
                variant: "filled"
                onClicked: root.addNadiRemoteRequested()
            }
        }
    }
}
