pragma Singleton

import QtQuick

QtObject {
    id: root

    property bool darkMode: true
    property real surfaceOpacity: 0.92
    property color accentColor: darkMode ? "#ffb0ca" : "#8b4a62"
    property var palette: ({})

    function pick(key: string, fallback: color): color {
        if (root.palette && root.palette[key] !== undefined && String(root.palette[key]).length > 0) {
            const raw = String(root.palette[key]);
            return raw.startsWith("#") ? raw : ("#" + raw);
        }
        return fallback;
    }

    readonly property color surface: pick("surface", darkMode ? "#191114" : "#fff8f8")
    readonly property color surfaceLowest: pick("surfaceContainerLowest", darkMode ? "#130c0e" : "#ffffff")
    readonly property color surfaceLow: pick("surfaceContainerLow", darkMode ? "#22191c" : "#fef0f3")
    readonly property color surfaceContainer: pick("surfaceContainer", darkMode ? "#261d20" : "#f8eaed")
    readonly property color surfaceHigh: pick("surfaceContainerHigh", darkMode ? "#31282a" : "#f2e5e8")
    readonly property color surfaceHighest: pick("surfaceContainerHighest", darkMode ? "#3c3235" : "#ecdfe2")

    readonly property color ink: pick("onSurface", darkMode ? "#efdfe2" : "#22191c")
    readonly property color inkMuted: pick("onSurfaceVariant", darkMode ? "#d5c2c6" : "#514347")
    readonly property color outline: pick("outline", darkMode ? "#9e8c91" : "#837377")
    readonly property color outlineVariant: pick("outlineVariant", darkMode ? "#514347" : "#d5c2c6")

    readonly property color primary: pick("primary", accentColor)
    readonly property color primaryInk: pick("onPrimary", darkMode ? "#541d34" : "#ffffff")
    readonly property color primaryContainer: pick("primaryContainer", darkMode ? "#6f334a" : "#ffd9e3")
    readonly property color primaryContainerInk: pick("onPrimaryContainer", darkMode ? "#ffd9e3" : "#3a071f")

    readonly property color secondary: pick("secondary", darkMode ? "#e2bdc7" : "#735760")
    readonly property color secondaryInk: pick("onSecondary", darkMode ? "#422932" : "#ffffff")
    readonly property color secondaryContainer: pick("secondaryContainer", darkMode ? "#5a3f48" : "#fed9e3")
    readonly property color secondaryContainerInk: pick("onSecondaryContainer", darkMode ? "#fed9e3" : "#2a151d")

    readonly property color tertiary: pick("tertiary", darkMode ? "#f0bc95" : "#7e5536")
    readonly property color tertiaryInk: pick("onTertiary", darkMode ? "#48290d" : "#ffffff")
    readonly property color tertiaryContainer: pick("tertiaryContainer", darkMode ? "#633e21" : "#ffdcc3")
    readonly property color tertiaryContainerInk: pick("onTertiaryContainer", darkMode ? "#ffdcc3" : "#2f1500")

    readonly property color error: pick("error", darkMode ? "#ffb4ab" : "#ba1a1a")
    readonly property color errorInk: pick("onError", darkMode ? "#690005" : "#ffffff")
    readonly property color errorContainer: pick("errorContainer", darkMode ? "#93000a" : "#ffdad6")
    readonly property color errorContainerInk: pick("onErrorContainer", darkMode ? "#ffdad6" : "#410002")

    readonly property color success: pick("success", darkMode ? "#b5ccba" : "#3a6946")
    readonly property color successInk: pick("onSuccess", darkMode ? "#213528" : "#ffffff")
    readonly property color successContainer: pick("successContainer", darkMode ? "#374b3e" : "#d1e9d6")
    readonly property color successContainerInk: pick("onSuccessContainer", darkMode ? "#d1e9d6" : "#0b2013")

    readonly property color warning: darkMode ? "#f5c67e" : "#825500"
    readonly property color warningContainer: darkMode ? "#633f00" : "#ffddb2"
    readonly property color info: darkMode ? "#a8c7fa" : "#1d5fa7"
    readonly property color infoContainer: darkMode ? "#1b4478" : "#d6e3ff"
    readonly property color scrim: pick("scrim", "#000000")

    function withAlpha(c: color, alpha: real): color {
        return Qt.rgba(c.r, c.g, c.b, Math.max(0.0, Math.min(1.0, alpha)))
    }
}
