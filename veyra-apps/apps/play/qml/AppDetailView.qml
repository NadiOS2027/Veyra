pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Veyra.UI

Item {
    id: root

    property string canonicalKey: ""
    property var appData: ({})
    property int selectedOfferIndex: 0
    property string permissionsText: ""
    property bool loadingPermissions: false
    property bool confirmUninstallOpen: false
    property string lightboxUrl: ""

    signal backRequested()

    function t(en: string, zh: string): string {
        return AppBridge.trBi(en, zh);
    }

    function reloadDetails(resetSelection: bool): void {
        if (canonicalKey.length === 0)
            return;
        const details = Store.appDetails(canonicalKey);
        appData = details;
        const offers = details.offers || [];
        if (resetSelection || selectedOfferIndex < 0 || selectedOfferIndex >= offers.length) {
            selectedOfferIndex = Number(details.preferredOfferIndex || 0);
            if (selectedOfferIndex < 0 || selectedOfferIndex >= offers.length)
                selectedOfferIndex = 0;
        }
        requestPermissionsForSelection();
    }

    function currentOffer(): var {
        const offers = appData.offers || [];
        if (selectedOfferIndex >= 0 && selectedOfferIndex < offers.length)
            return offers[selectedOfferIndex];
        return null;
    }

    function requestPermissionsForSelection(): void {
        const offer = currentOffer();
        if (!offer) {
            permissionsText = "";
            return;
        }
        loadingPermissions = true;
        permissionsText = "";
        Store.inspectPermissions(String(offer.backend), String(offer.appId));
    }

    onCanonicalKeyChanged: reloadDetails(true)

    Connections {
        target: Store
        function onCatalogUpdated(): void {
            if (root.canonicalKey.length > 0)
                root.reloadDetails(false);
        }
        function onPermissionsLoaded(backend: string, appId: string, text: string): void {
            const offer = root.currentOffer();
            if (offer && offer.backend === backend && offer.appId === appId) {
                root.loadingPermissions = false;
                root.permissionsText = text;
            }
        }
    }

    readonly property var activeOffer: {
        const offers = appData.offers || [];
        return (selectedOfferIndex >= 0 && selectedOfferIndex < offers.length) ? offers[selectedOfferIndex] : null;
    }
    readonly property var activeTask: {
        // Trigger re-evaluation on tasksChanged via Store.tasks reference
        const _tick = Store.tasks.length;
        return activeOffer ? Store.taskForSourceKey(String(activeOffer.sourceKey)) : ({});
    }
    readonly property bool taskRunning: activeTask && activeTask.taskId !== undefined

    ScrollView {
        id: detailScroll
        anchors.fill: parent
        contentWidth: availableWidth
        clip: true

        ColumnLayout {
            width: detailScroll.availableWidth
            spacing: Tokens.spaceLarge

            // Back Bar
            RowLayout {
                Layout.fillWidth: true
                spacing: Tokens.spaceMedium

                VeyraButton {
                    text: root.t("Back", "返回")
                    icon: "arrow_back"
                    variant: "tonal"
                    onClicked: root.backRequested()
                }

                Item { Layout.fillWidth: true }

                VeyraButton {
                    visible: String(root.appData.homepage || "").length > 0
                    text: root.t("Website", "官方网站")
                    icon: "open_in_new"
                    variant: "outlined"
                    onClicked: Store.openExternalUrl(String(root.appData.homepage))
                }
            }

            // Header Card
            StyledRect {
                Layout.fillWidth: true
                radius: Tokens.radiusExtraLarge
                color: Theme.surfaceContainer
                border.width: 1
                border.color: Theme.outlineVariant
                implicitHeight: headerCol.implicitHeight + Tokens.spaceLarge * 2

                ColumnLayout {
                    id: headerCol
                    anchors.fill: parent
                    anchors.margins: Tokens.spaceLarge
                    spacing: Tokens.spaceLarge

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: Tokens.spaceLarge

                        AppIcon {
                            iconSource: String(root.appData.iconSource || "")
                            fallbackIconName: String(root.appData.fallbackIconName || "")
                            appName: String(root.appData.name || "")
                            size: 88
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            Layout.minimumWidth: 0
                            spacing: Tokens.spaceExtraSmall

                            VeyraText {
                                Layout.fillWidth: true
                                text: String(root.appData.name || root.canonicalKey)
                                color: Theme.ink
                                font.pointSize: Tokens.pointTitleLarge
                                font.weight: Font.Bold
                                wrapMode: Text.WordWrap
                            }

                            VeyraText {
                                Layout.fillWidth: true
                                visible: String(root.appData.summary || "").length > 0
                                text: String(root.appData.summary || "")
                                color: Theme.inkMuted
                                font.pointSize: Tokens.pointBodyMedium
                                wrapMode: Text.WordWrap
                            }

                            Flow {
                                Layout.fillWidth: true
                                Layout.topMargin: Tokens.spaceExtraSmall
                                spacing: Tokens.spaceSmall

                                VeyraBadge {
                                    visible: String(root.appData.developer || "").length > 0
                                    text: String(root.appData.developer || "")
                                    tone: "neutral"
                                }
                                VeyraBadge {
                                    visible: String(root.appData.license || "").length > 0
                                    text: String(root.appData.license || "")
                                    tone: "info"
                                }
                                VeyraBadge {
                                    visible: Boolean(root.appData.isNadiOptimized)
                                    text: root.t("Optimized for Nadi OS", "专为 Nadi OS 优化")
                                    tone: "success"
                                }
                                VeyraBadge {
                                    visible: Boolean(root.appData.isMultiSource)
                                    text: root.t("Multi-Source Available", "支持切换多来源")
                                    tone: "success"
                                }
                            }
                        }
                    }

                    // Primary Actions & Active Progress for Selected Offer
                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: Tokens.spaceSmall
                        visible: root.activeOffer !== null

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: Tokens.spaceMedium

                            VeyraButton {
                                visible: Boolean(root.activeOffer && !root.activeOffer.installed)
                                enabled: !root.taskRunning
                                text: root.t("Install", "安装")
                                    + (root.activeOffer && root.activeOffer.sizeText ? (" · " + root.activeOffer.sizeText) : "")
                                icon: "download"
                                variant: "filled"
                                onClicked: {
                                    const o = root.activeOffer;
                                    Store.installOffer(o.backend, o.origin, o.appId, String(root.appData.name), o.installation);
                                }
                            }

                            VeyraButton {
                                visible: Boolean(root.activeOffer && root.activeOffer.installed)
                                text: root.t("Open", "打开")
                                icon: "play_arrow"
                                variant: "filled"
                                onClicked: {
                                    const o = root.activeOffer;
                                    Store.launchOffer(o.backend, o.appId, String(o.installation || ""));
                                }
                            }

                            VeyraButton {
                                visible: Boolean(root.activeOffer && root.activeOffer.installed && root.activeOffer.hasUpdate)
                                enabled: !root.taskRunning
                                text: root.t("Update to ", "更新至 ") + String(root.activeOffer ? root.activeOffer.availableVersion : "")
                                icon: "upgrade"
                                variant: "tonal"
                                onClicked: {
                                    const o = root.activeOffer;
                                    Store.updateOffer(o.backend, o.origin, o.appId, String(root.appData.name), o.installation);
                                }
                            }

                            VeyraButton {
                                visible: Boolean(root.activeOffer && root.activeOffer.installed)
                                enabled: !root.taskRunning
                                text: root.t("Uninstall", "卸载")
                                icon: "delete"
                                variant: "outlined"
                                onClicked: root.confirmUninstallOpen = true
                            }

                            Item { Layout.fillWidth: true }

                            VeyraText {
                                visible: root.activeOffer !== null
                                Layout.minimumWidth: 0
                                Layout.maximumWidth: 260
                                elide: Text.ElideRight
                                maximumLineCount: 1
                                text: root.activeOffer ? (root.activeOffer.originLabel + " · " + root.activeOffer.effectiveVersion) : ""
                                color: Theme.inkMuted
                                font.pointSize: Tokens.pointBodySmall
                            }
                        }

                        // Inline progress bar when task is queued or running for selected source
                        StyledRect {
                            visible: root.taskRunning
                            Layout.fillWidth: true
                            radius: Tokens.radiusMedium
                            color: Theme.surfaceHigh
                            implicitHeight: taskRow.implicitHeight + Tokens.spaceMedium * 2

                            RowLayout {
                                id: taskRow
                                anchors.fill: parent
                                anchors.margins: Tokens.spaceMedium
                                spacing: Tokens.spaceMedium

                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 6
                                    RowLayout {
                                        Layout.fillWidth: true
                                        VeyraText {
                                            Layout.fillWidth: true
                                            text: root.activeTask ? String(root.activeTask.statusText || "") : ""
                                            color: Theme.ink
                                            font.pointSize: Tokens.pointBodySmall
                                            elide: Text.ElideRight
                                        }
                                        VeyraText {
                                            visible: root.activeTask && root.activeTask.progress >= 0
                                            text: (root.activeTask ? root.activeTask.progress : 0) + "%"
                                            color: Theme.primary
                                            font.pointSize: Tokens.pointLabelMedium
                                            font.weight: Font.Bold
                                        }
                                    }
                                    Rectangle {
                                        Layout.fillWidth: true
                                        height: 6
                                        radius: 3
                                        color: Theme.surfaceHighest
                                        Rectangle {
                                            readonly property real ratio: root.activeTask && root.activeTask.progress >= 0
                                                ? Math.max(0.05, Math.min(1.0, root.activeTask.progress / 100.0))
                                                : 0.35
                                            width: parent.width * ratio
                                            height: parent.height
                                            radius: 3
                                            color: Theme.primary
                                        }
                                    }
                                }

                                VeyraButton {
                                    text: root.t("Cancel", "取消")
                                    variant: "outlined"
                                    onClicked: {
                                        if (root.activeTask && root.activeTask.taskId)
                                            Store.cancelTask(String(root.activeTask.taskId));
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // Nadi OS Optimization Details Banner
            StyledRect {
                visible: Boolean(root.activeOffer && root.activeOffer.nadiOptimized)
                Layout.fillWidth: true
                radius: Tokens.radiusLarge
                color: Theme.withAlpha(Theme.successContainer, 0.55)
                border.width: 1
                border.color: Theme.withAlpha(Theme.success, 0.5)
                implicitHeight: nadiDetailCol.implicitHeight + Tokens.spaceLarge * 2

                ColumnLayout {
                    id: nadiDetailCol
                    anchors.fill: parent
                    anchors.margins: Tokens.spaceLarge
                    spacing: Tokens.spaceSmall

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: Tokens.spaceSmall

                        VeyraIcon {
                            text: "auto_awesome"
                            color: Theme.success
                            font.pointSize: Tokens.pointIconMedium
                        }
                        VeyraText {
                            text: root.t("Nadi OS Optimization Active", "已启用 Nadi OS 专属优化适配")
                            color: Theme.ink
                            font.pointSize: Tokens.pointTitleSmall
                            font.weight: Font.Bold
                            Layout.fillWidth: true
                        }
                    }

                    VeyraText {
                        Layout.fillWidth: true
                        text: {
                            const note = root.activeOffer && root.activeOffer.nadiNote
                                ? String(root.activeOffer.nadiNote)
                                : "";
                            if (note.length > 0)
                                return note;
                            return root.t(
                                "Packaged with Nadi OS defaults (native Wayland, fcitx5 input method, HiDPI & tray fixes).",
                                "来自 Nadi 专属优化源：默认注入原生 Wayland、fcitx5 输入法、HiDPI 缩放与托盘图标适配。"
                            );
                        }
                        color: Theme.inkMuted
                        font.pointSize: Tokens.pointBodySmall
                        wrapMode: Text.WordWrap
                    }

                    Flow {
                        Layout.fillWidth: true
                        visible: Boolean(root.activeOffer && (root.activeOffer.nadiTags || []).length > 0)
                        spacing: Tokens.spaceSmall

                        Repeater {
                            model: root.activeOffer ? (root.activeOffer.nadiTags || []) : []
                            delegate: VeyraBadge {
                                required property string modelData
                                text: modelData
                                tone: "success"
                            }
                        }
                    }
                }
            }

            // Source Selector Card (Critical requirement: choose between Flatpak remotes & Linyaps)
            SectionCard {
                title: root.t("Package Sources", "应用来源选择")
                subtitle: (root.appData.offers || []).length > 1
                    ? root.t("This app is available from multiple sources. Select one to inspect, install, or manage independently.", "该应用在多个软件源中均可获取，点击即可切换当前安装与管理的来源。")
                    : root.t("Distribution channel and package source for this application.", "该应用的当前打包格式与软件仓库来源。")

                Flow {
                    Layout.fillWidth: true
                    spacing: Tokens.spaceMedium

                    Repeater {
                        model: root.appData.offers || []

                        delegate: StyledRect {
                            id: offerCard
                            required property var modelData
                            required property int index
                            readonly property bool selected: root.selectedOfferIndex === index

                            width: Math.max(268, Math.min(360, (parent.width - Tokens.spaceMedium) / 2))
                            implicitHeight: offerCol.implicitHeight + Tokens.spaceMedium * 2
                            clip: true
                            radius: Tokens.radiusLarge
                            color: selected ? Theme.withAlpha(Theme.primaryContainer, 0.5) : Theme.surfaceHigh
                            border.width: selected ? 2 : 1
                            border.color: selected ? Theme.primary : Theme.outlineVariant

                            ColumnLayout {
                                id: offerCol
                                anchors.fill: parent
                                anchors.margins: Tokens.spaceMedium
                                spacing: Tokens.spaceExtraSmall

                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: Tokens.spaceSmall

                                    VeyraIcon {
                                        text: offerCard.modelData.backend === "linyaps" ? "deployed_code" : "inventory_2"
                                        color: offerCard.selected ? Theme.primary : Theme.inkMuted
                                        font.pointSize: Tokens.pointIconMedium
                                    }

                                    VeyraText {
                                        Layout.fillWidth: true
                                        Layout.minimumWidth: 0
                                        text: String(offerCard.modelData.originLabel || "")
                                        color: Theme.ink
                                        font.pointSize: Tokens.pointTitleSmall
                                        font.weight: Font.DemiBold
                                        elide: Text.ElideRight
                                        maximumLineCount: 1
                                    }

                                    VeyraBadge {
                                        Layout.fillWidth: false
                                        visible: Boolean(offerCard.modelData.nadiOptimized)
                                            && String(offerCard.modelData.originLabel || "").indexOf("Nadi") < 0
                                        text: root.t("Nadi", "Nadi 优化")
                                        tone: "success"
                                    }
                                    VeyraBadge {
                                        Layout.fillWidth: false
                                        visible: Boolean(offerCard.modelData.hasUpdate)
                                        text: root.t("Update", "可更新")
                                        tone: "warning"
                                    }
                                    VeyraBadge {
                                        Layout.fillWidth: false
                                        visible: !offerCard.modelData.hasUpdate && Boolean(offerCard.modelData.installed)
                                        text: root.t("Installed", "已安装")
                                        tone: "success"
                                    }
                                }

                                VeyraText {
                                    Layout.fillWidth: true
                                    text: "ID: " + String(offerCard.modelData.appId || "")
                                    color: Theme.inkMuted
                                    font.family: Tokens.fontMono
                                    font.pointSize: Tokens.pointLabelSmall
                                    elide: Text.ElideRight
                                }

                                RowLayout {
                                    Layout.fillWidth: true
                                    VeyraText {
                                        text: root.t("Version: ", "版本: ") + (String(offerCard.modelData.effectiveVersion || "").length > 0 ? offerCard.modelData.effectiveVersion : "-")
                                        color: Theme.ink
                                        font.pointSize: Tokens.pointBodySmall
                                        Layout.fillWidth: true
                                        elide: Text.ElideRight
                                    }
                                    VeyraText {
                                        visible: String(offerCard.modelData.sizeText || "").length > 0
                                        text: String(offerCard.modelData.sizeText || "")
                                        color: Theme.inkMuted
                                        font.pointSize: Tokens.pointLabelSmall
                                    }
                                }
                            }

                            StateLayer {
                                radius: offerCard.radius
                                color: Theme.primary
                                onClicked: mouse => {
                                    if (mouse.button === Qt.LeftButton) {
                                        root.selectedOfferIndex = offerCard.index;
                                        root.requestPermissionsForSelection();
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // Screenshots Carousel
            SectionCard {
                visible: (root.appData.screenshots || []).length > 0
                title: root.t("Screenshots", "应用截图")

                Flickable {
                    Layout.fillWidth: true
                    implicitHeight: 220
                    contentWidth: shotRow.implicitWidth
                    clip: true

                    RowLayout {
                        id: shotRow
                        spacing: Tokens.spaceMedium

                        Repeater {
                            model: root.appData.screenshots || []
                            delegate: StyledRect {
                                id: shotFrame
                                required property string modelData
                                implicitWidth: 340
                                implicitHeight: 210
                                radius: Tokens.radiusMedium
                                color: Theme.surfaceLowest
                                border.width: 1
                                border.color: Theme.outlineVariant
                                clip: true

                                Image {
                                    anchors.fill: parent
                                    asynchronous: true
                                    fillMode: Image.PreserveAspectCrop
                                    source: shotFrame.modelData
                                }

                                StateLayer {
                                    radius: shotFrame.radius
                                    color: Theme.ink
                                    onClicked: mouse => {
                                        if (mouse.button === Qt.LeftButton)
                                            root.lightboxUrl = shotFrame.modelData;
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // About / Description
            SectionCard {
                visible: String(root.appData.description || "").length > 0
                title: root.t("About this app", "应用介绍")

                VeyraText {
                    Layout.fillWidth: true
                    text: String(root.appData.description || "")
                    color: Theme.ink
                    font.pointSize: Tokens.pointBodyMedium
                    lineHeight: 1.45
                    wrapMode: Text.WordWrap
                }
            }

            // Metadata & Permissions
            SectionCard {
                title: root.t("Package Details & Sandbox Permissions", "包详情与沙箱权限")

                GridLayout {
                    Layout.fillWidth: true
                    columns: 2
                    columnSpacing: Tokens.spaceLarge
                    rowSpacing: Tokens.spaceSmall

                    VeyraText { text: root.t("Backend & Origin", "打包源与仓库"); color: Theme.inkMuted; font.pointSize: Tokens.pointBodySmall }
                    VeyraText { text: root.activeOffer ? root.activeOffer.originLabel : "-"; color: Theme.ink; font.pointSize: Tokens.pointBodySmall; Layout.fillWidth: true; Layout.minimumWidth: 0; elide: Text.ElideRight; maximumLineCount: 1 }

                    VeyraText { text: root.t("Package ID", "应用标识"); color: Theme.inkMuted; font.pointSize: Tokens.pointBodySmall }
                    VeyraText { text: root.activeOffer ? root.activeOffer.appId : "-"; color: Theme.ink; font.family: Tokens.fontMono; font.pointSize: Tokens.pointBodySmall; Layout.fillWidth: true; Layout.minimumWidth: 0; elide: Text.ElideRight; maximumLineCount: 1 }

                    VeyraText { text: root.t("Runtime / Base", "运行时 / 基线"); color: Theme.inkMuted; font.pointSize: Tokens.pointBodySmall }
                    VeyraText {
                        text: root.activeOffer && String(root.activeOffer.runtimeInfo || "").length > 0
                            ? String(root.activeOffer.runtimeInfo)
                            : (root.activeOffer && String(root.activeOffer.branch || "").length > 0 ? String(root.activeOffer.branch) : "-")
                        color: Theme.ink
                        font.pointSize: Tokens.pointBodySmall
                        Layout.fillWidth: true
                        elide: Text.ElideRight
                    }
                }

                StyledRect {
                    Layout.fillWidth: true
                    Layout.topMargin: Tokens.spaceSmall
                    radius: Tokens.radiusMedium
                    color: Theme.surfaceLowest
                    border.width: 1
                    border.color: Theme.outlineVariant
                    implicitHeight: permText.implicitHeight + Tokens.spaceMedium * 2

                    VeyraText {
                        id: permText
                        anchors.fill: parent
                        anchors.margins: Tokens.spaceMedium
                        text: root.loadingPermissions
                            ? root.t("Inspecting sandbox permissions...", "正在查询沙箱元数据与权限…")
                            : (root.permissionsText.length > 0 ? root.permissionsText : root.t("No extra permissions metadata reported.", "暂无额外权限详情。"))
                        color: Theme.inkMuted
                        font.family: Tokens.fontMono
                        font.pointSize: Tokens.pointLabelSmall
                        wrapMode: Text.WordWrap
                    }
                }
            }

            Item { height: Tokens.spaceLarge }
        }
    }

    // Confirm uninstall modal
    Rectangle {
        visible: root.confirmUninstallOpen
        anchors.fill: parent
        color: Theme.withAlpha(Theme.scrim, 0.55)
        z: 20

        MouseArea { anchors.fill: parent; onClicked: root.confirmUninstallOpen = false }

        StyledRect {
            anchors.centerIn: parent
            width: Math.min(440, parent.width - 48)
            radius: Tokens.radiusExtraLarge
            color: Theme.surfaceContainer
            border.width: 1
            border.color: Theme.outlineVariant
            implicitHeight: confirmCol.implicitHeight + Tokens.spaceLarge * 2

            ColumnLayout {
                id: confirmCol
                anchors.fill: parent
                anchors.margins: Tokens.spaceLarge
                spacing: Tokens.spaceMedium

                VeyraText {
                    text: root.t("Confirm Uninstall", "确认卸载应用")
                    color: Theme.ink
                    font.pointSize: Tokens.pointTitleMedium
                    font.weight: Font.Bold
                }
                VeyraText {
                    Layout.fillWidth: true
                    text: root.t("Remove ", "确定要从 ")
                        + (root.activeOffer ? root.activeOffer.originLabel : "")
                        + root.t(" installation of ", " 卸载 ")
                        + String(root.appData.name || "") + "？"
                    color: Theme.inkMuted
                    font.pointSize: Tokens.pointBodyMedium
                    wrapMode: Text.WordWrap
                }
                RowLayout {
                    Layout.fillWidth: true
                    Item { Layout.fillWidth: true }
                    VeyraButton {
                        text: root.t("Cancel", "取消")
                        variant: "outlined"
                        onClicked: root.confirmUninstallOpen = false
                    }
                    VeyraButton {
                        text: root.t("Uninstall", "确认卸载")
                        variant: "filled"
                        onClicked: {
                            root.confirmUninstallOpen = false;
                            const o = root.activeOffer;
                            if (o)
                                Store.uninstallOffer(o.backend, o.origin, o.appId, String(root.appData.name), o.installation);
                        }
                    }
                }
            }
        }
    }

    // Screenshot Lightbox
    Rectangle {
        visible: root.lightboxUrl.length > 0
        anchors.fill: parent
        color: Theme.withAlpha(Theme.scrim, 0.85)
        z: 30

        MouseArea { anchors.fill: parent; onClicked: root.lightboxUrl = "" }

        Image {
            anchors.fill: parent
            anchors.margins: 48
            fillMode: Image.PreserveAspectFit
            source: root.lightboxUrl
        }
    }
}
