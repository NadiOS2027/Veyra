// Modified for Veyra (2026-12-02): Match active monitor by name with safe single-screen fallback.
pragma Singleton

import QtQuick
import Quickshell
import Caelestia
import qs.components
import qs.services

Singleton {
    property ShellRoot shellRoot
    property bool confirmSystemRebuild: false
    property bool emilyOpen: false
    property string emilyMode: "orb"

    function toggleEmilyOrb(): void {
        if (emilyOpen && emilyMode === "orb") {
            emilyOpen = false;
        } else {
            emilyMode = "orb";
            emilyOpen = true;
        }
    }

    function toggleEmilyText(): void {
        if (emilyOpen && emilyMode === "text") {
            emilyOpen = false;
        } else {
            emilyMode = "text";
            emilyOpen = true;
        }
    }

    function openEmily(mode: string): void {
        emilyMode = mode || "orb";
        emilyOpen = true;
    }

    function anySidebarOpen(): bool {
        return states.instances.some(s => s.sidebar);
    }

    function forScreen(screen: ShellScreen): ScreenState {
        for (const s of states.instances)
            if (s.modelData === screen)
                return s;
        return null;
    }

    function forActive(): ScreenState {
        const mon = Hypr.focusedMonitor;
        if (mon) {
            for (const s of states.instances) {
                const sm = Hypr.monitorFor(s.modelData);
                if (sm === mon || (sm && sm.name === mon.name))
                    return s;
            }
        }
        return states.instances.length > 0 ? states.instances[0] : null;
    }

    function componentsFor(screen: ShellScreen): Components {
        for (const c of components.instances)
            if (c.modelData === screen)
                return c;
        return null;
    }

    function componentsForActive(): Components {
        const mon = Hypr.focusedMonitor;
        if (mon) {
            for (const c of components.instances) {
                const cm = Hypr.monitorFor(c.modelData);
                if (cm === mon || (cm && cm.name === mon.name))
                    return c;
            }
        }
        return components.instances.length > 0 ? components.instances[0] : null;
    }

    Variants {
        id: states

        model: Screens.screens

        ScreenState {}
    }

    Variants {
        id: components

        model: Screens.screens

        Components {}
    }

    component Components: QtObject {
        required property ShellScreen modelData

        property var background
        property var rootWindow
        property var interactionWrapper
        property var bar
        property var panels

        function find(name: string, rootItem: Item): var {
            return CUtils.findChild(rootItem ?? rootWindow?.contentItem, name);
        }

        function findAll(name: string, rootItem: Item): var {
            return CUtils.findChildren(rootItem ?? rootWindow?.contentItem, name);
        }

        function findMatching(pattern: string, rootItem: Item): var {
            return CUtils.findChildrenMatching(rootItem ?? rootWindow?.contentItem, pattern);
        }
    }

    component ComponentRef: QtObject {
        required property ShellScreen screen
        required property string slot
        required property var component

        readonly property QtObject target: ShellState.componentsFor(screen)

        onTargetChanged: {
            if (target)
                target[slot] = component;
        }
        Component.onDestruction: {
            if (target && target[slot] === component)
                target[slot] = null;
        }
    }
}
