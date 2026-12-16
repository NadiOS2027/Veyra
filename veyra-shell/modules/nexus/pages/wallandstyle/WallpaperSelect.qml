pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Quickshell
import Caelestia.Components
import Caelestia.Config
import Caelestia.I18n
import Caelestia.Models
import Caelestia.Multimedia
import qs.components
import qs.components.controls
import qs.components.filedialog
import qs.services
import qs.utils
import qs.modules.nexus.common

PageBase {
    id: root

    title: Tr.tr("Wallpapers")
    isSubPage: true

    property string targetMode: root.nState.wallpaperEditMode || (Colours.light ? "light" : "dark")

    ColumnLayout {
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.top: parent.top
        width: root.cappedWidth
        spacing: Tokens.spacing.small

        Connections {
            target: root.nState

            function onWallpaperEditModeChanged(): void {
                if (root.nState.wallpaperEditMode)
                    root.targetMode = root.nState.wallpaperEditMode;
            }
        }

        ButtonRow {
            Layout.alignment: Qt.AlignHCenter
            spacing: Tokens.spacing.small

            IconTextButton {
                icon: "light_mode"
                text: Tr.tr("Light wallpaper")
                isToggle: true
                isRound: true
                checked: root.targetMode === "light"
                type: IconTextButton.Tonal
                onClicked: {
                    root.targetMode = "light";
                    root.nState.wallpaperEditMode = "light";
                }
            }

            IconTextButton {
                icon: "dark_mode"
                text: Tr.tr("Dark wallpaper")
                isToggle: true
                isRound: true
                checked: root.targetMode === "dark"
                type: IconTextButton.Tonal
                onClicked: {
                    root.targetMode = "dark";
                    root.nState.wallpaperEditMode = "dark";
                }
            }

            IconTextButton {
                icon: "contrast"
                text: Tr.tr("Both modes")
                isToggle: true
                isRound: true
                checked: root.targetMode === "both"
                type: IconTextButton.Tonal
                onClicked: {
                    root.targetMode = "both";
                    root.nState.wallpaperEditMode = "both";
                }
            }
        }

        ButtonRow {
            Layout.bottomMargin: Tokens.spacing.medium
            Layout.alignment: Qt.AlignHCenter
            spacing: Tokens.spacing.small

            IconTextButton {
                icon: "photo_library"
                text: Tr.tr("Browse")
                font: Tokens.font.body.large
                isRound: true
                shapeMorph: true
                horizontalPadding: Tokens.padding.extraLarge
                verticalPadding: Tokens.padding.medium
                onClicked: browseDialog.open()

                FileDialog {
                    id: browseDialog

                    title: Tr.tr("Select an image")
                    filterLabel: Tr.tr("Image files")
                    filters: Images.validImageExtensions
                    onAccepted: path => {
                        Wallpapers.setWallpaperForMode(root.targetMode, path);
                        root.nState.closeSubPage();
                    }
                }
            }

            IconTextButton {
                icon: "shuffle"
                text: Tr.tr("Random")
                font: Tokens.font.body.large
                isRound: true
                shapeMorph: true
                horizontalPadding: Tokens.padding.extraLarge
                verticalPadding: Tokens.padding.medium
                type: IconTextButton.Tonal
                onClicked: {
                    Wallpapers.setRandomForMode(root.targetMode);
                    root.nState.closeSubPage();
                }
            }
        }

        StyledText {
            Layout.topMargin: Tokens.spacing.small
            visible: Wallpapers.wallpaperPairs.length > 0
            text: Tr.tr("Light / dark wallpaper sets")
            font: Tokens.font.title.small
        }

        GridLayout {
            Layout.fillWidth: true
            visible: Wallpapers.wallpaperPairs.length > 0
            columns: 3
            rowSpacing: Tokens.spacing.medium
            columnSpacing: Tokens.spacing.large

            Repeater {
                model: Wallpapers.wallpaperPairs

                ColumnLayout {
                    id: subPairCard

                    required property var modelData
                    readonly property bool isSelectedPair: Wallpapers.effectiveLightWallpaper === modelData.lightPath && Wallpapers.effectiveDarkWallpaper === modelData.darkPath

                    Layout.fillWidth: true
                    spacing: Tokens.spacing.small

                    Item {
                        Layout.fillWidth: true
                        implicitHeight: Math.round(width * 0.62)

                        ClipRect {
                            anchors.fill: parent
                            radius: Tokens.rounding.largeIncreased
                            color: Colours.tPalette.m3surfaceContainer

                            Row {
                                anchors.fill: parent

                                Item {
                                    width: Math.floor(parent.width / 2)
                                    height: parent.height
                                    clip: true

                                    Visual {
                                        anchors.fill: parent
                                        source: subPairCard.modelData.lightPath
                                    }
                                }

                                Item {
                                    width: parent.width - Math.floor(parent.width / 2)
                                    height: parent.height
                                    clip: true

                                    Visual {
                                        anchors.fill: parent
                                        source: subPairCard.modelData.darkPath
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
                                    Wallpapers.setWallpaperPair(subPairCard.modelData.lightPath, subPairCard.modelData.darkPath);
                                    root.nState.closeSubPage();
                                }
                            }
                        }

                        StyledRect {
                            anchors.fill: parent
                            color: "transparent"
                            radius: Tokens.rounding.largeIncreased
                            border.width: subPairCard.isSelectedPair ? 2 : 1
                            border.color: subPairCard.isSelectedPair ? Colours.palette.m3primary : Qt.alpha(Colours.palette.m3outline, 0.35)
                            z: 2
                        }

                        StyledRect {
                            anchors.top: parent.top
                            anchors.left: parent.left
                            anchors.margins: Tokens.padding.smaller
                            z: 3
                            visible: !subPairCard.modelData.isBuiltIn
                            radius: Tokens.rounding.full
                            color: Qt.alpha(Colours.palette.m3surface, 0.88)
                            implicitWidth: subUserPairBadge.implicitWidth + Tokens.padding.normal * 2
                            implicitHeight: subUserPairBadge.implicitHeight + Tokens.padding.smaller

                            StyledText {
                                id: subUserPairBadge

                                anchors.centerIn: parent
                                text: Tr.tr("User")
                                color: Colours.palette.m3onSurface
                                font: Tokens.font.label.small
                            }
                        }
                    }

                    StyledText {
                        Layout.fillWidth: true
                        Layout.bottomMargin: Tokens.padding.small
                        text: subPairCard.modelData.name
                        color: subPairCard.isSelectedPair ? Colours.palette.m3primary : Colours.palette.m3onSurfaceVariant
                        font: Tokens.font.label.builders.small.weight(Font.Medium).build()
                        horizontalAlignment: Text.AlignHCenter
                        elide: Text.ElideRight
                    }
                }
            }
        }

        StyledText {
            Layout.topMargin: Tokens.spacing.small
            text: Tr.tr("Built-in wallpapers")
            font: Tokens.font.title.small
        }

        GridLayout {
            Layout.fillWidth: true
            columns: 3
            rowSpacing: Tokens.spacing.medium
            columnSpacing: Tokens.spacing.large

            Repeater {
                model: Wallpapers.builtInWallpapers

                WallItem {
                    required property var modelData

                    imgHeight: Math.round(width * 0.62)
                    radius: Tokens.rounding.largeIncreased
                    source: String(modelData?.path ?? "")
                    text: String(modelData?.name ?? "")
                    onClicked: {
                        Wallpapers.setWallpaperForMode(root.targetMode, modelData.path);
                        root.nState.closeSubPage();
                    }
                }
            }
        }

        StyledText {
            Layout.topMargin: Tokens.spacing.large
            text: Tr.tr("Local wallpapers")
            font: Tokens.font.title.small
        }

        GridLayout {
            Layout.fillWidth: true
            visible: localWalls.count > 0

            columns: Config.nexus.wallpapersPerRow
            rowSpacing: Tokens.spacing.medium
            columnSpacing: Tokens.spacing.large

            Repeater {
                id: localWalls

                model: {
                    const walls = Wallpapers.list;
                    const baseDir = Paths.wallsdir;
                    const categories = {};
                    const list = [];
                    for (const w of walls) {
                        if (w.parentDir !== baseDir) {
                            const category = Wallpapers.getCategoryFor(w);
                            if (category && (!(category in categories) || categories[category].name.localeCompare(w.name) > 0))
                                categories[category] = w;
                        } else {
                            list.push(w);
                        }
                    }
                    list.push(...Object.values(categories));
                    list.sort((a, b) => ((a.parentDir === baseDir) - (b.parentDir === baseDir)) || a.name.localeCompare(b.name));
                    while (list.length < Config.nexus.wallpapersPerRow)
                        list.push(null);
                    return list;
                }

                WallItem {
                    required property FileSystemEntry modelData

                    // Empty placeholders for sizing
                    opacity: modelData ? 1 : 0
                    enabled: modelData

                    source: String(modelData?.path ?? "")
                    text: {
                        if (!modelData)
                            return "";

                        if (modelData.parentDir !== Paths.wallsdir) {
                            const category = Wallpapers.getCategoryFor(modelData);
                            return category.slice(0, 1).toUpperCase() + category.slice(1);
                        }
                        return modelData.name;
                    }
                    onClicked: {
                        if (modelData.parentDir !== Paths.wallsdir) {
                            root.nState.selectedWallpaperCategory = Wallpapers.getCategoryFor(modelData);
                            root.nState.openSubPage(2); // Category page
                        } else {
                            Wallpapers.setWallpaperForMode(root.targetMode, modelData.path);
                            root.nState.closeSubPage();
                        }
                    }
                }
            }
        }

        Loader {
            Layout.fillWidth: true

            asynchronous: true
            active: localWalls.count === 0
            visible: active

            sourceComponent: StyledRect {
                color: Colours.tPalette.m3surfaceContainer
                radius: Tokens.rounding.extraLarge
                implicitHeight: noWallsLayout.implicitHeight + Tokens.padding.extraExtraLarge * 2

                ColumnLayout {
                    id: noWallsLayout

                    anchors.centerIn: parent
                    spacing: Tokens.spacing.extraSmall

                    MaterialIcon {
                        Layout.alignment: Qt.AlignHCenter
                        text: "hide_image"
                        color: Colours.palette.m3outline
                        fontStyle: Tokens.font.icon.extraLarge
                    }

                    StyledText {
                        Layout.alignment: Qt.AlignHCenter
                        text: Tr.tr("No local wallpapers found")
                        color: Colours.palette.m3outline
                        font: Tokens.font.title.small
                    }
                }
            }
        }
    }
}
