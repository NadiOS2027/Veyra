// Modified for Veyra (2026-12-02): Connected Veyra IPC drawer toggle events to ShellState.
import QtQuick
import Quickshell
import Quickshell.Io
import Caelestia
import Caelestia.Config
import Caelestia.Services
import qs.components.misc
import qs.services
import qs.modules.nexus

Scope {
    id: root

    property bool launcherInterrupted
    readonly property bool hasFullscreen: Hypr.focusedWorkspace?.toplevels.values.some(t => t.lastIpcObject.fullscreen > 1) ?? false

    Process {
        id: captureDaemonProc

        running: true
        command: ["veyra-capture", "--daemon"]
        onExited: (exitCode, exitStatus) => {
            if (exitCode !== 0 && !captureDaemonRestartTimer.running)
                captureDaemonRestartTimer.start();
        }
    }

    Timer {
        id: captureDaemonRestartTimer

        interval: 2000
        onTriggered: captureDaemonProc.running = true
    }

    Connections {
        function onVeyraDrawerToggle(drawer: string): void {
            if (drawer === "emily_text") {
                if (!root.hasFullscreen)
                    ShellState.toggleEmilyText();
                return;
            }
            if (root.hasFullscreen && ["launcher", "clipboard", "session", "dashboard"].includes(drawer)) {
                console.info(`[veyra] IPC toggle_drawer ignored due to fullscreen: ${drawer}`);
                return;
            }
            const screenState = ShellState.forActive();
            if (screenState && typeof screenState[drawer] === "boolean") {
                const next = !screenState[drawer];
                if (drawer === "clipboard" && next) {
                    screenState.launcher = false;
                    VeyraServices.refreshClipboardHistory();
                } else if (drawer === "launcher" && next) {
                    screenState.clipboard = false;
                }
                screenState[drawer] = next;
                console.info(`[veyra] IPC toggle_drawer drawer=${drawer} -> open=${screenState[drawer]}`);
            } else {
                console.warn(`[veyra] IPC toggle_drawer failed: drawer=${drawer} screenState=${screenState}`);
            }
        }

        function onVeyraOpenTerminal(): void {
            const configured = GlobalConfig.general.apps.terminal;
            const cmd = (configured && configured.length > 0) ? [...configured] : ["veyra-terminal"];
            Quickshell.execDetached(cmd);
        }

        function onVeyraOpenFiles(): void {
            const defApp = VeyraServices.queryDefaultApp("inode/directory");
            if (!defApp || defApp === "org.veyra.Files.desktop") {
                Quickshell.execDetached(["veyra-files"]);
            } else {
                Quickshell.execDetached(["xdg-open", Quickshell.env("HOME") || "/"]);
            }
        }

        function onVeyraCaptureRegion(): void {
            if (!captureDaemonProc.running)
                Quickshell.execDetached(["veyra-capture", "--region"]);
        }

        function onVeyraCaptureFullscreen(): void {
            if (!captureDaemonProc.running)
                Quickshell.execDetached(["veyra-capture", "--fullscreen"]);
        }

        target: Hypr
    }

    // qmllint disable unresolved-type
    CustomShortcut {
        // qmllint enable unresolved-type
        name: "emilyText"
        description: "Ask Emily (keyboard)"
        onPressed: {
            if (!root.hasFullscreen)
                ShellState.toggleEmilyText();
        }
    }

    // qmllint disable unresolved-type
    CustomShortcut {
        // qmllint enable unresolved-type
        name: "nexus"
        description: "Open Veyra Settings"
        onPressed: WindowFactory.create(null, {})
    }

    // qmllint disable unresolved-type
    CustomShortcut {
        // qmllint enable unresolved-type
        name: "showall"
        description: "Toggle launcher, dashboard and osd"
        onPressed: {
            if (root.hasFullscreen)
                return;
            const v = ShellState.forActive();
            v.launcher = v.dashboard = v.osd = v.utilities = !(v.launcher || v.dashboard || v.osd || v.utilities);
        }
    }

    // qmllint disable unresolved-type
    CustomShortcut {
        // qmllint enable unresolved-type
        name: "dashboard"
        description: "Toggle dashboard"
        onPressed: {
            if (root.hasFullscreen)
                return;
            const screenState = ShellState.forActive();
            screenState.dashboard = !screenState.dashboard;
        }
    }

    // qmllint disable unresolved-type
    CustomShortcut {
        // qmllint enable unresolved-type
        name: "session"
        description: "Toggle session menu"
        onPressed: {
            if (root.hasFullscreen)
                return;
            const screenState = ShellState.forActive();
            screenState.session = !screenState.session;
        }
    }

    // qmllint disable unresolved-type
    CustomShortcut {
        // qmllint enable unresolved-type
        name: "launcher"
        description: "Toggle launcher"
        onPressed: root.launcherInterrupted = false
        onReleased: {
            if (!root.launcherInterrupted && !root.hasFullscreen) {
                const screenState = ShellState.forActive();
                screenState.launcher = !screenState.launcher;
            }
            root.launcherInterrupted = false;
        }
    }

    // qmllint disable unresolved-type
    CustomShortcut {
        // qmllint enable unresolved-type
        name: "launcherInterrupt"
        description: "Interrupt launcher keybind"
        onPressed: root.launcherInterrupted = true
    }

    // qmllint disable unresolved-type
    CustomShortcut {
        // qmllint enable unresolved-type
        name: "sidebar"
        description: "Toggle sidebar"
        onPressed: {
            if (root.hasFullscreen || !Config.sidebar.enabled)
                return;
            const screenState = ShellState.forActive();
            screenState.sidebar = !screenState.sidebar;
        }
    }

    // qmllint disable unresolved-type
    CustomShortcut {
        // qmllint enable unresolved-type
        name: "clipboard"
        description: "Toggle clipboard history"
        onPressed: {
            if (root.hasFullscreen)
                return;
            const screenState = ShellState.forActive();
            const next = !screenState.clipboard;
            if (next) {
                screenState.launcher = false;
                VeyraServices.refreshClipboardHistory();
            }
            screenState.clipboard = next;
        }
    }

    // qmllint disable unresolved-type
    CustomShortcut {
        // qmllint enable unresolved-type
        name: "utilities"
        description: "Toggle utilities"
        onPressed: {
            if (root.hasFullscreen)
                return;
            const screenState = ShellState.forActive();
            screenState.utilities = !screenState.utilities;
        }
    }

    IpcHandler {
        function toggle(drawer: string): void {
            if (list().split("\n").includes(drawer)) {
                if (root.hasFullscreen && ["launcher", "clipboard", "session", "dashboard"].includes(drawer))
                    return;
                const screenState = ShellState.forActive();
                const next = !screenState[drawer];
                if (drawer === "clipboard" && next) {
                    screenState.launcher = false;
                    VeyraServices.refreshClipboardHistory();
                } else if (drawer === "launcher" && next) {
                    screenState.clipboard = false;
                }
                screenState[drawer] = next;
            } else {
                console.warn(lc, `Drawer "${drawer}" does not exist`);
            }
        }

        function list(): string {
            const screenState = ShellState.forActive();
            return Object.keys(screenState).filter(k => typeof screenState[k] === "boolean").join("\n");
        }

        function isOpen(drawer: string): string {
            const screenState = ShellState.forActive();
            if (typeof screenState[drawer] !== "boolean")
                return "unknown";
            return screenState[drawer] ? "1" : "0";
        }

        target: "drawers"
    }

    IpcHandler {
        function open(): void {
            WindowFactory.create(null, {});
        }

        function openPage(page: string): void {
            WindowFactory.create(null, { page: page });
        }

        target: "nexus"
    }

    IpcHandler {
        function toggle(): void {
            ShellState.toggleEmilyOrb();
        }

        function orb(): void {
            ShellState.toggleEmilyOrb();
        }

        function text(): void {
            ShellState.toggleEmilyText();
        }

        function open(): void {
            ShellState.openEmily("orb");
        }

        function close(): void {
            ShellState.emilyOpen = false;
        }

        target: "emily"
    }

    IpcHandler {
        function info(title: string, message: string, icon: string): void {
            Toaster.toast(title, message, icon, Toast.Info);
        }

        function success(title: string, message: string, icon: string): void {
            Toaster.toast(title, message, icon, Toast.Success);
        }

        function warn(title: string, message: string, icon: string): void {
            Toaster.toast(title, message, icon, Toast.Warning);
        }

        function error(title: string, message: string, icon: string): void {
            Toaster.toast(title, message, icon, Toast.Error);
        }

        target: "toaster"
    }

    LoggingCategory {
        id: lc

        name: "caelestia.qml.shortcuts"
        defaultLogLevel: LoggingCategory.Info
    }
}
