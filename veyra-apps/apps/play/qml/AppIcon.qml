pragma ComponentBehavior: Bound

import QtQuick
import Veyra.UI

StyledRect {
    id: root

    property string iconSource: ""
    property string fallbackIconName: ""
    property string appName: ""
    property real size: 52

    readonly property string resolvedPrimary: iconSource.length > 0 ? iconSource
        : (fallbackIconName.length > 0 ? ("image://themeicon/" + fallbackIconName) : "")
    readonly property string resolvedThemeFallback: fallbackIconName.length > 0
        ? ("image://themeicon/" + fallbackIconName) : ""
    readonly property string monogram: {
        const trimmed = appName.trim();
        if (trimmed.length === 0)
            return "?";
        return trimmed.slice(0, 1).toUpperCase();
    }

    implicitWidth: size
    implicitHeight: size
    width: size
    height: size
    radius: Math.round(size * 0.24)
    color: Theme.surfaceHighest
    border.width: 1
    border.color: Theme.withAlpha(Theme.outlineVariant, 0.55)
    clip: true

    Image {
        id: img
        anchors.fill: parent
        anchors.margins: Math.max(3, Math.round(root.size * 0.08))
        asynchronous: true
        cache: true
        smooth: true
        mipmap: true
        fillMode: Image.PreserveAspectFit
        source: root.resolvedPrimary
        visible: status === Image.Ready
        sourceSize.width: Math.max(64, Math.round(root.size * 2))
        sourceSize.height: Math.max(64, Math.round(root.size * 2))

        onStatusChanged: {
            if (status === Image.Error && root.resolvedThemeFallback.length > 0
                && source !== root.resolvedThemeFallback) {
                source = root.resolvedThemeFallback;
            }
        }
    }

    VeyraText {
        anchors.centerIn: parent
        visible: img.status !== Image.Ready
        text: root.monogram
        color: Theme.primary
        font.pointSize: Math.max(12, Math.round(root.size * 0.34))
        font.weight: Font.Bold
    }
}
