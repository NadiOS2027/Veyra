import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
MDialog {
    id: dialog
    objectName: "smartPlaylistDialog"
    property string playlistId: ""
    property int daysFilter: 0
    title: playlistId ? Theme.t("Edit rules") : Theme.t("New smart playlist")
    width: fitWidth(480); height: fitHeight(720)
    modal: true; standardButtons: Dialog.Cancel | Dialog.Ok; acceptText: Theme.t("Save")
    initialFocus: body.item ? body.item.firstField : null; acceptEnabled: body.item ? body.item.firstField.text.trim().length>0 : false
    scrollSource: body.item ? body.item.scrolling : null
    function edit(id) {
        built=true;
        body.item.populate(id);
        open();
    }
    onAccepted: body.item.save()
    // Loader creates the whole form synchronously before the enter transition.
    // Keep it after first use so reopening retains the existing control state.
    // https://doc.qt.io/qt-6/qtquick-performance.html#lazy-initialization
    Loader {
        id: body
        anchors.fill: parent
        active: dialog.built
        sourceComponent: Item {
            readonly property Item firstField: nameField
            readonly property Flickable scrolling: scroll.contentItem
            function populate(id) {
                const p=app.smartPlaylist(id), rules=p.rules || {};
                playlistId=id; nameField.text=p.title || ""; artistField.text=rules.artist || "";
                titleField.text=rules.title || ""; albumField.text=rules.album || "";
                yearFrom.text=rules.yearFrom ? String(rules.yearFrom) : ""; yearTo.text=rules.yearTo ? String(rules.yearTo) : "";
                minutesFrom.text=rules.minSeconds ? String(Math.round(rules.minSeconds/60)) : "";
                minutesTo.text=rules.maxSeconds ? String(Math.round(rules.maxSeconds/60)) : "";
                daysFilter=rules.days || 0; likedSwitch.checked=!!rules.likedOnly;
            }
            function save() {
                const id=app.saveSmartPlaylist(playlistId,nameField.text,{
                    artist:artistField.text,title:titleField.text,album:albumField.text,
                    source:"local",days:daysFilter,likedOnly:likedSwitch.checked,
                    yearFrom:parseInt(yearFrom.text) || 0,yearTo:parseInt(yearTo.text) || 0,
                    minSeconds:(parseInt(minutesFrom.text) || 0)*60,maxSeconds:(parseInt(minutesTo.text) || 0)*60});
                if(id)app.openPlaylist(id);
            }
            ScrollView {
                id: scroll; objectName: "smartScroll"; anchors.fill: parent; clip: true; contentWidth: availableWidth; contentHeight: fields.y+fields.implicitHeight; rightPadding: 10
                ScrollBar.vertical: MScrollBar { parent: scroll; x: scroll.width-width; height: scroll.availableHeight; orientation: Qt.Vertical }
                ColumnLayout {
                    // OutlinedTextField.kt:160-162 floats a focused label across its
                    // top border. Leave half its height above the first field
                    // so the clipped ScrollView does not cut that label off.
                    id: fields; y: Math.ceil(Theme.labelMedium/2)+2; width: scroll.availableWidth; spacing: 12
                    // OutlinedTextField.kt:160-162 passes one label to the decoration and
                    // input semantics. Each rule uses that label, including both
                    // ends of a range, so its name stays with the control.
                    MTextField { id: nameField; objectName: "smartName"; Layout.fillWidth: true; maximumLength: 120; label: Theme.t("Name") }
                    MTextField { id: artistField; objectName: "smartArtist"; Layout.fillWidth: true; maximumLength: 120; label: Theme.t("Artist contains") }
                    MTextField { id: titleField; objectName: "smartTitle"; Layout.fillWidth: true; maximumLength: 120; label: Theme.t("Title contains") }
                    MTextField { id: albumField; objectName: "smartAlbum"; Layout.fillWidth: true; maximumLength: 120; label: Theme.t("Album contains") }
                    RowLayout {
                        Layout.fillWidth: true; spacing: 8
                        MTextField { id: yearFrom; objectName: "smartYearFrom"; Layout.fillWidth: true; maximumLength: 4; label: Theme.t("From year"); inputMethodHints: Qt.ImhDigitsOnly; validator: IntValidator { bottom: 0; top: 9999 } }
                        MTextField { id: yearTo; objectName: "smartYearTo"; Layout.fillWidth: true; maximumLength: 4; label: Theme.t("To year"); inputMethodHints: Qt.ImhDigitsOnly; validator: IntValidator { bottom: 0; top: 9999 } }
                    }
                    RowLayout {
                        Layout.fillWidth: true; spacing: 8
                        MTextField { id: minutesFrom; objectName: "smartMinutesFrom"; Layout.fillWidth: true; maximumLength: 3; label: Theme.t("Shortest minutes"); inputMethodHints: Qt.ImhDigitsOnly; validator: IntValidator { bottom: 0; top: 600 } }
                        MTextField { id: minutesTo; objectName: "smartMinutesTo"; Layout.fillWidth: true; maximumLength: 3; label: Theme.t("Longest minutes"); inputMethodHints: Qt.ImhDigitsOnly; validator: IntValidator { bottom: 0; top: 600 } }
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        SungText { text: Theme.t("Last played"); Layout.fillWidth: true }
                        MButton { objectName: "smartPlayed"; text: dialog.daysFilter===0?Theme.t("Any time"):dialog.daysFilter===-1?Theme.t("Never"):Theme.tf("Over %1 days ago",[dialog.daysFilter]); tonal: true; onClicked: played.popup(this,0,height) }
                    }
                    MSwitch { id: likedSwitch; objectName: "smartLiked"; text: Theme.t("Liked songs only") }
                    SungText { text: Theme.t("Matches saved local music. All rules apply. A year or length rule skips songs that have no year or duration."); color: Theme.muted; font.pixelSize: Theme.bodySmall; wrapMode: Text.Wrap; Layout.fillWidth: true }
                }
            }
            MMenu { id: played; Repeater { model: [0,-1,7,30,90,365]; MMenuItem { required property int modelData; text: modelData===0?Theme.t("Any time"):modelData===-1?Theme.t("Never"):Theme.tf("Over %1 days ago",[modelData]); checkable: true; checked: dialog.daysFilter===modelData; onTriggered: dialog.daysFilter=modelData } } }
        }
    }
}
