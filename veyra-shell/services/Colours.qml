// Modified for Veyra (2026-12-03): Sync color scheme/variant bidirectionally with org.veyra.Services1 and yield blur control when veyra-services is active (ADR-014).
pragma Singleton
pragma ComponentBehavior: Bound

import QtQuick
import Quickshell
import Quickshell.Io
import Caelestia.Config
import Caelestia.Images
import Caelestia.Services
import qs.services
import qs.utils
import "BuiltInSchemes.js" as BuiltInSchemes

Singleton {
    id: root

    property bool showPreview
    property string scheme: "veyra"
    property string flavour: "default"
    property string variant: "tonalspot"
    property bool dynamicWallpaperColors: false
    property var rawColours: ({})
    readonly property bool light: showPreview ? previewLight : currentLight
    property bool currentLight
    property bool previewLight
    readonly property M3Palette palette: showPreview ? preview : current
    readonly property M3TPalette tPalette: M3TPalette {}
    readonly property M3Palette current: M3Palette {}
    readonly property M3Palette preview: M3Palette {}
    readonly property Transparency transparency: Transparency {}
    readonly property alias wallLuminance: analyser.luminance
    readonly property alias wallpaperSeedColour: analyser.dominantColour

    property bool cooldownPending
    property real lastBaseTransparency

    function getLuminance(c: color): real {
        if (c.r == 0 && c.g == 0 && c.b == 0)
            return 0;
        return Math.sqrt(0.299 * (c.r ** 2) + 0.587 * (c.g ** 2) + 0.114 * (c.b ** 2));
    }

    function alterColour(c: color, a: real, layer: int): color {
        const luminance = getLuminance(c);

        const offset = (!light || layer == 1 ? 1 : -layer / 2) * (light ? 0.2 : 0.3) * (1 - transparency.base) * (1 + wallLuminance * (light ? (layer == 1 ? 3 : 1) : 2.5));
        const scale = (luminance + offset) / luminance;
        const r = Math.max(0, Math.min(1, c.r * scale));
        const g = Math.max(0, Math.min(1, c.g * scale));
        const b = Math.max(0, Math.min(1, c.b * scale));

        return Qt.rgba(r, g, b, a);
    }

    function layer(c: color, layer: var): color {
        if (!transparency.enabled)
            return c;

        return layer === 0 ? Qt.alpha(c, transparency.base) : alterColour(c, transparency.layers, layer ?? 1);
    }

    function on(c: color): color {
        if (c.hslLightness < 0.5)
            return Qt.hsla(c.hslHue, c.hslSaturation, 0.9, 1);
        return Qt.hsla(c.hslHue, c.hslSaturation, 0.1, 1);
    }

    function normalizeHex(val: var, fallback: string): string {
        const cleaned = String(val ?? "").replace(/^#/, "").replace(/[^0-9a-fA-F]/g, "").toLowerCase();
        if (cleaned.length >= 6)
            return cleaned.slice(0, 6);
        return fallback;
    }

    function syncTerminalTheme(mode: string, paletteMap: var): void {
        const m = mode === "light" ? "light" : "dark";
        const p = paletteMap ?? ({});
        const bg = normalizeHex(p.background, m === "light" ? "fff8f8" : "191114");
        const fg = normalizeHex(p.onBackground, m === "light" ? "22191c" : "efdfe2");
        const pri = normalizeHex(p.primary, m === "light" ? "8b4a62" : "ffb0ca");
        const onPri = normalizeHex(p.onPrimary, m === "light" ? "ffffff" : "541d34");
        const defs = m === "light"
            ? ["9a9b9b", "c93b6b", "52774c", "8a6922", "4d5c94", "8b4a62", "44726c", "514347",
               "736468", "a82f57", "42623d", "705419", "3e4b7a", "70384e", "355b56", "22191c"]
            : ["353434", "ff4c8a", "ffbbb7", "ffdedf", "b3a2d5", "e98fb0", "ffba93", "eed1d2",
               "b39e9e", "ff80a3", "ffd3d0", "fff1f0", "dcbc93", "f9a8c2", "ffd1c0", "ffffff"];

        const term = [];
        for (let i = 0; i < 16; ++i)
            term.push(normalizeHex(p[`term${i}`], defs[i]));

        const footLines = [
            "[main]",
            `initial-color-theme=${m}`,
            "",
            `[colors-${m}]`,
            "alpha=0.95",
            `background=${bg}`,
            `foreground=${fg}`,
            `selection-foreground=${onPri}`,
            `selection-background=${pri}`
        ];
        for (let i = 0; i < 8; ++i)
            footLines.push(`regular${i}=${term[i]}`);
        for (let i = 0; i < 8; ++i)
            footLines.push(`bright${i}=${term[8 + i]}`);
        footLines.push("");

        const seqParts = [
            `\\033]10;#${fg}\\007`,
            `\\033]11;#${bg}\\007`,
            `\\033]12;#${pri}\\007`
        ];
        for (let i = 0; i < 16; ++i)
            seqParts.push(`\\033]4;${i};#${term[i]}\\007`);

        root._pendingFootTheme = footLines.join("\n");
        root._pendingTermSeq = seqParts.join("");
        termSyncTimer.restart();
    }

    property string _pendingFootTheme: ""
    property string _pendingTermSeq: ""

    function syncCompositorBorder(paletteMap: var): void {
        const p = paletteMap ?? ({});
        const focused = `#${normalizeHex(p.primary, "ffb0ca")}`;
        const unfocused = `#${normalizeHex(p.outlineVariant ?? p.outline, "524347")}`;
        Hypr.setBorderColor(focused, unfocused);
    }

    property string _pendingFcitx5Mode: "dark"
    property var _pendingFcitx5Colours: ({})

    function syncFcitx5Theme(mode: string, paletteMap: var): void {
        root._pendingFcitx5Mode = mode === "light" ? "light" : "dark";
        root._pendingFcitx5Colours = paletteMap ?? ({});
        fcitx5SyncTimer.restart();
    }

    function load(data: string, isPreview: bool): void {
        let parsed;
        try {
            parsed = JSON.parse(data);
        } catch (err) {
            return;
        }
        if (!parsed || !parsed.colours)
            return;

        const colours = isPreview ? preview : current;

        if (!isPreview) {
            root.scheme = parsed.name || root.scheme || "veyra";
            root.flavour = parsed.flavour || root.flavour || "default";
            root.variant = parsed.variant || root.variant || "tonalspot";
            if (typeof parsed.dynamic === "boolean")
                root.dynamicWallpaperColors = parsed.dynamic;
            root.rawColours = parsed.colours;
            currentLight = parsed.mode === "light";
        } else {
            previewLight = parsed.mode === "light";
        }

        for (const [name, colour] of Object.entries(parsed.colours)) {
            const propName = name.startsWith("term") ? name : `m3${name}`;
            if (colours.hasOwnProperty(propName))
                colours[propName] = `#${colour}`;
        }

        if (!isPreview) {
            const modeStr = parsed.mode === "light" ? "light" : "dark";
            syncTerminalTheme(modeStr, parsed.colours);
            syncCompositorBorder(parsed.colours);
            syncFcitx5Theme(modeStr, parsed.colours);
        }
    }

    function applyScheme(name: string, flavour: string, mode: string, variant: string, colours: var, fromService = false): void {
        const normalizedMode = mode === "light" ? "light" : "dark";
        const payload = JSON.stringify({
            name: name || "veyra",
            flavour: flavour || "default",
            mode: normalizedMode,
            variant: variant || root.variant || "tonalspot",
            dynamic: root.dynamicWallpaperColors,
            colours: colours
        });
        root.load(payload, false);
        schemeFile.setText(payload);

        if (VeyraServices.available) {
            const nextAccent = `#${normalizeHex(colours?.primary, "f38ba8")}`;
            if (!fromService) {
                VeyraServices.patchConfig({
                    "appearance": {
                        "color_scheme": normalizedMode,
                        "m3_variant": variant || root.variant || "tonalspot",
                        "dynamic_wallpaper_colors": root.dynamicWallpaperColors,
                        "accent_color": nextAccent
                    }
                });
            } else {
                const curAccent = String(VeyraServices.valueAt("appearance.accent_color", "")).toLowerCase();
                if (curAccent !== nextAccent)
                    VeyraServices.setValue("appearance.accent_color", nextAccent);
            }
        }
    }

    function applyMonetFromWallpaper(fromService = false): void {
        const mode = currentLight ? "light" : "dark";
        const seed = analyser.dominantColour.toString();
        const generated = BuiltInSchemes.generateMonetScheme(seed, mode, root.variant);
        applyScheme(generated.name, generated.flavour, generated.mode, root.variant, generated.colours, fromService);
    }

    function setDynamicWallpaperColors(enabled: bool): void {
        const next = Boolean(enabled);
        root.dynamicWallpaperColors = next;
        const mode = currentLight ? "light" : "dark";
        if (next) {
            applyMonetFromWallpaper(false);
        } else {
            const targetScheme = root.scheme === "dynamic" ? "veyra" : root.scheme;
            const targetFlavour = root.scheme === "dynamic" ? "default" : root.flavour;
            const chosen = BuiltInSchemes.findScheme(targetScheme, targetFlavour, mode);
            applyScheme(chosen.name, chosen.flavour, chosen.mode, root.variant, chosen.colours, false);
        }
    }

    function syncFromService(mode: string, v: string, dynamicWall: var): void {
        const targetMode = mode === "light" ? "light" : "dark";
        const targetVariant = v || root.variant || "tonalspot";
        const hasDyn = typeof dynamicWall === "boolean";
        const targetDyn = hasDyn ? dynamicWall : root.dynamicWallpaperColors;
        const currentMode = root.currentLight ? "light" : "dark";
        if (currentMode === targetMode && root.variant === targetVariant && root.dynamicWallpaperColors === targetDyn)
            return;

        root.variant = targetVariant;
        root.dynamicWallpaperColors = targetDyn;
        if (targetDyn) {
            const generated = BuiltInSchemes.generateMonetScheme(analyser.dominantColour.toString(), targetMode, targetVariant);
            applyScheme(generated.name, generated.flavour, generated.mode, targetVariant, generated.colours, true);
        } else {
            const targetScheme = root.scheme === "dynamic" ? "veyra" : root.scheme;
            const targetFlavour = root.scheme === "dynamic" ? "default" : root.flavour;
            const chosen = BuiltInSchemes.findScheme(targetScheme, targetFlavour, targetMode);
            applyScheme(chosen.name, chosen.flavour, chosen.mode, targetVariant, chosen.colours, true);
        }
    }

    function setMode(mode: string): void {
        const targetMode = mode === "light" ? "light" : "dark";
        Wallpapers.syncForMode(targetMode === "light");
        if (root.dynamicWallpaperColors) {
            const generated = BuiltInSchemes.generateMonetScheme(analyser.dominantColour.toString(), targetMode, root.variant);
            applyScheme(generated.name, generated.flavour, generated.mode, root.variant, generated.colours, false);
        } else {
            const chosen = BuiltInSchemes.findScheme(root.scheme, root.flavour, targetMode);
            applyScheme(chosen.name, chosen.flavour, chosen.mode, root.variant, chosen.colours, false);
        }
    }

    function setVariant(v: string): void {
        if (!v)
            return;
        root.variant = v;
        const mode = currentLight ? "light" : "dark";
        if (root.dynamicWallpaperColors) {
            const generated = BuiltInSchemes.generateMonetScheme(analyser.dominantColour.toString(), mode, v);
            applyScheme(generated.name, generated.flavour, generated.mode, v, generated.colours, false);
        } else {
            const colours = (root.rawColours && Object.keys(root.rawColours).length > 0)
                ? root.rawColours
                : BuiltInSchemes.findScheme(root.scheme, root.flavour, mode).colours;
            applyScheme(root.scheme, root.flavour, mode, v, colours, false);
        }
    }

    function listBuiltInSchemes(mode: string): var {
        return BuiltInSchemes.listSchemes(mode);
    }

    function reloadHyprRules(): void {
        // When veyra-services is connected it owns compositor blur synchronization via config.toml;
        // fallback directly only when running standalone without veyra-services.
        if (!VeyraServices.available)
            Hypr.setBlur(true, Math.max(0.15, Math.min(0.55, transparency.base - 0.10)));
    }

    function requestReloadHyprRules(): void {
        if (cooldownTimer.running) {
            root.cooldownPending = true;
        } else {
            root.reloadHyprRules();
            cooldownTimer.restart();
        }
    }

    Component.onCompleted: root.requestReloadHyprRules()

    Connections {
        function onConfigReloaded(): void {
            root.reloadHyprRules();
        }

        function onIpcConnectedChanged(): void {
            if (Hypr.ipcConnected && root.rawColours && Object.keys(root.rawColours).length > 0)
                root.syncCompositorBorder(root.rawColours);
        }

        target: Hypr
    }

    FileView {
        id: schemeFile

        path: `${Paths.state}/scheme.json`
        watchChanges: true
        printErrors: false
        onFileChanged: reload()
        onLoaded: root.load(text(), false)
        onLoadFailed: {
            const fallback = BuiltInSchemes.findScheme("veyra", "default", "dark");
            const payload = JSON.stringify({
                name: fallback.name,
                flavour: fallback.flavour,
                mode: fallback.mode,
                variant: root.variant,
                colours: fallback.colours
            });
            root.load(payload, false);
            Qt.callLater(() => schemeFile.setText(payload));
        }
    }

    ImageAnalyser {
        id: analyser

        source: Wallpapers.current
        onDominantColourChanged: {
            if (root.dynamicWallpaperColors)
                root.applyMonetFromWallpaper(true);
        }
    }

    Timer {
        id: cooldownTimer

        interval: 30
        onTriggered: {
            if (root.cooldownPending) {
                root.cooldownPending = false;
                root.reloadHyprRules();
                restart();
            }
        }
    }

    Timer {
        id: cAnimCompleteTimer

        interval: Tokens.anim.durations.expressiveSlowEffects
        onTriggered: root.requestReloadHyprRules()
    }

    Timer {
        id: termSyncTimer

        interval: 40
        onTriggered: {
            if (!root._pendingFootTheme)
                return;
            termSyncProc.exec([
                "sh", "-c",
                'dir="$1"; theme="$2"; seq="$3"; ' +
                'mkdir -p "$dir" || exit 1; ' +
                't_tmp="$dir/foot-theme.ini.tmp.$$"; ' +
                's_tmp="$dir/sequences.txt.tmp.$$"; ' +
                'printf "%s" "$theme" > "$t_tmp" && mv -f "$t_tmp" "$dir/foot-theme.ini"; ' +
                'printf "%b" "$seq" > "$s_tmp" && mv -f "$s_tmp" "$dir/sequences.txt"; ' +
                'uid="$(id -u)"; ' +
                'for pid in $(pgrep -u "$uid" -x foot 2>/dev/null || true); do ' +
                '  for child in $(pgrep -u "$uid" -P "$pid" 2>/dev/null || true); do ' +
                '    tty_path="$(readlink -f "/proc/$child/fd/0" 2>/dev/null || true)"; ' +
                '    case "$tty_path" in ' +
                '      /dev/pts/*) [ -w "$tty_path" ] && cat "$dir/sequences.txt" > "$tty_path" 2>/dev/null || true ;; ' +
                '    esac; ' +
                '  done; ' +
                'done',
                "_",
                Paths.state,
                root._pendingFootTheme,
                root._pendingTermSeq
            ]);
        }
    }

    Timer {
        id: fcitx5SyncTimer

        interval: 50
        repeat: false
        onTriggered: VeyraServices.syncFcitx5Theme(root._pendingFcitx5Mode, root._pendingFcitx5Colours)
    }

    Process {
        id: termSyncProc
    }

    component Transparency: QtObject {
        readonly property bool enabled: Tokens.transparency.enabled
        readonly property real base: Math.max(0, Math.min(1, Tokens.transparency.base - (root.light ? 0.1 : 0)))
        readonly property real layers: Math.max(0, Math.min(1, Tokens.transparency.layers))

        onEnabledChanged: {
            if (enabled)
                root.requestReloadHyprRules();
            else
                cAnimCompleteTimer.start();
        }
        onBaseChanged: {
            if (root.lastBaseTransparency > base)
                root.requestReloadHyprRules();
            else
                cAnimCompleteTimer.start();
            root.lastBaseTransparency = base;
        }
    }

    component M3TPalette: QtObject {
        readonly property color m3primary_paletteKeyColor: root.layer(root.palette.m3primary_paletteKeyColor)
        readonly property color m3secondary_paletteKeyColor: root.layer(root.palette.m3secondary_paletteKeyColor)
        readonly property color m3tertiary_paletteKeyColor: root.layer(root.palette.m3tertiary_paletteKeyColor)
        readonly property color m3neutral_paletteKeyColor: root.layer(root.palette.m3neutral_paletteKeyColor)
        readonly property color m3neutral_variant_paletteKeyColor: root.layer(root.palette.m3neutral_variant_paletteKeyColor)
        readonly property color m3background: root.layer(root.palette.m3background, 0)
        readonly property color m3onBackground: root.layer(root.palette.m3onBackground)
        readonly property color m3surface: root.layer(root.palette.m3surface, 0)
        readonly property color m3surfaceDim: root.layer(root.palette.m3surfaceDim, 0)
        readonly property color m3surfaceBright: root.layer(root.palette.m3surfaceBright, 0)
        readonly property color m3surfaceContainerLowest: root.layer(root.palette.m3surfaceContainerLowest)
        readonly property color m3surfaceContainerLow: root.layer(root.palette.m3surfaceContainerLow)
        readonly property color m3surfaceContainer: root.layer(root.palette.m3surfaceContainer)
        readonly property color m3surfaceContainerHigh: root.layer(root.palette.m3surfaceContainerHigh)
        readonly property color m3surfaceContainerHighest: root.layer(root.palette.m3surfaceContainerHighest)
        readonly property color m3onSurface: root.layer(root.palette.m3onSurface)
        readonly property color m3surfaceVariant: root.layer(root.palette.m3surfaceVariant, 0)
        readonly property color m3onSurfaceVariant: root.layer(root.palette.m3onSurfaceVariant)
        readonly property color m3inverseSurface: root.layer(root.palette.m3inverseSurface, 0)
        readonly property color m3inverseOnSurface: root.layer(root.palette.m3inverseOnSurface)
        readonly property color m3outline: root.layer(root.palette.m3outline)
        readonly property color m3outlineVariant: root.layer(root.palette.m3outlineVariant)
        readonly property color m3shadow: root.layer(root.palette.m3shadow)
        readonly property color m3scrim: root.layer(root.palette.m3scrim)
        readonly property color m3surfaceTint: root.layer(root.palette.m3surfaceTint)
        readonly property color m3primary: root.layer(root.palette.m3primary)
        readonly property color m3onPrimary: root.layer(root.palette.m3onPrimary)
        readonly property color m3primaryContainer: root.layer(root.palette.m3primaryContainer)
        readonly property color m3onPrimaryContainer: root.layer(root.palette.m3onPrimaryContainer)
        readonly property color m3inversePrimary: root.layer(root.palette.m3inversePrimary)
        readonly property color m3secondary: root.layer(root.palette.m3secondary)
        readonly property color m3onSecondary: root.layer(root.palette.m3onSecondary)
        readonly property color m3secondaryContainer: root.layer(root.palette.m3secondaryContainer)
        readonly property color m3onSecondaryContainer: root.layer(root.palette.m3onSecondaryContainer)
        readonly property color m3tertiary: root.layer(root.palette.m3tertiary)
        readonly property color m3onTertiary: root.layer(root.palette.m3onTertiary)
        readonly property color m3tertiaryContainer: root.layer(root.palette.m3tertiaryContainer)
        readonly property color m3onTertiaryContainer: root.layer(root.palette.m3onTertiaryContainer)
        readonly property color m3error: root.layer(root.palette.m3error)
        readonly property color m3onError: root.layer(root.palette.m3onError)
        readonly property color m3errorContainer: root.layer(root.palette.m3errorContainer)
        readonly property color m3onErrorContainer: root.layer(root.palette.m3onErrorContainer)
        readonly property color m3success: root.layer(root.palette.m3success)
        readonly property color m3onSuccess: root.layer(root.palette.m3onSuccess)
        readonly property color m3successContainer: root.layer(root.palette.m3successContainer)
        readonly property color m3onSuccessContainer: root.layer(root.palette.m3onSuccessContainer)
        readonly property color m3primaryFixed: root.layer(root.palette.m3primaryFixed)
        readonly property color m3primaryFixedDim: root.layer(root.palette.m3primaryFixedDim)
        readonly property color m3onPrimaryFixed: root.layer(root.palette.m3onPrimaryFixed)
        readonly property color m3onPrimaryFixedVariant: root.layer(root.palette.m3onPrimaryFixedVariant)
        readonly property color m3secondaryFixed: root.layer(root.palette.m3secondaryFixed)
        readonly property color m3secondaryFixedDim: root.layer(root.palette.m3secondaryFixedDim)
        readonly property color m3onSecondaryFixed: root.layer(root.palette.m3onSecondaryFixed)
        readonly property color m3onSecondaryFixedVariant: root.layer(root.palette.m3onSecondaryFixedVariant)
        readonly property color m3tertiaryFixed: root.layer(root.palette.m3tertiaryFixed)
        readonly property color m3tertiaryFixedDim: root.layer(root.palette.m3tertiaryFixedDim)
        readonly property color m3onTertiaryFixed: root.layer(root.palette.m3onTertiaryFixed)
        readonly property color m3onTertiaryFixedVariant: root.layer(root.palette.m3onTertiaryFixedVariant)
    }

    component M3Palette: QtObject {
        property color m3primary_paletteKeyColor: "#a8627b"
        property color m3secondary_paletteKeyColor: "#8e6f78"
        property color m3tertiary_paletteKeyColor: "#986e4c"
        property color m3neutral_paletteKeyColor: "#807477"
        property color m3neutral_variant_paletteKeyColor: "#837377"
        property color m3background: "#191114"
        property color m3onBackground: "#efdfe2"
        property color m3surface: "#191114"
        property color m3surfaceDim: "#191114"
        property color m3surfaceBright: "#403739"
        property color m3surfaceContainerLowest: "#130c0e"
        property color m3surfaceContainerLow: "#22191c"
        property color m3surfaceContainer: "#261d20"
        property color m3surfaceContainerHigh: "#31282a"
        property color m3surfaceContainerHighest: "#3c3235"
        property color m3onSurface: "#efdfe2"
        property color m3surfaceVariant: "#514347"
        property color m3onSurfaceVariant: "#d5c2c6"
        property color m3inverseSurface: "#efdfe2"
        property color m3inverseOnSurface: "#372e30"
        property color m3outline: "#9e8c91"
        property color m3outlineVariant: "#514347"
        property color m3shadow: "#000000"
        property color m3scrim: "#000000"
        property color m3surfaceTint: "#ffb0ca"
        property color m3primary: "#ffb0ca"
        property color m3onPrimary: "#541d34"
        property color m3primaryContainer: "#6f334a"
        property color m3onPrimaryContainer: "#ffd9e3"
        property color m3inversePrimary: "#8b4a62"
        property color m3secondary: "#e2bdc7"
        property color m3onSecondary: "#422932"
        property color m3secondaryContainer: "#5a3f48"
        property color m3onSecondaryContainer: "#ffd9e3"
        property color m3tertiary: "#f0bc95"
        property color m3onTertiary: "#48290c"
        property color m3tertiaryContainer: "#b58763"
        property color m3onTertiaryContainer: "#000000"
        property color m3error: "#ffb4ab"
        property color m3onError: "#690005"
        property color m3errorContainer: "#93000a"
        property color m3onErrorContainer: "#ffdad6"
        property color m3success: "#B5CCBA"
        property color m3onSuccess: "#213528"
        property color m3successContainer: "#374B3E"
        property color m3onSuccessContainer: "#D1E9D6"
        property color m3primaryFixed: "#ffd9e3"
        property color m3primaryFixedDim: "#ffb0ca"
        property color m3onPrimaryFixed: "#39071f"
        property color m3onPrimaryFixedVariant: "#6f334a"
        property color m3secondaryFixed: "#ffd9e3"
        property color m3secondaryFixedDim: "#e2bdc7"
        property color m3onSecondaryFixed: "#2b151d"
        property color m3onSecondaryFixedVariant: "#5a3f48"
        property color m3tertiaryFixed: "#ffdcc3"
        property color m3tertiaryFixedDim: "#f0bc95"
        property color m3onTertiaryFixed: "#2f1500"
        property color m3onTertiaryFixedVariant: "#623f21"
        property color term0: "#353434"
        property color term1: "#ff4c8a"
        property color term2: "#ffbbb7"
        property color term3: "#ffdedf"
        property color term4: "#b3a2d5"
        property color term5: "#e98fb0"
        property color term6: "#ffba93"
        property color term7: "#eed1d2"
        property color term8: "#b39e9e"
        property color term9: "#ff80a3"
        property color term10: "#ffd3d0"
        property color term11: "#fff1f0"
        property color term12: "#dcbc93"
        property color term13: "#f9a8c2"
        property color term14: "#ffd1c0"
        property color term15: "#ffffff"
    }
}
