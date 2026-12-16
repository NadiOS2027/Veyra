pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Caelestia.Components
import Caelestia.Config
import Caelestia.I18n
import Caelestia.Multimedia
import Caelestia.Services
import qs.components
import qs.components.controls
import qs.components.filedialog
import qs.components.widgets
import qs.services
import qs.utils
import qs.modules.nexus.common

PageBase {
    id: root

    readonly property var appearanceCfg: VeyraServices.config?.appearance ?? ({})
    readonly property bool isNadiOS: (SysInfo.osId ?? "").toLowerCase() === "nadios" || (SysInfo.osName ?? "").trim() === "Nadi OS"
    readonly property bool scheduleEnabled: Boolean(root.appearanceCfg.auto_color_scheme_schedule ?? false)
    property string editingMode: Colours.light ? "light" : "dark"
    property string browseTargetMode: "dark"
    property bool showAddSetCard: false
    property string newSetName: ""
    property string newSetLightPath: ""
    property string newSetDarkPath: ""
    property string confirmDeletePairId: ""

    readonly property var quickWallpapers: {
        const seen = {};
        const out = [];
        for (const w of Wallpapers.builtInWallpapers) {
            if (w && w.path && !seen[w.path]) {
                seen[w.path] = true;
                out.push({ path: String(w.path), name: String(w.name) });
            }
        }
        let localAdded = 0;
        for (const w of Wallpapers.list) {
            if (localAdded >= 6)
                break;
            if (w && !w.isDir && w.path && !seen[w.path]) {
                seen[w.path] = true;
                out.push({ path: String(w.path), name: String(w.name) });
                localAdded += 1;
            }
        }
        return out;
    }

    readonly property list<MenuItem> lightTimeItems: [
        MenuItem { text: "05:00"; value: "05:00" },
        MenuItem { text: "05:30"; value: "05:30" },
        MenuItem { text: "06:00"; value: "06:00" },
        MenuItem { text: "06:30"; value: "06:30" },
        MenuItem { text: "07:00"; value: "07:00" },
        MenuItem { text: "07:30"; value: "07:30" },
        MenuItem { text: "08:00"; value: "08:00" },
        MenuItem { text: "08:30"; value: "08:30" },
        MenuItem { text: "09:00"; value: "09:00" },
        MenuItem { text: "10:00"; value: "10:00" }
    ]

    readonly property list<MenuItem> darkTimeItems: [
        MenuItem { text: "16:30"; value: "16:30" },
        MenuItem { text: "17:00"; value: "17:00" },
        MenuItem { text: "17:30"; value: "17:30" },
        MenuItem { text: "18:00"; value: "18:00" },
        MenuItem { text: "18:30"; value: "18:30" },
        MenuItem { text: "19:00"; value: "19:00" },
        MenuItem { text: "19:30"; value: "19:30" },
        MenuItem { text: "20:00"; value: "20:00" },
        MenuItem { text: "21:00"; value: "21:00" },
        MenuItem { text: "22:00"; value: "22:00" }
    ]

    function findTimeItem(items: list<MenuItem>, val: string, fallbackIdx: int): MenuItem {
        const clean = String(val || "");
        return items.find(i => i.value === clean) ?? items[fallbackIdx];
    }

    title: Tr.tr("Wallpaper & style")

    ColumnLayout {
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.top: parent.top
        width: root.cappedWidth
        spacing: Tokens.spacing.large

        Connections {
            target: Colours

            function onLightChanged(): void {
                root.editingMode = Colours.light ? "light" : "dark";
            }
        }

        Connections {
            target: Wallpapers

            function onUserPairSaved(name, lightPath, darkPath): void {
                root.showAddSetCard = false;
                root.newSetName = "";
                root.newSetLightPath = "";
                root.newSetDarkPath = "";
                root.confirmDeletePairId = "";
            }

            function onUserPairRemoved(name): void {
                root.confirmDeletePairId = "";
            }
        }

        FileDialog {
            id: directBrowseDialog

            title: Tr.tr("Select an image")
            filterLabel: Tr.tr("Image files")
            filters: Images.validImageExtensions
            onAccepted: path => Wallpapers.setWallpaperForMode(root.browseTargetMode, path)
        }

        FileDialog {
            id: newSetLightDialog

            title: Tr.tr("Select light image")
            filterLabel: Tr.tr("Image files")
            filters: Images.validImageExtensions
            onAccepted: path => {
                Wallpapers.pairActionError = "";
                root.newSetLightPath = path;
            }
        }

        FileDialog {
            id: newSetDarkDialog

            title: Tr.tr("Select dark image")
            filterLabel: Tr.tr("Image files")
            filters: Images.validImageExtensions
            onAccepted: path => {
                Wallpapers.pairActionError = "";
                root.newSetDarkPath = path;
            }
        }

        StyledRect {
            Layout.fillWidth: true
            visible: !Config.background.wallpaperEnabled
            color: Colours.tPalette.m3surfaceContainer
            radius: Tokens.rounding.large
            implicitHeight: Math.round(Math.min(180, root.cappedWidth * 0.28))

            ColumnLayout {
                anchors.centerIn: parent
                spacing: Tokens.spacing.extraSmall

                MaterialIcon {
                    Layout.alignment: Qt.AlignHCenter
                    text: "hide_image"
                    color: Colours.palette.m3onSurfaceVariant
                    fontStyle: Tokens.font.icon.extraLarge
                }

                StyledText {
                    Layout.alignment: Qt.AlignHCenter
                    text: Tr.tr("Wallpaper disabled")
                    color: Colours.palette.m3onSurfaceVariant
                    font: Tokens.font.body.large
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            visible: Config.background.wallpaperEnabled
            spacing: Tokens.spacing.medium

            Repeater {
                model: [
                    {
                        mode: "light",
                        icon: "light_mode",
                        label: Tr.tr("Light wallpaper"),
                        source: Wallpapers.effectiveLightWallpaper,
                        isActiveMode: Colours.light
                    },
                    {
                        mode: "dark",
                        icon: "dark_mode",
                        label: Tr.tr("Dark wallpaper"),
                        source: Wallpapers.effectiveDarkWallpaper,
                        isActiveMode: !Colours.light
                    }
                ]

                Item {
                    id: modeCard

                    required property var modelData
                    readonly property bool isEditing: root.editingMode === modelData.mode

                    Layout.fillWidth: true
                    implicitHeight: Math.round(Math.min(185, root.cappedWidth * 0.28))

                    ClipRect {
                        anchors.fill: parent
                        color: Colours.tPalette.m3surfaceContainer
                        radius: Tokens.rounding.large

                        Visual {
                            anchors.fill: parent
                            source: modeCard.modelData.source
                        }

                        StateLayer {
                            anchors.fill: parent
                            onClicked: root.editingMode = modeCard.modelData.mode
                        }
                    }

                    StyledRect {
                        anchors.fill: parent
                        color: "transparent"
                        radius: Tokens.rounding.large
                        border.width: modeCard.isEditing ? 2 : 1
                        border.color: modeCard.isEditing ? Colours.palette.m3primary : Qt.alpha(Colours.palette.m3outline, 0.4)
                        z: 2
                    }

                    StyledRect {
                        anchors.top: parent.top
                        anchors.left: parent.left
                        anchors.margins: Tokens.padding.small
                        z: 3
                        radius: Tokens.rounding.full
                        color: modeCard.isEditing ? Colours.palette.m3primaryContainer : Qt.alpha(Colours.palette.m3surface, 0.85)
                        implicitWidth: modeBadgeRow.implicitWidth + Tokens.padding.normal * 2
                        implicitHeight: modeBadgeRow.implicitHeight + Tokens.padding.smaller * 2

                        RowLayout {
                            id: modeBadgeRow

                            anchors.centerIn: parent
                            spacing: Tokens.spacing.extraSmall

                            MaterialIcon {
                                text: modeCard.modelData.icon
                                color: modeCard.isEditing ? Colours.palette.m3onPrimaryContainer : Colours.palette.m3onSurface
                                fontStyle: Tokens.font.icon.small
                            }

                            StyledText {
                                text: modeCard.modelData.label
                                color: modeCard.isEditing ? Colours.palette.m3onPrimaryContainer : Colours.palette.m3onSurface
                                font: Tokens.font.label.small
                            }
                        }
                    }

                    StyledRect {
                        anchors.top: parent.top
                        anchors.right: parent.right
                        anchors.margins: Tokens.padding.small
                        z: 3
                        visible: modeCard.modelData.isActiveMode
                        radius: Tokens.rounding.full
                        color: Colours.palette.m3primary
                        implicitWidth: inUseBadge.implicitWidth + Tokens.padding.normal * 2
                        implicitHeight: inUseBadge.implicitHeight + Tokens.padding.smaller * 2

                        StyledText {
                            id: inUseBadge

                            anchors.centerIn: parent
                            text: Tr.tr("In use")
                            color: Colours.palette.m3onPrimary
                            font: Tokens.font.label.small
                        }
                    }

                    IconTextButton {
                        anchors.bottom: parent.bottom
                        anchors.right: parent.right
                        anchors.margins: Tokens.padding.small
                        z: 3
                        icon: "folder_open"
                        text: Tr.tr("Browse")
                        font: Tokens.font.label.medium
                        isRound: true
                        type: IconTextButton.Tonal
                        horizontalPadding: Tokens.padding.medium
                        verticalPadding: Tokens.padding.smaller
                        onClicked: {
                            root.editingMode = modeCard.modelData.mode;
                            root.browseTargetMode = modeCard.modelData.mode;
                            directBrowseDialog.open();
                        }
                    }
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            visible: Config.background.wallpaperEnabled
            spacing: Tokens.spacing.small

            StyledText {
                Layout.fillWidth: true
                text: Tr.tr("Light / dark wallpaper sets")
                font: Tokens.font.title.small
            }

            IconTextButton {
                icon: root.showAddSetCard ? "close" : "add"
                text: root.showAddSetCard ? Tr.tr("Cancel") : Tr.tr("Add set")
                font: Tokens.font.label.medium
                isRound: true
                type: TextButton.Tonal
                horizontalPadding: Tokens.padding.medium
                verticalPadding: Tokens.padding.smaller
                onClicked: {
                    Wallpapers.pairActionError = "";
                    root.confirmDeletePairId = "";
                    if (root.showAddSetCard) {
                        root.showAddSetCard = false;
                    } else {
                        root.newSetName = "";
                        root.newSetLightPath = "";
                        root.newSetDarkPath = "";
                        root.showAddSetCard = true;
                    }
                }
            }
        }

        StyledRect {
            Layout.fillWidth: true
            visible: Config.background.wallpaperEnabled && root.showAddSetCard
            color: Colours.tPalette.m3surfaceContainer
            radius: Tokens.rounding.large
            border.width: 1
            border.color: Qt.alpha(Colours.palette.m3outlineVariant, 0.7)
            implicitHeight: addSetCol.implicitHeight + Tokens.padding.large * 2

            ColumnLayout {
                id: addSetCol

                anchors.fill: parent
                anchors.margins: Tokens.padding.large
                spacing: Tokens.spacing.normal

                StyledText {
                    Layout.fillWidth: true
                    text: Tr.tr("Custom light / dark sets are saved in %1").arg(Paths.wallsdir)
                    color: Colours.palette.m3onSurfaceVariant
                    font: Tokens.font.body.small
                    wrapMode: Text.WordWrap
                }

                StyledTextField {
                    id: setNameField

                    Layout.fillWidth: true
                    type: StyledTextField.Outlined
                    placeholderText: Tr.tr("Set name")
                    text: root.newSetName
                    onTextEdited: {
                        Wallpapers.pairActionError = "";
                        root.newSetName = text;
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Tokens.spacing.medium

                    Repeater {
                        model: [
                            {
                                mode: "light",
                                label: Tr.tr("Light image"),
                                selectedPath: root.newSetLightPath
                            },
                            {
                                mode: "dark",
                                label: Tr.tr("Dark image"),
                                selectedPath: root.newSetDarkPath
                            }
                        ]

                        Item {
                            id: pickerCard

                            required property var modelData
                            readonly property bool hasSelection: String(modelData.selectedPath || "").length > 0

                            Layout.fillWidth: true
                            implicitHeight: Math.round(Math.min(130, root.cappedWidth * 0.2))

                            ClipRect {
                                anchors.fill: parent
                                radius: Tokens.rounding.medium
                                color: Colours.tPalette.m3surfaceContainerHigh

                                Visual {
                                    anchors.fill: parent
                                    visible: pickerCard.hasSelection
                                    source: pickerCard.hasSelection ? pickerCard.modelData.selectedPath : ""
                                }

                                ColumnLayout {
                                    anchors.centerIn: parent
                                    visible: !pickerCard.hasSelection
                                    spacing: Tokens.spacing.extraSmall

                                    MaterialIcon {
                                        Layout.alignment: Qt.AlignHCenter
                                        text: "add_photo_alternate"
                                        color: Colours.palette.m3onSurfaceVariant
                                        fontStyle: Tokens.font.icon.large
                                    }

                                    StyledText {
                                        Layout.alignment: Qt.AlignHCenter
                                        text: pickerCard.modelData.label
                                        color: Colours.palette.m3onSurfaceVariant
                                        font: Tokens.font.label.medium
                                    }
                                }

                                StateLayer {
                                    anchors.fill: parent
                                    onClicked: {
                                        if (pickerCard.modelData.mode === "light")
                                            newSetLightDialog.open();
                                        else
                                            newSetDarkDialog.open();
                                    }
                                }
                            }

                            StyledRect {
                                anchors.fill: parent
                                color: "transparent"
                                radius: Tokens.rounding.medium
                                border.width: pickerCard.hasSelection ? 2 : 1
                                border.color: pickerCard.hasSelection ? Colours.palette.m3primary : Qt.alpha(Colours.palette.m3outline, 0.4)
                                z: 2
                            }

                            StyledRect {
                                anchors.top: parent.top
                                anchors.left: parent.left
                                anchors.margins: Tokens.padding.smaller
                                visible: pickerCard.hasSelection
                                z: 3
                                radius: Tokens.rounding.full
                                color: Qt.alpha(Colours.palette.m3surface, 0.88)
                                implicitWidth: pickerBadgeText.implicitWidth + Tokens.padding.normal * 2
                                implicitHeight: pickerBadgeText.implicitHeight + Tokens.padding.smaller * 2

                                StyledText {
                                    id: pickerBadgeText

                                    anchors.centerIn: parent
                                    text: pickerCard.modelData.label
                                    color: Colours.palette.m3onSurface
                                    font: Tokens.font.label.small
                                }
                            }
                        }
                    }
                }

                StyledText {
                    Layout.fillWidth: true
                    visible: Wallpapers.pairActionError.length > 0
                    text: Wallpapers.pairActionError
                    color: Colours.palette.m3error
                    font: Tokens.font.body.small
                    wrapMode: Text.WordWrap
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Tokens.spacing.small

                    Item {
                        Layout.fillWidth: true
                    }

                    TextButton {
                        text: Tr.tr("Cancel")
                        type: TextButton.Text
                        isRound: true
                        enabled: !Wallpapers.pairActionBusy
                        onClicked: {
                            Wallpapers.pairActionError = "";
                            root.showAddSetCard = false;
                        }
                    }

                    IconTextButton {
                        icon: "check"
                        text: Tr.tr("Save & apply")
                        isRound: true
                        type: TextButton.Filled
                        horizontalPadding: Tokens.padding.medium
                        verticalPadding: Tokens.padding.smaller
                        enabled: !Wallpapers.pairActionBusy
                            && root.newSetName.trim().length > 0
                            && root.newSetLightPath.length > 0
                            && root.newSetDarkPath.length > 0
                        onClicked: Wallpapers.saveUserWallpaperPair(root.newSetName, root.newSetLightPath, root.newSetDarkPath)
                    }
                }
            }
        }

        GridLayout {
            Layout.fillWidth: true
            visible: Config.background.wallpaperEnabled && Wallpapers.wallpaperPairs.length > 0
            columns: 3
            rowSpacing: Tokens.spacing.small
            columnSpacing: Tokens.spacing.medium

            Repeater {
                model: Wallpapers.wallpaperPairs

                ColumnLayout {
                    id: pairCard

                    required property var modelData
                    readonly property bool isSelectedPair: Wallpapers.effectiveLightWallpaper === modelData.lightPath && Wallpapers.effectiveDarkWallpaper === modelData.darkPath
                    readonly property bool isConfirmingDelete: !modelData.isBuiltIn && root.confirmDeletePairId === modelData.id

                    Layout.fillWidth: true
                    spacing: Tokens.spacing.extraSmall

                    Item {
                        Layout.fillWidth: true
                        implicitHeight: Math.round(width * 0.62)

                        ClipRect {
                            anchors.fill: parent
                            radius: Tokens.rounding.medium
                            color: Colours.tPalette.m3surfaceContainer

                            Row {
                                anchors.fill: parent

                                Item {
                                    width: Math.floor(parent.width / 2)
                                    height: parent.height
                                    clip: true

                                    Visual {
                                        anchors.fill: parent
                                        source: pairCard.modelData.lightPath
                                    }
                                }

                                Item {
                                    width: parent.width - Math.floor(parent.width / 2)
                                    height: parent.height
                                    clip: true

                                    Visual {
                                        anchors.fill: parent
                                        source: pairCard.modelData.darkPath
                                    }
                                }
                            }

                            Rectangle {
                                anchors.horizontalCenter: parent.horizontalCenter
                                anchors.top: parent.top
                                anchors.bottom: parent.bottom
                                width: 1
                                color: Qt.alpha(Colours.palette.m3outlineVariant, 0.7)
                            }

                            StateLayer {
                                anchors.fill: parent
                                onClicked: {
                                    root.confirmDeletePairId = "";
                                    Wallpapers.setWallpaperPair(pairCard.modelData.lightPath, pairCard.modelData.darkPath);
                                }
                            }
                        }

                        StyledRect {
                            anchors.fill: parent
                            color: "transparent"
                            radius: Tokens.rounding.medium
                            border.width: pairCard.isSelectedPair ? 2 : 1
                            border.color: pairCard.isSelectedPair ? Colours.palette.m3primary : Qt.alpha(Colours.palette.m3outline, 0.35)
                            z: 2
                        }

                        StyledRect {
                            anchors.top: parent.top
                            anchors.left: parent.left
                            anchors.margins: Tokens.padding.smaller
                            z: 3
                            visible: !pairCard.modelData.isBuiltIn
                            radius: Tokens.rounding.full
                            color: Qt.alpha(Colours.palette.m3surface, 0.88)
                            implicitWidth: userPairBadge.implicitWidth + Tokens.padding.normal * 2
                            implicitHeight: userPairBadge.implicitHeight + Tokens.padding.smaller

                            StyledText {
                                id: userPairBadge

                                anchors.centerIn: parent
                                text: Tr.tr("User")
                                color: Colours.palette.m3onSurface
                                font: Tokens.font.label.small
                            }
                        }

                        StyledRect {
                            anchors.top: parent.top
                            anchors.right: parent.right
                            anchors.margins: Tokens.padding.smaller
                            z: 3
                            visible: pairCard.isSelectedPair
                            radius: Tokens.rounding.full
                            color: Colours.palette.m3primary
                            implicitWidth: pairCheckBadge.implicitWidth + Tokens.padding.smaller * 2
                            implicitHeight: pairCheckBadge.implicitHeight + Tokens.padding.smaller * 2

                            MaterialIcon {
                                id: pairCheckBadge

                                anchors.centerIn: parent
                                text: "check"
                                color: Colours.palette.m3onPrimary
                                fontStyle: Tokens.font.icon.small
                            }
                        }
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: Tokens.spacing.extraSmall

                        StyledText {
                            Layout.fillWidth: true
                            text: pairCard.modelData.name
                            color: pairCard.isSelectedPair ? Colours.palette.m3primary : Colours.palette.m3onSurfaceVariant
                            font: Tokens.font.label.small
                            horizontalAlignment: pairCard.modelData.isBuiltIn ? Text.AlignHCenter : Text.AlignLeft
                            elide: Text.ElideRight
                        }

                        StyledRect {
                            visible: !pairCard.modelData.isBuiltIn
                            radius: Tokens.rounding.full
                            color: pairCard.isConfirmingDelete ? Colours.palette.m3errorContainer : Colours.tPalette.m3surfaceContainerHigh
                            implicitWidth: deletePairRow.implicitWidth + Tokens.padding.small * 2
                            implicitHeight: deletePairRow.implicitHeight + Tokens.padding.smaller

                            RowLayout {
                                id: deletePairRow

                                anchors.centerIn: parent
                                spacing: Tokens.spacing.extraSmall

                                MaterialIcon {
                                    text: pairCard.isConfirmingDelete ? "delete_forever" : "delete_outline"
                                    color: pairCard.isConfirmingDelete ? Colours.palette.m3onErrorContainer : Colours.palette.m3onSurfaceVariant
                                    fontStyle: Tokens.font.icon.small
                                }

                                StyledText {
                                    visible: pairCard.isConfirmingDelete
                                    text: Tr.tr("Confirm delete")
                                    color: Colours.palette.m3onErrorContainer
                                    font: Tokens.font.label.small
                                }
                            }

                            StateLayer {
                                anchors.fill: parent
                                radius: parent.radius
                                disabled: Wallpapers.pairActionBusy
                                color: pairCard.isConfirmingDelete ? Colours.palette.m3onErrorContainer : Colours.palette.m3onSurface
                                onClicked: {
                                    if (pairCard.isConfirmingDelete) {
                                        root.confirmDeletePairId = "";
                                        Wallpapers.removeUserWallpaperPair(pairCard.modelData);
                                    } else {
                                        root.confirmDeletePairId = pairCard.modelData.id;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            visible: Config.background.wallpaperEnabled
            spacing: Tokens.spacing.small

            StyledText {
                Layout.fillWidth: true
                text: root.editingMode === "light" ? Tr.tr("Select light mode wallpaper") : Tr.tr("Select dark mode wallpaper")
                font: Tokens.font.title.small
                elide: Text.ElideRight
            }

            ButtonRow {
                spacing: Tokens.spacing.small

                IconTextButton {
                    icon: "photo_library"
                    text: Tr.tr("Browse")
                    font: Tokens.font.body.medium
                    isRound: true
                    shapeMorph: true
                    type: IconTextButton.Tonal
                    horizontalPadding: Tokens.padding.large
                    verticalPadding: Tokens.padding.small
                    onClicked: {
                        root.browseTargetMode = root.editingMode;
                        directBrowseDialog.open();
                    }
                }

                IconTextButton {
                    icon: "wallpaper"
                    text: Tr.tr("All wallpapers")
                    font: Tokens.font.body.medium
                    isRound: true
                    shapeMorph: true
                    type: IconTextButton.Tonal
                    horizontalPadding: Tokens.padding.large
                    verticalPadding: Tokens.padding.small
                    onClicked: {
                        root.nState.wallpaperEditMode = root.editingMode;
                        root.nState.openSubPage(1); // Wallpaper page
                    }
                }

                IconTextButton {
                    icon: "palette"
                    text: Tr.tr("Colours")
                    font: Tokens.font.body.medium
                    isRound: true
                    shapeMorph: true
                    type: IconTextButton.Tonal
                    horizontalPadding: Tokens.padding.large
                    verticalPadding: Tokens.padding.small
                    onClicked: root.nState.openSubPage(3) // Colours page
                }
            }
        }

        GridLayout {
            Layout.fillWidth: true
            visible: Config.background.wallpaperEnabled && root.quickWallpapers.length > 0
            columns: 3
            rowSpacing: Tokens.spacing.small
            columnSpacing: Tokens.spacing.medium

            Repeater {
                model: root.quickWallpapers

                ColumnLayout {
                    id: quickCard

                    required property var modelData
                    readonly property bool selectedForEditingMode: modelData.path === Wallpapers.effectiveWallpaperForMode(root.editingMode)

                    Layout.fillWidth: true
                    spacing: Tokens.spacing.extraSmall

                    Item {
                        Layout.fillWidth: true
                        implicitHeight: Math.round(width * 0.62)

                        ClipRect {
                            anchors.fill: parent
                            radius: Tokens.rounding.medium
                            color: Colours.tPalette.m3surfaceContainer

                            Visual {
                                anchors.fill: parent
                                source: quickCard.modelData.path
                            }

                            StateLayer {
                                anchors.fill: parent
                                onClicked: Wallpapers.setWallpaperForMode(root.editingMode, quickCard.modelData.path)
                            }
                        }

                        StyledRect {
                            anchors.fill: parent
                            color: "transparent"
                            radius: Tokens.rounding.medium
                            border.width: quickCard.selectedForEditingMode ? 2 : 0
                            border.color: Colours.palette.m3primary
                            z: 2
                        }

                        StyledRect {
                            anchors.top: parent.top
                            anchors.right: parent.right
                            anchors.margins: Tokens.padding.smaller
                            z: 3
                            visible: quickCard.selectedForEditingMode
                            radius: Tokens.rounding.full
                            color: Colours.palette.m3primary
                            implicitWidth: checkBadge.implicitWidth + Tokens.padding.smaller * 2
                            implicitHeight: checkBadge.implicitHeight + Tokens.padding.smaller * 2

                            MaterialIcon {
                                id: checkBadge

                                anchors.centerIn: parent
                                text: "check"
                                color: Colours.palette.m3onPrimary
                                fontStyle: Tokens.font.icon.small
                            }
                        }
                    }

                    StyledText {
                        Layout.fillWidth: true
                        text: quickCard.modelData.name
                        color: quickCard.selectedForEditingMode ? Colours.palette.m3primary : Colours.palette.m3onSurfaceVariant
                        font: Tokens.font.label.small
                        horizontalAlignment: Text.AlignHCenter
                        elide: Text.ElideRight
                    }
                }
            }
        }

        IconTextButton {
            Layout.alignment: Qt.AlignHCenter
            visible: !Config.background.wallpaperEnabled
            icon: "palette"
            text: Tr.tr("Colours")
            font: Tokens.font.body.large
            isRound: true
            shapeMorph: true
            type: IconTextButton.Tonal
            horizontalPadding: Tokens.padding.extraLarge
            verticalPadding: Tokens.padding.medium
            onClicked: root.nState.openSubPage(3) // Colours page
        }

        ToggleRow {
            first: true
            text: Tr.tr("Display wallpaper")
            checked: Config.background.wallpaperEnabled
            onToggled: GlobalConfig.background.wallpaperEnabled = checked
        }

        ToggleRow {
            Layout.topMargin: Tokens.spacing.extraSmall / 2 - parent.spacing

            text: Tr.tr("Transparency")
            // TRANSLATORS: %1/%2 = opacity values from 0 to 1 for the base surface and layered surfaces
            subtext: Tr.tr("Base %1, layers %2").arg(Colours.transparency.base).arg(Colours.transparency.layers)
            checked: Colours.transparency.enabled
            onToggled: GlobalConfig.appearance.transparency.enabled = checked
        }

        ToggleRow {
            id: darkThemeRow

            Layout.topMargin: Tokens.spacing.extraSmall / 2 - parent.spacing

            text: Tr.tr("Dark theme")
            onToggled: Colours.setMode(checked ? "dark" : "light")
        }

        Binding {
            target: darkThemeRow
            property: "checked"
            value: !Colours.light
        }

        ToggleRow {
            id: dynamicColoursRow

            Layout.topMargin: Tokens.spacing.extraSmall / 2 - parent.spacing

            text: Tr.tr("Dynamic wallpaper colours")
            subtext: Tr.tr("Generate Material 3 Monet palette from current wallpaper")
            onToggled: Colours.setDynamicWallpaperColors(checked)
        }

        Binding {
            target: dynamicColoursRow
            property: "checked"
            value: Boolean(root.appearanceCfg.dynamic_wallpaper_colors ?? Colours.dynamicWallpaperColors)
        }

        ToggleRow {
            id: autoScheduleRow

            Layout.topMargin: Tokens.spacing.extraSmall / 2 - parent.spacing

            last: !root.scheduleEnabled && root.isNadiOS
            text: Tr.tr("Scheduled light / dark mode")
            subtext: Tr.tr("Automatically switch theme, light/dark wallpapers, and browser color-scheme on schedule")
            onToggled: VeyraServices.setValue("appearance.auto_color_scheme_schedule", checked)
        }

        Binding {
            target: autoScheduleRow
            property: "checked"
            value: root.scheduleEnabled
        }

        SelectRow {
            id: lightStartRow

            Layout.topMargin: Tokens.spacing.extraSmall / 2 - parent.spacing

            visible: root.scheduleEnabled
            label: Tr.tr("Light mode start")
            subtext: Tr.tr("Local time to switch to light theme and light wallpaper")
            menuItems: root.lightTimeItems
            onSelected: item => VeyraServices.setValue("appearance.light_mode_start", item.value)
        }

        Binding {
            target: lightStartRow
            property: "active"
            value: root.findTimeItem(root.lightTimeItems, String(root.appearanceCfg.light_mode_start ?? "07:00"), 4)
        }

        SelectRow {
            id: darkStartRow

            Layout.topMargin: Tokens.spacing.extraSmall / 2 - parent.spacing

            visible: root.scheduleEnabled
            last: root.isNadiOS
            label: Tr.tr("Dark mode start")
            subtext: Tr.tr("Local time to switch to dark theme and dark wallpaper")
            menuItems: root.darkTimeItems
            onSelected: item => VeyraServices.setValue("appearance.dark_mode_start", item.value)
        }

        Binding {
            target: darkStartRow
            property: "active"
            value: root.findTimeItem(root.darkTimeItems, String(root.appearanceCfg.dark_mode_start ?? "19:00"), 5)
        }

        ConnectedRect {
            Layout.topMargin: Tokens.spacing.extraSmall / 2 - parent.spacing
            Layout.fillWidth: true
            visible: !root.isNadiOS
            last: true
            color: Colours.tPalette.m3secondaryContainer
            implicitHeight: themeScopeWarnLayout.implicitHeight + Tokens.padding.medium * 2

            RowLayout {
                id: themeScopeWarnLayout

                anchors.fill: parent
                anchors.margins: Tokens.padding.medium
                anchors.leftMargin: Tokens.padding.largeIncreased
                anchors.rightMargin: Tokens.padding.largeIncreased
                spacing: Tokens.spacing.medium

                MaterialIcon {
                    text: "info"
                    color: Colours.palette.m3onSecondaryContainer
                    fontStyle: Tokens.font.icon.medium
                }

                StyledText {
                    Layout.fillWidth: true
                    text: Tr.tr("On non-Nadi OS distros, scheduled & portal color-scheme sync relies on gsettings and active xdg-desktop-portal-veyra registration for browser prefers-color-scheme.")
                    color: Colours.palette.m3onSecondaryContainer
                    font: Tokens.font.label.small
                    wrapMode: Text.WordWrap
                }
            }
        }

        SectionHeader {
            text: Tr.tr("Window & typography")
        }

        ToggleRow {
            id: blurEnabledRow

            first: true
            text: Tr.tr("Background blur")
            subtext: Tr.tr("Compositor surface blur behind translucent layers")
            onToggled: VeyraServices.setValue("appearance.blur_enabled", checked)
        }

        Binding {
            target: blurEnabledRow
            property: "checked"
            value: Boolean(root.appearanceCfg.blur_enabled ?? true)
        }

        StepperRow {
            label: Tr.tr("Window corner radius (px)")
            subtext: Tr.tr("Rounded corner radius applied by veyra-compositor")
            value: Number(root.appearanceCfg.corner_radius ?? 12)
            from: 0
            to: 32
            stepSize: 2
            onMoved: v => VeyraServices.setValue("appearance.corner_radius", v)
        }

        TextFieldRow {
            label: Tr.tr("UI font family")
            subtext: Tr.tr("Primary desktop font")
            value: String(root.appearanceCfg.font_family ?? "Inter")
            onEditingFinished: v => {
                const clean = v.trim();
                if (clean.length > 0 && clean !== String(root.appearanceCfg.font_family ?? "Inter"))
                    VeyraServices.setValue("appearance.font_family", clean);
            }
        }

        TextFieldRow {
            last: true
            label: Tr.tr("Monospace font family")
            subtext: Tr.tr("Terminal & code font")
            value: String(root.appearanceCfg.mono_font_family ?? "JetBrains Mono")
            onEditingFinished: v => {
                const clean = v.trim();
                if (clean.length > 0 && clean !== String(root.appearanceCfg.mono_font_family ?? "JetBrains Mono"))
                    VeyraServices.setValue("appearance.mono_font_family", clean);
            }
        }
    }
}
