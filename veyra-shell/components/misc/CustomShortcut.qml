// Modified for Veyra (2026-12-02): Removed Quickshell.Hyprland GlobalShortcut dependency;
// compositor shortcuts trigger drawers over Veyra NDJSON v1 IPC instead.
import QtQuick

QtObject {
    property string appid: "veyra"
    property string name: ""
    property string description: ""

    signal pressed
    signal released
}
