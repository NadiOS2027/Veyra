pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Effects
import Quickshell
import Quickshell.Services.SystemTray
import Caelestia
import Caelestia.Config
import qs.components
import qs.services

MouseArea {
    id: root

    required property SystemTrayItem modelData

    readonly property int iconSize: Math.round(Tokens.font.body.small.pointSize * 2)
    readonly property string itemId: root.modelData.id ?? ""
    readonly property string itemIcon: root.modelData.icon ?? ""
    readonly property string itemTitle: root.modelData.title ?? ""
    readonly property string itemTooltip: root.modelData.tooltipTitle ?? ""

    readonly property bool isFcitx: root.itemId.toLowerCase().includes("fcitx")
    readonly property bool fcitxActiveCjk: {
        if (!root.isFcitx)
            return false;
        const probe = `${root.itemIcon} ${root.itemTooltip} ${root.itemTitle}`.toLowerCase();
        const cjkNeedles = [
            "pinyin", "拼音", "wubi", "五笔", "rime", "中州", "shuangpin", "双拼",
            "zhuyin", "注音", "cangjie", "仓颉", "bopomofo", "chinese", "中文",
            "libpinyin", "sunpinyin", "cloudpinyin", "googlepinyin", "wbpy",
            "ziranma", "erbi"
        ];
        return cjkNeedles.some(k => probe.includes(k));
    }

    readonly property bool isGenericChromiumId: /^chrome_status_icon/i.test(root.itemId)

    QsMenuOpener {
        id: menuProbe

        menu: (root.isGenericChromiumId && !root.itemTitle && !root.itemTooltip && root.modelData.hasMenu) ? root.modelData.menu : null
    }

    readonly property string inferredAppName: {
        if (!menuProbe.menu)
            return "";
        const ignore = new Set(["窗口", "主窗口", "应用", "程序", "window", "app", "application"]);
        for (const entry of menuProbe.children.values) {
            if (!entry || entry.isSeparator)
                continue;
            const text = String(entry.text ?? "").replace(/&/g, "").trim();
            if (!text)
                continue;
            const m = text.match(/^(?:退出|关闭|打开|显示|关于)\s+(.+)$/)
                ?? text.match(/^(?:退出|关闭|打开)(.+)$/)
                ?? text.match(/^(?:quit|exit|open|show|about)\s+(.+)$/i);
            if (m && m[1]) {
                const candidate = m[1].trim();
                if (candidate && !ignore.has(candidate.toLowerCase()))
                    return candidate;
            }
        }
        return "";
    }

    readonly property string effectiveTitle: root.itemTitle || root.itemTooltip || root.inferredAppName

    readonly property var customSub: {
        for (const sub of GlobalConfig.bar.tray.iconSubs.values) {
            if (sub.id === root.itemId)
                return sub;
        }
        return null;
    }

    readonly property string papirusSource: {
        if (root.isFcitx)
            return "";
        if (root.customSub?.image)
            return Qt.resolvedUrl(root.customSub.image);
        const iconArg = root.customSub?.icon || root.itemIcon;
        return CUtils.resolvePapirusTrayIcon(iconArg, root.isGenericChromiumId ? "" : root.itemId, root.effectiveTitle, !Colours.light);
    }

    readonly property bool hasPapirusIcon: !root.isFcitx && root.papirusSource.length > 0 && papirusImg.status !== Image.Error

    readonly property string fallbackGlyph: {
        const raw = (root.effectiveTitle || (root.isGenericChromiumId ? "" : root.itemId) || "?").trim();
        if (!raw.length)
            return "?";
        const first = Array.from(raw)[0] ?? "?";
        return first.toUpperCase();
    }

    acceptedButtons: Qt.LeftButton | Qt.RightButton
    implicitWidth: iconSize
    implicitHeight: iconSize

    onClicked: event => {
        if (event.button === Qt.LeftButton)
            modelData.activate();
        else
            modelData.secondaryActivate();
    }

    // Layer 1: Dedicated Monet Fcitx5 badge ("中" / "EN")
    Rectangle {
        visible: root.isFcitx
        anchors.centerIn: parent
        width: root.iconSize
        height: root.iconSize
        radius: Tokens.rounding.extraSmall
        color: root.fcitxActiveCjk ? Colours.palette.m3primaryContainer : Qt.alpha(Colours.palette.m3secondary, 0.10)
        border.width: 1.5
        border.color: root.fcitxActiveCjk ? Qt.alpha(Colours.palette.m3primary, 0.35) : Colours.palette.m3secondary

        Behavior on color {
            CAnim {}
        }

        Behavior on border.color {
            CAnim {}
        }

        StyledText {
            anchors.centerIn: parent
            text: root.fcitxActiveCjk ? "中" : "EN"
            color: root.fcitxActiveCjk ? Colours.palette.m3onPrimaryContainer : Colours.palette.m3secondary
            font: Tokens.font.body.builders.small.size(
                root.fcitxActiveCjk
                    ? Math.max(10, Math.round(root.iconSize * 0.52))
                    : Math.max(8, Math.round(root.iconSize * 0.40))
            ).weight(Font.DemiBold).build()
        }
    }

    // Layer 2: Papirus panel icon (native when recolour=false, Monet secondary alpha-mask when recolour=true)
    Image {
        id: papirusImg

        anchors.fill: parent
        asynchronous: true
        smooth: true
        mipmap: true
        fillMode: Image.PreserveAspectFit
        sourceSize.width: Math.ceil(root.iconSize * 2)
        sourceSize.height: Math.ceil(root.iconSize * 2)
        source: root.papirusSource
        visible: root.hasPapirusIcon && !Config.bar.tray.recolour
        layer.enabled: root.hasPapirusIcon && Config.bar.tray.recolour
    }

    Rectangle {
        visible: root.hasPapirusIcon && Config.bar.tray.recolour
        anchors.fill: parent
        color: Colours.palette.m3secondary
        layer.enabled: true
        layer.effect: MultiEffect {
            maskEnabled: true
            maskSource: papirusImg
        }

        Behavior on color {
            CAnim {}
        }
    }

    // Layer 3: Uniform Monet circular + first-character fallback for unsupported apps
    Rectangle {
        visible: !root.isFcitx && !root.hasPapirusIcon
        anchors.fill: parent
        radius: width / 2
        color: Colours.palette.m3primaryContainer
        border.width: 1
        border.color: Qt.alpha(Colours.palette.m3primary, 0.28)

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
            font: Tokens.font.body.builders.large.size(Math.max(10, Math.round(root.iconSize * 0.50))).weight(Font.DemiBold).build()
        }
    }
}
