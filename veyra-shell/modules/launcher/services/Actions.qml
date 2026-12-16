// Modified for Veyra (2026-12-03): Route openSettings/openNexus to veyra-settings without caelestia CLI (ADR-014).
pragma Singleton

import QtQuick
import Quickshell
import Caelestia.Config
import Caelestia.I18n
import Caelestia.Services
import qs.services
import qs.utils
import qs.modules.launcher
import qs.modules.nexus

Searcher {
    id: root

    key: "commandSearchKey"
    keys: ["commandSearchKey"]

    function extractEnglishName(raw: var): string {
        const s = String(raw ?? "");
        if (!s.startsWith("\u0001"))
            return s;
        let body = s.slice(1);
        const lastArg = body.lastIndexOf("\u0002");
        if (lastArg !== -1)
            body = body.slice(lastArg + 1);
        const ctxIdx = body.indexOf("\u0004");
        if (ctxIdx !== -1)
            body = body.slice(ctxIdx + 1);
        const pluralIdx = body.indexOf("\u0003");
        if (pluralIdx !== -1)
            body = body.slice(0, pluralIdx);
        return body;
    }

    function transformSearch(search: string): string {
        return search.slice(GlobalConfig.launcher.actionPrefix.length);
    }

    list: variants.instances
    useFuzzy: GlobalConfig.launcher.useFuzzy.actions

    Variants {
        id: variants

        model: {
            const enableDangerous = GlobalConfig.launcher.enableDangerousActions;
            return GlobalConfig.launcher.actions.values.filter(a => {
                if (!a.enabled || (!enableDangerous && a.dangerous))
                    return false;
                const cmd = a.command ?? [];
                if (cmd[0] === "randomWallpaper")
                    return false;
                if (cmd[0] === "autocomplete" && cmd[1] === "wallpaper")
                    return false;
                return true;
            });
        }

        Action {}
    }

    component Action: QtObject {
        required property var modelData
        readonly property string englishName: root.extractEnglishName(modelData.name)
        readonly property string commandToken: (command.length > 1 && command[0] === "autocomplete") ? String(command[1]).toLowerCase() : englishName.toLowerCase()
        readonly property string commandSearchKey: commandToken === englishName.toLowerCase() ? englishName : `${commandToken} ${englishName}`
        readonly property string name: modelData.name ? Tr.trMarked(modelData.name) : Tr.trCtx("Unnamed", "launcher action with no name")
        readonly property string desc: modelData.description ? Tr.trMarked(modelData.description) : Tr.trCtx("No description", "launcher action with no description")
        readonly property string icon: modelData.icon ?? "help_outline"
        readonly property list<string> command: modelData.command ?? []
        readonly property bool enabled: modelData.enabled ?? true
        readonly property bool dangerous: modelData.dangerous ?? false

        function onClicked(list: AppList): void {
            if (command.length === 0)
                return;

            if (command[0] === "autocomplete" && command.length > 1) {
                list.search.text = `${GlobalConfig.launcher.actionPrefix}${command[1]} `;
            } else if (command[0] === "setMode" && command.length > 1) {
                list.screenState.launcher = false;
                Colours.setMode(command[1]);
            } else if (command[0] === "openSettings" || command[0] === "openNexus") {
                list.screenState.launcher = false;
                WindowFactory.create(null, {});
            } else if (command[0] === "lockSession" || (command[0] === "loginctl" && command[1] === "lock-session")) {
                list.screenState.launcher = false;
                Hypr.requestLock();
            } else {
                list.screenState.launcher = false;
                if (!SessionManager.exec(command))
                    Quickshell.execDetached(command);
            }
        }
    }
}
