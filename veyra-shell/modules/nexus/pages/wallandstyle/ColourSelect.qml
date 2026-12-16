// Modified for Veyra (2026-12-03): Real-time wallpaper Monet colour extraction, Material 3 variant picker, and built-in scheme browser (ADR-014).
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

    readonly property var appearanceCfg: VeyraServices.config?.appearance ?? ({})
    readonly property string effectiveMode: Colours.light ? "light" : "dark"
    readonly property var availableSchemes: Colours.listBuiltInSchemes(effectiveMode)

    readonly property list<MenuItem> variantItems: [
        MenuItem { text: Tr.trCtx("Tonal Spot", "M3 scheme variant name"); value: "tonalspot" },
        MenuItem { text: Tr.trCtx("Vibrant", "M3 scheme variant name"); value: "vibrant" },
        MenuItem { text: Tr.trCtx("Expressive", "M3 scheme variant name"); value: "expressive" },
        MenuItem { text: Tr.trCtx("Fidelity", "M3 scheme variant name"); value: "fidelity" },
        MenuItem { text: Tr.trCtx("Content", "M3 scheme variant name"); value: "content" },
        MenuItem { text: Tr.trCtx("Fruit Salad", "M3 scheme variant name"); value: "fruitsalad" },
        MenuItem { text: Tr.trCtx("Rainbow", "M3 scheme variant name"); value: "rainbow" },
        MenuItem { text: Tr.trCtx("Neutral", "M3 scheme variant name"); value: "neutral" },
        MenuItem { text: Tr.trCtx("Monochrome", "M3 scheme variant name"); value: "monochrome" }
    ]

    function findVariantItem(val: string): MenuItem {
        const key = String(val || "tonalspot").toLowerCase();
        return variantItems.find(i => i.value === key) ?? variantItems[0];
    }

    title: Tr.tr("Colours")
    isSubPage: true

    ColumnLayout {
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.top: parent.top
        width: root.cappedWidth
        spacing: Tokens.spacing.extraSmall / 2

        SectionHeader {
            first: true
            text: Tr.tr("Monet dynamic colour")
        }

        ToggleRow {
            id: dynamicRow

            first: true
            text: Tr.tr("Dynamic wallpaper colours")
            subtext: Tr.tr("Extract dominant wallpaper tone automatically via Material 3 Monet")
            onToggled: Colours.setDynamicWallpaperColors(checked)
        }

        Binding {
            target: dynamicRow
            property: "checked"
            value: Boolean(root.appearanceCfg.dynamic_wallpaper_colors ?? Colours.dynamicWallpaperColors)
        }

        ConnectedRect {
            Layout.fillWidth: true
            implicitHeight: seedRow.implicitHeight + Tokens.padding.medium * 2

            RowLayout {
                id: seedRow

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
                        text: Tr.tr("Wallpaper seed tone")
                        font: Tokens.font.body.small
                        elide: Text.ElideRight
                    }

                    StyledText {
                        Layout.fillWidth: true
                        text: String(Colours.wallpaperSeedColour).toUpperCase()
                        color: Colours.palette.m3outline
                        font: Tokens.font.label.small
                        elide: Text.ElideRight
                    }
                }

                StyledRect {
                    implicitWidth: Tokens.sizes.nexus.radioSize * 1.4
                    implicitHeight: Tokens.sizes.nexus.radioSize * 1.4
                    radius: Tokens.rounding.full
                    color: Colours.wallpaperSeedColour
                    border.width: 1
                    border.color: Colours.palette.m3outlineVariant
                }
            }
        }

        SelectRow {
            id: variantRow

            last: true
            label: Tr.tr("Palette variant")
            subtext: Tr.tr("Chroma & tonal contrast style for generated colours")
            menuItems: root.variantItems
            onSelected: item => Colours.setVariant(String(item.value))
        }

        Binding {
            target: variantRow
            property: "active"
            value: root.findVariantItem(root.appearanceCfg.m3_variant ?? Colours.variant)
        }

        SectionHeader {
            text: Tr.tr("Built-in palettes")
        }

        Repeater {
            model: root.availableSchemes

            delegate: ConnectedRect {
                id: schemeCard

                required property var modelData
                required property int index

                readonly property bool selected: !Boolean(root.appearanceCfg.dynamic_wallpaper_colors ?? Colours.dynamicWallpaperColors) && Colours.scheme === modelData.name && Colours.flavour === modelData.flavour

                Layout.fillWidth: true
                first: index === 0
                last: index === root.availableSchemes.length - 1
                implicitHeight: cardLayout.implicitHeight + Tokens.padding.medium * 2
                color: selected ? Colours.tPalette.m3secondaryContainer : Colours.tPalette.m3surfaceContainer

                StateLayer {
                    onClicked: {
                        Colours.dynamicWallpaperColors = false;
                        Colours.applyScheme(
                            schemeCard.modelData.name,
                            schemeCard.modelData.flavour,
                            root.effectiveMode,
                            Colours.variant,
                            schemeCard.modelData.colours,
                            false
                        );
                    }
                }

                RowLayout {
                    id: cardLayout

                    anchors.fill: parent
                    anchors.margins: Tokens.padding.medium
                    anchors.leftMargin: Tokens.padding.largeIncreased
                    anchors.rightMargin: Tokens.padding.largeIncreased
                    spacing: Tokens.spacing.medium

                    Row {
                        spacing: 4

                        Repeater {
                            model: [
                                schemeCard.modelData.colours.primary,
                                schemeCard.modelData.colours.secondary,
                                schemeCard.modelData.colours.tertiary,
                                schemeCard.modelData.colours.surfaceContainerHigh
                            ]

                            delegate: StyledRect {
                                required property string modelData
                                implicitWidth: 16
                                implicitHeight: 16
                                radius: Tokens.rounding.full
                                color: `#${modelData}`
                                border.width: 1
                                border.color: Colours.palette.m3outlineVariant
                            }
                        }
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 0

                        StyledText {
                            Layout.fillWidth: true
                            text: `${schemeCard.modelData.name} (${schemeCard.modelData.flavour})`
                            font: Tokens.font.body.small
                            color: schemeCard.selected ? Colours.palette.m3onSecondaryContainer : Colours.palette.m3onSurface
                            elide: Text.ElideRight
                        }

                        StyledText {
                            Layout.fillWidth: true
                            text: schemeCard.selected ? Tr.tr("Active") : Tr.tr("Click to apply")
                            font: Tokens.font.label.small
                            color: schemeCard.selected ? Colours.palette.m3primary : Colours.palette.m3outline
                            elide: Text.ElideRight
                        }
                    }

                    MaterialIcon {
                        visible: schemeCard.selected
                        text: "check"
                        color: Colours.palette.m3primary
                        fontStyle: Tokens.font.icon.medium
                    }
                }
            }
        }
    }
}
