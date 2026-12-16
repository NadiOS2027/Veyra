// Modified for Veyra (2026-12-03): Native Caelestia Nexus single FloatingWindow settings entry with reactive page switching.
pragma Singleton

import QtQuick
import Quickshell
import Caelestia.Config
import Caelestia.I18n
import qs.components
import qs.services
import qs.modules.nexus

Singleton {
    id: root

    property var activeWindow: null

    function create(parent: Item, props: var): void {
        const requested = props?.page ?? props?.["nState.currentPageIdx"] ?? props?.currentPageIdx;
        const hasRequested = requested !== undefined && requested !== null && String(requested).length > 0;
        const targetIdx = hasRequested ? PageRegistry.indexFor(requested) : 0;

        if (activeWindow) {
            if (hasRequested)
                activeWindow.setPage(targetIdx);
            activeWindow.requestActivate();
            return;
        }

        const obj = nexusComp.createObject(parent ?? dummy, {
            initialPageIdx: targetIdx
        });
        activeWindow = obj;
    }

    QtObject {
        id: dummy
    }

    Component {
        id: nexusComp

        FloatingWindow {
            id: win

            property int initialPageIdx: 0

            function setPage(idx: int): void {
                nexus.nState.currentPageIdx = idx;
            }

            color: Colours.tPalette.m3surface
            surfaceFormat.opaque: false

            onVisibleChanged: {
                if (!visible) {
                    if (root.activeWindow === win)
                        root.activeWindow = null;
                    destroy();
                }
            }

            Component.onDestruction: {
                if (root.activeWindow === win)
                    root.activeWindow = null;
            }

            implicitWidth: nexus.implicitWidth
            implicitHeight: nexus.implicitHeight

            minimumSize.width: contentItem.Tokens.sizes.nexus.minWidth
            minimumSize.height: contentItem.Tokens.sizes.nexus.minHeight

            contentItem.Config.screen: screen.name
            contentItem.Tokens.screen: screen.name

            title: {
                const pageLabel = PageRegistry.pages[nexus.nState.currentPageIdx]?.label ?? "";
                return pageLabel.length > 0 ? Tr.tr("Settings — %1").arg(pageLabel) : Tr.tr("Settings");
            }

            Nexus {
                id: nexus

                anchors.fill: parent
                nState.screen: win.screen
                nState.isWindow: true
                nState.currentPageIdx: win.initialPageIdx
                onClose: {
                    if (root.activeWindow === win)
                        root.activeWindow = null;
                    win.destroy();
                }
            }

            Behavior on color {
                CAnim {}
            }
        }
    }
}
