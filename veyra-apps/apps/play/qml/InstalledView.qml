pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Veyra.UI

ColumnLayout {
    id: root

    property string sourceFilter: "all"
    property string filterText: ""
    property var rows: []
    property var pendingUninstall: null

    signal openApp(string canonicalKey)

    function t(en: string, zh: string): string {
        return AppBridge.trBi(en, zh);
    }

    function reload(): void {
        rows = Store.installedOfferRows(sourceFilter, filterText);
    }

    Connections {
        target: Store
        function onCatalogUpdated(): void {
            root.reload();
        }
    }

    onSourceFilterChanged: reload()
    onFilterTextChanged: reload()
    Component.onCompleted: reload()

    spacing: Tokens.spaceMedium

    RowLayout {
        Layout.fillWidth: true
        spacing: Tokens.spaceMedium

        VeyraSelect {
            currentValue: root.sourceFilter
            model: [
                { label: root.t("All", "全部") + " (" + Store.installedCount + ")", value: "all" },
                { label: "Flatpak", value: "flatpak" },
                { label: root.t("Linyaps", "如意玲珑"), value: "linyaps" }
            ]
            onSelected: val => { root.sourceFilter = String(val); }
        }

        VeyraTextField {
            Layout.fillWidth: true
            placeholderText: root.t("Filter installed apps...", "筛选已安装应用…")
            onTextChanged: root.filterText = text
        }

        VeyraButton {
            text: root.t("Prune Runtimes", "清理未使用运行时")
            icon: "cleaning_services"
            variant: "outlined"
            onClicked: Store.pruneUnused()
        }
    }

    ListView {
        Layout.fillWidth: true
        Layout.fillHeight: true
        clip: true
        spacing: Tokens.spaceSmall
        model: root.rows

        ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }

        delegate: StyledRect {
            id: rowCard
            required property var modelData

            width: ListView.view.width
            implicitHeight: rowLayout.implicitHeight + Tokens.spaceMedium * 2
            clip: true
            radius: Tokens.radiusLarge
            color: Theme.surfaceContainer
            border.width: 1
            border.color: Theme.outlineVariant

            RowLayout {
                id: rowLayout
                anchors.fill: parent
                anchors.margins: Tokens.spaceMedium
                spacing: Tokens.spaceMedium

                AppIcon {
                    iconSource: String(rowCard.modelData.iconSource || "")
                    fallbackIconName: String(rowCard.modelData.fallbackIconName || "")
                    appName: String(rowCard.modelData.appName || "")
                    size: 48
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    spacing: 3

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: Tokens.spaceSmall
                        VeyraText {
                            Layout.fillWidth: true
                            Layout.minimumWidth: 0
                            text: String(rowCard.modelData.appName || "")
                            color: Theme.ink
                            font.pointSize: Tokens.pointTitleSmall
                            font.weight: Font.DemiBold
                            elide: Text.ElideRight
                            maximumLineCount: 1
                        }
                        VeyraBadge {
                            Layout.fillWidth: false
                            text: String(rowCard.modelData.originLabel || "")
                            tone: String(rowCard.modelData.originLabel || "").indexOf("Nadi") >= 0
                                ? "success"
                                : (rowCard.modelData.backend === "linyaps" ? "neutral" : "info")
                        }
                        VeyraBadge {
                            Layout.fillWidth: false
                            visible: Boolean(rowCard.modelData.hasUpdate)
                            text: root.t("Update", "可更新")
                            tone: "warning"
                        }
                    }

                    VeyraText {
                        Layout.fillWidth: true
                        text: String(rowCard.modelData.appId || "")
                            + (rowCard.modelData.effectiveVersion ? (" · " + rowCard.modelData.effectiveVersion) : "")
                            + (rowCard.modelData.sizeText ? (" · " + rowCard.modelData.sizeText) : "")
                        color: Theme.inkMuted
                        font.pointSize: Tokens.pointLabelSmall
                        elide: Text.ElideRight
                    }
                }

                VeyraButton {
                    text: root.t("Open", "打开")
                    icon: "play_arrow"
                    variant: "filled"
                    onClicked: Store.launchOffer(
                        String(rowCard.modelData.backend),
                        String(rowCard.modelData.appId),
                        String(rowCard.modelData.installation || "")
                    )
                }

                VeyraButton {
                    visible: Boolean(rowCard.modelData.hasUpdate)
                    text: root.t("Update", "更新")
                    icon: "upgrade"
                    variant: "tonal"
                    onClicked: {
                        const d = rowCard.modelData;
                        Store.updateOffer(d.backend, d.origin, d.appId, d.appName, d.installation);
                    }
                }

                VeyraButton {
                    text: root.t("Details", "详情")
                    variant: "outlined"
                    onClicked: root.openApp(String(rowCard.modelData.canonicalKey))
                }

                VeyraIconButton {
                    icon: "delete"
                    variant: "outlined"
                    Accessible.name: root.t("Uninstall", "卸载")
                    ToolTip.visible: hovered
                    ToolTip.text: root.t("Uninstall", "卸载")
                    onClicked: root.pendingUninstall = rowCard.modelData
                }
            }
        }
    }

    // Confirm Uninstall
    Rectangle {
        visible: root.pendingUninstall !== null
        Layout.fillWidth: true
        implicitHeight: visible ? 68 : 0
        radius: Tokens.radiusLarge
        color: Theme.errorContainer

        RowLayout {
            anchors.fill: parent
            anchors.margins: Tokens.spaceMedium
            spacing: Tokens.spaceMedium

            VeyraText {
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                text: root.pendingUninstall
                    ? (root.t("Confirm uninstall ", "确认卸载 ") + root.pendingUninstall.appName + " (" + root.pendingUninstall.originLabel + ")？")
                    : ""
                color: Theme.errorContainerInk
                font.pointSize: Tokens.pointBodyMedium
                font.weight: Font.Medium
                wrapMode: Text.WordWrap
                maximumLineCount: 2
                elide: Text.ElideRight
            }

            VeyraButton {
                text: root.t("Cancel", "取消")
                variant: "outlined"
                onClicked: root.pendingUninstall = null
            }
            VeyraButton {
                text: root.t("Uninstall", "确认卸载")
                variant: "filled"
                onClicked: {
                    const d = root.pendingUninstall;
                    root.pendingUninstall = null;
                    if (d)
                        Store.uninstallOffer(d.backend, d.origin, d.appId, d.appName, d.installation);
                }
            }
        }
    }
}
