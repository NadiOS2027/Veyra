import QtQuick
import QtQuick.Dialogs

Item {
    id: root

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

    function emitSelected(urls) {
        for (let i = 0; i < urls.length; ++i) {
            let s = String(urls[i]);
            if (s.startsWith("file://"))
                s = s.slice(7);
            console.log(decodeURIComponent(s));
        }
    }

    FileDialog {
        id: fileDialog
        title: root.req.title || "Select File"
        fileMode: root.req.mode === "SaveFile" ? FileDialog.SaveFile
            : (root.req.multiple ? FileDialog.OpenFiles : FileDialog.OpenFile)
        onAccepted: {
            if (selectedFiles && selectedFiles.length > 0)
                root.emitSelected(selectedFiles);
            else if (selectedFile)
                root.emitSelected([selectedFile]);
            Qt.exit(0);
        }
        onRejected: Qt.exit(1)
    }

    FolderDialog {
        id: folderDialog
        title: root.req.title || "Select Folder"
        onAccepted: {
            if (selectedFolder)
                root.emitSelected([selectedFolder]);
            Qt.exit(0);
        }
        onRejected: Qt.exit(1)
    }

    Component.onCompleted: {
        if (req.directory)
            folderDialog.open();
        else
            fileDialog.open();
    }
}
