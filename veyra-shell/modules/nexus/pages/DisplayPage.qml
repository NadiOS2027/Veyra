// Modified for Veyra (2026-12-03): Display & Prism policy settings page inside Nexus bound reactively to org.veyra.Services1.
// Modified for Veyra (2026-12-13): Add Stage 2 multi-monitor arrangement canvas (drag-and-drop with magnetic edge snap),
// resolution/refresh/rotation/enable controls, local draft workflow, and 15-second safe confirmation rollback.
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Caelestia.Config
import Caelestia.I18n
import Caelestia.Services
import qs.components
import qs.components.controls
import qs.services
import qs.modules.nexus.common

PageBase {
    id: root

    readonly property var displayCfg: VeyraServices.config?.display ?? ({})
    readonly property var effectiveState: VeyraServices.effectiveState ?? ({})
    readonly property var confirmInfo: effectiveState.display_confirmation ?? ({})
    readonly property bool confirmPending: Boolean(confirmInfo.pending)
    readonly property string confirmToken: String(confirmInfo.token ?? "")
    readonly property int confirmSeconds: Number(confirmInfo.seconds_remaining ?? 0)

    function toJsArray(seq: var): var {
        if (!seq || seq.length === undefined)
            return [];
        const arr = [];
        for (let i = 0; i < seq.length; i++)
            arr.push(seq[i]);
        return arr;
    }

    readonly property var outputsList: {
        const effOutputs = toJsArray(effectiveState.outputs);
        if (effOutputs.length > 0)
            return effOutputs;
        if (Hypr.veyraOutput && Hypr.veyraOutput.name)
            return [Hypr.veyraOutput];
        return [];
    }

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
        for (let i = 0; i < outputsList.length; i++) {
            const o = outputsList[i];
            if (o && o.name)
                map[String(o.name)] = o;
        }
        return map;
    }

    readonly property var selectedLiveOutput: liveOutputMap[selectedOutputName] ?? (outputsList.length > 0 ? outputsList[0] : null)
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
        for (let i = 0; i < outputsList.length; i++) {
            const name = String(outputsList[i].name ?? "");
            const d = draftOutputs[name];
            if (d ? Boolean(d.enabled) : Boolean(outputsList[i].enabled ?? true))
                count++;
        }
        return count;
    }

    readonly property bool canToggleSelectedDisable: !Boolean(selectedDraft.enabled) || enabledDraftCount > 1

    readonly property var selectedModes: toJsArray(selectedLiveOutput?.modes)

    readonly property list<MenuItem> scaleItems: [
        MenuItem { text: "100% (1.0x)"; value: 1.0 },
        MenuItem { text: "125% (1.25x)"; value: 1.25 },
        MenuItem { text: "150% (1.5x)"; value: 1.5 },
        MenuItem { text: "175% (1.75x)"; value: 1.75 },
        MenuItem { text: "200% (2.0x)"; value: 2.0 }
    ]

    readonly property list<MenuItem> prismItems: [
        MenuItem { text: Tr.tr("Auto"); value: "auto" },
        MenuItem { text: Tr.tr("Native Integer"); value: "native-integer" },
        MenuItem { text: Tr.tr("Native Fractional"); value: "native-fractional" },
        MenuItem { text: Tr.tr("Supersample"); value: "supersample" }
    ]

    readonly property list<MenuItem> rotationItems: [
        MenuItem { text: Tr.tr("0° (Normal)"); value: "normal" },
        MenuItem { text: Tr.tr("90° (Clockwise)"); value: "90" },
        MenuItem { text: Tr.tr("180° (Inverted)"); value: "180" },
        MenuItem { text: Tr.tr("270° (Counter-clockwise)"); value: "270" }
    ]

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

    function modeKey(m: var): string {
        return `${Number(m.w ?? 0)}x${Number(m.h ?? 0)}@${Number(m.refresh_mhz ?? 60000)}`;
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

        for (let i = 0; i < outputsList.length; i++) {
            const o = outputsList[i];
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
        const names = outputsList.map(o => String(o.name ?? "")).filter(n => copy[n]);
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
        if (!dirty || confirmPending)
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

        const res = VeyraServices.previewDisplayConfig({ display: { outputs: outPatch } });
        if (res && res.ok) {
            dirty = false;
            errorMessage = "";
        } else {
            errorMessage = String(res?.error ?? Tr.tr("Failed to apply display configuration"));
        }
    }

    function findScaleItem(scaleVal: real): MenuItem {
        const target = Number(scaleVal || 1.0);
        for (let i = 0; i < scaleItems.length; i++) {
            if (Math.abs(Number(scaleItems[i].value) - target) < 0.01)
                return scaleItems[i];
        }
        return scaleItems[0];
    }

    function findPrismItem(modeVal: string): MenuItem {
        const target = String(modeVal || "auto");
        for (let i = 0; i < prismItems.length; i++) {
            if (prismItems[i].value === target)
                return prismItems[i];
        }
        return prismItems[0];
    }

    function findRotationItem(rotVal: string): MenuItem {
        const target = String(rotVal || "normal");
        for (let i = 0; i < rotationItems.length; i++) {
            if (rotationItems[i].value === target)
                return rotationItems[i];
        }
        return rotationItems[0];
    }

    readonly property var arrangementLayout: {
        const items = [];
        const byName = {};
        let minX = Infinity;
        let minY = Infinity;
        let maxX = -Infinity;
        let maxY = -Infinity;
        let fallbackOffset = 0;

        for (let i = 0; i < outputsList.length; i++) {
            const o = outputsList[i];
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

        if (items.length === 0) {
            return { items: [], byName: ({}), scale: 0.1, originX: 0, originY: 0, boundsW: 1920, boundsH: 1080 };
        }
        const boundsW = Math.max(100, maxX - minX);
        const boundsH = Math.max(100, maxY - minY);
        const availW = Math.max(200, arrangementCanvas.width - 48);
        const availH = Math.max(120, arrangementCanvas.height - 36);
        const autoScale = Math.min(availW / boundsW, availH / boundsH, 0.22);
        const effScale = draggingName.length > 0 ? dragFrozenScale : autoScale;
        const effOriginX = draggingName.length > 0 ? dragFrozenOriginX : (minX - (availW / effScale - boundsW) / 2);
        const effOriginY = draggingName.length > 0 ? dragFrozenOriginY : (minY - (availH / effScale - boundsH) / 2);
        return {
            items: items,
            byName: byName,
            scale: effScale,
            originX: effOriginX,
            originY: effOriginY,
            boundsW: boundsW,
            boundsH: boundsH
        };
    }

    Component.onCompleted: syncDraftFromLive(true)

    title: Tr.tr("Display & Prism")

    ColumnLayout {
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.top: parent.top
        width: root.cappedWidth
        spacing: Tokens.spacing.extraSmall / 2

        Item {
            visible: false
            Layout.preferredWidth: 0
            Layout.preferredHeight: 0

            Connections {
                target: VeyraServices
                function onConfigChanged(): void {
                    root.syncDraftFromLive(false);
                }
                function onEffectiveStateChanged(): void {
                    const nowPending = Boolean(VeyraServices.effectiveState?.display_confirmation?.pending);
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
                onActivated: VeyraServices.revertDisplayConfig()
            }
        }

        // 15-second safe confirmation banner
        ConnectedRect {
            visible: root.confirmPending
            first: true
            last: true
            Layout.fillWidth: true
            Layout.bottomMargin: Tokens.spacing.medium
            color: Colours.tPalette.m3surfaceContainerHigh
            border.width: 1
            border.color: Colours.palette.m3primary
            implicitHeight: confirmRow.implicitHeight + Tokens.padding.large * 2

            RowLayout {
                id: confirmRow

                anchors.fill: parent
                anchors.margins: Tokens.padding.large
                spacing: Tokens.spacing.medium

                MaterialIcon {
                    text: "timer"
                    color: Colours.palette.m3primary
                    fontStyle: Tokens.font.icon.medium
                    fill: 1
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2

                    StyledText {
                        Layout.fillWidth: true
                        text: Tr.tr("Keep these display settings?")
                        font: Tokens.font.body.medium
                    }

                    StyledText {
                        Layout.fillWidth: true
                        text: Tr.tr("Reverting to previous layout in %1s (press Esc to revert now)").arg(root.confirmSeconds)
                        color: Colours.palette.m3outline
                        font: Tokens.font.label.small
                        wrapMode: Text.WordWrap
                    }
                }

                IconTextButton {
                    text: Tr.tr("Revert now")
                    icon: "undo"
                    type: IconTextButton.Tonal
                    onClicked: VeyraServices.revertDisplayConfig()
                }

                IconTextButton {
                    text: Tr.tr("Keep changes")
                    icon: "check"
                    type: IconTextButton.Filled
                    onClicked: VeyraServices.confirmDisplayConfig(root.confirmToken)
                }
            }
        }

        // Validation / apply error banner
        ConnectedRect {
            visible: root.errorMessage.length > 0
            first: true
            last: true
            Layout.fillWidth: true
            Layout.bottomMargin: Tokens.spacing.small
            color: Colours.tPalette.m3errorContainer
            implicitHeight: errText.implicitHeight + Tokens.padding.medium * 2

            StyledText {
                id: errText

                anchors.fill: parent
                anchors.margins: Tokens.padding.medium
                text: root.errorMessage
                color: Colours.palette.m3onErrorContainer
                font: Tokens.font.label.medium
                wrapMode: Text.WordWrap
            }
        }

        SectionHeader {
            first: true
            text: Tr.tr("Display arrangement")
        }

        ConnectedRect {
            first: true
            last: root.outputsList.length === 0
            Layout.fillWidth: true
            implicitHeight: arrCol.implicitHeight + Tokens.padding.large * 2

            ColumnLayout {
                id: arrCol

                anchors.fill: parent
                anchors.margins: Tokens.padding.large
                spacing: Tokens.spacing.medium

                Item {
                    id: arrangementCanvas

                    Layout.fillWidth: true
                    implicitHeight: 210
                    clip: true

                    StyledRect {
                        anchors.fill: parent
                        radius: Tokens.rounding.medium
                        color: Colours.tPalette.m3surfaceContainerLowest
                        border.width: 1
                        border.color: Colours.palette.m3outlineVariant
                    }

                    StyledText {
                        anchors.centerIn: parent
                        visible: root.outputsList.length === 0
                        text: VeyraServices.available ? Tr.tr("No active outputs reported") : Tr.tr("Services unavailable")
                        color: Colours.palette.m3outline
                        font: Tokens.font.body.small
                    }

                    Repeater {
                        model: root.outputsList

                        delegate: StyledRect {
                            id: monitorTile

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
                            readonly property bool isSelected: outName === root.selectedOutputName
                            readonly property bool isDragging: outName === root.draggingName
                            readonly property real canvasScale: root.arrangementLayout.scale

                            z: (isDragging || isSelected) ? 2 : 1
                            x: 24 + (tileInfo.x - root.arrangementLayout.originX) * canvasScale
                            y: 18 + (tileInfo.y - root.arrangementLayout.originY) * canvasScale
                            width: Math.max(54, tileInfo.w * canvasScale)
                            height: Math.max(40, tileInfo.h * canvasScale)
                            radius: Tokens.rounding.small
                            opacity: tileInfo.enabled ? 1.0 : 0.45
                            color: isSelected
                                ? Colours.tPalette.m3primaryContainer
                                : Colours.tPalette.m3surfaceContainerHigh
                            border.width: isSelected ? 2 : 1
                            border.color: isSelected
                                ? Colours.palette.m3primary
                                : Colours.palette.m3outline

                            Column {
                                anchors.centerIn: parent
                                width: parent.width - 8
                                spacing: 2

                                StyledText {
                                    width: parent.width
                                    horizontalAlignment: Text.AlignHCenter
                                    text: monitorTile.outName
                                    font: Tokens.font.label.medium
                                    color: monitorTile.isSelected ? Colours.palette.m3onPrimaryContainer : Colours.palette.m3onSurface
                                    elide: Text.ElideRight
                                }

                                StyledText {
                                    width: parent.width
                                    horizontalAlignment: Text.AlignHCenter
                                    text: monitorTile.tileInfo.enabled
                                        ? `${monitorTile.tileInfo.w}×${monitorTile.tileInfo.h}`
                                        : Tr.tr("Disabled")
                                    font: Tokens.font.label.small
                                    color: monitorTile.isSelected ? Colours.palette.m3onPrimaryContainer : Colours.palette.m3outline
                                    elide: Text.ElideRight
                                }

                                StyledText {
                                    width: parent.width
                                    visible: monitorTile.tileInfo.enabled
                                    horizontalAlignment: Text.AlignHCenter
                                    text: `(${monitorTile.tileInfo.x}, ${monitorTile.tileInfo.y})`
                                    font: Tokens.font.label.small
                                    color: monitorTile.isSelected ? Colours.palette.m3onPrimaryContainer : Colours.palette.m3outline
                                    elide: Text.ElideRight
                                }
                            }
                        }
                    }

                    MouseArea {
                        id: canvasDragArea

                        property real startCanvasX: 0
                        property real startCanvasY: 0
                        property real origOutX: 0
                        property real origOutY: 0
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
                        enabled: !root.confirmPending && root.outputsList.length > 0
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
                            startCanvasX = mouse.x;
                            startCanvasY = mouse.y;
                            origOutX = hit.x;
                            origOutY = hit.y;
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
                            let nextX = Math.round(origOutX + (mouse.x - startCanvasX) / sc);
                            let nextY = Math.round(origOutY + (mouse.y - startCanvasY) / sc);
                            const myW = dragW;
                            const myH = dragH;
                            const snapThresh = 48;

                            const others = root.arrangementLayout.items;
                            for (let i = 0; i < others.length; i++) {
                                const o = others[i];
                                if (o.name === root.draggingName || !o.enabled)
                                    continue;
                                if (Math.abs(nextX - (o.x + o.w)) <= snapThresh)
                                    nextX = o.x + o.w;
                                else if (Math.abs((nextX + myW) - o.x) <= snapThresh)
                                    nextX = o.x - myW;
                                else if (Math.abs(nextX - o.x) <= snapThresh)
                                    nextX = o.x;
                                else if (Math.abs((nextX + myW) - (o.x + o.w)) <= snapThresh)
                                    nextX = o.x + o.w - myW;
                                else if (Math.abs((nextX + myW * 0.5) - (o.x + o.w * 0.5)) <= snapThresh)
                                    nextX = Math.round(o.x + (o.w - myW) * 0.5);

                                if (Math.abs(nextY - (o.y + o.h)) <= snapThresh)
                                    nextY = o.y + o.h;
                                else if (Math.abs((nextY + myH) - o.y) <= snapThresh)
                                    nextY = o.y - myH;
                                else if (Math.abs(nextY - o.y) <= snapThresh)
                                    nextY = o.y;
                                else if (Math.abs((nextY + myH) - (o.y + o.h)) <= snapThresh)
                                    nextY = o.y + o.h - myH;
                                else if (Math.abs((nextY + myH * 0.5) - (o.y + o.h * 0.5)) <= snapThresh)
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

                // Quick align + monitor selector pills
                RowLayout {
                    Layout.fillWidth: true
                    spacing: Tokens.spacing.small

                    Flow {
                        Layout.fillWidth: true
                        spacing: Tokens.spacing.small

                        Repeater {
                            model: root.outputsList

                            IconTextButton {
                                id: monitorPill

                                required property var modelData
                                readonly property string outName: String(modelData.name ?? "")
                                readonly property bool isSel: outName === root.selectedOutputName

                                text: outName
                                icon: (root.draftOutputs[outName]?.enabled ?? true) ? "monitor" : "desktop_access_disabled"
                                type: isSel ? IconTextButton.Filled : IconTextButton.Tonal
                                onClicked: root.selectedOutputName = monitorPill.outName
                            }
                        }
                    }

                    IconTextButton {
                        text: Tr.tr("Side-by-side")
                        icon: "view_column"
                        type: IconTextButton.Tonal
                        disabled: root.outputsList.length < 2 || root.confirmPending
                        onClicked: root.autoAlign(false)
                    }

                    IconTextButton {
                        text: Tr.tr("Stacked")
                        icon: "view_agenda"
                        type: IconTextButton.Tonal
                        disabled: root.outputsList.length < 2 || root.confirmPending
                        onClicked: root.autoAlign(true)
                    }
                }
            }
        }

        // Draft Apply / Discard bar
        ConnectedRect {
            visible: root.dirty && !root.confirmPending
            last: root.outputsList.length === 0
            Layout.fillWidth: true
            color: Colours.tPalette.m3surfaceContainerHigh
            implicitHeight: draftBar.implicitHeight + Tokens.padding.medium * 2

            RowLayout {
                id: draftBar

                anchors.fill: parent
                anchors.margins: Tokens.padding.medium
                anchors.leftMargin: Tokens.padding.largeIncreased
                anchors.rightMargin: Tokens.padding.largeIncreased
                spacing: Tokens.spacing.medium

                StyledText {
                    Layout.fillWidth: true
                    text: Tr.tr("Unsaved display layout changes")
                    color: Colours.palette.m3primary
                    font: Tokens.font.body.small
                }

                IconTextButton {
                    text: Tr.tr("Discard")
                    icon: "close"
                    type: IconTextButton.Tonal
                    onClicked: {
                        root.errorMessage = "";
                        root.syncDraftFromLive(true);
                    }
                }

                IconTextButton {
                    text: Tr.tr("Apply changes")
                    icon: "check"
                    type: IconTextButton.Filled
                    onClicked: root.applyDraft()
                }
            }
        }

        // Selected monitor controls
        SectionHeader {
            visible: root.selectedLiveOutput !== null
            text: root.selectedLiveOutput
                ? `${Tr.tr("Display settings")} — ${root.selectedOutputName}`
                : Tr.tr("Display settings")
        }

        ToggleRow {
            id: enableOutputRow

            visible: root.selectedLiveOutput !== null
            first: true
            disabled: !root.canToggleSelectedDisable || root.confirmPending
            text: Tr.tr("Enable display")
            subtext: root.canToggleSelectedDisable
                ? Tr.tr("Turn this output on or off (at least one display must remain active)")
                : Tr.tr("Cannot disable the only active display")
            onToggled: root.updateSelectedField("enabled", checked)
        }

        Binding {
            target: enableOutputRow
            property: "checked"
            value: Boolean(root.selectedDraft.enabled)
        }

        ConnectedRect {
            visible: root.selectedLiveOutput !== null && root.selectedModes.length > 0
            Layout.fillWidth: true
            implicitHeight: modesCol.implicitHeight + Tokens.padding.medium * 2

            ColumnLayout {
                id: modesCol

                anchors.fill: parent
                anchors.margins: Tokens.padding.medium
                anchors.leftMargin: Tokens.padding.largeIncreased
                anchors.rightMargin: Tokens.padding.largeIncreased
                spacing: Tokens.spacing.small

                StyledText {
                    Layout.fillWidth: true
                    text: Tr.tr("Resolution & refresh rate")
                    font: Tokens.font.body.small
                }

                Flow {
                    Layout.fillWidth: true
                    spacing: Tokens.spacing.small

                    Repeater {
                        model: root.selectedModes

                        IconTextButton {
                            id: modeChip

                            required property var modelData
                            readonly property string mKey: root.modeKey(modelData)
                            readonly property bool isChosen: String(root.selectedDraft.mode ?? "") === mKey
                            readonly property string hzStr: (Number(modelData.refresh_mhz ?? 60000) / 1000.0).toFixed(2)

                            text: `${modelData.w}×${modelData.h} @ ${hzStr} Hz${modelData.preferred ? " ★" : ""}`
                            icon: isChosen ? "check" : ""
                            type: isChosen ? IconTextButton.Filled : IconTextButton.Tonal
                            disabled: !Boolean(root.selectedDraft.enabled) || root.confirmPending
                            onClicked: root.updateSelectedField("mode", modeChip.mKey)
                        }
                    }
                }
            }
        }

        SelectRow {
            id: outRotationRow

            visible: root.selectedLiveOutput !== null
            disabled: !Boolean(root.selectedDraft.enabled) || root.confirmPending
            label: Tr.tr("Rotation")
            subtext: Tr.tr("Logical screen orientation (0°, 90°, 180°, 270°)")
            menuItems: root.rotationItems
            onSelected: item => root.updateSelectedField("transform", String(item.value))
        }

        Binding {
            target: outRotationRow
            property: "active"
            value: root.findRotationItem(String(root.selectedDraft.transform ?? "normal"))
        }

        SelectRow {
            id: outScaleRow

            visible: root.selectedLiveOutput !== null
            disabled: !Boolean(root.selectedDraft.enabled) || root.confirmPending
            label: Tr.tr("Scale")
            subtext: Tr.tr("Logical UI scale for this display")
            menuItems: root.scaleItems
            onSelected: item => root.updateSelectedField("scale", Number(item.value))
        }

        Binding {
            target: outScaleRow
            property: "active"
            value: root.findScaleItem(Number(root.selectedDraft.scale ?? 1.0))
        }

        SelectRow {
            id: outPrismRow

            visible: root.selectedLiveOutput !== null
            disabled: !Boolean(root.selectedDraft.enabled) || root.confirmPending
            label: Tr.tr("Prism mode")
            subtext: Tr.tr("Per-output rendering strategy (auto, native, or supersample)")
            menuItems: root.prismItems
            onSelected: item => root.updateSelectedField("prism_mode", String(item.value))
        }

        Binding {
            target: outPrismRow
            property: "active"
            value: root.findPrismItem(String(root.selectedDraft.prism_mode ?? "auto"))
        }

        InfoRow {
            visible: root.selectedLiveOutput !== null
            last: true
            icon: "info"
            label: root.selectedLiveOutput
                ? `${root.selectedOutputName} · ${root.selectedLiveOutput.make ?? ""} ${root.selectedLiveOutput.model ?? ""}`.trim()
                : ""
            subtext: {
                const o = root.selectedLiveOutput;
                if (!o)
                    return "";
                const hz = (Number(o.refresh_mhz ?? 60000) / 1000.0).toFixed(2);
                const stateWord = (o.enabled ?? true) ? `${o.logical_w ?? 0}×${o.logical_h ?? 0} @ (${o.x ?? 0}, ${o.y ?? 0})` : Tr.tr("Disabled");
                const fb = o.fallback_reason ? ` · ${o.fallback_reason}` : "";
                return `${o.physical_w ?? 0}×${o.physical_h ?? 0} @ ${hz} Hz · ${Tr.tr("Logical")} ${stateWord}${fb}`;
            }
            value: String(root.selectedLiveOutput?.effective_strategy ?? "Auto")
        }

        SectionHeader {
            text: Tr.tr("Default output policy")
        }

        SelectRow {
            id: scaleRow

            first: true
            label: Tr.tr("Default scale")
            subtext: Tr.tr("Logical UI scale for displays without an explicit override")
            menuItems: root.scaleItems
            onSelected: item => VeyraServices.setValue("display.default_scale", item.value)
        }

        Binding {
            target: scaleRow
            property: "active"
            value: root.findScaleItem(root.displayCfg.default_scale ?? 1.0)
        }

        SelectRow {
            id: prismRow

            last: true
            label: Tr.tr("Default Prism mode")
            subtext: Tr.tr("Per-output rendering strategy (auto, native, or supersample)")
            menuItems: root.prismItems
            onSelected: item => VeyraServices.setValue("display.default_prism_mode", item.value)
        }

        Binding {
            target: prismRow
            property: "active"
            value: root.findPrismItem(root.displayCfg.default_prism_mode ?? "auto")
        }
    }
}
