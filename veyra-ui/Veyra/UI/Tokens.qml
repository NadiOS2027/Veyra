pragma Singleton

import QtQuick

QtObject {
    id: root

    // Corner radii (logical px, aligned with Material 3 Expressive tokens)
    readonly property int radiusExtraSmall: 4
    readonly property int radiusSmall: 8
    readonly property int radiusMedium: 12
    readonly property int radiusLarge: 16
    readonly property int radiusLargeIncreased: 20
    readonly property int radiusExtraLarge: 28
    readonly property int radiusExtraLargeIncreased: 32
    readonly property int radiusExtraExtraLarge: 48
    readonly property int radiusFull: 9999

    // Spacing & padding
    readonly property int spaceExtraSmall: 4
    readonly property int spaceSmall: 8
    readonly property int spaceMedium: 12
    readonly property int spaceLarge: 16
    readonly property int spaceLargeIncreased: 20
    readonly property int spaceExtraLarge: 28

    // Typography
    readonly property string fontSans: "Noto Sans"
    readonly property string fontMono: "CaskaydiaCove NF"
    readonly property string fontIcons: "Material Symbols Rounded"

    readonly property int fontSizeExtraSmall: 13
    readonly property int fontSizeSmall: 14
    readonly property int fontSizeMedium: 16
    readonly property int fontSizeNormal: 17
    readonly property int fontSizeLarge: 22
    readonly property int fontSizeExtraLarge: 28

    // M3 Nexus typography & icon scales (matched to 96-DPI Nexus point tokens)
    readonly property int fontTitleLarge: 28
    readonly property int fontTitleMedium: 21
    readonly property int fontTitleSmall: 18
    readonly property int fontBodyLarge: 19
    readonly property int fontBodyMedium: 17
    readonly property int fontBodySmall: 15
    readonly property int fontLabelMedium: 15
    readonly property int fontLabelSmall: 14

    readonly property int iconSmall: 20
    readonly property int iconMedium: 24
    readonly property int iconLarge: 32

    // Nexus Settings 1:1 point-size tokens (matches FontTokens appearanceconfig.hpp)
    readonly property int pointTitleLarge: 22
    readonly property int pointTitleMedium: 16
    readonly property int pointTitleSmall: 14
    readonly property int pointBodyLarge: 16
    readonly property int pointBodyMedium: 14
    readonly property int pointBodySmall: 12
    readonly property int pointLabelLarge: 14
    readonly property int pointLabelMedium: 12
    readonly property int pointLabelSmall: 11

    readonly property int pointIconSmall: 15
    readonly property int pointIconMedium: 18
    readonly property int pointIconLarge: 24
    readonly property int pointIconExtraLarge: 36

    // Shell frame geometry (Caelestia-inspired left rail + rounded border cutout)
    readonly property int barWidth: 56
    readonly property int barInnerWidth: 40
    readonly property int borderThickness: 10
    readonly property int borderRounding: 24

    // Animation durations (ms)
    readonly property int animSmall: 200
    readonly property int animNormal: 400
    readonly property int animLarge: 600
    readonly property int animExtraLarge: 1000

    readonly property int animFastSpatial: 350
    readonly property int animDefaultSpatial: 500
    readonly property int animSlowSpatial: 650

    readonly property int animFastEffects: 150
    readonly property int animDefaultEffects: 200
    readonly property int animSlowEffects: 300

    // Material 3 & Expressive cubic bezier splines
    readonly property list<real> curveStandard: [0.2, 0.0, 0.0, 1.0, 1.0, 1.0]
    readonly property list<real> curveEmphasized: [0.05, 0.0, 0.1333, 0.06, 0.1667, 0.4, 0.2083, 0.82, 0.25, 1.0, 1.0, 1.0]
    readonly property list<real> curveExpressiveFastSpatial: [0.42, 1.67, 0.21, 0.9, 1.0, 1.0]
    readonly property list<real> curveExpressiveDefaultSpatial: [0.38, 1.21, 0.22, 1.0, 1.0, 1.0]
    readonly property list<real> curveExpressiveSlowSpatial: [0.39, 1.29, 0.35, 0.98, 1.0, 1.0]
    readonly property list<real> curveExpressiveFastEffects: [0.31, 0.94, 0.34, 1.0, 1.0, 1.0]
    readonly property list<real> curveExpressiveDefaultEffects: [0.34, 0.8, 0.34, 1.0, 1.0, 1.0]
    readonly property list<real> curveExpressiveSlowEffects: [0.34, 0.88, 0.34, 1.0, 1.0, 1.0]
}
