// SPDX-License-Identifier: MIT
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Veyra.UI

ApplicationWindow {
    id: root

    width: 960
    height: 660
    minimumWidth: 560
    minimumHeight: 500
    visible: false
    color: Theme.surface
    title: AppBridge.appTitle("Capture", "截图")

    Behavior on color {
        VeyraColorAnim {}
    }

    readonly property bool zh: AppBridge.isChinese
    readonly property var kbMap: AppBridge.keybindings ?? ({})
    readonly property string regionHotkey: String(kbMap.capture_region || "Shift+Super+S")
    readonly property string fullHotkey: String(kbMap.capture_fullscreen || "Print")

    function t(en: string, zhStr: string): string {
        return AppBridge.trBi(en, zhStr);
    }

    readonly property var navItems: [
        { id: 0, icon: "crop", zhLabel: "快速捕获", enLabel: "Quick Capture" },
        { id: 1, icon: "tune", zhLabel: "保存与文件", enLabel: "Save & Files" },
        { id: 2, icon: "palette", zhLabel: "标注与外观", enLabel: "Annotation & Look" }
    ]

    readonly property var swatchPalette: [
        String(Theme.primary),
        "#FF3B30",
        "#FF9500",
        "#FFCC00",
        "#34C759",
        "#00C7BE",
        "#0A84FF",
        "#AF52DE",
        "#FFFFFF"
    ]

    onClosing: close => {
        close.accepted = false;
        Capture.mainWindowVisible = false;
        if (!Capture.daemonMode && !Capture.overlayVisible)
            Qt.quit();
    }

    RowLayout {
        anchors.fill: parent
        spacing: 0

        // Left Navigation Rail — aligned 1:1 with Veyra Settings
        StyledRect {
            Layout.fillHeight: true
            Layout.preferredWidth: root.width < 760 ? 176 : 220
            Layout.minimumWidth: root.width < 760 ? 176 : 220
            radius: 0
            color: Theme.surfaceLow

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: Tokens.spaceLarge
                spacing: Tokens.spaceSmall

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Tokens.spaceSmall

                    StyledRect {
                        implicitWidth: 40
                        implicitHeight: 40
                        radius: Tokens.radiusMedium
                        color: Theme.primaryContainer

                        VeyraIcon {
                            anchors.centerIn: parent
                            text: "crop"
                            color: Theme.primaryContainerInk
                            font.pointSize: Tokens.pointIconMedium
                        }
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 0

                        VeyraText {
                            text: AppBridge.appTitle("Capture", "截图")
                            font.pointSize: Tokens.pointTitleMedium
                            font.weight: Font.Bold
                            color: Theme.ink
                        }

                        VeyraText {
                            text: "capture.ini"
                            font.family: Tokens.fontMono
                            font.pointSize: Tokens.pointLabelSmall
                            color: Theme.inkMuted
                        }
                    }
                }

                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 1
                    color: Theme.outlineVariant
                }

                Repeater {
                    model: root.navItems

                    delegate: StyledRect {
                        id: navPill

                        required property var modelData
                        readonly property bool selected: Capture.activePage === modelData.id

                        Layout.fillWidth: true
                        implicitHeight: 42
                        radius: Tokens.radiusFull
                        color: selected ? Theme.primaryContainer : "transparent"
                        activeFocusOnTab: true

                        Accessible.role: Accessible.ListItem
                        Accessible.name: root.zh ? modelData.zhLabel : modelData.enLabel

                        Keys.onReturnPressed: event => {
                            event.accepted = true;
                            Capture.activePage = navPill.modelData.id;
                        }
                        Keys.onSpacePressed: event => {
                            event.accepted = true;
                            Capture.activePage = navPill.modelData.id;
                        }

                        RowLayout {
                            anchors.fill: parent
                            anchors.leftMargin: Tokens.spaceMedium
                            anchors.rightMargin: Tokens.spaceMedium
                            spacing: Tokens.spaceMedium

                            VeyraIcon {
                                text: navPill.modelData.icon
                                fill: navPill.selected ? 1.0 : 0.0
                                color: navPill.selected ? Theme.primaryContainerInk : Theme.inkMuted
                                font.pointSize: Tokens.pointIconMedium
                            }

                            VeyraText {
                                Layout.fillWidth: true
                                text: root.zh ? navPill.modelData.zhLabel : navPill.modelData.enLabel
                                font.pointSize: Tokens.pointBodySmall
                                font.weight: navPill.selected ? Font.DemiBold : Font.Medium
                                color: navPill.selected ? Theme.primaryContainerInk : Theme.ink
                                elide: Text.ElideRight
                            }
                        }

                        StateLayer {
                            radius: navPill.radius
                            color: navPill.selected ? Theme.primaryContainerInk : Theme.ink
                            onClicked: Capture.activePage = navPill.modelData.id
                        }
                    }
                }

                Item {
                    Layout.fillHeight: true
                }

                VeyraButton {
                    Layout.fillWidth: true
                    variant: "filled"
                    icon: "crop"
                    text: Capture.countdownSeconds > 0
                        ? root.t(`Capturing (${Capture.countdownSeconds}s)…`, `准备截图 (${Capture.countdownSeconds}s)…`)
                        : root.t("Region Capture", "立即区域截图")
                    onClicked: Capture.startRegionCapture(-1)
                }

                VeyraText {
                    Layout.fillWidth: true
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.WordWrap
                    text: Capture.daemonMode
                        ? root.t("Background Service Active · MIT", "常驻截图服务已就绪 · MIT")
                        : root.t("Veyra Desktop · MIT", "Veyra Desktop · MIT")
                    font.pointSize: Tokens.pointLabelSmall
                    color: Theme.inkMuted
                }
            }
        }

        // Hairline divider
        Rectangle {
            Layout.fillHeight: true
            Layout.preferredWidth: 1
            color: Theme.outlineVariant
        }

        // Right Content Area
        Flickable {
            id: rightFlick
            readonly property int pageMargin: root.width < 760 ? Tokens.spaceLarge : Tokens.spaceExtraLarge
            Layout.fillWidth: true
            Layout.fillHeight: true
            contentWidth: width
            contentHeight: pageContent.implicitHeight + pageMargin * 2
            clip: true

            ScrollBar.vertical: ScrollBar {
                policy: ScrollBar.AsNeeded
            }

            ColumnLayout {
                id: pageContent

                readonly property bool compact: width < 480
                x: rightFlick.pageMargin
                y: rightFlick.pageMargin
                width: Math.max(200, rightFlick.width - rightFlick.pageMargin * 2)
                spacing: Tokens.spaceLarge

                // Optional status feedback banner
                StyledRect {
                    visible: Capture.statusBanner.length > 0
                    Layout.fillWidth: true
                    radius: Tokens.radiusLarge
                    color: Theme.secondaryContainer
                    implicitHeight: bannerRow.implicitHeight + Tokens.spaceMedium * 2

                    RowLayout {
                        id: bannerRow
                        anchors.fill: parent
                        anchors.margins: Tokens.spaceMedium
                        spacing: Tokens.spaceSmall

                        VeyraIcon {
                            text: "check_circle"
                            color: Theme.secondaryContainerInk
                            font.pointSize: Tokens.pointIconMedium
                        }

                        VeyraText {
                            Layout.fillWidth: true
                            text: Capture.statusBanner
                            color: Theme.secondaryContainerInk
                            font.pointSize: Tokens.pointBodySmall
                            wrapMode: Text.WordWrap
                        }
                    }
                }

                // ==============================================================
                // Page 0: Quick Capture & Global Shortcuts
                // ==============================================================
                ColumnLayout {
                    visible: Capture.activePage === 0
                    Layout.fillWidth: true
                    spacing: Tokens.spaceLarge

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 2
                        VeyraText {
                            Layout.fillWidth: true
                            text: root.t("Capture & Shortcuts", "快速捕获与快捷键")
                            font.pointSize: Tokens.pointTitleLarge
                            font.weight: Font.Bold
                            wrapMode: Text.WordWrap
                        }
                        VeyraText {
                            Layout.fillWidth: true
                            text: root.t("Instant Wayland screencopy snapshot with Snipaste-style selection and Flameshot-parity annotation",
                                         "基于 Wayland 原生零拷贝快照，毫秒级框选窗口与全套绘图批注")
                            font.pointSize: Tokens.pointLabelSmall
                            color: Theme.inkMuted
                            wrapMode: Text.WordWrap
                        }
                    }

                    // Primary Capture Mode Cards (responsive 2-col wide / 1-col half-tiled)
                    GridLayout {
                        Layout.fillWidth: true
                        columns: pageContent.compact ? 1 : 2
                        columnSpacing: Tokens.spaceMedium
                        rowSpacing: Tokens.spaceMedium

                        StyledRect {
                            Layout.fillWidth: true
                            implicitHeight: Math.max(108, regionCardRow.implicitHeight + Tokens.spaceLarge * 2)
                            radius: Tokens.radiusLargeIncreased
                            color: Theme.primaryContainer
                            border.width: 1
                            border.color: Theme.primary

                            RowLayout {
                                id: regionCardRow
                                anchors.fill: parent
                                anchors.margins: Tokens.spaceLarge
                                spacing: Tokens.spaceMedium

                                StyledRect {
                                    implicitWidth: 46
                                    implicitHeight: 46
                                    radius: Tokens.radiusMedium
                                    color: Theme.primary

                                    VeyraIcon {
                                        anchors.centerIn: parent
                                        text: "crop"
                                        color: Theme.primaryInk
                                        font.pointSize: Tokens.pointIconLarge
                                    }
                                }

                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 4

                                    Flow {
                                        Layout.fillWidth: true
                                        spacing: Tokens.spaceSmall
                                        VeyraText {
                                            text: root.t("Region & Annotate", "区域截图与标注")
                                            color: Theme.primaryContainerInk
                                            font.pointSize: Tokens.pointTitleSmall
                                            font.weight: Font.Bold
                                        }
                                        VeyraBadge {
                                            text: root.regionHotkey
                                            tone: "info"
                                        }
                                    }

                                    VeyraText {
                                        Layout.fillWidth: true
                                        text: root.t("Instant screen freeze, smart window snap, magnifier loupe & 12 annotation tools",
                                                     "立即锁定当前画面、悬停吸附窗口、像素放大镜与 12 种标注工具")
                                        color: Theme.primaryContainerInk
                                        font.pointSize: Tokens.pointLabelSmall
                                        wrapMode: Text.WordWrap
                                    }
                                }
                            }

                            StateLayer {
                                radius: Tokens.radiusLargeIncreased
                                color: Theme.primaryContainerInk
                                onClicked: Capture.startRegionCapture(-1)
                            }
                        }

                        StyledRect {
                            Layout.fillWidth: true
                            implicitHeight: Math.max(108, fullCardRow.implicitHeight + Tokens.spaceLarge * 2)
                            radius: Tokens.radiusLargeIncreased
                            color: Theme.surfaceContainer
                            border.width: 1
                            border.color: Theme.outlineVariant

                            RowLayout {
                                id: fullCardRow
                                anchors.fill: parent
                                anchors.margins: Tokens.spaceLarge
                                spacing: Tokens.spaceMedium

                                StyledRect {
                                    implicitWidth: 46
                                    implicitHeight: 46
                                    radius: Tokens.radiusMedium
                                    color: Theme.surfaceHigh

                                    VeyraIcon {
                                        anchors.centerIn: parent
                                        text: "fullscreen"
                                        color: Theme.primary
                                        font.pointSize: Tokens.pointIconLarge
                                    }
                                }

                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 4

                                    Flow {
                                        Layout.fillWidth: true
                                        spacing: Tokens.spaceSmall
                                        VeyraText {
                                            text: root.t("Fullscreen Capture", "全屏截图")
                                            color: Theme.ink
                                            font.pointSize: Tokens.pointTitleSmall
                                            font.weight: Font.Bold
                                        }
                                        VeyraBadge {
                                            text: root.fullHotkey
                                            tone: "neutral"
                                        }
                                    }

                                    VeyraText {
                                        Layout.fillWidth: true
                                        text: root.t("Capture active display immediately, copy to Clipboard History and save PNG",
                                                     "立即捕获当前显示器画面，自动写入剪贴板历史并保存图片文件")
                                        color: Theme.inkMuted
                                        font.pointSize: Tokens.pointLabelSmall
                                        wrapMode: Text.WordWrap
                                    }
                                }
                            }

                            StateLayer {
                                radius: Tokens.radiusLargeIncreased
                                color: Theme.ink
                                onClicked: Capture.startFullscreenCapture(-1)
                            }
                        }
                    }

                    SectionCard {
                        title: root.t("Capture Options", "捕获选项")
                        subtitle: root.t("Applied when triggering capture from this panel or shortcuts", "控制倒计时、放大镜与鼠标指针采集")

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: Tokens.spaceSmall

                            VeyraText {
                                text: root.t("Countdown Delay", "延迟截图时间")
                                font.pointSize: Tokens.pointBodyMedium
                                font.weight: Font.Medium
                                color: Theme.ink
                            }

                            VeyraSelect {
                                Layout.fillWidth: true
                                currentValue: Capture.delaySeconds
                                model: [
                                    { value: 0, label: root.t("None", "无延迟") },
                                    { value: 3, label: root.t("3s", "3 秒") },
                                    { value: 5, label: root.t("5s", "5 秒") },
                                    { value: 10, label: root.t("10s", "10 秒") }
                                ]
                                onSelected: value => Capture.delaySeconds = Number(value)
                            }
                        }

                        SettingRow {
                            icon: "zoom_in"
                            title: root.t("Show Pixel Loupe & Color Inspector", "显示像素放大镜与取色器")
                            description: root.t("Inspect exact cursor pixels and press C to copy HEX", "选区过程中实时放大像素格，按 C 键复制当前 HEX 色值")

                            VeyraSwitch {
                                checked: Capture.showMagnifier
                                onToggled: next => Capture.showMagnifier = next
                            }
                        }

                        SettingRow {
                            icon: "arrow_selector_tool"
                            title: root.t("Include Cursor Pointer", "截图包含鼠标指针")
                            description: root.t("Composite hardware cursor into screencopy frame", "通过 zwlr_screencopy 硬件合成鼠标指针")

                            VeyraSwitch {
                                checked: Capture.includeCursor
                                onToggled: next => Capture.includeCursor = next
                            }
                        }
                    }

                    SectionCard {
                        title: root.t("Global System Shortcuts", "全局系统快捷键")
                        subtitle: root.t("Managed centrally by Veyra Compositor & Settings -> Shortcuts", "统一由合成器与系统「设置 - 快捷键」维护，实时热更新")

                        SettingRow {
                            icon: "crop"
                            title: root.t("Region Screenshot", "区域截图")
                            description: "keybindings.capture_region"
                            badgeText: root.regionHotkey
                            badgeTone: "info"

                            VeyraButton {
                                variant: "tonal"
                                icon: "keyboard"
                                text: pageContent.compact
                                    ? root.t("Edit", "修改")
                                    : root.t("Configure in Settings", "在系统设置中修改")
                                onClicked: Capture.openGlobalShortcuts()
                            }
                        }

                        SettingRow {
                            icon: "fullscreen"
                            title: root.t("Fullscreen Screenshot", "全屏截图")
                            description: "keybindings.capture_fullscreen"
                            badgeText: root.fullHotkey
                            badgeTone: "neutral"

                            VeyraButton {
                                variant: "tonal"
                                icon: "keyboard"
                                text: pageContent.compact
                                    ? root.t("Edit", "修改")
                                    : root.t("Configure in Settings", "在系统设置中修改")
                                onClicked: Capture.openGlobalShortcuts()
                            }
                        }
                    }
                }

                // ==============================================================
                // Page 1: Save & File Workflow
                // ==============================================================
                ColumnLayout {
                    visible: Capture.activePage === 1
                    Layout.fillWidth: true
                    spacing: Tokens.spaceLarge

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 2
                        VeyraText {
                            Layout.fillWidth: true
                            text: root.t("Save & Files", "保存与文件")
                            font.pointSize: Tokens.pointTitleLarge
                            font.weight: Font.Bold
                            wrapMode: Text.WordWrap
                        }
                        VeyraText {
                            Layout.fillWidth: true
                            text: root.t("Output folder, filename template tokens, image format and clipboard sync",
                                         "截图输出目录、命名模板变量、图像编码格式与剪贴板联动")
                            font.pointSize: Tokens.pointLabelSmall
                            color: Theme.inkMuted
                            wrapMode: Text.WordWrap
                        }
                    }

                    SectionCard {
                        title: root.t("Storage & Naming", "路径与文件命名")

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: Tokens.spaceSmall

                            VeyraText {
                                text: root.t("Save Directory", "默认保存目录")
                                font.pointSize: Tokens.pointBodyMedium
                                font.weight: Font.Medium
                                color: Theme.ink
                            }
                            VeyraText {
                                Layout.fillWidth: true
                                text: Capture.saveDir
                                font.family: Tokens.fontMono
                                font.pointSize: Tokens.pointLabelSmall
                                color: Theme.inkMuted
                                wrapMode: Text.WrapAnywhere
                            }
                            Flow {
                                Layout.fillWidth: true
                                spacing: Tokens.spaceSmall
                                VeyraButton {
                                    variant: "tonal"
                                    text: root.t("Browse…", "更改目录")
                                    onClicked: Capture.chooseSaveDirectory()
                                }
                                VeyraButton {
                                    variant: "outlined"
                                    text: root.t("Open", "打开")
                                    onClicked: Capture.openSaveDirectory()
                                }
                            }
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: Tokens.spaceSmall

                            VeyraText {
                                text: root.t("Filename Template", "文件名模板")
                                font.pointSize: Tokens.pointBodyMedium
                                font.weight: Font.Medium
                                color: Theme.ink
                            }
                            VeyraText {
                                Layout.fillWidth: true
                                text: root.t(`Preview: ${Capture.filenamePreview}`, `预览：${Capture.filenamePreview}`)
                                font.pointSize: Tokens.pointLabelSmall
                                color: Theme.inkMuted
                                wrapMode: Text.WrapAnywhere
                            }
                            VeyraTextField {
                                Layout.fillWidth: true
                                monospace: true
                                text: Capture.filenameTemplate
                                onCommitted: val => Capture.filenameTemplate = val
                            }
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: Tokens.spaceSmall

                            VeyraText {
                                text: root.t("Image Format", "图片格式")
                                font.pointSize: Tokens.pointBodyMedium
                                font.weight: Font.Medium
                                color: Theme.ink
                            }
                            VeyraSelect {
                                Layout.fillWidth: true
                                currentValue: Capture.imageFormat
                                model: [
                                    { value: "png", label: "PNG" },
                                    { value: "jpg", label: "JPEG" },
                                    { value: "webp", label: "WebP" }
                                ]
                                onSelected: value => Capture.imageFormat = String(value)
                            }
                        }

                        ColumnLayout {
                            visible: Capture.imageFormat !== "png"
                            Layout.fillWidth: true
                            spacing: Tokens.spaceSmall

                            VeyraText {
                                text: root.t("Lossy Compression Quality", "压缩质量")
                                font.pointSize: Tokens.pointBodyMedium
                                font.weight: Font.Medium
                                color: Theme.ink
                            }
                            VeyraSlider {
                                Layout.fillWidth: true
                                from: 40
                                to: 100
                                stepSize: 2
                                unit: "%"
                                value: Capture.jpegQuality
                                onMoved: v => Capture.jpegQuality = Math.round(v)
                            }
                        }
                    }

                    SectionCard {
                        title: root.t("Automation & Clipboard", "自动化与剪贴板行为")

                        SettingRow {
                            icon: "content_paste"
                            title: root.t("Copy Fullscreen Capture to Clipboard", "全屏截图自动复制到剪贴板")
                            description: root.t("Sync fullscreen shots directly into Clipboard History", "全屏捕获完成后立即同步写入剪贴板历史")

                            VeyraSwitch {
                                checked: Capture.autoCopyFullscreen
                                onToggled: next => Capture.autoCopyFullscreen = next
                            }
                        }

                        SettingRow {
                            icon: "save"
                            title: root.t("Auto-save Fullscreen Capture to Disk", "全屏截图自动保存文件")
                            description: root.t("Write lossless/encoded file into the save directory automatically", "全屏捕获时自动写入默认保存目录")

                            VeyraSwitch {
                                checked: Capture.autoSaveFullscreen
                                onToggled: next => Capture.autoSaveFullscreen = next
                            }
                        }

                        SettingRow {
                            icon: "sync"
                            title: root.t("Also Save File When Copying Region", "复制选区截图时同时保存文件")
                            description: root.t("Archive annotated region captures automatically on Ctrl+C", "在选区界面按 Ctrl+C 复制时同步保存一份文件")

                            VeyraSwitch {
                                checked: Capture.autoSaveOnCopy
                                onToggled: next => Capture.autoSaveOnCopy = next
                            }
                        }
                    }
                }

                // ==============================================================
                // Page 2: Annotation & Overlay Appearance
                // ==============================================================
                ColumnLayout {
                    visible: Capture.activePage === 2
                    Layout.fillWidth: true
                    spacing: Tokens.spaceLarge

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 2
                        VeyraText {
                            Layout.fillWidth: true
                            text: root.t("Annotation & Look", "标注与外观")
                            font.pointSize: Tokens.pointTitleLarge
                            font.weight: Font.Bold
                            wrapMode: Text.WordWrap
                        }
                        VeyraText {
                            Layout.fillWidth: true
                            text: root.t("Synced automatically to Veyra system Monet colors and dark/light theme",
                                         "自动同步 Veyra 系统主题色与明暗模式，配置保存于 capture.ini")
                            font.pointSize: Tokens.pointLabelSmall
                            color: Theme.inkMuted
                            wrapMode: Text.WordWrap
                        }
                    }

                    SectionCard {
                        title: root.t("Overlay & Default Brush", "遮罩与默认画笔")

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: Tokens.spaceExtraSmall

                            VeyraText {
                                text: root.t("Outside-Selection Scrim Opacity", "选区外暗角遮罩透明度")
                                font.pointSize: Tokens.pointBodyMedium
                                font.weight: Font.Medium
                                color: Theme.ink
                            }
                            VeyraSlider {
                                Layout.fillWidth: true
                                from: 15
                                to: 85
                                stepSize: 5
                                unit: "%"
                                value: Math.round(Capture.scrimOpacity * 100)
                                onMoved: v => Capture.scrimOpacity = Math.round(v) / 100.0
                            }
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: Tokens.spaceExtraSmall

                            VeyraText {
                                text: root.t("Default Stroke / Mosaic Size", "默认线条与马赛克粗细")
                                font.pointSize: Tokens.pointBodyMedium
                                font.weight: Font.Medium
                                color: Theme.ink
                            }
                            VeyraSlider {
                                Layout.fillWidth: true
                                from: 1
                                to: 16
                                stepSize: 1
                                unit: " px"
                                value: Capture.defaultStrokeWidth
                                onMoved: v => Capture.defaultStrokeWidth = Math.round(v)
                            }
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: Tokens.spaceSmall

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: Tokens.spaceSmall
                                VeyraText {
                                    text: root.t("Default Annotation Color", "默认标注颜色")
                                    font.pointSize: Tokens.pointBodyMedium
                                    font.weight: Font.Medium
                                    color: Theme.ink
                                }
                                VeyraText {
                                    text: String(Capture.defaultColor)
                                    font.family: Tokens.fontMono
                                    font.pointSize: Tokens.pointLabelSmall
                                    color: Theme.inkMuted
                                }
                            }

                            Flow {
                                Layout.fillWidth: true
                                spacing: Tokens.spaceSmall

                                Repeater {
                                    model: root.swatchPalette

                                    delegate: StyledRect {
                                        id: swatchBtn

                                        required property string modelData
                                        readonly property bool active: Qt.colorEqual(Capture.defaultColor, modelData)

                                        implicitWidth: 28
                                        implicitHeight: 28
                                        radius: 14
                                        color: modelData
                                        border.width: active ? 2.5 : 1
                                        border.color: active ? Theme.ink : Theme.outlineVariant

                                        StateLayer {
                                            radius: 14
                                            onClicked: Capture.defaultColor = swatchBtn.modelData
                                        }
                                    }
                                }
                            }
                        }
                    }

                    SectionCard {
                        title: root.t("Reset", "恢复默认设置")
                        subtitle: root.t("Clear custom capture preferences in capture.ini (clean-room MIT component)",
                                         "重置本地 capture.ini 截图偏好配置")

                        SettingRow {
                            icon: "restart_alt"
                            title: root.t("Restore Capture Defaults", "恢复截图工具默认设置")

                            VeyraButton {
                                variant: "tonal"
                                text: root.t("Reset Defaults", "恢复默认")
                                onClicked: Capture.resetSettingsToDefaults()
                            }
                        }
                    }
                }
            }
        }
    }
}
