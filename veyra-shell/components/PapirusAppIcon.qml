pragma ComponentBehavior: Bound

import QtQuick
import Quickshell
import Quickshell.Widgets
import Caelestia
import Caelestia.Config
import qs.components
import qs.services

Item {
    id: root

    property string iconName: ""
    property string appId: ""
    property string startupClass: ""
    property string fallbackLabel: ""
    property real implicitSize: 32
    property bool allowSystemFallback: true

    readonly property string papirusSource: (iconName.length > 0 || appId.length > 0 || startupClass.length > 0)
        ? CUtils.resolvePapirusIcon(iconName, appId, startupClass, !Colours.light)
        : ""
    readonly property bool hasPapirusIcon: papirusSource.length > 0 && papirusImg.status !== Image.Error

    readonly property string systemIconSource: {
        if (hasPapirusIcon || !allowSystemFallback || iconName.length === 0)
            return "";
        if (iconName.startsWith("image://") || iconName.startsWith("file://"))
            return iconName;
        return Quickshell.iconPath(iconName, true);
    }
    readonly property bool hasSystemIcon: systemIconSource.length > 0 && systemIcon.status !== Image.Error

    readonly property real targetRenderSize: Math.max(16, Math.ceil((width > 0 ? width : implicitSize) * 2))
    readonly property string fallbackGlyph: {
        const raw = (fallbackLabel || appId || iconName || "?").trim();
        if (!raw.length)
            return "?";
        const first = Array.from(raw)[0] ?? "?";
        return first.toUpperCase();
    }

    implicitWidth: implicitSize
    implicitHeight: implicitSize

    Image {
        id: papirusImg

        anchors.fill: parent
        asynchronous: true
        smooth: true
        mipmap: true
        fillMode: Image.PreserveAspectFit
        sourceSize.width: root.targetRenderSize
        sourceSize.height: root.targetRenderSize
        source: root.papirusSource
        visible: root.hasPapirusIcon
    }

    IconImage {
        id: systemIcon

        anchors.fill: parent
        asynchronous: true
        implicitSize: root.implicitSize
        source: root.systemIconSource
        visible: !root.hasPapirusIcon && root.hasSystemIcon
    }

    Rectangle {
        anchors.fill: parent
        radius: width / 2
        color: Colours.palette.m3primaryContainer
        border.width: 1
        border.color: Qt.alpha(Colours.palette.m3primary, 0.28)
        visible: !root.hasPapirusIcon && !root.hasSystemIcon

        Behavior on color {
            CAnim {}
        }

        Behavior on border.color {
            CAnim {}
        }

        StyledText {
            anchors.centerIn: parent
            text: root.fallbackGlyph
            color: Colours.palette.m3onPrimaryContainer
            font: Tokens.font.body.builders.large.size(Math.max(10, Math.round(parent.width * 0.46))).weight(Font.DemiBold).build()
        }
    }
}
