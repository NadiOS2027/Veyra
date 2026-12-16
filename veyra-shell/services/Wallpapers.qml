// Modified for Veyra (2026-12-03): Persist wallpaper changes through org.veyra.Services1 without caelestia CLI (ADR-014).
pragma Singleton

import QtQuick
import Quickshell
import Quickshell.Io
import Caelestia.Config
import Caelestia.I18n
import Caelestia.Models
import Caelestia.Services
import qs.services
import qs.utils

Searcher {
    id: root

    readonly property string currentNamePath: `${Paths.state}/wallpaper/path.txt`
    readonly property string fallback: Quickshell.shellPath("assets/wallpaper.webp")

    property bool showPreview: false
    readonly property string current: showPreview ? previewPath : actualCurrent
    property string previewPath
    property string actualCurrent
    property string darkWallpaper: ""
    property string lightWallpaper: ""
    property bool _syncedFromService: false
    property bool previewColourLock
    property bool pendingPreviewClear
    property bool pairActionBusy: false
    property string pairActionError: ""

    signal userPairSaved(string name, string lightPath, string darkPath)
    signal userPairRemoved(string name)

    readonly property var builtInWallpapers: {
        const collectDir = (rawEntries) => {
            const grouped = {};
            for (const entry of rawEntries) {
                if (!entry || entry.isDir)
                    continue;
                const key = entry.baseName || entry.name;
                const ext = (entry.suffix || "").toLowerCase();
                const isRaster = ext === "png" || ext === "jpg" || ext === "jpeg" || ext === "webp";
                if (!(key in grouped) || isRaster)
                    grouped[key] = entry;
            }
            return grouped;
        };

        const nadiRaw = nixNadiWalls.entries.length > 0 ? nixNadiWalls.entries : usrNadiWalls.entries;
        const veyraRaw = nixSystemWalls.entries.length > 0 ? nixSystemWalls.entries : usrSystemWalls.entries;
        const sources = [collectDir(nadiRaw), collectDir(veyraRaw)];

        const metaMap = {
            "nadi-os-wallpaper-light-8k": { name: Tr.tr("Nadi (Light)"), modeHint: "light", pairId: "nadi", pairName: Tr.tr("Nadi"), order: 1 },
            "nadi-os-wallpaper-dark-8k": { name: Tr.tr("Nadi (Dark)"), modeHint: "dark", pairId: "nadi", pairName: Tr.tr("Nadi"), order: 2 },
            "nadi-os-wallpaper-landscape-light-8k": { name: Tr.tr("Nadi Landscape (Light)"), modeHint: "light", pairId: "nadi-landscape", pairName: Tr.tr("Nadi Landscape"), order: 3 },
            "nadi-os-wallpaper-landscape-dark-8k": { name: Tr.tr("Nadi Landscape (Dark)"), modeHint: "dark", pairId: "nadi-landscape", pairName: Tr.tr("Nadi Landscape"), order: 4 },
            "veyra-prism-light": { name: Tr.tr("Veyra Prism (Light)"), modeHint: "light", pairId: "veyra-prism", pairName: Tr.tr("Veyra Prism"), order: 5 },
            "veyra-prism-dark": { name: Tr.tr("Veyra Prism (Dark)"), modeHint: "dark", pairId: "veyra-prism", pairName: Tr.tr("Veyra Prism"), order: 6 }
        };

        const out = [];
        const seenPaths = {};
        for (const grouped of sources) {
            const keys = Object.keys(grouped).sort((a, b) => {
                const oa = (a in metaMap) ? metaMap[a].order : 999;
                const ob = (b in metaMap) ? metaMap[b].order : 999;
                return (oa - ob) || a.localeCompare(b);
            });
            for (const key of keys) {
                const entry = grouped[key];
                if (!entry || !entry.path || seenPaths[entry.path])
                    continue;
                seenPaths[entry.path] = true;
                const meta = metaMap[key];
                out.push({
                    path: entry.path,
                    name: meta ? meta.name : key,
                    modeHint: meta ? meta.modeHint : "any",
                    pairId: meta ? meta.pairId : "",
                    pairName: meta ? meta.pairName : ""
                });
            }
        }

        if (!seenPaths[root.fallback]) {
            out.push({
                path: root.fallback,
                name: Tr.tr("Featured wallpaper"),
                modeHint: "any",
                pairId: "",
                pairName: ""
            });
        }
        return out;
    }

    readonly property var builtInPairs: {
        const byPair = {};
        const order = [];
        for (const item of builtInWallpapers) {
            if (!item.pairId)
                continue;
            if (!(item.pairId in byPair)) {
                byPair[item.pairId] = {
                    id: item.pairId,
                    name: item.pairName,
                    lightPath: "",
                    darkPath: "",
                    isBuiltIn: true,
                    isSubfolderPair: false,
                    setDir: ""
                };
                order.push(item.pairId);
            }
            if (item.modeHint === "light" && !byPair[item.pairId].lightPath)
                byPair[item.pairId].lightPath = item.path;
            else if (item.modeHint === "dark" && !byPair[item.pairId].darkPath)
                byPair[item.pairId].darkPath = item.path;
        }
        const pairs = [];
        for (const id of order) {
            const pair = byPair[id];
            if (pair.lightPath && pair.darkPath)
                pairs.push(pair);
        }
        return pairs;
    }

    readonly property var userPairs: {
        const cleanBaseDir = String(Paths.wallsdir || "").replace(/\/+$/, "");
        if (!cleanBaseDir)
            return [];
        const basePrefix = `${cleanBaseDir}/`;
        const byPair = {};
        const order = [];

        const isRaster = ext => ext === "png" || ext === "jpg" || ext === "jpeg" || ext === "webp";
        const ensurePair = (key, name, isSubfolder, setDir) => {
            if (!(key in byPair)) {
                byPair[key] = {
                    id: `user:${key}`,
                    name: name,
                    lightPath: "",
                    darkPath: "",
                    lightIsRaster: false,
                    darkIsRaster: false,
                    isBuiltIn: false,
                    isSubfolderPair: isSubfolder,
                    setDir: setDir
                };
                order.push(key);
            }
            return byPair[key];
        };

        for (const entry of wallpapers.entries) {
            if (!entry || entry.isDir || !entry.path || !entry.isImage)
                continue;
            const parentDir = String(entry.parentDir || "").replace(/\/+$/, "");
            const relDir = parentDir === cleanBaseDir
                ? ""
                : (parentDir.startsWith(basePrefix) ? parentDir.slice(basePrefix.length) : "");
            const base = String(entry.baseName || entry.name || "");
            const baseLower = base.toLowerCase();
            const extLower = String(entry.suffix || "").toLowerCase();
            const raster = isRaster(extLower);

            let key = "";
            let displayName = "";
            let role = "";
            let isSubfolder = false;
            let setDir = "";

            if (relDir !== "" && (baseLower === "light" || baseLower === "day" || baseLower === "dark" || baseLower === "night")) {
                role = (baseLower === "light" || baseLower === "day") ? "light" : "dark";
                key = `dir:${relDir.toLowerCase()}`;
                const slashIdx = relDir.lastIndexOf("/");
                displayName = slashIdx >= 0 ? relDir.slice(slashIdx + 1) : relDir;
                isSubfolder = true;
                setDir = parentDir;
            } else {
                const match = base.match(/^(.+?)[_-](light|dark|day|night)$/i);
                if (!match)
                    continue;
                const stem = match[1].trim();
                if (!stem)
                    continue;
                const token = match[2].toLowerCase();
                role = (token === "light" || token === "day") ? "light" : "dark";
                key = `suffix:${relDir.toLowerCase()}/${stem.toLowerCase()}`;
                displayName = relDir !== "" ? `${stem} (${relDir})` : stem;
                isSubfolder = false;
                setDir = "";
            }

            const pair = ensurePair(key, displayName, isSubfolder, setDir);
            if (role === "light") {
                if (!pair.lightPath || (raster && !pair.lightIsRaster)) {
                    pair.lightPath = entry.path;
                    pair.lightIsRaster = raster;
                }
            } else {
                if (!pair.darkPath || (raster && !pair.darkIsRaster)) {
                    pair.darkPath = entry.path;
                    pair.darkIsRaster = raster;
                }
            }
        }

        const pairs = [];
        for (const key of order) {
            const pair = byPair[key];
            if (pair.lightPath && pair.darkPath) {
                pairs.push({
                    id: pair.id,
                    name: pair.name,
                    lightPath: pair.lightPath,
                    darkPath: pair.darkPath,
                    isBuiltIn: false,
                    isSubfolderPair: pair.isSubfolderPair,
                    setDir: pair.setDir
                });
            }
        }
        pairs.sort((a, b) => a.name.localeCompare(b.name));
        return pairs;
    }

    readonly property var wallpaperPairs: [...root.builtInPairs, ...root.userPairs]

    readonly property string defaultDarkWallpaper: {
        const found = builtInWallpapers.find(w => w.modeHint === "dark");
        return found ? found.path : root.fallback;
    }

    readonly property string defaultLightWallpaper: {
        const found = builtInWallpapers.find(w => w.modeHint === "light");
        return found ? found.path : root.fallback;
    }

    readonly property string effectiveDarkWallpaper: darkWallpaper || defaultDarkWallpaper
    readonly property string effectiveLightWallpaper: lightWallpaper || defaultLightWallpaper

    function effectiveWallpaperForMode(mode: string): string {
        return mode === "light" ? effectiveLightWallpaper : effectiveDarkWallpaper;
    }

    function getCategoryFor(w: FileSystemEntry): string {
        let category = w.parentDir.slice(Paths.wallsdir.length + 1);
        if (category.includes("/"))
            category = category.slice(0, category.indexOf("/"));
        return category;
    }

    function setRandomForMode(mode: string): void {
        const poolSet = {};
        for (const w of root.builtInWallpapers) {
            if (w && w.path)
                poolSet[w.path] = true;
        }
        for (const w of root.list) {
            if (w && w.path)
                poolSet[w.path] = true;
        }
        const items = Object.keys(poolSet);
        if (items.length === 0) {
            setWallpaperForMode(mode, root.fallback);
            return;
        }
        const normalizedMode = (!mode || mode === "current") ? (Colours.light ? "light" : "dark") : mode;
        const currentForMode = normalizedMode === "both" ? root.actualCurrent : root.effectiveWallpaperForMode(normalizedMode);
        const candidates = items.length > 1 ? items.filter(p => p !== currentForMode) : items;
        const pool = candidates.length > 0 ? candidates : items;
        const idx = Math.floor(Math.random() * pool.length);
        setWallpaperForMode(normalizedMode, pool[idx]);
    }

    function setRandom(): void {
        setRandomForMode("current");
    }

    function syncFromService(path: string, darkPath = "", lightPath = "", schemeMode = ""): void {
        root._syncedFromService = true;
        root.darkWallpaper = String(darkPath || "");
        root.lightWallpaper = String(lightPath || "");

        const activeMode = schemeMode ? String(schemeMode) : (Colours.light ? "light" : "dark");
        const resolved = path || root.effectiveWallpaperForMode(activeMode);
        if (!resolved || actualCurrent === resolved)
            return;
        actualCurrent = resolved;
        previewColourLock = false;
        currentWallFile.setText(resolved);
    }

    function syncForMode(isLight: bool): void {
        const target = isLight ? root.effectiveLightWallpaper : root.effectiveDarkWallpaper;
        if (!target || actualCurrent === target)
            return;
        actualCurrent = target;
        previewColourLock = false;
        currentWallFile.setText(target);
    }

    function setWallpaperForMode(mode: string, path: string): void {
        if (!path)
            return;
        const normalizedMode = (!mode || mode === "current") ? (Colours.light ? "light" : "dark") : mode;
        if (normalizedMode === "both") {
            root.darkWallpaper = path;
            root.lightWallpaper = path;
            actualCurrent = path;
            previewColourLock = false;
            currentWallFile.setText(path);
            if (VeyraServices.available) {
                VeyraServices.patchConfig({
                    "shell": {
                        "wallpaper_path": path,
                        "wallpaper_dark_path": path,
                        "wallpaper_light_path": path
                    }
                });
            }
            return;
        }

        if (normalizedMode === "light") {
            root.lightWallpaper = path;
            if (Colours.light) {
                actualCurrent = path;
                previewColourLock = false;
                currentWallFile.setText(path);
            }
            if (VeyraServices.available)
                VeyraServices.setValue("shell.wallpaper_light_path", path);
        } else {
            root.darkWallpaper = path;
            if (!Colours.light) {
                actualCurrent = path;
                previewColourLock = false;
                currentWallFile.setText(path);
            }
            if (VeyraServices.available)
                VeyraServices.setValue("shell.wallpaper_dark_path", path);
        }
    }

    function setWallpaper(path: string): void {
        setWallpaperForMode(Colours.light ? "light" : "dark", path);
    }

    function setWallpaperPair(lightPath: string, darkPath: string): void {
        if (!lightPath || !darkPath)
            return;
        root.lightWallpaper = lightPath;
        root.darkWallpaper = darkPath;
        const activePath = Colours.light ? lightPath : darkPath;
        actualCurrent = activePath;
        previewColourLock = false;
        currentWallFile.setText(activePath);
        if (VeyraServices.available) {
            VeyraServices.patchConfig({
                "shell": {
                    "wallpaper_path": activePath,
                    "wallpaper_light_path": lightPath,
                    "wallpaper_dark_path": darkPath
                }
            });
        }
    }

    function reloadUserWallpapers(): void {
        wallpapers.path = "";
        Qt.callLater(() => {
            wallpapers.path = Paths.wallsdir;
        });
    }

    function _sanitizePairFolderName(rawName: string): string {
        return String(rawName || "")
            .trim()
            .replace(/[\/\\\x00-\x1f]+/g, "-")
            .replace(/^\.+/, "")
            .trim();
    }

    function _imageExtension(filePath: string): string {
        const clean = String(filePath || "").trim();
        const slash = clean.lastIndexOf("/");
        const fileName = slash >= 0 ? clean.slice(slash + 1) : clean;
        const dot = fileName.lastIndexOf(".");
        if (dot <= 0 || dot === fileName.length - 1)
            return "png";
        const ext = fileName.slice(dot + 1).toLowerCase().replace(/[^a-z0-9]/g, "");
        return ext.length > 0 && ext.length <= 8 ? ext : "png";
    }

    function saveUserWallpaperPair(rawName: string, lightSource: string, darkSource: string): void {
        root.pairActionError = "";
        if (root.pairActionBusy)
            return;

        const safeName = _sanitizePairFolderName(rawName);
        if (!safeName || safeName === "." || safeName === "..") {
            root.pairActionError = Tr.tr("Set name is required");
            return;
        }
        const lightSrc = String(lightSource || "").trim();
        if (!lightSrc) {
            root.pairActionError = Tr.tr("Light image is required");
            return;
        }
        const darkSrc = String(darkSource || "").trim();
        if (!darkSrc) {
            root.pairActionError = Tr.tr("Dark image is required");
            return;
        }

        const baseDir = String(Paths.wallsdir || "").replace(/\/+$/, "");
        if (!baseDir) {
            root.pairActionError = Tr.tr("Wallpapers directory is unavailable");
            return;
        }

        const destDir = `${baseDir}/${safeName}`;
        const lightDst = `${destDir}/light.${_imageExtension(lightSrc)}`;
        const darkDst = `${destDir}/dark.${_imageExtension(darkSrc)}`;

        root.pairActionBusy = true;
        savePairProc.pairName = safeName;
        savePairProc.lightDst = lightDst;
        savePairProc.darkDst = darkDst;
        savePairProc.command = [
            "sh",
            "-c",
            "set -eu; dest_dir=\"$1\"; light_src=\"$2\"; light_dst=\"$3\"; dark_src=\"$4\"; dark_dst=\"$5\"; mkdir -p -- \"$dest_dir\"; cp -f -- \"$light_src\" \"$dest_dir/.tmp-light.$$\"; cp -f -- \"$dark_src\" \"$dest_dir/.tmp-dark.$$\"; rm -f -- \"$dest_dir\"/light.* \"$dest_dir\"/day.* \"$dest_dir\"/dark.* \"$dest_dir\"/night.*; mv -f -- \"$dest_dir/.tmp-light.$$\" \"$light_dst\"; mv -f -- \"$dest_dir/.tmp-dark.$$\" \"$dark_dst\"",
            "--",
            destDir,
            lightSrc,
            lightDst,
            darkSrc,
            darkDst
        ];
        savePairProc.running = true;
    }

    function removeUserWallpaperPair(pair: var): void {
        root.pairActionError = "";
        if (root.pairActionBusy || !pair || pair.isBuiltIn)
            return;

        const baseDir = String(Paths.wallsdir || "").replace(/\/+$/, "");
        const wallsPrefix = baseDir ? `${baseDir}/` : "";
        const lightPath = String(pair.lightPath || "");
        const darkPath = String(pair.darkPath || "");
        if (!wallsPrefix || !lightPath.startsWith(wallsPrefix) || !darkPath.startsWith(wallsPrefix)) {
            root.pairActionError = Tr.tr("Refusing to remove files outside %1").arg(Paths.wallsdir);
            return;
        }

        const setDir = (pair.isSubfolderPair && pair.setDir && String(pair.setDir).startsWith(wallsPrefix))
            ? String(pair.setDir)
            : "";

        root.pairActionBusy = true;
        removePairProc.pairName = String(pair.name || "");
        removePairProc.removedLightPath = lightPath;
        removePairProc.removedDarkPath = darkPath;
        removePairProc.command = [
            "sh",
            "-c",
            "set -eu; light_path=\"$1\"; dark_path=\"$2\"; set_dir=\"$3\"; rm -f -- \"$light_path\" \"$dark_path\"; if [ -n \"$set_dir\" ] && [ -d \"$set_dir\" ]; then rmdir -- \"$set_dir\" 2>/dev/null || true; fi",
            "--",
            lightPath,
            darkPath,
            setDir
        ];
        removePairProc.running = true;
    }

    function preview(path: string): void {
        previewPath = path;
        showPreview = true;
    }

    function stopPreview(): void {
        showPreview = false;
        if (previewColourLock)
            pendingPreviewClear = true;
        else
            Colours.showPreview = false;
    }

    onPreviewColourLockChanged: {
        if (!previewColourLock && pendingPreviewClear)
            Colours.showPreview = false;
    }

    list: wallpapers.entries
    key: "relativePath"
    useFuzzy: GlobalConfig.launcher.useFuzzy.wallpapers
    extraOpts: useFuzzy ? ({}) : ({
            forward: false
        })

    IpcHandler {
        function get(): string {
            return root.actualCurrent;
        }

        function set(path: string): void {
            root.setWallpaper(path);
        }

        function setDark(path: string): void {
            root.setWallpaperForMode("dark", path);
        }

        function setLight(path: string): void {
            root.setWallpaperForMode("light", path);
        }

        function list(): string {
            return root.list.map(w => w.path).join("\n");
        }

        target: "wallpaper"
    }

    FileView {
        id: currentWallFile

        path: root.currentNamePath
        watchChanges: true
        printErrors: false
        onFileChanged: reload()
        onLoaded: {
            if (root._syncedFromService)
                return;
            let wall = text().trim();
            if (!wall) {
                wall = root.fallback;
                Qt.callLater(() => currentWallFile.setText(root.fallback));
            }
            root.actualCurrent = wall;
            root.previewColourLock = false;
        }
        onLoadFailed: {
            if (root._syncedFromService)
                return;
            root.actualCurrent = root.fallback;
            root.previewColourLock = false;
            Qt.callLater(() => currentWallFile.setText(root.fallback));
        }
    }

    FileSystemModel {
        id: nixNadiWalls

        recursive: false
        path: "/run/current-system/sw/share/backgrounds/nadi"
        filter: FileSystemModel.Images
    }

    FileSystemModel {
        id: usrNadiWalls

        recursive: false
        path: "/usr/share/backgrounds/nadi"
        filter: FileSystemModel.Images
    }

    FileSystemModel {
        id: nixSystemWalls

        recursive: false
        path: "/run/current-system/sw/share/backgrounds/veyra"
        filter: FileSystemModel.Images
    }

    FileSystemModel {
        id: usrSystemWalls

        recursive: false
        path: "/usr/share/backgrounds/veyra"
        filter: FileSystemModel.Images
    }

    Process {
        id: savePairProc

        property string pairName: ""
        property string lightDst: ""
        property string darkDst: ""
        property string errText: ""

        running: false
        stderr: StdioCollector {
            onStreamFinished: savePairProc.errText = text.trim()
        }
        onStarted: errText = ""
        onExited: (exitCode, exitStatus) => {
            root.pairActionBusy = false;
            if (exitCode === 0) {
                root.setWallpaperPair(savePairProc.lightDst, savePairProc.darkDst);
                root.reloadUserWallpapers();
                root.userPairSaved(savePairProc.pairName, savePairProc.lightDst, savePairProc.darkDst);
            } else {
                root.pairActionError = Tr.tr("Failed to save wallpaper set: %1").arg(savePairProc.errText || String(exitCode));
            }
        }
    }

    Process {
        id: removePairProc

        property string pairName: ""
        property string removedLightPath: ""
        property string removedDarkPath: ""
        property string errText: ""

        running: false
        stderr: StdioCollector {
            onStreamFinished: removePairProc.errText = text.trim()
        }
        onStarted: errText = ""
        onExited: (exitCode, exitStatus) => {
            root.pairActionBusy = false;
            if (exitCode === 0) {
                const resetLight = root.lightWallpaper === removePairProc.removedLightPath;
                const resetDark = root.darkWallpaper === removePairProc.removedDarkPath;
                if (resetLight && resetDark)
                    root.setWallpaperPair(root.defaultLightWallpaper, root.defaultDarkWallpaper);
                else if (resetLight)
                    root.setWallpaperForMode("light", root.defaultLightWallpaper);
                else if (resetDark)
                    root.setWallpaperForMode("dark", root.defaultDarkWallpaper);
                root.reloadUserWallpapers();
                root.userPairRemoved(removePairProc.pairName);
            } else {
                root.pairActionError = Tr.tr("Failed to remove wallpaper set: %1").arg(removePairProc.errText || String(exitCode));
            }
        }
    }

    FileSystemModel {
        id: wallpapers

        recursive: true
        path: Paths.wallsdir
        filter: FileSystemModel.Images | FileSystemModel.Videos
    }
}
