// Modified for Veyra (2026-12-02): Replaced hyprctl/xmllint XKB polling with Veyra IPC v1 keyboard state.
pragma ComponentBehavior: Bound

import QtQuick
import Caelestia
import Caelestia.Config
import Caelestia.I18n
import qs.services

Item {
    id: model

    property alias visibleModel: visibleModel
    property string activeLabel: ""
    property int activeIndex: -1

    function start(): void {
        _syncFromHypr();
    }

    function refresh(): void {
        Hypr.sendIpc({ cmd: "get_state" });
        _syncFromHypr();
    }

    function switchTo(idx: int): void {
        Hypr.switchKbLayout(idx);
    }

    function _pretty(name: string): string {
        const s = String(name || "").trim();
        const paren = s.match(/^(.*)\(([^)]+)\)$/);
        if (paren) {
            const lang = paren[1].trim();
            const code = paren[2].trim().slice(0, 2).toUpperCase();
            return Tr.trCtx("%1 - %2", "keyboard layout code and name").arg(code).arg(lang || s);
        }
        const code = s.replace(/[^a-zA-Z]/g, "").slice(0, 2).toUpperCase() || "US";
        return Tr.trCtx("%1 - %2", "keyboard layout code and name").arg(code).arg(s);
    }

    function _syncFromHypr(): void {
        const layouts = Hypr.kbLayouts ?? [];
        const idx = Hypr.kbActiveLayoutIndex ?? -1;

        layoutsModel.clear();
        for (let i = 0; i < layouts.length; ++i) {
            const name = String(layouts[i] ?? "").trim();
            if (!name)
                continue;
            layoutsModel.append({
                layoutIndex: i,
                token: name,
                label: _pretty(name)
            });
        }

        model.activeIndex = (idx >= 0 && idx < layoutsModel.count) ? idx : (layoutsModel.count > 0 ? 0 : -1);
        model.activeLabel = (model.activeIndex >= 0 && model.activeIndex < layoutsModel.count)
            ? layoutsModel.get(model.activeIndex).label
            : "";

        _rebuildVisible();
    }

    function _rebuildVisible(): void {
        visibleModel.clear();

        let arr = [];
        for (let i = 0; i < layoutsModel.count; ++i)
            arr.push(layoutsModel.get(i));

        arr = arr.filter(i => i.layoutIndex !== activeIndex);
        arr.forEach(i => visibleModel.append(i));

        if (!GlobalConfig.utilities.toasts.kbLimit)
            return;

        if (layoutsModel.count > 4)
            Toaster.toast(Tr.tr("Keyboard layout limit"), Tr.tr("XKB supports only 4 layouts at a time"), "warning");
    }

    visible: false

    Component.onCompleted: _syncFromHypr()

    Connections {
        function onVeyraKeyboardChanged(): void {
            model._syncFromHypr();
        }

        target: Hypr
    }

    ListModel {
        id: visibleModel
    }

    ListModel {
        id: layoutsModel
    }
}
