pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Veyra.UI

ColumnLayout {
    id: root

    property var rows: []

    signal openApp(string canonicalKey)

    function t(en: string, zh: string): string {
        return AppBridge.trBi(en, zh);
    }

    function reload(): void {
        rows = Store.updateOfferRows();
    }

    Connections {
        target: Store
        function onCatalogUpdated(): void {
            root.reload();
        }
    }
    Component.onCompleted: reload()

    spacing: Tokens.spaceMedium

    StyledRect {
        Layout.fillWidth: true
        radius: Tokens.radiusLarge
        color: Theme.surfaceContainer
        border.width: 1
        border.color: Theme.outlineVariant
        implicitHeight: hdrRow.implicitHeight + Tokens.spaceLarge * 2

        RowLayout {
            id: hdrRow
            anchors.fill: parent
            anchors.margins: Tokens.spaceLarge
            spacing: Tokens.spaceMedium

            ColumnLayout {
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                spacing: 4
                VeyraText {
                    Layout.fillWidth: true
                    text: root.rows.length > 0
                        ? (root.rows.length + " " + root.t("Updates Available", "个应用有新版本可用"))
                        : root.t("All Applications Up to Date", "所有应用均已是最新版本")
                    color: Theme.ink
                    font.pointSize: Tokens.pointTitleMedium
                    font.weight: Font.Bold
                    wrapMode: Text.WordWrap
                }
                VeyraText {
                    Layout.fillWidth: true
                    text: Store.checkingUpdates
                        ? root.t("Checking Flatpak & Linyaps repositories...", "正在检查 Flatpak 与如意玲珑更新…")
                        : root.t("Keep installed applications across Flatpak and Linyaps current.", "同步检测 Flatpak 远程仓库与如意玲珑应用更新。")
                    color: Theme.inkMuted
                    font.pointSize: Tokens.pointBodySmall
                    wrapMode: Text.WordWrap
                }
            }

            VeyraButton {
                text: Store.checkingUpdates ? root.t("Checking...", "检查中…") : root.t("Check for Updates", "检查更新")
                icon: "refresh"
                enabled: !Store.checkingUpdates
                variant: "tonal"
                onClicked: Store.checkUpdates()
            }

            VeyraButton {
                visible: root.rows.length > 0
                text: root.t("Update All", "全部更新")
                icon: "system_update_alt"
                variant: "filled"
                onClicked: Store.updateAll()
            }
        }
    }

    Item {
        Layout.fillWidth: true
        Layout.fillHeight: true

        ListView {
            anchors.fill: parent
            clip: true
            spacing: Tokens.spaceSmall
            model: root.rows
            visible: root.rows.length > 0

            ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }

            delegate: StyledRect {
                id: updCard
                required property var modelData

                width: ListView.view.width
                implicitHeight: updRow.implicitHeight + Tokens.spaceMedium * 2
                clip: true
                radius: Tokens.radiusLarge
                color: Theme.surfaceContainer
                border.width: 1
                border.color: Theme.outlineVariant

                RowLayout {
                    id: updRow
                    anchors.fill: parent
                    anchors.margins: Tokens.spaceMedium
                    spacing: Tokens.spaceMedium

                    AppIcon {
                        iconSource: String(updCard.modelData.iconSource || "")
                        fallbackIconName: String(updCard.modelData.fallbackIconName || "")
                        appName: String(updCard.modelData.appName || "")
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
                                text: String(updCard.modelData.appName || "")
                                color: Theme.ink
                                font.pointSize: Tokens.pointTitleSmall
                                font.weight: Font.DemiBold
                                elide: Text.ElideRight
                                maximumLineCount: 1
                            }
                            VeyraBadge {
                                Layout.fillWidth: false
                                text: String(updCard.modelData.originLabel || "")
                                tone: String(updCard.modelData.originLabel || "").indexOf("Nadi") >= 0
                                    ? "success"
                                    : (updCard.modelData.backend === "linyaps" ? "neutral" : "info")
                            }
                        }

                        VeyraText {
                            Layout.fillWidth: true
                            text: String(updCard.modelData.appId || "") + " · "
                                + String(updCard.modelData.effectiveVersion || "")
                            color: Theme.inkMuted
                            font.pointSize: Tokens.pointBodySmall
                            elide: Text.ElideRight
                        }
                    }

                    VeyraButton {
                        text: root.t("Details", "详情")
                        variant: "outlined"
                        onClicked: root.openApp(String(updCard.modelData.canonicalKey))
                    }

                    VeyraButton {
                        text: root.t("Update", "更新")
                        icon: "upgrade"
                        variant: "filled"
                        onClicked: {
                            const d = updCard.modelData;
                            Store.updateOffer(d.backend, d.origin, d.appId, d.appName, d.installation);
                        }
                    }
                }
            }
        }

        ColumnLayout {
            anchors.centerIn: parent
            spacing: Tokens.spaceMedium
            visible: root.rows.length === 0

            VeyraIcon {
                Layout.alignment: Qt.AlignHCenter
                text: "check_circle"
                font.pointSize: Tokens.pointIconExtraLarge
                color: Theme.success
            }
            VeyraText {
                Layout.alignment: Qt.AlignHCenter
                text: root.t("Everything looks up to date", "当前暂无需要更新的应用")
                color: Theme.inkMuted
                font.pointSize: Tokens.pointBodyLarge
            }
        }
    }
}
