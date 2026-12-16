import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ApplicationWindow {
    id: win

    readonly property var req: {
        const raw = Qt.application.arguments.find(a => a.startsWith("--req="));
        if (!raw)
            return ({});
        try {
            return JSON.parse(raw.slice(6));
        } catch (e) {
            return ({});
        }
    }

    visible: true
    width: 440
    height: 220
    title: req.title || "Veyra Portal Permission"
    flags: Qt.Dialog

    property bool decided: false

    onClosing: {
        if (!decided)
            Qt.exit(1);
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 20
        spacing: 14

        Label {
            Layout.fillWidth: true
            text: win.req.title || "Permission Request"
            font.bold: true
            font.pixelSize: 16
            wrapMode: Text.WordWrap
        }

        Label {
            Layout.fillWidth: true
            Layout.fillHeight: true
            text: win.req.body || (`Application '${win.req.app_id || "unknown"}' requests access (${win.req.portal || "desktop"}).`)
            wrapMode: Text.WordWrap
        }

        RowLayout {
            Layout.fillWidth: true
            Layout.alignment: Qt.AlignRight
            spacing: 10

            Button {
                text: "Deny"
                onClicked: {
                    win.decided = true;
                    Qt.exit(1);
                }
            }

            Button {
                highlighted: true
                text: "Allow"
                onClicked: {
                    win.decided = true;
                    Qt.exit(0);
                }
            }
        }
    }
}
