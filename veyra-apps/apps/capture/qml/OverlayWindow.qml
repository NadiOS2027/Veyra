// SPDX-License-Identifier: MIT
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Veyra.UI
import Veyra.CaptureNative 1.0

Window {
    id: root

    x: 0
    y: 0
    width: Math.max(640, Capture.overlayWidth)
    height: Math.max(480, Capture.overlayHeight)
    visible: false
    flags: Qt.FramelessWindowHint
    color: "#000000"
    title: AppBridge.appTitle("Capture Overlay", "区域截图")

    function showAndFocus(): void {
        root.colorPopoverOpen = false;
        root.editingText = false;
        root.reeditingTextIndex = -1;
        root.showFullScreen();
        rootFocus.forceActiveFocus();
    }

    function showLayerAndFocus(): void {
        root.colorPopoverOpen = false;
        root.editingText = false;
        root.reeditingTextIndex = -1;
        root.show();
        root.requestActivate();
        rootFocus.forceActiveFocus();
    }

    onClosing: close => {
        close.accepted = false;
        Capture.cancelOverlay();
    }

    readonly property bool zh: AppBridge.isChinese
    property bool colorPopoverOpen: false
    property bool editingText: false
    property int reeditingTextIndex: -1
    property real textAnchorX: 0
    property real textAnchorY: 0

    function t(en: string, zhStr: string): string {
        return AppBridge.trBi(en, zhStr);
    }

    // Tool IDs matching CaptureCanvasItem::AnnotationTool enum
    // 0:Select, 1:Pencil, 2:Line, 3:Arrow, 4:Rectangle, 5:FilledRect,
    // 6:Circle, 7:Marker, 8:Text, 9:Counter, 10:Pixelate, 11:Blur, 12:Invert
    readonly property var drawTools: [
        { id: 1, icon: "edit", zhTip: "铅笔 (P)", enTip: "Pencil (P)" },
        { id: 2, icon: "horizontal_rule", zhTip: "直线 (L)", enTip: "Line (L)" },
        { id: 3, icon: "north_east", zhTip: "箭头 (A)", enTip: "Arrow (A)" },
        { id: 4, icon: "crop_square", zhTip: "矩形框 (R)", enTip: "Rectangle (R)" },
        { id: 5, icon: "rectangle", zhTip: "填充矩形", enTip: "Filled Rectangle" },
        { id: 6, icon: "circle", zhTip: "椭圆/圆 (O)", enTip: "Circle (O)" },
        { id: 7, icon: "brush", zhTip: "荧光笔 (M)", enTip: "Marker (M)" },
        { id: 8, icon: "title", zhTip: "文字标注 (T)", enTip: "Text (T)" },
        { id: 9, icon: "looks_one", zhTip: "序号气泡 (N)", enTip: "Counter (N)" },
        { id: 10, icon: "grid_on", zhTip: "马赛克 (X)", enTip: "Pixelate (X)" },
        { id: 11, icon: "blur_on", zhTip: "高斯模糊 (B)", enTip: "Blur (B)" },
        { id: 12, icon: "invert_colors", zhTip: "反色 (I)", enTip: "Invert (I)" }
    ]

    readonly property var colorChoices: [
        String(Theme.primary),
        "#FF3B30",
        "#FF9500",
        "#FFCC00",
        "#34C759",
        "#00C7BE",
        "#0A84FF",
        "#AF52DE",
        "#FFFFFF",
        "#1C1B1F"
    ]

    onVisibleChanged: {
        if (visible) {
            root.colorPopoverOpen = false;
            root.editingText = false;
            rootFocus.forceActiveFocus();
        }
    }

    function openInlineTextEditor(xPos: real, yPos: real): void {
        if (root.editingText)
            root.commitInlineText();
        root.reeditingTextIndex = -1;
        root.textAnchorX = xPos;
        root.textAnchorY = yPos;
        inlineTextInput.text = "";
        root.editingText = true;
        inlineTextInput.forceActiveFocus();
        Qt.callLater(() => {
            if (root.editingText) {
                root.requestActivate();
                inlineTextInput.forceActiveFocus();
            }
        });
    }

    function openInlineTextReeditor(idx: int, xPos: real, yPos: real, currentText: string): void {
        if (root.editingText)
            root.commitInlineText();
        root.reeditingTextIndex = idx;
        root.textAnchorX = xPos;
        root.textAnchorY = yPos;
        inlineTextInput.text = currentText;
        root.editingText = true;
        inlineTextInput.forceActiveFocus();
        inlineTextInput.selectAll();
        Qt.callLater(() => {
            if (root.editingText) {
                root.requestActivate();
                inlineTextInput.forceActiveFocus();
                inlineTextInput.selectAll();
            }
        });
    }

    function commitInlineText(): void {
        if (!root.editingText)
            return;
        const txt = inlineTextInput.text;
        const editIdx = root.reeditingTextIndex;
        inlineTextInput.text = "";
        root.editingText = false;
        root.reeditingTextIndex = -1;
        if (editIdx >= 0) {
            canvas.updateSelectedTextAnnotation(txt);
        } else if (txt.trim().length > 0) {
            canvas.commitTextAnnotation(Qt.point(root.textAnchorX, root.textAnchorY), txt);
        }
        rootFocus.forceActiveFocus();
    }

    function cancelInlineText(): void {
        inlineTextInput.text = "";
        root.editingText = false;
        root.reeditingTextIndex = -1;
        rootFocus.forceActiveFocus();
    }

    Item {
        id: rootFocus

        anchors.fill: parent
        focus: true

        Keys.onPressed: event => {
            if (root.editingText) {
                if (event.key === Qt.Key_Escape && inlineTextInput.preeditText.length === 0) {
                    root.cancelInlineText();
                    event.accepted = true;
                } else {
                    event.accepted = false;
                }
                return;
            }

            const mods = event.modifiers;
            if (event.key === Qt.Key_Escape) {
                event.accepted = true;
                if (canvas.hasSelectedAnnotation)
                    canvas.clearAnnotationSelection();
                else
                    Capture.cancelOverlay();
                return;
            }
            if ((event.key === Qt.Key_Delete || event.key === Qt.Key_Backspace) && canvas.hasSelectedAnnotation) {
                event.accepted = true;
                canvas.deleteSelectedAnnotation();
                return;
            }
            if ((mods & Qt.ControlModifier) && (mods & Qt.ShiftModifier) && event.key === Qt.Key_Z) {
                event.accepted = true;
                canvas.redo();
                return;
            }
            if ((mods & Qt.ControlModifier) && event.key === Qt.Key_Z) {
                event.accepted = true;
                canvas.undo();
                return;
            }
            if ((mods & Qt.ControlModifier) && event.key === Qt.Key_C) {
                event.accepted = true;
                Capture.copyCroppedToClipboard();
                return;
            }
            if ((mods & Qt.ControlModifier) && event.key === Qt.Key_S) {
                event.accepted = true;
                Capture.saveCroppedToDefault();
                return;
            }
            if (event.key === Qt.Key_F3 || ((mods & Qt.ControlModifier) && event.key === Qt.Key_P)) {
                event.accepted = true;
                Capture.pinCroppedImage();
                return;
            }
            if ((mods & Qt.ControlModifier) && event.key === Qt.Key_A) {
                event.accepted = true;
                canvas.selectAll();
                return;
            }
            if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
                event.accepted = true;
                Capture.copyCroppedToClipboard();
                return;
            }
            if (event.key === Qt.Key_C && mods === Qt.NoModifier) {
                event.accepted = true;
                Capture.copyHexToClipboard(canvas.cursorHex);
                return;
            }

            // Selection move / resize via arrow keys
            const resizeMode = (mods & Qt.ShiftModifier) !== 0;
            if (event.key === Qt.Key_Left) {
                event.accepted = true;
                canvas.nudgeSelection(-1, 0, resizeMode);
                return;
            }
            if (event.key === Qt.Key_Right) {
                event.accepted = true;
                canvas.nudgeSelection(1, 0, resizeMode);
                return;
            }
            if (event.key === Qt.Key_Up) {
                event.accepted = true;
                canvas.nudgeSelection(0, -1, resizeMode);
                return;
            }
            if (event.key === Qt.Key_Down) {
                event.accepted = true;
                canvas.nudgeSelection(0, 1, resizeMode);
                return;
            }

            // Tool quick keys when selection active
            if (mods === Qt.NoModifier && canvas.hasSelection) {
                switch (event.key) {
                case Qt.Key_V: canvas.activeTool = 0; event.accepted = true; break;
                case Qt.Key_P: canvas.activeTool = 1; event.accepted = true; break;
                case Qt.Key_L: canvas.activeTool = 2; event.accepted = true; break;
                case Qt.Key_A: canvas.activeTool = 3; event.accepted = true; break;
                case Qt.Key_R: canvas.activeTool = 4; event.accepted = true; break;
                case Qt.Key_O: canvas.activeTool = 6; event.accepted = true; break;
                case Qt.Key_M: canvas.activeTool = 7; event.accepted = true; break;
                case Qt.Key_T: canvas.activeTool = 8; event.accepted = true; break;
                case Qt.Key_N: canvas.activeTool = 9; event.accepted = true; break;
                case Qt.Key_X: canvas.activeTool = 10; event.accepted = true; break;
                case Qt.Key_B: canvas.activeTool = 11; event.accepted = true; break;
                case Qt.Key_I: canvas.activeTool = 12; event.accepted = true; break;
                }
            }
        }

        CaptureCanvasItem {
            id: canvas

            anchors.fill: parent
            accentColor: Theme.primary

            Component.onCompleted: Capture.registerCanvas(canvas)
            onTextEditRequested: (x, y) => root.openInlineTextEditor(x, y)
            onTextReeditRequested: (idx, x, y, txt) => root.openInlineTextReeditor(idx, x, y, txt)
            onDoubleClickedCopy: Capture.copyCroppedToClipboard()
            onCancelled: Capture.cancelOverlay()
        }

        // GPU-composited selected annotation highlight box + endpoint/corner handles
        Item {
            id: selectedAnnotOverlay

            visible: canvas.hasSelectedAnnotation && !canvas.interacting
            anchors.fill: parent

            readonly property rect box: canvas.selectedAnnotationBounds
            readonly property bool showBoxOutline: canvas.selectedAnnotationTool !== 2 && canvas.selectedAnnotationTool !== 3

            Rectangle {
                visible: selectedAnnotOverlay.showBoxOutline && selectedAnnotOverlay.box.width > 0
                x: selectedAnnotOverlay.box.x - 4
                y: selectedAnnotOverlay.box.y - 4
                width: selectedAnnotOverlay.box.width + 8
                height: selectedAnnotOverlay.box.height + 8
                radius: 4
                color: "transparent"
                border.width: 1.5
                border.color: Theme.withAlpha(Theme.primary, 0.85)
            }

            Repeater {
                model: canvas.selectedAnnotationHandles

                delegate: Rectangle {
                    required property var modelData
                    x: modelData.x - 5.5
                    y: modelData.y - 5.5
                    width: 11
                    height: 11
                    radius: 5.5
                    color: "#ffffff"
                    border.width: 2
                    border.color: Theme.primary
                }
            }
        }

        // GPU-composited 8 circular selection handles (hidden while dragging)
        Item {
            id: selectionHandles

            visible: canvas.hasSelection && !canvas.interacting
            anchors.fill: parent

            readonly property rect sel: canvas.selectionRect
            readonly property var handleCoords: [
                [sel.x, sel.y],
                [sel.x + sel.width * 0.5, sel.y],
                [sel.x + sel.width, sel.y],
                [sel.x + sel.width, sel.y + sel.height * 0.5],
                [sel.x + sel.width, sel.y + sel.height],
                [sel.x + sel.width * 0.5, sel.y + sel.height],
                [sel.x, sel.y + sel.height],
                [sel.x, sel.y + sel.height * 0.5]
            ]

            Repeater {
                model: selectionHandles.handleCoords

                delegate: Rectangle {
                    required property var modelData
                    x: modelData[0] - 5
                    y: modelData[1] - 5
                    width: 10
                    height: 10
                    radius: 5
                    color: "#ffffff"
                    border.width: 2
                    border.color: Theme.primary
                }
            }
        }

        // Top-left Snipaste/Veyra Pixel Loupe & Color Inspector HUD (plain items, zero animations on drag)
        Rectangle {
            id: loupeCard

            visible: Capture.showMagnifier && canvas.cursorInside && (!canvas.hasSelection || canvas.interacting)
            radius: Tokens.radiusLarge
            color: Theme.withAlpha(Theme.surfaceContainer, 0.94)
            border.width: 1
            border.color: Theme.outlineVariant
            width: 204
            height: 184

            x: {
                const margin = 20;
                const preferRight = canvas.cursorPos.x + margin + width <= root.width - 12;
                return preferRight ? (canvas.cursorPos.x + margin) : Math.max(12, canvas.cursorPos.x - margin - width);
            }
            y: {
                const margin = 20;
                const preferBelow = canvas.cursorPos.y + margin + height <= root.height - 12;
                return preferBelow ? (canvas.cursorPos.y + margin) : Math.max(12, canvas.cursorPos.y - margin - height);
            }

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: 10
                spacing: 8

                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 112
                    radius: Tokens.radiusMedium
                    color: Theme.surfaceLowest
                    border.width: 1
                    border.color: Theme.outlineVariant
                    clip: true

                    LoupePreviewItem {
                        anchors.fill: parent
                        canvas: canvas
                        cursorPos: canvas.cursorPos
                        zoomFactor: 5
                        accentColor: Theme.primary
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8

                    Rectangle {
                        implicitWidth: 18
                        implicitHeight: 18
                        radius: 6
                        color: canvas.cursorColor
                        border.width: 1
                        border.color: Theme.outlineVariant
                    }

                    Text {
                        Layout.fillWidth: true
                        renderType: Text.NativeRendering
                        text: canvas.cursorHex
                        font.family: Tokens.fontMono
                        font.pointSize: Tokens.pointLabelMedium
                        font.weight: Font.Bold
                        color: Theme.ink
                    }

                    Text {
                        renderType: Text.NativeRendering
                        text: `${Math.round(canvas.cursorPos.x)},${Math.round(canvas.cursorPos.y)}`
                        font.family: Tokens.fontMono
                        font.pointSize: Tokens.pointLabelSmall
                        color: Theme.inkMuted
                    }
                }

                Text {
                    Layout.fillWidth: true
                    renderType: Text.NativeRendering
                    text: canvas.hasSelection
                        ? root.t(`${Math.round(canvas.selectionRect.width)}×${Math.round(canvas.selectionRect.height)} · Release`,
                                 `${Math.round(canvas.selectionRect.width)}×${Math.round(canvas.selectionRect.height)} · 松开进入标注`)
                        : ((canvas.hoveredWindowRect.width > 0 && canvas.hoveredWindowRect.height > 0)
                            ? root.t("Click snap · Drag · C hex", "点击吸附 · 拖拽框选 · C复制色值")
                            : root.t("Drag · Right/Esc · C hex", "拖拽选区 · 右键/Esc · C复制色值"))
                    font.family: Tokens.fontSans
                    font.pointSize: Tokens.pointLabelSmall
                    color: Theme.inkMuted
                    elide: Text.ElideRight
                }
            }
        }

        // Top-of-selection Monospace Size & Tool Width Badge (plain items, zero animations on drag)
        Rectangle {
            id: sizeBadge

            visible: canvas.hasSelection
            radius: Tokens.radiusSmall
            color: Theme.withAlpha(Theme.surfaceLowest, 0.90)
            border.width: 1
            border.color: Theme.outlineVariant
            implicitWidth: badgeRow.implicitWidth + 18
            implicitHeight: 28

            x: Math.max(12, Math.min(root.width - width - 12, canvas.selectionRect.x))
            y: canvas.selectionRect.y >= 38
                ? (canvas.selectionRect.y - height - 8)
                : Math.min(root.height - height - 12, canvas.selectionRect.y + 8)

            RowLayout {
                id: badgeRow
                anchors.centerIn: parent
                spacing: 10

                Text {
                    renderType: Text.NativeRendering
                    text: `${Math.round(canvas.selectionRect.width)} × ${Math.round(canvas.selectionRect.height)}`
                    font.family: Tokens.fontMono
                    font.pointSize: Tokens.pointLabelSmall
                    font.weight: Font.DemiBold
                    color: Theme.ink
                }

                Text {
                    visible: canvas.activeTool !== 0 || canvas.hasSelectedAnnotation
                    renderType: Text.NativeRendering
                    text: (canvas.activeTool === 8 || canvas.selectedAnnotationTool === 8)
                        ? `${canvas.fontSize}px`
                        : `${canvas.strokeWidth}px`
                    font.family: Tokens.fontMono
                    font.pointSize: Tokens.pointLabelSmall
                    color: Theme.primary
                }
            }
        }

        // Floating Material 3 Expressive Pill Annotation Toolbar Dock
        StyledRect {
            id: toolbarDock

            visible: canvas.hasSelection && !canvas.interacting
            radius: Tokens.radiusExtraLarge
            color: Theme.withAlpha(Theme.surfaceContainer, 0.95)
            border.width: 1
            border.color: Theme.outlineVariant
            implicitWidth: Math.min(root.width - 24, dockRow.implicitWidth + 16)
            implicitHeight: 50

            x: {
                const pref = canvas.selectionRect.x + canvas.selectionRect.width - width;
                return Math.max(12, Math.min(root.width - width - 12, pref));
            }
            y: {
                const below = canvas.selectionRect.y + canvas.selectionRect.height + 10;
                if (below + height <= root.height - 12)
                    return below;
                const above = canvas.selectionRect.y - height - 10;
                if (above >= 12)
                    return above;
                return Math.max(12, canvas.selectionRect.y + canvas.selectionRect.height - height - 12);
            }

            RowLayout {
                id: dockRow

                anchors.centerIn: parent
                spacing: 2

                // Move / Select mode button
                VeyraIconButton {
                    size: 34
                    iconSize: Tokens.pointIconMedium
                    icon: "arrow_selector_tool"
                    variant: canvas.activeTool === 0 ? "filled" : "text"
                    onClicked: {
                        if (root.editingText)
                            root.commitInlineText();
                        canvas.activeTool = 0;
                        rootFocus.forceActiveFocus();
                    }
                }

                // 12 Flameshot-parity annotation tools
                Repeater {
                    model: root.drawTools

                    delegate: VeyraIconButton {
                        required property var modelData
                        size: 34
                        iconSize: Tokens.pointIconMedium
                        icon: modelData.icon
                        iconFill: canvas.activeTool === modelData.id ? 1.0 : 0.0
                        variant: canvas.activeTool === modelData.id ? "filled" : "text"
                        onClicked: {
                            if (root.editingText)
                                root.commitInlineText();
                            canvas.activeTool = (canvas.activeTool === modelData.id) ? 0 : modelData.id;
                            rootFocus.forceActiveFocus();
                        }
                    }
                }

                // Divider
                Rectangle {
                    Layout.preferredWidth: 1
                    Layout.preferredHeight: 22
                    Layout.leftMargin: 3
                    Layout.rightMargin: 3
                    color: Theme.outlineVariant
                }

                // Color & Stroke Width Popover Toggle
                StyledRect {
                    implicitWidth: 32
                    implicitHeight: 32
                    radius: 16
                    color: root.colorPopoverOpen ? Theme.primaryContainer : Theme.surfaceHigh
                    border.width: 1
                    border.color: root.colorPopoverOpen ? Theme.primary : Theme.outlineVariant

                    Rectangle {
                        anchors.centerIn: parent
                        width: 16
                        height: 16
                        radius: 8
                        color: canvas.activeColor
                        border.width: 1.5
                        border.color: Theme.ink
                    }

                    StateLayer {
                        radius: 16
                        onClicked: root.colorPopoverOpen = !root.colorPopoverOpen
                    }
                }

                VeyraIconButton {
                    visible: canvas.hasSelectedAnnotation
                    size: 34
                    icon: "delete"
                    variant: "text"
                    onClicked: {
                        canvas.deleteSelectedAnnotation();
                        rootFocus.forceActiveFocus();
                    }
                }

                VeyraIconButton {
                    size: 34
                    icon: "undo"
                    variant: "text"
                    enabled: canvas.canUndo
                    onClicked: {
                        canvas.undo();
                        rootFocus.forceActiveFocus();
                    }
                }

                VeyraIconButton {
                    size: 34
                    icon: "redo"
                    variant: "text"
                    enabled: canvas.canRedo
                    onClicked: {
                        canvas.redo();
                        rootFocus.forceActiveFocus();
                    }
                }

                Rectangle {
                    Layout.preferredWidth: 1
                    Layout.preferredHeight: 22
                    Layout.leftMargin: 3
                    Layout.rightMargin: 3
                    color: Theme.outlineVariant
                }

                VeyraIconButton {
                    size: 34
                    icon: "push_pin"
                    variant: "tonal"
                    onClicked: {
                        if (root.editingText)
                            root.commitInlineText();
                        Capture.pinCroppedImage();
                    }
                }

                VeyraIconButton {
                    size: 34
                    icon: "save"
                    variant: "tonal"
                    onClicked: {
                        if (root.editingText)
                            root.commitInlineText();
                        Capture.saveCroppedToDefault();
                    }
                }

                VeyraIconButton {
                    size: 34
                    icon: "close"
                    variant: "surface"
                    onClicked: Capture.cancelOverlay()
                }

                VeyraButton {
                    implicitHeight: 34
                    variant: "filled"
                    icon: "check"
                    text: root.t("Copy", "复制")
                    onClicked: {
                        if (root.editingText)
                            root.commitInlineText();
                        Capture.copyCroppedToClipboard();
                    }
                }
            }
        }

        // Color & Stroke Size Floating Sheet
        StyledRect {
            id: colorPopover

            visible: toolbarDock.visible && root.colorPopoverOpen
            radius: Tokens.radiusLargeIncreased
            color: Theme.withAlpha(Theme.surfaceContainer, 0.97)
            border.width: 1
            border.color: Theme.outlineVariant
            implicitWidth: popCol.implicitWidth + 24
            implicitHeight: popCol.implicitHeight + 24

            x: Math.max(12, Math.min(root.width - width - 12, toolbarDock.x + toolbarDock.width - width - 80))
            y: toolbarDock.y >= height + 16
                ? (toolbarDock.y - height - 8)
                : Math.min(root.height - height - 12, toolbarDock.y + toolbarDock.height + 8)

            ColumnLayout {
                id: popCol

                anchors.centerIn: parent
                spacing: 10

                RowLayout {
                    spacing: 8
                    Repeater {
                        model: root.colorChoices

                        delegate: StyledRect {
                            id: sw

                            required property string modelData
                            readonly property bool active: Qt.colorEqual(canvas.activeColor, modelData)

                            implicitWidth: 26
                            implicitHeight: 26
                            radius: 13
                            color: modelData
                            border.width: active ? 2.5 : 1
                            border.color: active ? Theme.ink : Theme.outlineVariant

                            StateLayer {
                                radius: 13
                                onClicked: {
                                    canvas.activeColor = sw.modelData;
                                    Capture.defaultColor = sw.modelData;
                                }
                            }
                        }
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 10

                    VeyraText {
                        text: root.t("Size", "粗细")
                        font.pointSize: Tokens.pointLabelSmall
                        color: Theme.inkMuted
                    }

                    VeyraSlider {
                        Layout.fillWidth: true
                        from: 1
                        to: 20
                        stepSize: 1
                        unit: " px"
                        value: canvas.strokeWidth
                        onMoved: v => {
                            const w = Math.round(v);
                            canvas.strokeWidth = w;
                            Capture.defaultStrokeWidth = w;
                        }
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 10

                    VeyraText {
                        text: root.t("Font", "字号")
                        font.pointSize: Tokens.pointLabelSmall
                        color: Theme.inkMuted
                    }

                    VeyraSlider {
                        Layout.fillWidth: true
                        from: 12
                        to: 72
                        stepSize: 2
                        unit: " px"
                        value: canvas.fontSize
                        onMoved: v => {
                            const sz = Math.round(v);
                            canvas.fontSize = sz;
                            Capture.defaultFontSize = sz;
                        }
                    }
                }
            }
        }

        // Backdrop click outside text box commits typed text cleanly
        MouseArea {
            anchors.fill: parent
            visible: root.editingText
            z: 20
            acceptedButtons: Qt.LeftButton | Qt.RightButton
            onPressed: mouse => {
                mouse.accepted = true;
                if (mouse.button === Qt.RightButton)
                    root.cancelInlineText();
                else
                    root.commitInlineText();
            }
        }

        // Inline Text Tool Entry Box
        Rectangle {
            id: inlineTextBox

            visible: root.editingText
            z: 21
            x: Math.max(12, Math.min(root.width - width - 12, root.textAnchorX))
            y: Math.max(12, Math.min(root.height - height - 12, root.textAnchorY - 8))
            width: Math.max(240, Math.min(root.width - 40, inlineTextInput.contentWidth + 72))
            height: Math.max(44, inlineTextInput.contentHeight + 20)
            radius: Tokens.radiusMedium
            color: Theme.withAlpha(Theme.surfaceLowest, 0.96)
            border.width: 2
            border.color: Theme.primary

            MouseArea {
                anchors.fill: parent
                onPressed: mouse => {
                    mouse.accepted = true;
                    inlineTextInput.forceActiveFocus();
                }
            }

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 12
                anchors.rightMargin: 8
                spacing: 6

                TextInput {
                    id: inlineTextInput

                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    verticalAlignment: TextInput.AlignVCenter
                    color: canvas.activeColor
                    selectionColor: Theme.primaryContainer
                    selectedTextColor: Theme.primaryContainerInk
                    cursorVisible: activeFocus
                    font.family: Tokens.fontSans
                    font.pixelSize: canvas.fontSize
                    font.weight: Font.DemiBold
                    selectByMouse: true
                    activeFocusOnTab: true

                    Keys.onReturnPressed: event => {
                        if (inlineTextInput.preeditText.length === 0) {
                            event.accepted = true;
                            root.commitInlineText();
                        }
                    }
                    Keys.onEnterPressed: event => {
                        if (inlineTextInput.preeditText.length === 0) {
                            event.accepted = true;
                            root.commitInlineText();
                        }
                    }
                    Keys.onEscapePressed: event => {
                        if (inlineTextInput.preeditText.length === 0) {
                            event.accepted = true;
                            root.cancelInlineText();
                        }
                    }

                    Text {
                        anchors.fill: parent
                        verticalAlignment: Text.AlignVCenter
                        visible: inlineTextInput.text.length === 0 && inlineTextInput.preeditText.length === 0
                        text: root.t("Type text · Enter", "输入文字 · 回车确认")
                        color: Theme.inkMuted
                        font.family: Tokens.fontSans
                        font.pixelSize: Math.max(12, canvas.fontSize - 2)
                        elide: Text.ElideRight
                    }
                }

                VeyraIconButton {
                    size: 28
                    iconSize: Tokens.pointIconSmall
                    icon: "check"
                    variant: "tonal"
                    onClicked: root.commitInlineText()
                }
            }
        }
    }
}
