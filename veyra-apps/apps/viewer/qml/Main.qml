pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Veyra.UI

ApplicationWindow {
    id: root

    width: 1080
    height: 700
    minimumWidth: 720
    minimumHeight: 480
    visible: true
    color: Theme.surfaceLow
    title: Viewer.fileName.length > 0
        ? (Viewer.fileName + " — " + AppBridge.appTitle("Viewer", "图像查看器"))
        : AppBridge.appTitle("Viewer", "图像查看器")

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
    property real panX: 0
    property real panY: 0

    function t(en: string, zh: string): string {
        return AppBridge.trBi(en, zh);
    }

    function effectiveScale(): real {
        if (Viewer.imageWidth <= 0 || Viewer.imageHeight <= 0)
            return 1.0;
        if (!Viewer.fitMode)
            return Viewer.zoomFactor;
        const rotated = (Viewer.rotation % 180) !== 0;
        const w = rotated ? Viewer.imageHeight : Viewer.imageWidth;
        const h = rotated ? Viewer.imageWidth : Viewer.imageHeight;
        return Math.min(1.0, Math.min((viewport.width - 32) / w, (viewport.height - 32) / h));
    }

    function requestOpenImage(): void {
        AppBridge.openFileChooser("viewer_open", {
            mode: "OpenFile",
            title: root.t("Open Image", "打开图片"),
            filters: [
                {
                    label: root.t("Images (*.png, *.jpg, *.webp, *.svg…)", "图片文件 (*.png, *.jpg, *.webp, *.svg…)"),
                    patterns: ["*.png", "*.jpg", "*.jpeg", "*.webp", "*.bmp", "*.gif", "*.svg", "*.avif", "*.tif", "*.tiff"]
                },
                {
                    label: root.t("All Files (*)", "所有文件 (*)"),
                    patterns: ["*"]
                }
            ]
        });
    }

    Connections {
        target: Viewer
        function onImageChanged(): void {
            root.panX = 0;
            root.panY = 0;
        }
    }

    Connections {
        target: AppBridge
        function onFileChooserFinished(requestId: string, accepted: bool, paths: list<string>): void {
            if (requestId === "viewer_open" && accepted && paths.length > 0)
                Viewer.openPath(paths[0]);
        }
    }

    Shortcut {
        sequence: "Left"
        onActivated: Viewer.previousImage()
    }
    Shortcut {
        sequence: "Right"
        onActivated: Viewer.nextImage()
    }
    Shortcut {
        sequence: "Ctrl+="
        onActivated: Viewer.zoomIn()
    }
    Shortcut {
        sequence: "Ctrl+-"
        onActivated: Viewer.zoomOut()
    }
    Shortcut {
        sequence: "0"
        onActivated: {
            root.panX = 0;
            root.panY = 0;
            Viewer.resetZoom();
        }
    }
    Shortcut {
        sequence: "1"
        onActivated: Viewer.actualSize()
    }
    Shortcut {
        sequence: "R"
        onActivated: Viewer.rotateCw()
    }
    Shortcut {
        sequence: "I"
        onActivated: root.sidebarOpen = !root.sidebarOpen
    }

    RowLayout {
        anchors.fill: parent
        spacing: 0

        // Left Nexus Sidebar (Actions & EXIF)
        Item {
            visible: root.sidebarOpen
            Layout.preferredWidth: 272
            Layout.fillHeight: true

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: Tokens.spaceLarge
                spacing: Tokens.spaceMedium

                // App identity header
                RowLayout {
                    Layout.fillWidth: true
                    spacing: Tokens.spaceMedium

                    StyledRect {
                        implicitWidth: 38
                        implicitHeight: 38
                        radius: Tokens.radiusFull
                        color: Theme.primary

                        VeyraIcon {
                            anchors.centerIn: parent
                            text: "image"
                            fill: 1.0
                            color: Theme.primaryInk
                            font.pointSize: Tokens.pointIconSmall
                            opticalSize: 20
                        }
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 0

                        VeyraText {
                            Layout.fillWidth: true
                            text: AppBridge.appTitle("Viewer", "图像查看器")
                            font.pointSize: Tokens.pointTitleMedium
                            font.weight: Font.Bold
                            elide: Text.ElideRight
                        }

                        VeyraText {
                            Layout.fillWidth: true
                            text: Viewer.currentPath.length > 0
                                ? `${Viewer.imageWidth} × ${Viewer.imageHeight} · ${Viewer.imageFormat}`
                                : root.t("No image loaded", "未打开图片")
                            color: Theme.inkMuted
                            font.pointSize: Tokens.pointLabelSmall
                            elide: Text.ElideRight
                        }
                    }
                }

                VeyraButton {
                    Layout.fillWidth: true
                    icon: "folder_open"
                    text: root.t("Open Image…", "打开图片…")
                    variant: "filled"
                    onClicked: root.requestOpenImage()
                }

                // Scrollable Nexus connected actions + EXIF details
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
                            { id: "wallpaper", icon: "wallpaper", en: "Set as Wallpaper", zh: "设为桌面壁纸", subEn: "Sync to shell & Monet", subZh: "同步壁纸与莫奈取色", selected: false },
                            { id: "fit", icon: "fit_screen", en: "Fit Window", zh: "适应窗口", subEn: "Scale to viewport", subZh: "按视口自适应缩放", selected: Viewer.fitMode },
                            { id: "actual", icon: "zoom_in_map", en: "Actual Size (1:1)", zh: "原始比例 (1:1)", subEn: "100% pixel scale", subZh: "100% 像素比例显示", selected: !Viewer.fitMode && Math.abs(Viewer.zoomFactor - 1.0) < 0.01 },
                            { id: "rotate", icon: "rotate_right", en: "Rotate 90°", zh: "顺时针旋转 90°", subEn: "Press R shortcut", subZh: "快捷键 R", selected: false },
                            { id: "flip", icon: "flip", en: "Flip Horizontal", zh: "水平翻转", subEn: "Mirror preview", subZh: "镜像预览当前图像", selected: Viewer.flippedH },
                            { id: "copy", icon: "content_copy", en: "Copy Image", zh: "复制图像", subEn: "To Wayland clipboard", subZh: "复制到系统剪贴板", selected: false },
                            { id: "reveal", icon: "folder", en: "Reveal in Files", zh: "在文件管理器中显示", subEn: "Open parent folder", subZh: "定位所在目录", selected: false },
                            { id: "trash", icon: "delete", en: "Move to Trash", zh: "移入回收站", subEn: "Remove current image", subZh: "删除当前图像", selected: false }
                        ]

                        Repeater {
                            model: navCol.actionList

                            delegate: ConnectedCard {
                                id: actCard

                                required property var modelData
                                required property int index

                                Layout.fillWidth: true
                                Layout.preferredHeight: 54
                                first: index === 0
                                last: index === navCol.actionList.length - 1
                                enabled: Viewer.currentPath.length > 0
                                opacity: enabled ? 1.0 : 0.45
                                selected: modelData.selected
                                normalColor: Theme.surfaceHigh
                                selectedColor: Theme.secondaryContainer
                                onClicked: {
                                    switch (modelData.id) {
                                    case "wallpaper":
                                        Viewer.setAsWallpaper(AppBridge);
                                        break;
                                    case "fit":
                                        root.panX = 0;
                                        root.panY = 0;
                                        Viewer.resetZoom();
                                        break;
                                    case "actual":
                                        root.panX = 0;
                                        root.panY = 0;
                                        Viewer.actualSize();
                                        break;
                                    case "rotate":
                                        Viewer.rotateCw();
                                        break;
                                    case "flip":
                                        Viewer.toggleFlipH();
                                        break;
                                    case "copy":
                                        Viewer.copyImageToClipboard();
                                        break;
                                    case "reveal":
                                        Viewer.revealInFiles(AppBridge);
                                        break;
                                    case "trash":
                                        Viewer.trashCurrentImage();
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
                                        color: actCard.selected ? Theme.primary : Theme.secondaryContainer

                                        VeyraIcon {
                                            anchors.centerIn: parent
                                            text: actCard.modelData.icon
                                            fill: actCard.selected ? 1.0 : 0.0
                                            color: actCard.selected ? Theme.primaryInk : Theme.secondaryContainerInk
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
                                            color: actCard.selected ? Theme.secondaryContainerInk : Theme.ink
                                            font.pointSize: Tokens.pointBodyMedium
                                            font.weight: actCard.selected ? Font.DemiBold : Font.Normal
                                            elide: Text.ElideRight
                                        }

                                        VeyraText {
                                            Layout.fillWidth: true
                                            text: root.t(actCard.modelData.subEn, actCard.modelData.subZh)
                                            color: actCard.selected
                                                ? Theme.withAlpha(Theme.secondaryContainerInk, 0.78)
                                                : Theme.inkMuted
                                            font.pointSize: Tokens.pointLabelSmall
                                            elide: Text.ElideRight
                                        }
                                    }
                                }
                            }
                        }

                        // EXIF & Metadata connected section
                        VeyraText {
                            visible: Viewer.currentPath.length > 0
                            Layout.topMargin: Tokens.spaceMedium
                            text: root.t("Details & EXIF", "图像与 EXIF 信息")
                            color: Theme.inkMuted
                            font.pointSize: Tokens.pointLabelSmall
                            font.weight: Font.DemiBold
                        }

                        ConnectedCard {
                            visible: Viewer.currentPath.length > 0
                            Layout.fillWidth: true
                            implicitHeight: metaSizeCol.implicitHeight + Tokens.spaceMedium * 2
                            first: true
                            interactive: false
                            normalColor: Theme.surfaceContainer

                            ColumnLayout {
                                id: metaSizeCol

                                anchors.fill: parent
                                anchors.margins: Tokens.spaceMedium
                                spacing: 2

                                VeyraText {
                                    text: root.t("Dimensions & Size", "分辨率与大小")
                                    color: Theme.inkMuted
                                    font.pointSize: Tokens.pointLabelSmall
                                }
                                VeyraText {
                                    Layout.fillWidth: true
                                    text: `${Viewer.imageWidth} × ${Viewer.imageHeight} · ${Viewer.fileSizeText}`
                                    font.pointSize: Tokens.pointBodySmall
                                }
                            }
                        }

                        ConnectedCard {
                            visible: Viewer.currentPath.length > 0 && Boolean(Viewer.exifInfo.make || Viewer.exifInfo.model || Viewer.exifInfo.dateTime)
                            Layout.fillWidth: true
                            implicitHeight: metaExifCol.implicitHeight + Tokens.spaceMedium * 2
                            interactive: false
                            normalColor: Theme.surfaceContainer

                            ColumnLayout {
                                id: metaExifCol

                                anchors.fill: parent
                                anchors.margins: Tokens.spaceMedium
                                spacing: 2

                                VeyraText {
                                    text: root.t("Camera & Captured", "相机与拍摄时间")
                                    color: Theme.inkMuted
                                    font.pointSize: Tokens.pointLabelSmall
                                }
                                VeyraText {
                                    Layout.fillWidth: true
                                    text: [
                                        [Viewer.exifInfo.make, Viewer.exifInfo.model].filter(Boolean).join(" "),
                                        Viewer.exifInfo.dateTime || ""
                                    ].filter(Boolean).join(" · ")
                                    font.pointSize: Tokens.pointBodySmall
                                    wrapMode: Text.Wrap
                                }
                            }
                        }

                        ConnectedCard {
                            visible: Viewer.currentPath.length > 0
                            Layout.fillWidth: true
                            implicitHeight: metaPathCol.implicitHeight + Tokens.spaceMedium * 2
                            last: true
                            interactive: false
                            normalColor: Theme.surfaceContainer

                            ColumnLayout {
                                id: metaPathCol

                                anchors.fill: parent
                                anchors.margins: Tokens.spaceMedium
                                spacing: 2

                                VeyraText {
                                    text: root.t("Path", "文件路径")
                                    color: Theme.inkMuted
                                    font.pointSize: Tokens.pointLabelSmall
                                }
                                VeyraText {
                                    Layout.fillWidth: true
                                    text: Viewer.currentPath
                                    font.pointSize: Tokens.pointLabelSmall
                                    wrapMode: Text.WrapAnywhere
                                }
                            }
                        }
                    }
                }
            }
        }

        // Right Inset Rounded Canvas Stage
        StyledRect {
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.topMargin: 12
            Layout.rightMargin: 12
            Layout.bottomMargin: 12
            Layout.leftMargin: root.sidebarOpen ? 0 : 12
            radius: Tokens.radiusExtraLarge
            color: Theme.surface

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: Tokens.spaceLarge
                spacing: Tokens.spaceMedium

                // Header bar
                RowLayout {
                    Layout.fillWidth: true
                    spacing: Tokens.spaceSmall

                    VeyraIconButton {
                        size: 36
                        icon: root.sidebarOpen ? "left_panel_close" : "left_panel_open"
                        variant: "surface"
                        onClicked: root.sidebarOpen = !root.sidebarOpen
                    }

                    VeyraIconButton {
                        size: 36
                        icon: "chevron_left"
                        variant: "surface"
                        enabled: Viewer.siblingCount > 1
                        onClicked: Viewer.previousImage()
                    }

                    VeyraIconButton {
                        size: 36
                        icon: "chevron_right"
                        variant: "surface"
                        enabled: Viewer.siblingCount > 1
                        onClicked: Viewer.nextImage()
                    }

                    VeyraText {
                        Layout.fillWidth: true
                        text: Viewer.fileName.length > 0
                            ? Viewer.fileName
                            : root.t("Select an image to view", "打开图片进行查看")
                        font.pointSize: Tokens.pointTitleMedium
                        font.weight: Font.Bold
                        elide: Text.ElideMiddle
                    }

                    VeyraBadge {
                        visible: Viewer.siblingCount > 0
                        text: `${Viewer.siblingIndex + 1} / ${Viewer.siblingCount}`
                        tone: "accent"
                    }

                    VeyraButton {
                        icon: "wallpaper"
                        text: root.t("Set as Wallpaper", "设为壁纸")
                        variant: "filled"
                        enabled: Viewer.currentPath.length > 0
                        onClicked: Viewer.setAsWallpaper(AppBridge)
                    }
                }

                // Rounded viewport stage
                StyledRect {
                    id: viewport

                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    radius: Tokens.radiusLargeIncreased
                    color: Theme.surfaceLowest
                    clip: true

                    Image {
                        id: imgItem

                        visible: Viewer.currentPath.length > 0
                        anchors.centerIn: parent
                        anchors.horizontalCenterOffset: root.panX
                        anchors.verticalCenterOffset: root.panY
                        source: Viewer.currentPath.length > 0 ? ("file://" + Viewer.currentPath) : ""
                        asynchronous: true
                        cache: false
                        smooth: true
                        mipmap: true
                        rotation: Viewer.rotation
                        transform: Scale {
                            origin.x: imgItem.width / 2
                            origin.y: imgItem.height / 2
                            xScale: (Viewer.flippedH ? -1 : 1) * root.effectiveScale()
                            yScale: (Viewer.flippedV ? -1 : 1) * root.effectiveScale()
                        }
                    }

                    MouseArea {
                        anchors.fill: parent
                        acceptedButtons: Qt.LeftButton
                        property real lastX: 0
                        property real lastY: 0

                        onPressed: mouse => {
                            lastX = mouse.x;
                            lastY = mouse.y;
                        }
                        onPositionChanged: mouse => {
                            if (pressed && Viewer.currentPath.length > 0 && !Viewer.fitMode) {
                                root.panX += mouse.x - lastX;
                                root.panY += mouse.y - lastY;
                                lastX = mouse.x;
                                lastY = mouse.y;
                            }
                        }
                        onWheel: wheel => {
                            if (Viewer.currentPath.length === 0)
                                return;
                            if (wheel.angleDelta.y > 0)
                                Viewer.zoomIn();
                            else if (wheel.angleDelta.y < 0)
                                Viewer.zoomOut();
                        }
                    }

                    // Empty placeholder
                    ColumnLayout {
                        anchors.centerIn: parent
                        visible: Viewer.currentPath.length === 0
                        spacing: Tokens.spaceMedium

                        StyledRect {
                            Layout.alignment: Qt.AlignHCenter
                            implicitWidth: 68
                            implicitHeight: 68
                            radius: Tokens.radiusFull
                            color: Theme.secondaryContainer

                            VeyraIcon {
                                anchors.centerIn: parent
                                text: "image"
                                fill: 1.0
                                color: Theme.secondaryContainerInk
                                font.pointSize: Tokens.pointIconLarge
                                opticalSize: 32
                            }
                        }

                        VeyraText {
                            Layout.alignment: Qt.AlignHCenter
                            text: root.t("Open an image to preview, inspect EXIF, or set wallpaper", "打开图片以预览、检查 EXIF 或一键设为桌面壁纸")
                            color: Theme.inkMuted
                            font.pointSize: Tokens.pointBodyMedium
                        }

                        VeyraButton {
                            Layout.alignment: Qt.AlignHCenter
                            icon: "folder_open"
                            text: root.t("Choose Image…", "选择图片…")
                            variant: "filled"
                            onClicked: root.requestOpenImage()
                        }
                    }

                    // Floating pill zoom controls
                    StyledRect {
                        visible: Viewer.currentPath.length > 0
                        anchors.horizontalCenter: parent.horizontalCenter
                        anchors.bottom: parent.bottom
                        anchors.bottomMargin: Tokens.spaceLarge
                        height: 46
                        width: pillRow.implicitWidth + Tokens.spaceLarge
                        radius: Tokens.radiusFull
                        color: Theme.withAlpha(Theme.surfaceHigh, 0.94)
                        border.width: 1
                        border.color: Theme.outlineVariant

                        RowLayout {
                            id: pillRow

                            anchors.centerIn: parent
                            spacing: Tokens.spaceExtraSmall

                            VeyraIconButton {
                                size: 34
                                iconSize: Tokens.pointIconSmall
                                icon: "zoom_out"
                                variant: "text"
                                onClicked: Viewer.zoomOut()
                            }

                            VeyraText {
                                text: Math.round(root.effectiveScale() * 100) + "%"
                                font.pointSize: Tokens.pointLabelSmall
                                font.family: Tokens.fontMono
                                font.weight: Font.DemiBold
                            }

                            VeyraIconButton {
                                size: 34
                                iconSize: Tokens.pointIconSmall
                                icon: "zoom_in"
                                variant: "text"
                                onClicked: Viewer.zoomIn()
                            }

                            VeyraIconButton {
                                size: 34
                                iconSize: Tokens.pointIconSmall
                                icon: "fit_screen"
                                variant: Viewer.fitMode ? "tonal" : "text"
                                onClicked: {
                                    root.panX = 0;
                                    root.panY = 0;
                                    Viewer.resetZoom();
                                }
                            }

                            VeyraButton {
                                implicitHeight: 32
                                text: "1:1"
                                variant: !Viewer.fitMode && Math.abs(Viewer.zoomFactor - 1.0) < 0.01 ? "tonal" : "text"
                                onClicked: {
                                    root.panX = 0;
                                    root.panY = 0;
                                    Viewer.actualSize();
                                }
                            }
                        }
                    }
                }

                // Bottom status text
                VeyraText {
                    Layout.fillWidth: true
                    text: Viewer.lastError.length > 0 ? Viewer.lastError : Viewer.statusMessage
                    color: Viewer.lastError.length > 0 ? Theme.error : Theme.inkMuted
                    font.pointSize: Tokens.pointLabelSmall
                    elide: Text.ElideRight
                }
            }
        }
    }
}
