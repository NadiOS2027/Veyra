// Modified for Veyra (2026-12-03): Interactive compositor keybinding editor inside Nexus bound reactively to org.veyra.Services1 and veyra-compositor IPC (ADR-014).
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Caelestia.Config
import Caelestia.I18n
import Caelestia.Services
import qs.components
import qs.components.controls
import qs.services
import qs.modules.nexus.common

PageBase {
    id: root

    readonly property var kbCfg: VeyraServices.config?.keybindings ?? ({})
    property string recordingKey: ""
    property string errorMessage: ""

    readonly property var defaultBindings: ({
        toggle_launcher: "Super+D",
        open_terminal: "Super+Return",
        open_files: "Super+E",
        toggle_clipboard: "Super+V",
        capture_region: "Shift+Super+S",
        capture_fullscreen: "Print",
        lock_session: "Super+Q",
        close_focused: "Super+X",
        toggle_maximize: "Super+M",
        toggle_fullscreen: "Super+N",
        toggle_floating: "Super+F",
        focus_left: "Super+H",
        focus_right: "Super+L",
        focus_up: "Super+K",
        focus_down: "Super+J",
        move_column_left: "Shift+Super+H",
        move_column_right: "Shift+Super+L",
        cycle_column_width: "Super+R",
        center_column: "Super+C",
        toggle_stack: "Super+S",
        move_workspace_prev: "Super+Up",
        move_workspace_next: "Super+Down",
        cycle_output: "Super+O",
        move_window_to_output: "Shift+Super+O",
        toggle_emily_text: "Super+A",
        toggle_prism_ab: "Super+P",
        quit_compositor: "Super+Escape"
    })

    function qtKeyToToken(key: int): string {
        if (key >= Qt.Key_A && key <= Qt.Key_Z)
            return String.fromCharCode(key);
        if (key >= Qt.Key_0 && key <= Qt.Key_9)
            return String.fromCharCode(key);
        if (key >= Qt.Key_F1 && key <= Qt.Key_F12)
            return `F${key - Qt.Key_F1 + 1}`;
        switch (key) {
        case Qt.Key_Space:
            return "Space";
        case Qt.Key_Escape:
            return "Escape";
        case Qt.Key_Return:
        case Qt.Key_Enter:
            return "Return";
        case Qt.Key_Tab:
        case Qt.Key_Backtab:
            return "Tab";
        case Qt.Key_Backspace:
            return "BackSpace";
        case Qt.Key_Delete:
            return "Delete";
        case Qt.Key_Left:
            return "Left";
        case Qt.Key_Right:
            return "Right";
        case Qt.Key_Up:
            return "Up";
        case Qt.Key_Down:
            return "Down";
        case Qt.Key_Home:
            return "Home";
        case Qt.Key_End:
            return "End";
        case Qt.Key_PageUp:
            return "PageUp";
        case Qt.Key_PageDown:
            return "PageDown";
        case Qt.Key_Comma:
        case Qt.Key_Less:
            return "Comma";
        case Qt.Key_Period:
        case Qt.Key_Greater:
            return "Period";
        case Qt.Key_BracketLeft:
        case Qt.Key_BraceLeft:
            return "BracketLeft";
        case Qt.Key_BracketRight:
        case Qt.Key_BraceRight:
            return "BracketRight";
        case Qt.Key_Minus:
        case Qt.Key_Underscore:
            return "Minus";
        case Qt.Key_Equal:
        case Qt.Key_Plus:
            return "Equal";
        case Qt.Key_Slash:
        case Qt.Key_Question:
            return "Slash";
        case Qt.Key_Semicolon:
        case Qt.Key_Colon:
            return "Semicolon";
        case Qt.Key_Apostrophe:
        case Qt.Key_QuoteDbl:
            return "Apostrophe";
        case Qt.Key_QuoteLeft:
        case Qt.Key_AsciiTilde:
            return "Grave";
        case Qt.Key_Backslash:
        case Qt.Key_Bar:
            return "Backslash";
        case Qt.Key_Print:
        case Qt.Key_SysReq:
            return "Print";
        default:
            return "";
        }
    }

    function applyBinding(actionKey: string, combo: string): void {
        errorMessage = "";
        if (!VeyraServices.available) {
            errorMessage = Tr.tr("veyra-services unavailable; cannot save shortcut");
            return;
        }
        const ok = VeyraServices.setValue(`keybindings.${actionKey}`, combo);
        if (!ok) {
            errorMessage = String(VeyraServices.effectiveState?.last_error ?? "") || Tr.tr("Invalid or conflicting shortcut: %1").arg(combo);
        }
    }

    function startRecording(actionKey: string): void {
        if (recordingKey === actionKey) {
            recordingKey = "";
            return;
        }
        errorMessage = "";
        recordingKey = actionKey;
        keyCaptureFocus.forceActiveFocus();
    }

    title: Tr.tr("Shortcuts")

    component BindingRow: ConnectedRect {
        id: rowRoot

        required property string actionKey
        required property string label
        property string subtext: ""

        readonly property bool isRecording: root.recordingKey === actionKey
        readonly property string currentCombo: String(root.kbCfg[actionKey] ?? root.defaultBindings[actionKey] ?? "")

        Layout.fillWidth: true
        implicitHeight: rowInner.implicitHeight + Tokens.padding.medium * 2

        RowLayout {
            id: rowInner

            anchors.fill: parent
            anchors.margins: Tokens.padding.medium
            anchors.leftMargin: Tokens.padding.largeIncreased
            anchors.rightMargin: Tokens.padding.largeIncreased
            spacing: Tokens.spacing.medium

            ColumnLayout {
                Layout.fillWidth: true
                spacing: 0

                StyledText {
                    Layout.fillWidth: true
                    text: rowRoot.label
                    font: Tokens.font.body.small
                    elide: Text.ElideRight
                }

                StyledText {
                    Layout.fillWidth: true
                    visible: rowRoot.subtext.length > 0
                    text: rowRoot.subtext
                    color: Colours.palette.m3outline
                    font: Tokens.font.label.small
                    elide: Text.ElideRight
                }
            }

            StyledRect {
                color: rowRoot.isRecording ? Colours.tPalette.m3primaryContainer : Colours.tPalette.m3surfaceContainerHigh
                radius: Tokens.rounding.small
                implicitWidth: comboLabel.implicitWidth + Tokens.padding.medium * 2
                implicitHeight: comboLabel.implicitHeight + Tokens.padding.small * 2

                StyledText {
                    id: comboLabel

                    anchors.centerIn: parent
                    text: rowRoot.isRecording ? Tr.tr("Press keys… (Esc cancel)") : rowRoot.currentCombo
                    color: rowRoot.isRecording ? Colours.palette.m3onPrimaryContainer : Colours.palette.m3onSurface
                    font: Tokens.font.label.medium
                }
            }

            IconTextButton {
                text: rowRoot.isRecording ? Tr.tr("Cancel") : Tr.tr("Edit")
                icon: rowRoot.isRecording ? "close" : "edit"
                type: IconTextButton.Tonal
                onClicked: root.startRecording(rowRoot.actionKey)
            }
        }
    }

    ColumnLayout {
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.top: parent.top
        width: root.cappedWidth
        spacing: Tokens.spacing.extraSmall / 2

        FocusScope {
            id: keyCaptureFocus

            Layout.preferredWidth: 0
            Layout.preferredHeight: 0
            Layout.maximumHeight: 0
            focus: root.recordingKey.length > 0

            Keys.onPressed: event => {
                if (!root.recordingKey)
                    return;
                const k = event.key;
                if (k === Qt.Key_Control || k === Qt.Key_Shift || k === Qt.Key_Alt || k === Qt.Key_Meta || k === Qt.Key_Super_L || k === Qt.Key_Super_R) {
                    event.accepted = true;
                    return;
                }
                const mods = event.modifiers;
                if (k === Qt.Key_Escape && mods === Qt.NoModifier) {
                    root.recordingKey = "";
                    event.accepted = true;
                    return;
                }
                const token = root.qtKeyToToken(k);
                if (!token) {
                    root.errorMessage = Tr.tr("Unsupported key for shortcut");
                    root.recordingKey = "";
                    event.accepted = true;
                    return;
                }
                const parts = [];
                if (mods & Qt.ControlModifier)
                    parts.push("Ctrl");
                if (mods & Qt.AltModifier)
                    parts.push("Alt");
                if (mods & Qt.ShiftModifier)
                    parts.push("Shift");
                if (mods & Qt.MetaModifier)
                    parts.push("Super");
                if (parts.length === 0 && !token.startsWith("F") && token !== "Print") {
                    root.errorMessage = Tr.tr("Shortcut must include Ctrl, Alt, Super, Print, or a function key");
                    event.accepted = true;
                    return;
                }
                parts.push(token);
                const targetKey = root.recordingKey;
                root.recordingKey = "";
                root.applyBinding(targetKey, parts.join("+"));
                event.accepted = true;
            }
        }

        ConnectedRect {
            visible: root.errorMessage.length > 0
            first: true
            last: true
            Layout.fillWidth: true
            color: Colours.tPalette.m3errorContainer
            implicitHeight: errRow.implicitHeight + Tokens.padding.medium * 2

            RowLayout {
                id: errRow

                anchors.fill: parent
                anchors.margins: Tokens.padding.medium
                anchors.leftMargin: Tokens.padding.largeIncreased
                anchors.rightMargin: Tokens.padding.largeIncreased
                spacing: Tokens.spacing.small

                MaterialIcon {
                    text: "error"
                    color: Colours.palette.m3onErrorContainer
                    fontStyle: Tokens.font.icon.medium
                }

                StyledText {
                    Layout.fillWidth: true
                    text: root.errorMessage
                    color: Colours.palette.m3onErrorContainer
                    font: Tokens.font.body.small
                    wrapMode: Text.WordWrap
                }
            }
        }

        SectionHeader {
            first: true
            text: Tr.tr("Session & Launcher")
        }

        BindingRow {
            first: true
            actionKey: "toggle_launcher"
            label: Tr.tr("Toggle launcher")
        }

        BindingRow {
            actionKey: "open_terminal"
            label: Tr.tr("Open terminal")
        }

        BindingRow {
            actionKey: "open_files"
            label: Tr.tr("Open file manager")
        }

        BindingRow {
            actionKey: "toggle_clipboard"
            label: Tr.tr("Toggle clipboard history")
        }

        BindingRow {
            actionKey: "toggle_emily_text"
            label: Tr.tr("Ask Emily")
        }

        BindingRow {
            actionKey: "capture_region"
            label: Tr.tr("Region screenshot")
        }

        BindingRow {
            actionKey: "capture_fullscreen"
            label: Tr.tr("Fullscreen screenshot")
        }

        BindingRow {
            actionKey: "lock_session"
            label: Tr.tr("Lock session")
        }

        BindingRow {
            last: true
            actionKey: "quit_compositor"
            label: Tr.tr("Exit compositor session")
            subtext: Tr.tr("Note: Ctrl+Alt+F1..F12 remain reserved for TTY VT switching")
        }

        SectionHeader {
            text: Tr.tr("Windows")
        }

        BindingRow {
            first: true
            actionKey: "close_focused"
            label: Tr.tr("Close focused window")
        }

        BindingRow {
            actionKey: "toggle_maximize"
            label: Tr.tr("Maximize / restore window")
        }

        BindingRow {
            actionKey: "toggle_fullscreen"
            label: Tr.tr("Toggle fullscreen")
        }

        BindingRow {
            last: true
            actionKey: "toggle_floating"
            label: Tr.tr("Toggle floating mode")
        }

        SectionHeader {
            text: Tr.tr("Flow Columns & Workspaces")
        }

        BindingRow {
            first: true
            actionKey: "focus_left"
            label: Tr.tr("Focus column left")
        }

        BindingRow {
            actionKey: "focus_right"
            label: Tr.tr("Focus column right")
        }

        BindingRow {
            actionKey: "focus_up"
            label: Tr.tr("Focus window up")
        }

        BindingRow {
            actionKey: "focus_down"
            label: Tr.tr("Focus window down")
        }

        BindingRow {
            actionKey: "move_column_left"
            label: Tr.tr("Move column left")
        }

        BindingRow {
            actionKey: "move_column_right"
            label: Tr.tr("Move column right")
        }

        BindingRow {
            actionKey: "cycle_column_width"
            label: Tr.tr("Cycle column width preset")
        }

        BindingRow {
            actionKey: "center_column"
            label: Tr.tr("Center focused column")
        }

        BindingRow {
            actionKey: "toggle_stack"
            label: Tr.tr("Stack / expel with left column")
        }

        BindingRow {
            actionKey: "move_workspace_prev"
            label: Tr.tr("Move window to previous workspace")
        }

        BindingRow {
            last: true
            actionKey: "move_workspace_next"
            label: Tr.tr("Move window to next workspace")
        }

        SectionHeader {
            text: Tr.tr("Display & Prism")
        }

        BindingRow {
            first: true
            actionKey: "cycle_output"
            label: Tr.tr("Cycle active display")
        }

        BindingRow {
            actionKey: "move_window_to_output"
            label: Tr.tr("Move window to next display")
        }

        BindingRow {
            actionKey: "toggle_prism_ab"
            label: Tr.tr("Toggle Prism supersampling A/B")
        }

        ConnectedRect {
            last: true
            Layout.fillWidth: true
            implicitHeight: resetRow.implicitHeight + Tokens.padding.medium * 2

            RowLayout {
                id: resetRow

                anchors.fill: parent
                anchors.margins: Tokens.padding.medium
                anchors.leftMargin: Tokens.padding.largeIncreased
                anchors.rightMargin: Tokens.padding.largeIncreased

                StyledText {
                    Layout.fillWidth: true
                    text: Tr.tr("Restore all compositor shortcuts to Veyra defaults")
                    color: Colours.palette.m3outline
                    font: Tokens.font.label.small
                    wrapMode: Text.WordWrap
                }

                IconTextButton {
                    text: Tr.tr("Reset defaults")
                    icon: "restart_alt"
                    type: IconTextButton.Tonal
                    onClicked: {
                        root.recordingKey = "";
                        root.errorMessage = "";
                        VeyraServices.patchConfig({ keybindings: root.defaultBindings });
                    }
                }
            }
        }
    }
}
