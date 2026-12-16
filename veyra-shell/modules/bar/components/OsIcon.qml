// Modified for Veyra (2026-12-02): Accept screenState directly, use full bar-width StateLayer hit-box, and log click activation.
import QtQuick
import Caelestia.Config
import qs.components
import qs.components.effects
import qs.services
import qs.utils

Item {
    id: root

    property ScreenState screenState: null

    implicitWidth: Tokens.sizes.bar.innerWidth
    implicitHeight: Tokens.sizes.bar.innerWidth

    StateLayer {
        radius: Tokens.rounding.full
        onClicked: {
            const targetState = root.screenState ?? ShellState.forActive();
            if (targetState) {
                targetState.launcher = !targetState.launcher;
                console.info(`[veyra] OsIcon clicked -> launcher=${targetState.launcher}`);
            } else {
                console.warn("[veyra] OsIcon clicked but no ScreenState found");
            }
        }
    }

    Loader {
        asynchronous: true
        anchors.centerIn: parent
        sourceComponent: SysInfo.isDefaultLogo ? caelestiaLogo : distroIcon
    }

    Component {
        id: caelestiaLogo

        Logo {
            implicitWidth: Math.round(Tokens.font.body.large.pointSize * 1.6)
            implicitHeight: Math.round(Tokens.font.body.large.pointSize * 1.6)
        }
    }

    Component {
        id: distroIcon

        ColouredIcon {
            source: SysInfo.osLogo
            implicitSize: Math.round(Tokens.font.body.large.pointSize * 1.2)
            colour: Colours.palette.m3tertiary
        }
    }
}
