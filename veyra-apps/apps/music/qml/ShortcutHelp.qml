import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

MDialog {
    id: dialog
    objectName: "shortcutHelp"
    width: fitWidth(540); height: fitHeight(660)
    initialFocus: shortcuts
    title: Theme.t("Keyboard shortcuts"); modal: true; standardButtons: Dialog.Close
    scrollSource: shortcuts
    contentItem: ListView {
        id: shortcuts; objectName: "shortcutList"; clip: true; spacing: 4
        boundsBehavior: Flickable.StopAtBounds
        model: dialog.visible ? [
            [Theme.t("Search music"),"Ctrl+K / Ctrl+F"],
            [Theme.t("Quick actions"),"Ctrl+Shift+P"],
            [Theme.t("Show playing song"),"Ctrl+J"],
            [Theme.t("Queue"),"Ctrl+L"],
            [Theme.t("Lyrics"),"Ctrl+Y"],
            [Theme.t("Play / pause¹"),"Space"],
            [Theme.t("Previous / next track"),"Ctrl+← / →"],
            [Theme.t("Seek 10 seconds¹"),"← / →"],
            [Theme.t("Volume¹"),"Ctrl+↑ / ↓"],
            [Theme.t("Mute¹"),"M"],
            [Theme.t("Back"),"Alt+←"],
            [Theme.t("Mini player"),"Ctrl+M"],
            [Theme.t("Immersive player"),"F11"],
            [Theme.t("Select all songs²"),"Ctrl+A"],
            [Theme.t("Extend selection²"),"Shift+↑ / ↓"],
            [Theme.t("Toggle selection²"),"Ctrl+Space"],
            [Theme.t("Play focused song²"),"Enter"],
            [Theme.t("Track menu²"),"Shift+F10"],
            [Theme.t("Remove selection²"),"Delete"],
            [Theme.t("Close / clear selection"),"Esc"],
            [Theme.t("Keyboard shortcuts¹"),"? / F1"],
            [Theme.t("Quit"),"Ctrl+Q"]
        ] : []
        ScrollBar.vertical: MScrollBar {}
        delegate: RowLayout {
            required property var modelData
            width: shortcuts.width-12; height: Math.max(48,description.implicitHeight+16); spacing: 16
            SungText { id: description; text: modelData[0]; Layout.fillWidth: true; wrapMode: Text.Wrap; font.pixelSize: Theme.bodyMedium }
            // ListTokens.kt:341-342 sets ItemTrailingSupportingTextColor to OnSurfaceVariant;
            // these key combinations support the action label at the row end.
            SungText { objectName: "shortcutKeys"; text: modelData[1]; Layout.preferredWidth: 155; horizontalAlignment: Text.AlignRight; color: Theme.muted; font.pixelSize: Theme.labelLarge; labelRole: true }
        }
        footer: SungText { width: shortcuts.width-16; text: Theme.t("¹ Outside text fields and controls. ² With the song list focused."); wrapMode: Text.Wrap; color: Theme.muted; font.pixelSize: Theme.bodySmall; topPadding: 16 }
    }
}
