pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Veyra.UI

ScrollView {
    id: root

    property bool addRemoteDialogOpen: false
    property string newRepoBackend: "flatpak"
    property string newRepoName: ""
    property string newRepoUrl: ""
    property bool newFlatpakUserScope: false

    function t(en: string, zh: string): string {
        return AppBridge.trBi(en, zh);
    }

    function openAddNadiRemote(): void {
        newRepoBackend = "flatpak";
        newRepoName = "nadi";
        newRepoUrl = "https://flatpak.nadios.org/nadi.flatpakrepo";
        newFlatpakUserScope = false;
        addRemoteDialogOpen = true;
    }

    contentWidth: availableWidth
    clip: true

    ColumnLayout {
        width: root.availableWidth
        spacing: Tokens.spaceLarge

        // Maintenance Card
        SectionCard {
            title: root.t("Catalog & Storage Maintenance", "目录刷新与存储维护")
            subtitle: root.t("Synchronize Flatpak AppStream / Linyaps store indexes or remove unused runtimes.", "手动同步 Flatpak AppStream、如意玲珑在线索引，或清理未使用的运行时缓存。")

            RowLayout {
                Layout.fillWidth: true
                spacing: Tokens.spaceMedium

                VeyraButton {
                    text: root.t("Refresh Catalogs & Icons", "刷新软件源与商店索引")
                    icon: "sync"
                    variant: "filled"
                    onClicked: {
                        Store.refreshMetadata();
                        Store.refreshCatalog(true);
                    }
                }

                VeyraButton {
                    text: root.t("Prune Unused Runtimes", "清理未使用依赖")
                    icon: "cleaning_services"
                    variant: "tonal"
                    onClicked: Store.pruneUnused()
                }
            }
        }

        // Flatpak Remotes
        SectionCard {
            title: root.t("Flatpak Remotes", "Flatpak 软件源")
            subtitle: root.t("Configured system and user Flatpak repositories.", "系统及用户级 Flatpak 远程仓库列表。")

            Repeater {
                model: Store.flatpakRemotes
                delegate: StyledRect {
                    id: fpRepoRow
                    required property var modelData
                    Layout.fillWidth: true
                    implicitHeight: fpRowLayout.implicitHeight + Tokens.spaceMedium * 2
                    clip: true
                    radius: Tokens.radiusMedium
                    color: Theme.surfaceHigh

                    RowLayout {
                        id: fpRowLayout
                        anchors.fill: parent
                        anchors.margins: Tokens.spaceMedium
                        spacing: Tokens.spaceMedium

                        ColumnLayout {
                            Layout.fillWidth: true
                            Layout.minimumWidth: 0
                            spacing: 2
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: Tokens.spaceSmall
                                VeyraText {
                                    Layout.fillWidth: true
                                    Layout.minimumWidth: 0
                                    text: String(fpRepoRow.modelData.name || "")
                                    color: Theme.ink
                                    font.pointSize: Tokens.pointTitleSmall
                                    font.weight: Font.DemiBold
                                    elide: Text.ElideRight
                                    maximumLineCount: 1
                                }
                                VeyraBadge {
                                    Layout.fillWidth: false
                                    text: String(fpRepoRow.modelData.scope || "system")
                                    tone: "info"
                                }
                            }
                            VeyraText {
                                Layout.fillWidth: true
                                text: String(fpRepoRow.modelData.url || "")
                                color: Theme.inkMuted
                                font.family: Tokens.fontMono
                                font.pointSize: Tokens.pointLabelSmall
                                elide: Text.ElideRight
                            }
                        }

                        VeyraIconButton {
                            icon: "delete"
                            variant: "outlined"
                            Accessible.name: root.t("Remove Remote", "移除源")
                            ToolTip.visible: hovered
                            ToolTip.text: root.t("Remove Remote", "移除源")
                            onClicked: Store.removeFlatpakRemote(
                                String(fpRepoRow.modelData.name),
                                fpRepoRow.modelData.scope === "user"
                            )
                        }
                    }
                }
            }

            VeyraButton {
                text: root.t("Add Flatpak Remote", "添加 Flatpak 源")
                icon: "add"
                variant: "outlined"
                onClicked: {
                    root.newRepoBackend = "flatpak";
                    root.newRepoName = "";
                    root.newRepoUrl = "";
                    root.newFlatpakUserScope = false;
                    root.addRemoteDialogOpen = true;
                }
            }
        }

        // Linyaps Repositories
        SectionCard {
            title: root.t("Linyaps Repositories", "如意玲珑仓库源")
            subtitle: root.t("Configured Linyaps (ll-cli) remote repositories.", "当前配置的如意玲珑软件源列表。")

            Repeater {
                model: Store.linyapsRepos
                delegate: StyledRect {
                    id: llRepoRow
                    required property var modelData
                    Layout.fillWidth: true
                    implicitHeight: llRowLayout.implicitHeight + Tokens.spaceMedium * 2
                    clip: true
                    radius: Tokens.radiusMedium
                    color: Theme.surfaceHigh

                    RowLayout {
                        id: llRowLayout
                        anchors.fill: parent
                        anchors.margins: Tokens.spaceMedium
                        spacing: Tokens.spaceMedium

                        ColumnLayout {
                            Layout.fillWidth: true
                            Layout.minimumWidth: 0
                            spacing: 2
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: Tokens.spaceSmall
                                VeyraText {
                                    Layout.fillWidth: true
                                    Layout.minimumWidth: 0
                                    text: String(llRepoRow.modelData.name || "")
                                    color: Theme.ink
                                    font.pointSize: Tokens.pointTitleSmall
                                    font.weight: Font.DemiBold
                                    elide: Text.ElideRight
                                    maximumLineCount: 1
                                }
                                VeyraBadge {
                                    Layout.fillWidth: false
                                    visible: Boolean(llRepoRow.modelData.isDefault)
                                    text: root.t("Default", "默认")
                                    tone: "success"
                                }
                            }
                            VeyraText {
                                Layout.fillWidth: true
                                text: String(llRepoRow.modelData.url || "")
                                color: Theme.inkMuted
                                font.family: Tokens.fontMono
                                font.pointSize: Tokens.pointLabelSmall
                                elide: Text.ElideRight
                            }
                        }

                        VeyraIconButton {
                            visible: !llRepoRow.modelData.isDefault
                            icon: "delete"
                            variant: "outlined"
                            Accessible.name: root.t("Remove Repo", "移除源")
                            ToolTip.visible: hovered
                            ToolTip.text: root.t("Remove Repo", "移除源")
                            onClicked: Store.removeLinyapsRepo(String(llRepoRow.modelData.name))
                        }
                    }
                }
            }

            VeyraButton {
                text: root.t("Add Linyaps Repository", "添加玲珑源")
                icon: "add"
                variant: "outlined"
                onClicked: {
                    root.newRepoBackend = "linyaps";
                    root.newRepoName = "";
                    root.newRepoUrl = "";
                    root.addRemoteDialogOpen = true;
                }
            }
        }

        // Inline Add Repository Dialog Card
        SectionCard {
            visible: root.addRemoteDialogOpen
            title: root.newRepoBackend === "linyaps"
                ? root.t("Add Linyaps Repository", "添加如意玲珑仓库")
                : root.t("Add Flatpak Remote", "添加 Flatpak 远程仓库")

            ColumnLayout {
                Layout.fillWidth: true
                spacing: Tokens.spaceSmall

                VeyraTextField {
                    Layout.fillWidth: true
                    placeholderText: root.t("Repository Name (e.g. flathub)", "仓库名称（例如 flathub）")
                    text: root.newRepoName
                    onTextChanged: root.newRepoName = text
                }

                VeyraTextField {
                    Layout.fillWidth: true
                    placeholderText: root.newRepoBackend === "linyaps"
                        ? "https://mirror-repo-linglong.deepin.com"
                        : "https://dl.flathub.org/repo/flathub.flatpakrepo"
                    text: root.newRepoUrl
                    onTextChanged: root.newRepoUrl = text
                }

                RowLayout {
                    visible: root.newRepoBackend === "flatpak"
                    spacing: Tokens.spaceMedium
                    VeyraText {
                        text: root.t("User-only installation (--user)", "仅当前用户作用域 (--user)")
                        color: Theme.ink
                        font.pointSize: Tokens.pointBodySmall
                        Layout.fillWidth: true
                    }
                    VeyraSwitch {
                        checked: root.newFlatpakUserScope
                        onToggled: val => { root.newFlatpakUserScope = val; }
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    Item { Layout.fillWidth: true }
                    VeyraButton {
                        text: root.t("Cancel", "取消")
                        variant: "outlined"
                        onClicked: root.addRemoteDialogOpen = false
                    }
                    VeyraButton {
                        text: root.t("Add", "确认添加")
                        variant: "filled"
                        enabled: root.newRepoName.trim().length > 0 && root.newRepoUrl.trim().length > 0
                        onClicked: {
                            if (root.newRepoBackend === "linyaps")
                                Store.addLinyapsRepo(root.newRepoName, root.newRepoUrl);
                            else
                                Store.addFlatpakRemote(root.newRepoName, root.newRepoUrl, root.newFlatpakUserScope);
                            root.addRemoteDialogOpen = false;
                        }
                    }
                }
            }
        }

        Item { height: Tokens.spaceLarge }
    }
}
