pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Veyra.UI

ColumnLayout {
    id: root

    property var services
    property bool zh: true

    readonly property var displayCfg: services?.config?.display ?? ({})
    readonly property var effectiveState: services?.effectiveState ?? ({})
    function toJsArray(seq: var): var {
        if (!seq || seq.length === undefined)
            return [];
        const arr = [];
        for (let i = 0; i < seq.length; i++)
            arr.push(seq[i]);
        return arr;
    }

    readonly property var effectiveOutputs: toJsArray(effectiveState.outputs)
    readonly property bool compositorConnected: Boolean(effectiveState.compositor_connected)
    readonly property string applyStatus: String(effectiveState.apply_status ?? "deferred")
    readonly property var confirmInfo: effectiveState.display_confirmation ?? ({})
    readonly property bool confirmPending: Boolean(confirmInfo.pending)
    readonly property string confirmToken: String(confirmInfo.token ?? "")
    readonly property int confirmSeconds: Number(confirmInfo.seconds_remaining ?? 0)

    property var draftOutputs: ({})
    property bool dirty: false
    property string selectedOutputName: ""
    property string errorMessage: ""
    property string draggingName: ""
    property real dragFrozenScale: 0.1
    property real dragFrozenOriginX: 0
    property real dragFrozenOriginY: 0
    property bool prevConfirmPending: false

    readonly property var liveOutputMap: {
        const map = {};
        for (let i = 0; i < effectiveOutputs.length; i++) {
            const o = effectiveOutputs[i];
            if (o && o.name)
                map[String(o.name)] = o;
        }
        return map;
    }

    readonly property var selectedLiveOutput: liveOutputMap[selectedOutputName] ?? (effectiveOutputs.length > 0 ? effectiveOutputs[0] : null)
    readonly property var selectedDraft: draftOutputs[selectedOutputName] ?? ({
        enabled: true,
        x: 0,
        y: 0,
        mode: "",
        transform: "normal",
        scale: Number(displayCfg.default_scale ?? 1.0),
        prism_mode: String(displayCfg.default_prism_mode ?? "auto")
    })

    readonly property int enabledDraftCount: {
        let count = 0;
        for (let i = 0; i < effectiveOutputs.length; i++) {
            const name = String(effectiveOutputs[i].name ?? "");
            const d = draftOutputs[name];
            if (d ? Boolean(d.enabled) : Boolean(effectiveOutputs[i].enabled ?? true))
                count++;
        }
        return count;
    }

    readonly property bool canToggleSelectedDisable: !Boolean(selectedDraft.enabled) || enabledDraftCount > 1

    readonly property var modeSelectModel: {
        const modes = toJsArray(selectedLiveOutput?.modes);
        if (modes.length === 0)
            return [];
        const list = [];
        for (let i = 0; i < modes.length; i++) {
            const m = modes[i];
            const val = `${Number(m.w ?? 0)}x${Number(m.h ?? 0)}@${Number(m.refresh_mhz ?? 60000)}`;
            const hz = (Number(m.refresh_mhz ?? 60000) / 1000.0).toFixed(2);
            list.push({
                value: val,
                label: `${m.w}×${m.h} @ ${hz} Hz${m.preferred ? " ★" : ""}`
            });
        }
        return list;
    }

    function parseModeDimensions(modeStr: string, fallbackW: int, fallbackH: int): var {
        const raw = String(modeStr ?? "").trim();
        const atIdx = raw.indexOf("@");
        const dims = atIdx > 0 ? raw.slice(0, atIdx) : raw;
        const xIdx = dims.toLowerCase().indexOf("x");
        if (xIdx > 0) {
            const pw = parseInt(dims.slice(0, xIdx), 10);
            const ph = parseInt(dims.slice(xIdx + 1), 10);
            if (pw > 0 && ph > 0)
                return { w: pw, h: ph };
        }
        return { w: Math.max(640, fallbackW || 1920), h: Math.max(480, fallbackH || 1080) };
    }

    function computeDraftLogicalSize(name: string, d: var): var {
        const live = liveOutputMap[name];
        const phys = parseModeDimensions(d.mode, Number(live?.physical_w ?? 1920), Number(live?.physical_h ?? 1080));
        const sc = Math.max(0.5, Number(d.scale || 1.0));
        let lw = Math.max(320, Math.round(phys.w / sc));
        let lh = Math.max(240, Math.round(phys.h / sc));
        const tr = String(d.transform ?? "normal");
        if (tr === "90" || tr === "270") {
            const tmp = lw;
            lw = lh;
            lh = tmp;
        }
        return { w: lw, h: lh };
    }

    function cloneDraftMap(): var {
        const copy = {};
        const keys = Object.keys(draftOutputs);
        for (let i = 0; i < keys.length; i++) {
            const k = keys[i];
            const src = draftOutputs[k];
            copy[k] = {
                enabled: Boolean(src.enabled),
                x: Number(src.x ?? 0),
                y: Number(src.y ?? 0),
                mode: String(src.mode ?? ""),
                transform: String(src.transform ?? "normal"),
                scale: Number(src.scale ?? 1.0),
                prism_mode: String(src.prism_mode ?? "auto")
            };
        }
        return copy;
    }

    function syncDraftFromLive(force: bool): void {
        if (dirty && !force)
            return;
        const cfgMap = displayCfg.outputs ?? ({});
        const defScale = Number(displayCfg.default_scale ?? 1.0);
        const defPrism = String(displayCfg.default_prism_mode ?? "auto");
        const next = {};
        let firstName = "";

        for (let i = 0; i < effectiveOutputs.length; i++) {
            const o = effectiveOutputs[i];
            const name = String(o.name ?? "");
            if (!name)
                continue;
            if (!firstName)
                firstName = name;
            const cfgOut = cfgMap[name];
            const liveMode = (o.physical_w && o.physical_h && o.refresh_mhz)
                ? `${o.physical_w}x${o.physical_h}@${o.refresh_mhz}`
                : "";
            next[name] = {
                enabled: cfgOut && cfgOut.enabled !== undefined ? Boolean(cfgOut.enabled) : Boolean(o.enabled ?? true),
                x: cfgOut && cfgOut.x !== undefined && cfgOut.x !== null ? Number(cfgOut.x) : Number(o.x ?? 0),
                y: cfgOut && cfgOut.y !== undefined && cfgOut.y !== null ? Number(cfgOut.y) : Number(o.y ?? 0),
                mode: cfgOut && cfgOut.mode ? String(cfgOut.mode) : liveMode,
                transform: cfgOut && cfgOut.transform ? String(cfgOut.transform) : String(o.transform ?? "normal"),
                scale: cfgOut && cfgOut.scale !== undefined ? Number(cfgOut.scale) : Number(o.requested_scale ?? defScale),
                prism_mode: cfgOut && cfgOut.prism_mode ? String(cfgOut.prism_mode) : String(o.requested_mode ?? defPrism)
            };
        }

        draftOutputs = next;
        if (!selectedOutputName || !next[selectedOutputName])
            selectedOutputName = firstName;
        dirty = false;
    }

    function updateSelectedField(field: string, value: var): void {
        if (!selectedOutputName || confirmPending)
            return;
        const copy = cloneDraftMap();
        if (!copy[selectedOutputName])
            return;
        copy[selectedOutputName][field] = value;
        draftOutputs = copy;
        dirty = true;
        errorMessage = "";
    }

    function normalizeDraftPositions(copy: var): void {
        const names = Object.keys(copy);
        let minX = Infinity;
        let minY = Infinity;
        for (let i = 0; i < names.length; i++) {
            const d = copy[names[i]];
            if (d.enabled) {
                minX = Math.min(minX, Number(d.x));
                minY = Math.min(minY, Number(d.y));
            }
        }
        if (!isFinite(minX) || !isFinite(minY))
            return;
        const dx = Math.round(minX);
        const dy = Math.round(minY);
        if (dx === 0 && dy === 0)
            return;
        for (let i = 0; i < names.length; i++) {
            copy[names[i]].x = Math.round(Number(copy[names[i]].x) - dx);
            copy[names[i]].y = Math.round(Number(copy[names[i]].y) - dy);
        }
    }

    function autoAlign(vertical: bool): void {
        if (confirmPending)
            return;
        const copy = cloneDraftMap();
        const names = effectiveOutputs.map(o => String(o.name ?? "")).filter(n => copy[n]);
        names.sort((a, b) => vertical ? (copy[a].y - copy[b].y) : (copy[a].x - copy[b].x));
        let cursor = 0;
        for (let i = 0; i < names.length; i++) {
            const name = names[i];
            if (!copy[name].enabled)
                continue;
            const sz = computeDraftLogicalSize(name, copy[name]);
            if (vertical) {
                copy[name].x = 0;
                copy[name].y = cursor;
                cursor += sz.h;
            } else {
                copy[name].x = cursor;
                copy[name].y = 0;
                cursor += sz.w;
            }
        }
        normalizeDraftPositions(copy);
        draftOutputs = copy;
        dirty = true;
        errorMessage = "";
    }

    function applyDraft(): void {
        if (!dirty || confirmPending || !services)
            return;
        const copy = cloneDraftMap();
        normalizeDraftPositions(copy);
        draftOutputs = copy;

        const existingMap = displayCfg.outputs ?? ({});
        const outPatch = {};
        const names = Object.keys(copy);
        for (let i = 0; i < names.length; i++) {
            const name = names[i];
            const d = copy[name];
            const prevCfg = existingMap[name];
            const entry = {
                enabled: Boolean(d.enabled),
                x: Math.round(Number(d.x)),
                y: Math.round(Number(d.y)),
                transform: String(d.transform || "normal"),
                scale: Number(d.scale || 1.0),
                prism_mode: String(d.prism_mode || "auto")
            };
            if (d.mode && String(d.mode).length > 0)
                entry.mode = String(d.mode);
            if (prevCfg && prevCfg.render_scale !== undefined && prevCfg.render_scale !== null)
                entry.render_scale = prevCfg.render_scale;
            outPatch[name] = entry;
        }

        const res = services.previewDisplayConfig({ display: { outputs: outPatch } });
        if (res && res.ok) {
            dirty = false;
            errorMessage = "";
        } else {
            errorMessage = String(res?.error ?? (zh ? "应用显示配置失败" : "Failed to apply display configuration"));
        }
    }

    readonly property var arrangementLayout: {
        const items = [];
        const byName = {};
        let minX = Infinity;
        let minY = Infinity;
        let maxX = -Infinity;
        let maxY = -Infinity;
        let fallbackOffset = 0;

        for (let i = 0; i < effectiveOutputs.length; i++) {
            const o = effectiveOutputs[i];
            const name = String(o.name ?? "");
            if (!name)
                continue;
            const d = draftOutputs[name] ?? {
                enabled: Boolean(o.enabled ?? true),
                x: Number(o.x ?? 0),
                y: Number(o.y ?? 0),
                mode: "",
                transform: String(o.transform ?? "normal"),
                scale: Number(o.requested_scale ?? 1.0),
                prism_mode: String(o.requested_mode ?? "auto")
            };
            const sz = computeDraftLogicalSize(name, d);
            const lx = d.enabled ? Number(d.x) : fallbackOffset;
            const ly = d.enabled ? Number(d.y) : 0;
            if (!d.enabled)
                fallbackOffset += sz.w + 200;
            minX = Math.min(minX, lx);
            minY = Math.min(minY, ly);
            maxX = Math.max(maxX, lx + sz.w);
            maxY = Math.max(maxY, ly + sz.h);
            const item = {
                name: name,
                enabled: Boolean(d.enabled),
                x: lx,
                y: ly,
                w: sz.w,
                h: sz.h,
                transform: String(d.transform ?? "normal"),
                active: Boolean(o.active)
            };
            items.push(item);
            byName[name] = item;
        }

        if (items.length === 0)
            return { items: [], byName: ({}), scale: 0.1, originX: 0, originY: 0 };

        const boundsW = Math.max(100, maxX - minX);
        const boundsH = Math.max(100, maxY - minY);
        const availW = Math.max(200, arrangementCanvas.width - 48);
        const availH = Math.max(120, arrangementCanvas.height - 36);
        const autoScale = Math.min(availW / boundsW, availH / boundsH, 0.22);
        const effScale = draggingName.length > 0 ? dragFrozenScale : autoScale;
        const effOriginX = draggingName.length > 0 ? dragFrozenOriginX : (minX - (availW / effScale - boundsW) / 2);
        const effOriginY = draggingName.length > 0 ? dragFrozenOriginY : (minY - (availH / effScale - boundsH) / 2);
        return { items: items, byName: byName, scale: effScale, originX: effOriginX, originY: effOriginY };
    }

    Component.onCompleted: syncDraftFromLive(true)

    Connections {
        target: root.services
        function onConfigChanged(): void {
            root.syncDraftFromLive(false);
        }
        function onEffectiveStateChanged(): void {
            const nowPending = Boolean(root.services?.effectiveState?.display_confirmation?.pending);
            if (root.prevConfirmPending && !nowPending)
                root.syncDraftFromLive(true);
            else if (!root.dirty)
                root.syncDraftFromLive(false);
            root.prevConfirmPending = nowPending;
        }
    }

    Shortcut {
        sequence: "Escape"
        enabled: root.confirmPending
        onActivated: root.services?.revertDisplayConfig()
    }

    anchors.left: parent ? parent.left : undefined
    anchors.right: parent ? parent.right : undefined
    anchors.margins: Tokens.spaceExtraLarge
    spacing: Tokens.spaceLarge

    VeyraText {
        text: root.zh ? "显示与 Prism HiDPI" : "Display & Prism HiDPI"
        font.pixelSize: Tokens.fontSizeExtraLarge
        font.weight: Font.Bold
    }

    // 15-second confirmation banner
    StyledRect {
        visible: root.confirmPending
        Layout.fillWidth: true
        radius: Tokens.radiusLarge
        color: Theme.primaryContainer
        border.width: 1
        border.color: Theme.primary
        implicitHeight: confirmLayout.implicitHeight + Tokens.spaceLarge * 2

        RowLayout {
            id: confirmLayout

            anchors.fill: parent
            anchors.margins: Tokens.spaceLarge
            spacing: Tokens.spaceMedium

            VeyraIcon {
                text: "timer"
                color: Theme.primaryContainerInk
                font.pointSize: Tokens.pointIconMedium
            }

            ColumnLayout {
                Layout.fillWidth: true
                spacing: 2

                VeyraText {
                    text: root.zh ? "是否保留当前显示设置？" : "Keep these display settings?"
                    color: Theme.primaryContainerInk
                    font.pointSize: Tokens.pointBodyMedium
                    font.weight: Font.DemiBold
                }

                VeyraText {
                    text: root.zh
                        ? `将在 ${root.confirmSeconds} 秒后自动恢复先前布局（按 Esc 立即恢复）`
                        : `Reverting to previous layout in ${root.confirmSeconds}s (press Esc to revert now)`
                    color: Theme.primaryContainerInk
                    font.pointSize: Tokens.pointLabelSmall
                    wrapMode: Text.WordWrap
                }
            }

            VeyraButton {
                text: root.zh ? "立即恢复" : "Revert now"
                icon: "undo"
                variant: "outlined"
                onClicked: root.services?.revertDisplayConfig()
            }

            VeyraButton {
                text: root.zh ? "保留更改" : "Keep changes"
                icon: "check"
                variant: "filled"
                onClicked: root.services?.confirmDisplayConfig(root.confirmToken)
            }
        }
    }

    // Validation / apply error banner
    StyledRect {
        visible: root.errorMessage.length > 0
        Layout.fillWidth: true
        radius: Tokens.radiusMedium
        color: Theme.errorContainer
        implicitHeight: errLabel.implicitHeight + Tokens.spaceMedium * 2

        VeyraText {
            id: errLabel

            anchors.fill: parent
            anchors.margins: Tokens.spaceMedium
            text: root.errorMessage
            color: Theme.errorContainerInk
            font.pointSize: Tokens.pointLabelMedium
            wrapMode: Text.WordWrap
        }
    }

    // Arrangement canvas + selector
    SectionCard {
        title: root.zh ? "多屏拓扑与实时状态" : "Display Arrangement & Live State"
        subtitle: root.compositorConnected
            ? (root.zh ? `合成器已连接 (${root.applyStatus})` : `Compositor connected (${root.applyStatus})`)
            : (root.zh ? "合成器未运行：修改已写入配置并处于待同步 (deferred) 状态。" : "Compositor offline: changes persisted and marked deferred.")

        Item {
            id: arrangementCanvas

            Layout.fillWidth: true
            implicitHeight: 210
            clip: true

            StyledRect {
                anchors.fill: parent
                radius: Tokens.radiusMedium
                color: Theme.surfaceLowest
                border.width: 1
                border.color: Theme.outlineVariant
            }

            VeyraText {
                anchors.centerIn: parent
                visible: root.effectiveOutputs.length === 0
                text: root.zh
                    ? "暂无合成器输出状态快照（可在会话运行中查看并排列显示器）。"
                    : "No live compositor output snapshot available yet."
                color: Theme.inkMuted
                font.pixelSize: Tokens.fontSizeSmall
            }

            Repeater {
                model: root.effectiveOutputs

                delegate: StyledRect {
                    id: tile

                    required property var modelData
                    readonly property string outName: String(modelData.name ?? "")
                    readonly property var tileInfo: root.arrangementLayout.byName[outName] ?? ({
                        name: outName,
                        enabled: true,
                        x: 0,
                        y: 0,
                        w: 1280,
                        h: 720
                    })
                    readonly property bool isSel: outName === root.selectedOutputName
                    readonly property bool isDragging: outName === root.draggingName
                    readonly property real sc: root.arrangementLayout.scale

                    z: (isDragging || isSel) ? 2 : 1
                    x: 24 + (tileInfo.x - root.arrangementLayout.originX) * sc
                    y: 18 + (tileInfo.y - root.arrangementLayout.originY) * sc
                    width: Math.max(54, tileInfo.w * sc)
                    height: Math.max(40, tileInfo.h * sc)
                    radius: Tokens.radiusSmall
                    opacity: tileInfo.enabled ? 1.0 : 0.45
                    color: isSel ? Theme.primaryContainer : Theme.surfaceHigh
                    border.width: isSel ? 2 : 1
                    border.color: isSel ? Theme.primary : Theme.outline

                    Column {
                        anchors.centerIn: parent
                        width: parent.width - 8
                        spacing: 2

                        VeyraText {
                            width: parent.width
                            horizontalAlignment: Text.AlignHCenter
                            text: tile.outName
                            color: tile.isSel ? Theme.primaryContainerInk : Theme.ink
                            font.pointSize: Tokens.pointLabelMedium
                            font.weight: Font.DemiBold
                            elide: Text.ElideRight
                        }

                        VeyraText {
                            width: parent.width
                            horizontalAlignment: Text.AlignHCenter
                            text: tile.tileInfo.enabled
                                ? `${tile.tileInfo.w}×${tile.tileInfo.h}`
                                : (root.zh ? "已禁用" : "Disabled")
                            color: tile.isSel ? Theme.primaryContainerInk : Theme.inkMuted
                            font.pointSize: Tokens.pointLabelSmall
                            elide: Text.ElideRight
                        }

                        VeyraText {
                            width: parent.width
                            visible: tile.tileInfo.enabled
                            horizontalAlignment: Text.AlignHCenter
                            text: `(${tile.tileInfo.x}, ${tile.tileInfo.y})`
                            color: tile.isSel ? Theme.primaryContainerInk : Theme.inkMuted
                            font.pointSize: Tokens.pointLabelSmall
                            elide: Text.ElideRight
                        }
                    }
                }
            }

            MouseArea {
                property real startX: 0
                property real startY: 0
                property real origX: 0
                property real origY: 0
                property real dragW: 0
                property real dragH: 0
                property bool hoveredTile: false

                function hitTestMonitor(px: real, py: real): var {
                    const layout = root.arrangementLayout;
                    const items = layout.items;
                    const sc = layout.scale;
                    let hit = null;
                    for (let pass = 0; pass < 2; pass++) {
                        for (let i = items.length - 1; i >= 0; i--) {
                            const item = items[i];
                            const isSel = item.name === root.selectedOutputName;
                            if ((pass === 0 && !isSel) || (pass === 1 && isSel))
                                continue;
                            const tx = 24 + (item.x - layout.originX) * sc;
                            const ty = 18 + (item.y - layout.originY) * sc;
                            const tw = Math.max(54, item.w * sc);
                            const th = Math.max(40, item.h * sc);
                            if (px >= tx && px <= tx + tw && py >= ty && py <= ty + th) {
                                hit = item;
                                break;
                            }
                        }
                        if (hit)
                            break;
                    }
                    return hit;
                }

                anchors.fill: parent
                z: 10
                enabled: !root.confirmPending && root.effectiveOutputs.length > 0
                preventStealing: true
                hoverEnabled: true
                cursorShape: root.draggingName.length > 0
                    ? Qt.ClosedHandCursor
                    : (hoveredTile ? Qt.OpenHandCursor : Qt.ArrowCursor)

                onExited: {
                    if (root.draggingName.length === 0)
                        hoveredTile = false;
                }

                onPressed: mouse => {
                    const hit = hitTestMonitor(mouse.x, mouse.y);
                    if (!hit)
                        return;
                    root.selectedOutputName = hit.name;
                    hoveredTile = hit.enabled;
                    if (!hit.enabled)
                        return;
                    startX = mouse.x;
                    startY = mouse.y;
                    origX = hit.x;
                    origY = hit.y;
                    dragW = hit.w;
                    dragH = hit.h;
                    root.dragFrozenScale = root.arrangementLayout.scale;
                    root.dragFrozenOriginX = root.arrangementLayout.originX;
                    root.dragFrozenOriginY = root.arrangementLayout.originY;
                    root.draggingName = hit.name;
                }

                onPositionChanged: mouse => {
                    if (root.draggingName.length === 0) {
                        const hit = hitTestMonitor(mouse.x, mouse.y);
                        hoveredTile = Boolean(hit && hit.enabled);
                        return;
                    }
                    const sc = Math.max(0.01, root.dragFrozenScale);
                    let nextX = Math.round(origX + (mouse.x - startX) / sc);
                    let nextY = Math.round(origY + (mouse.y - startY) / sc);
                    const myW = dragW;
                    const myH = dragH;
                    const snap = 48;
                    const others = root.arrangementLayout.items;
                    for (let i = 0; i < others.length; i++) {
                        const o = others[i];
                        if (o.name === root.draggingName || !o.enabled)
                            continue;
                        if (Math.abs(nextX - (o.x + o.w)) <= snap)
                            nextX = o.x + o.w;
                        else if (Math.abs((nextX + myW) - o.x) <= snap)
                            nextX = o.x - myW;
                        else if (Math.abs(nextX - o.x) <= snap)
                            nextX = o.x;
                        else if (Math.abs((nextX + myW) - (o.x + o.w)) <= snap)
                            nextX = o.x + o.w - myW;
                        else if (Math.abs((nextX + myW * 0.5) - (o.x + o.w * 0.5)) <= snap)
                            nextX = Math.round(o.x + (o.w - myW) * 0.5);

                        if (Math.abs(nextY - (o.y + o.h)) <= snap)
                            nextY = o.y + o.h;
                        else if (Math.abs((nextY + myH) - o.y) <= snap)
                            nextY = o.y - myH;
                        else if (Math.abs(nextY - o.y) <= snap)
                            nextY = o.y;
                        else if (Math.abs((nextY + myH) - (o.y + o.h)) <= snap)
                            nextY = o.y + o.h - myH;
                        else if (Math.abs((nextY + myH * 0.5) - (o.y + o.h * 0.5)) <= snap)
                            nextY = Math.round(o.y + (o.h - myH) * 0.5);
                    }
                    const copy = root.cloneDraftMap();
                    if (copy[root.draggingName]) {
                        copy[root.draggingName].x = nextX;
                        copy[root.draggingName].y = nextY;
                        root.draftOutputs = copy;
                        root.dirty = true;
                        root.errorMessage = "";
                    }
                }

                onReleased: mouse => {
                    if (root.draggingName.length > 0) {
                        root.draggingName = "";
                        const copy = root.cloneDraftMap();
                        root.normalizeDraftPositions(copy);
                        root.draftOutputs = copy;
                    }
                    const hit = hitTestMonitor(mouse.x, mouse.y);
                    hoveredTile = Boolean(hit && hit.enabled);
                }

                onCanceled: {
                    root.draggingName = "";
                    hoveredTile = false;
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: Tokens.spaceSmall

            Flow {
                Layout.fillWidth: true
                spacing: Tokens.spaceSmall

                Repeater {
                    model: root.effectiveOutputs

                    VeyraButton {
                        id: selPill

                        required property var modelData
                        readonly property string outName: String(modelData.name ?? "")
                        readonly property bool isSel: outName === root.selectedOutputName

                        text: outName
                        icon: (root.draftOutputs[outName]?.enabled ?? true) ? "monitor" : "desktop_access_disabled"
                        variant: isSel ? "filled" : "tonal"
                        onClicked: root.selectedOutputName = selPill.outName
                    }
                }
            }

            VeyraButton {
                text: root.zh ? "水平并排" : "Side-by-side"
                icon: "view_column"
                variant: "tonal"
                enabled: root.effectiveOutputs.length >= 2 && !root.confirmPending
                onClicked: root.autoAlign(false)
            }

            VeyraButton {
                text: root.zh ? "垂直堆叠" : "Stacked"
                icon: "view_agenda"
                variant: "tonal"
                enabled: root.effectiveOutputs.length >= 2 && !root.confirmPending
                onClicked: root.autoAlign(true)
            }
        }

        // Draft Apply / Discard bar
        RowLayout {
            visible: root.dirty && !root.confirmPending
            Layout.fillWidth: true
            spacing: Tokens.spaceSmall

            VeyraText {
                Layout.fillWidth: true
                text: root.zh ? "存在未应用的显示器布局或参数更改" : "Unsaved display layout changes"
                color: Theme.primary
                font.pointSize: Tokens.pointBodySmall
                font.weight: Font.Medium
            }

            VeyraButton {
                text: root.zh ? "放弃" : "Discard"
                icon: "close"
                variant: "outlined"
                onClicked: {
                    root.errorMessage = "";
                    root.syncDraftFromLive(true);
                }
            }

            VeyraButton {
                text: root.zh ? "应用更改" : "Apply changes"
                icon: "check"
                variant: "filled"
                onClicked: root.applyDraft()
            }
        }
    }

    // Selected monitor inspector
    SectionCard {
        visible: root.selectedLiveOutput !== null
        title: root.selectedLiveOutput
            ? (root.zh ? `显示器配置 — ${root.selectedOutputName}` : `Display Settings — ${root.selectedOutputName}`)
            : ""
        subtitle: {
            const o = root.selectedLiveOutput;
            if (!o)
                return "";
            const hz = (Number(o.refresh_mhz ?? 60000) / 1000.0).toFixed(2);
            const stateWord = (o.enabled ?? true) ? `${o.logical_w}×${o.logical_h} @ (${o.x ?? 0}, ${o.y ?? 0})` : (root.zh ? "已禁用" : "Disabled");
            const fb = o.fallback_reason ? ` · ${o.fallback_reason}` : "";
            return `${o.physical_w}×${o.physical_h} @ ${hz} Hz · ${o.effective_strategy ?? "Auto"} · ${stateWord}${fb}`;
        }

        SettingRow {
            icon: "power_settings_new"
            title: root.zh ? "启用此显示器" : "Enable Display"
            description: root.canToggleSelectedDisable
                ? (root.zh ? "开启或关闭此输出（至少保留一台活动显示器）" : "Turn this output on or off (at least one must stay active)")
                : (root.zh ? "无法关闭唯一处于启用状态的显示器" : "Cannot disable the only active display")

            VeyraSwitch {
                checked: Boolean(root.selectedDraft.enabled)
                enabled: root.canToggleSelectedDisable && !root.confirmPending
                onToggled: next => root.updateSelectedField("enabled", next)
            }
        }

        SettingRow {
            visible: root.modeSelectModel.length > 0
            icon: "aspect_ratio"
            title: root.zh ? "分辨率与刷新率" : "Resolution & Refresh"
            description: `display.outputs.${root.selectedOutputName}.mode`

            VeyraSelect {
                enabled: Boolean(root.selectedDraft.enabled) && !root.confirmPending
                model: root.modeSelectModel
                currentValue: String(root.selectedDraft.mode ?? "")
                onSelected: value => root.updateSelectedField("mode", String(value))
            }
        }

        SettingRow {
            icon: "screen_rotation"
            title: root.zh ? "旋转方向" : "Rotation"
            description: `display.outputs.${root.selectedOutputName}.transform`

            VeyraSelect {
                enabled: Boolean(root.selectedDraft.enabled) && !root.confirmPending
                model: [
                    { value: "normal", label: root.zh ? "0° (正常)" : "0° (Normal)" },
                    { value: "90", label: "90°" },
                    { value: "180", label: "180°" },
                    { value: "270", label: "270°" }
                ]
                currentValue: String(root.selectedDraft.transform ?? "normal")
                onSelected: value => root.updateSelectedField("transform", String(value))
            }
        }

        SettingRow {
            icon: "zoom_in"
            title: root.zh ? "按屏缩放" : "Output Scale"
            description: `display.outputs.${root.selectedOutputName}.scale`

            VeyraSelect {
                enabled: Boolean(root.selectedDraft.enabled) && !root.confirmPending
                model: [
                    { value: 1.0, label: "100% (1.0x)" },
                    { value: 1.25, label: "125% (1.25x)" },
                    { value: 1.5, label: "150% (1.5x)" },
                    { value: 1.75, label: "175% (1.75x)" },
                    { value: 2.0, label: "200% (2.0x)" }
                ]
                currentValue: Number(root.selectedDraft.scale ?? 1.0)
                onSelected: value => root.updateSelectedField("scale", Number(value))
            }
        }

        SettingRow {
            icon: "auto_awesome"
            title: root.zh ? "按屏 Prism 策略" : "Output Prism Mode"
            description: `display.outputs.${root.selectedOutputName}.prism_mode`

            VeyraSelect {
                enabled: Boolean(root.selectedDraft.enabled) && !root.confirmPending
                model: [
                    { value: "auto", label: "Auto" },
                    { value: "native-integer", label: "NativeInteger" },
                    { value: "native-fractional", label: "NativeFractional" },
                    { value: "supersample", label: "Supersample" }
                ]
                currentValue: String(root.selectedDraft.prism_mode ?? "auto")
                onSelected: value => root.updateSelectedField("prism_mode", String(value))
            }
        }
    }

    SectionCard {
        title: root.zh ? "全局默认缩放策略 ([display])" : "Global Default Scaling ([display])"
        subtitle: root.zh
            ? "未单独指定配置的输出将使用以下默认缩放与 Prism 策略。"
            : "Outputs without per-monitor overrides inherit these defaults."

        SettingRow {
            icon: "zoom_in"
            title: root.zh ? "默认 UI 缩放倍率" : "Default UI Scale"
            description: "display.default_scale"

            VeyraSelect {
                model: [
                    { value: 1.0, label: "100% (1.0x)" },
                    { value: 1.25, label: "125% (1.25x)" },
                    { value: 1.5, label: "150% (1.5x)" },
                    { value: 1.75, label: "175% (1.75x)" },
                    { value: 2.0, label: "200% (2.0x)" }
                ]
                currentValue: Number(root.services?.valueAt("display.default_scale", 1.0) ?? 1.0)
                onSelected: value => root.services.setValue("display.default_scale", Number(value))
            }
        }

        SettingRow {
            icon: "auto_awesome"
            title: root.zh ? "默认 Prism 渲染模式" : "Default Prism Strategy"
            description: "display.default_prism_mode"

            VeyraSelect {
                model: [
                    { value: "auto", label: "Auto" },
                    { value: "native-integer", label: "NativeInteger" },
                    { value: "native-fractional", label: "NativeFractional" },
                    { value: "supersample", label: "Supersample" }
                ]
                currentValue: String(root.services?.valueAt("display.default_prism_mode", "auto") ?? "auto")
                onSelected: value => root.services.setValue("display.default_prism_mode", String(value))
            }
        }
    }
}
