// Modified for Veyra (2026-12-02): Replaced Quickshell.Hyprland and HyprExtras
// socket/plugin calls with Veyra NDJSON v1 Unix-domain-socket IPC (VEYRA_IPC_SOCKET).
pragma Singleton

import QtQuick
import Quickshell
import Quickshell.Io
import Caelestia.I18n

Singleton {
    id: root

    property bool ipcConnected: false
    property string previewImageSource: ""
    property string previewWindowId: ""
    property int previewWidth: 0
    property int previewHeight: 0
    readonly property string socketPath: {
        const explicitPath = Quickshell.env("VEYRA_IPC_SOCKET");
        if (explicitPath && explicitPath.length > 0)
            return explicitPath;
        const runtimeDir = Quickshell.env("XDG_RUNTIME_DIR") || "/tmp";
        const display = Quickshell.env("WAYLAND_DISPLAY") || "wayland-1";
        return `${runtimeDir}/veyra-ipc-${display}.sock`;
    }

    property int veyraActiveWs: 0
    property int veyraWsCount: 10
    property var veyraWorkspaces: [
        ({ index: 0, window_count: 0, occupied: false, focused: true }),
        ({ index: 1, window_count: 0, occupied: false, focused: false }),
        ({ index: 2, window_count: 0, occupied: false, focused: false }),
        ({ index: 3, window_count: 0, occupied: false, focused: false }),
        ({ index: 4, window_count: 0, occupied: false, focused: false }),
        ({ index: 5, window_count: 0, occupied: false, focused: false }),
        ({ index: 6, window_count: 0, occupied: false, focused: false }),
        ({ index: 7, window_count: 0, occupied: false, focused: false }),
        ({ index: 8, window_count: 0, occupied: false, focused: false }),
        ({ index: 9, window_count: 0, occupied: false, focused: false })
    ]
    property var veyraWindows: []
    property var veyraOutputs: []
    property string _lastWorkspacesJson: ""
    property string _lastWindowsJson: ""
    property string _lastOutputJson: ""
    property string _lastOutputsJson: ""
    property string _lastKeyboardJson: ""
    property bool veyraLocked: false
    property var veyraKeyboard: ({
        layouts: ["English (US)"],
        active_layout: 0,
        caps_lock: false,
        num_lock: false
    })
    property var veyraOutput: ({
        name: "Veyra",
        logical_w: 1280,
        logical_h: 800,
        scale: 1.0,
        prism_strategy: "NativeInteger",
        prism_client_scale: 1.0,
        prism_mode: "auto"
    })

    readonly property bool usingLua: false
    readonly property int activeWsId: veyraActiveWs + 1

    // Build monitors, per-monitor workspaces (Niri-style), and toplevels together in
    // one reactive graph so `wsObj.monitor === monitorFor(screen)` and each screen tracks
    // its own independent `activeWorkspace` and window set.
    readonly property var _scene: {
        const screens = Quickshell.screens;
        const outInfoMap = {};
        if (Array.isArray(veyraOutputs)) {
            for (let i = 0; i < veyraOutputs.length; ++i) {
                const o = veyraOutputs[i];
                if (o && o.name)
                    outInfoMap[String(o.name)] = o;
            }
        }

        const monList = [];
        const monByName = {};
        for (let i = 0; i < screens.length; ++i) {
            const s = screens[i];
            const monName = s.name || `Output-${i}`;
            const outInfo = outInfoMap[monName];
            const monObj = {
                id: i,
                name: monName,
                x: outInfo?.x ?? (s.x ?? 0),
                y: outInfo?.y ?? (s.y ?? 0),
                width: outInfo?.logical_w ?? (s.width ?? 1280),
                height: outInfo?.logical_h ?? (s.height ?? 800),
                focused: false,
                activeWorkspace: null,
                workspacesById: ({}),
                lastIpcObject: {
                    id: i,
                    name: monName,
                    specialWorkspace: { id: 0, name: "" }
                }
            };
            monList.push(monObj);
            monByName[monName] = monObj;
        }
        if (monList.length === 0) {
            const fallbackName = veyraOutput?.name || "Veyra";
            const outInfo = outInfoMap[fallbackName];
            const monObj = {
                id: 0,
                name: fallbackName,
                x: outInfo?.x ?? 0,
                y: outInfo?.y ?? 0,
                width: outInfo?.logical_w ?? (veyraOutput?.logical_w ?? 1280),
                height: outInfo?.logical_h ?? (veyraOutput?.logical_h ?? 800),
                focused: true,
                activeWorkspace: null,
                workspacesById: ({}),
                lastIpcObject: {
                    id: 0,
                    name: fallbackName,
                    specialWorkspace: { id: 0, name: "" }
                }
            };
            monList.push(monObj);
            monByName[fallbackName] = monObj;
        }

        let focusedIdx = 0;
        const targetMonName = veyraOutput?.name;
        if (targetMonName) {
            const matchIdx = monList.findIndex(m => m.name === targetMonName);
            if (matchIdx >= 0)
                focusedIdx = matchIdx;
        } else {
            const activeOutIdx = monList.findIndex(m => Boolean(outInfoMap[m.name]?.active));
            if (activeOutIdx >= 0)
                focusedIdx = activeOutIdx;
        }
        for (let i = 0; i < monList.length; ++i)
            monList[i].focused = (i === focusedIdx);

        const primaryMon = monList[focusedIdx] ?? monList[0];
        const outW = veyraOutput?.logical_w ?? 1280;
        const outH = veyraOutput?.logical_h ?? 800;
        const wsList = [];
        const total = Math.max(1, veyraWsCount);

        for (let m = 0; m < monList.length; ++m) {
            const mon = monList[m];
            const outInfo = outInfoMap[mon.name];
            const monActiveIdx = (typeof outInfo?.active_workspace === "number")
                ? outInfo.active_workspace
                : (mon.focused ? veyraActiveWs : 0);
            const monActiveWsId = monActiveIdx + 1;

            for (let i = 0; i < total; ++i) {
                const id = i + 1;
                const wsObj = {
                    id: id,
                    name: String(id),
                    monitor: mon,
                    toplevels: { values: [] },
                    lastIpcObject: { id: id, name: String(id), windows: 0 }
                };
                mon.workspacesById[id] = wsObj;
                wsList.push(wsObj);
            }
            mon.activeWorkspace = mon.workspacesById[monActiveWsId] ?? mon.workspacesById[1] ?? null;
        }

        const wsMap = primaryMon.workspacesById;

        const topList = [];
        for (let i = 0; i < veyraWindows.length; ++i) {
            const w = veyraWindows[i];
            if (!w)
                continue;
            const ownerMon = (w.output && monByName[String(w.output)])
                ? monByName[String(w.output)]
                : primaryMon;
            const wsId = (Number(w.workspace) || 0) + 1;
            const wsObj = ownerMon.workspacesById[wsId] ?? ownerMon.workspacesById[1] ?? wsList[0];
            const fsState = w.fullscreen ? 2 : (w.maximized ? 1 : 0);
            const rawCls = (w.app_id && String(w.app_id).length > 0) ? String(w.app_id) : "wayland";
            const title = (w.title && String(w.title).length > 0) ? String(w.title) : rawCls;
            const rawClsLower = rawCls.toLowerCase();
            const settingsPrefix = Tr.tr("Settings");
            const isSettingsWin = title === "Settings"
                || title === "设置"
                || title === settingsPrefix
                || title.startsWith("Settings —")
                || title.startsWith("设置 —")
                || title.startsWith(settingsPrefix + " —");
            const cls = ((rawClsLower === "org.quickshell" || rawClsLower === "quickshell" || rawClsLower === ".quickshell-wrapped") && isSettingsWin)
                ? "org.veyra.Settings"
                : rawCls;
            const topObj = {
                address: String(w.id ?? i),
                title: title,
                focused: Boolean(w.focused),
                workspace: wsObj,
                monitor: ownerMon,
                wayland: null,
                lastIpcObject: {
                    address: String(w.id ?? i),
                    title: title,
                    initialTitle: title,
                    class: cls,
                    initialClass: cls,
                    mapped: true,
                    floating: Boolean(w.floating),
                    fullscreen: fsState,
                    pinned: false,
                    xwayland: false,
                    at: [Number(w.x) || 0, Number(w.y) || 0],
                    size: [Number(w.w) > 0 ? Number(w.w) : outW, Number(w.h) > 0 ? Number(w.h) : outH],
                    tags: [],
                    pid: 0,
                    workspace: { id: wsObj.id, name: wsObj.name }
                }
            };
            topList.push(topObj);
            wsObj.toplevels.values.push(topObj);
            wsObj.lastIpcObject.windows = wsObj.toplevels.values.length;
        }

        return { monList: monList, focusedIdx: focusedIdx, byId: wsMap, wsList: wsList, topList: topList };
    }

    readonly property var workspaces: ({
        values: _scene.wsList
    })
    readonly property var toplevels: ({
        values: _scene.topList
    })
    readonly property var monitors: ({
        values: _scene.monList
    })

    readonly property var activeToplevel: {
        const list = _scene.topList;
        for (let i = 0; i < list.length; ++i) {
            if (list[i].focused)
                return list[i];
        }
        return null;
    }
    readonly property var focusedWorkspace: _scene.byId[activeWsId] ?? _scene.wsList[0] ?? null
    readonly property var focusedMonitor: _scene.monList[_scene.focusedIdx] ?? _scene.monList[0]

    readonly property var keyboard: null
    readonly property bool capsLock: Boolean(veyraKeyboard?.caps_lock)
    readonly property bool numLock: Boolean(veyraKeyboard?.num_lock)
    readonly property string defaultKbLayout: "us"
    readonly property var kbLayouts: (Array.isArray(veyraKeyboard?.layouts) && veyraKeyboard.layouts.length > 0) ? veyraKeyboard.layouts : ["English (US)"]
    readonly property int kbActiveLayoutIndex: typeof veyraKeyboard?.active_layout === "number" ? veyraKeyboard.active_layout : 0
    readonly property string kbLayoutFull: kbLayouts[kbActiveLayoutIndex] ?? Tr.trCtx("Default", "keyboard layout")
    readonly property string kbLayout: _shortKbCode(kbLayoutFull)
    readonly property var kbMap: new Map()

    readonly property alias extras: extrasShim
    readonly property alias options: extrasShim.options
    readonly property alias devices: extrasShim.devices

    property string lastSpecialWorkspace: ""

    signal configReloaded
    signal veyraDrawerToggle(string drawer)
    signal veyraOpenTerminal
    signal veyraOpenFiles
    signal veyraCaptureRegion
    signal veyraCaptureFullscreen
    signal veyraCursorPos(real x, real y)
    signal veyraLockRequested

    function requestLock(): void {
        veyraLockRequested();
    }

    function _shortKbCode(name: string): string {
        const s = String(name || "").trim();
        const paren = s.match(/\(([^)]+)\)/);
        if (paren && paren[1]) {
            const inner = paren[1].trim().toLowerCase().replace(/[^a-z]/g, "");
            if (inner.length >= 2)
                return inner.slice(0, 2);
        }
        const alpha = s.toLowerCase().replace(/[^a-z]/g, "");
        return alpha.length >= 2 ? alpha.slice(0, 2) : "us";
    }

    function sendIpc(payload: var): void {
        if (!ipcSocket.connected)
            return;
        ipcSocket.write(JSON.stringify(Object.assign({ version: 1 }, payload)) + "\n");
        ipcSocket.flush();
    }

    function togglePrismAB(): void {
        sendIpc({ cmd: "toggle_prism_ab" });
    }

    function setBlur(enabled: bool, ignoreAlpha: real): void {
        sendIpc({ cmd: "set_blur", enabled: enabled, ignore_alpha: ignoreAlpha });
    }

    function setBorderColor(focusedHex: string, unfocusedHex = ""): void {
        if (!focusedHex)
            return;
        const payload = { cmd: "set_border_color", focused: focusedHex };
        if (unfocusedHex)
            payload.unfocused = unfocusedHex;
        sendIpc(payload);
    }

    function requestFocusedPreview(maxW = 480, maxH = 360): void {
        sendIpc({
            cmd: "capture_focused_preview",
            max_width: Math.max(64, Math.min(1024, Math.round(maxW))),
            max_height: Math.max(64, Math.min(1024, Math.round(maxH)))
        });
    }

    function switchKbLayout(index: int): void {
        sendIpc({ cmd: "switch_kb_layout", index: index });
    }

    function requestCursorPos(): void {
        sendIpc({ cmd: "get_cursor_pos" });
    }

    function dispatch(request: string): void {
        const req = String(request || "").trim();
        if (req.length === 0)
            return;

        if (req.startsWith("workspace ")) {
            const target = req.slice("workspace ".length).trim();
            if (target === "r+1") {
                const next = (veyraActiveWs + 1) % Math.max(1, veyraWsCount);
                sendIpc({ cmd: "switch_workspace", index: next });
                return;
            }
            if (target === "r-1") {
                const count = Math.max(1, veyraWsCount);
                const prev = (veyraActiveWs + count - 1) % count;
                sendIpc({ cmd: "switch_workspace", index: prev });
                return;
            }
            const parsed = parseInt(target, 10);
            if (!isNaN(parsed) && parsed >= 1) {
                sendIpc({ cmd: "switch_workspace", index: parsed - 1 });
                return;
            }
        } else if (req.startsWith("movetoworkspace ")) {
            const parts = req.slice("movetoworkspace ".length).split(",");
            const parsed = parseInt(parts[0], 10);
            if (!isNaN(parsed) && parsed >= 1) {
                sendIpc({ cmd: "switch_workspace", index: parsed - 1 });
            }
        } else if (req.startsWith("togglefloating")) {
            sendIpc({ cmd: "toggle_floating" });
        } else if (req.startsWith("killwindow")) {
            sendIpc({ cmd: "close_focused" });
        } else if (req.startsWith("fullscreen")) {
            sendIpc({ cmd: "toggle_fullscreen" });
        }
    }

    function focusWorkspace(ws: var, monitorName = ""): void {
        const idx = parseInt(String(ws), 10);
        if (!isNaN(idx) && idx >= 1) {
            const payload = { cmd: "switch_workspace", index: idx - 1 };
            if (monitorName && String(monitorName).length > 0)
                payload.output = String(monitorName);
            sendIpc(payload);
        }
    }

    function toggleSpecial(name: string): void {
        // Veyra does not expose Hyprland special workspaces.
    }

    function cycleSpecialWorkspace(direction: string): void {
        // Veyra does not expose Hyprland special workspaces.
    }

    function monitorNames(): list<string> {
        return _scene.monList.map(m => m.name);
    }

    function monitorFor(screen: ShellScreen): var {
        const mons = _scene.monList;
        if (!screen)
            return mons[0];
        for (let i = 0; i < mons.length; ++i) {
            if (mons[i].name === screen.name)
                return mons[i];
        }
        return mons[0];
    }

    function trimWsName(name: string): string {
        return name.startsWith("special:") ? name.slice("special:".length) : name;
    }

    function toplevelsForWs(ws: int, ignoredTags = [], monitor = null): list<var> {
        const targetMon = monitor ?? focusedMonitor;
        const wsObj = targetMon?.workspacesById?.[ws] ?? _scene.byId[ws];
        if (!wsObj)
            return [];
        return wsObj.toplevels.values.filter(t => !isToplevelIgnored(t, ignoredTags));
    }

    function isToplevelIgnored(toplevel: var, ignoredTags = []): bool {
        const ipc = toplevel?.lastIpcObject;
        if (!ipc?.class || !ipc.mapped)
            return true;
        return ipc.tags?.some(tag => ignoredTags.includes(tag.replace(/\*$/, ""))) ?? false;
    }

    function reloadDynamicConfs(): void {
        // Handled by veyra-compositor directly.
    }

    function _handleLine(line: string): void {
        const trimmed = line.trim();
        if (trimmed.length === 0)
            return;

        let msg = null;
        try {
            msg = JSON.parse(trimmed);
        } catch (err) {
            return;
        }
        if (!msg || msg.version !== 1)
            return;

        if (msg.type === "state") {
            if (typeof msg.active_workspace === "number" && root.veyraActiveWs !== msg.active_workspace)
                root.veyraActiveWs = msg.active_workspace;
            if (typeof msg.workspace_count === "number" && root.veyraWsCount !== msg.workspace_count)
                root.veyraWsCount = msg.workspace_count;
            if (Array.isArray(msg.workspaces)) {
                const wsJson = JSON.stringify(msg.workspaces);
                if (wsJson !== root._lastWorkspacesJson) {
                    root._lastWorkspacesJson = wsJson;
                    root.veyraWorkspaces = msg.workspaces;
                }
            }
            if (msg.output) {
                const outJson = JSON.stringify(msg.output);
                if (outJson !== root._lastOutputJson) {
                    root._lastOutputJson = outJson;
                    root.veyraOutput = msg.output;
                }
            }
            if (Array.isArray(msg.outputs)) {
                const outsJson = JSON.stringify(msg.outputs);
                if (outsJson !== root._lastOutputsJson) {
                    root._lastOutputsJson = outsJson;
                    root.veyraOutputs = msg.outputs;
                }
            }
            if (Array.isArray(msg.windows)) {
                const winJson = JSON.stringify(msg.windows);
                if (winJson !== root._lastWindowsJson) {
                    root._lastWindowsJson = winJson;
                    root.veyraWindows = msg.windows;
                }
            }
            if (msg.keyboard) {
                const kbJson = JSON.stringify(msg.keyboard);
                if (kbJson !== root._lastKeyboardJson) {
                    root._lastKeyboardJson = kbJson;
                    root.veyraKeyboard = msg.keyboard;
                }
            }
            root.veyraLocked = Boolean(msg.locked);
        } else if (msg.type === "toggle_drawer" && typeof msg.drawer === "string") {
            root.veyraDrawerToggle(msg.drawer);
        } else if (msg.type === "open_terminal") {
            root.veyraOpenTerminal();
        } else if (msg.type === "open_files") {
            root.veyraOpenFiles();
        } else if (msg.type === "capture_region") {
            root.veyraCaptureRegion();
        } else if (msg.type === "capture_fullscreen") {
            root.veyraCaptureFullscreen();
        } else if (msg.type === "lock_session") {
            root.veyraLockRequested();
        } else if (msg.type === "window_preview") {
            root.previewWindowId = String(msg.id ?? "");
            root.previewWidth = Number(msg.w) || 0;
            root.previewHeight = Number(msg.h) || 0;
            root.previewImageSource = msg.path ? ("file://" + String(msg.path) + "?seq=" + String(msg.seq ?? 0)) : "";
        } else if (msg.type === "reply" && msg.ok === true && typeof msg.x === "number" && typeof msg.y === "number") {
            root.veyraCursorPos(msg.x, msg.y);
        }
    }

    Socket {
        id: ipcSocket

        path: root.socketPath
        connected: true

        onConnectionStateChanged: {
            root.ipcConnected = connected;
            if (connected) {
                root.sendIpc({ cmd: "get_state" });
                root.configReloaded();
            }
        }

        onError: {
            root.ipcConnected = false;
            reconnectTimer.start();
        }

        parser: SplitParser {
            splitMarker: "\n"
            onRead: data => root._handleLine(data)
        }
    }

    Timer {
        id: reconnectTimer

        interval: 1000
        repeat: true
        running: !root.ipcConnected
        onTriggered: {
            if (!ipcSocket.connected) {
                ipcSocket.connected = false;
                ipcSocket.connected = true;
            }
        }
    }

    IpcHandler {
        function refreshDevices(): void {}
        function cycleSpecialWorkspace(direction: string): void {}
        function listSpecialWorkspaces(): string {
            return "";
        }

        target: "hypr"
    }

    QtObject {
        id: extrasShim

        property var options: ({})
        property var devices: ({ keyboards: [] })
        property bool usingLua: false

        function message(m: string): void {}
        function batchMessage(msgs: var): void {}
        function applyOptions(opts: var): void {}
        function refreshOptions(): void {}
        function refreshDevices(): void {}
    }
}
