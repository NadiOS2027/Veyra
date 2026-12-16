// Modified for Veyra (2026-12-03): Synchronize shell presentation state from org.veyra.Services1 (~/.config/veyra/config.toml) without write-back loops (ADR-014).
import QtQuick
import Caelestia.Config
import Caelestia.Services
import Caelestia.State
import qs.services

Item {
    id: root

    visible: false
    width: 0
    height: 0

    function applyFromService(): void {
        if (!VeyraServices.available)
            return;

        const schemeMode = String(VeyraServices.valueAt("appearance.color_scheme", "dark"));
        const m3Variant = String(VeyraServices.valueAt("appearance.m3_variant", "tonalspot"));
        const dynamicWall = Boolean(VeyraServices.valueAt("appearance.dynamic_wallpaper_colors", false));

        const wallPath = String(VeyraServices.valueAt("shell.wallpaper_path", ""));
        const darkWallPath = String(VeyraServices.valueAt("shell.wallpaper_dark_path", ""));
        const lightWallPath = String(VeyraServices.valueAt("shell.wallpaper_light_path", ""));
        Wallpapers.syncFromService(wallPath, darkWallPath, lightWallPath, schemeMode);

        Colours.syncFromService(schemeMode, m3Variant, dynamicWall);

        const weatherLoc = String(VeyraServices.valueAt("shell.weather_location", ""));
        if (GlobalConfig.services.weatherLocation !== weatherLoc)
            GlobalConfig.services.weatherLocation = weatherLoc;

        const dnd = Boolean(VeyraServices.valueAt("services.notifications_dnd", PersistentState.doNotDisturb));
        if (PersistentState.doNotDisturb !== dnd)
            PersistentState.doNotDisturb = dnd;

        const barPersistent = Boolean(VeyraServices.valueAt("shell.bar_persistent", GlobalConfig.bar.persistent));
        if (GlobalConfig.bar.persistent !== barPersistent)
            GlobalConfig.bar.persistent = barPersistent;

        const use24h = Boolean(VeyraServices.valueAt("shell.use_24h_clock", true));
        const targetClock = use24h ? ClockFormat.TwentyFourHour : ClockFormat.TwelveHour;
        if (GlobalConfig.services.clockFormat !== targetClock)
            GlobalConfig.services.clockFormat = targetClock;

        const weatherUnit = String(VeyraServices.valueAt("shell.weather_unit", "celsius"));
        const targetWeather = weatherUnit === "fahrenheit" ? TemperatureUnit.Fahrenheit : TemperatureUnit.Celsius;
        if (GlobalConfig.services.weatherUnits !== targetWeather)
            GlobalConfig.services.weatherUnits = targetWeather;

        const lang = String(VeyraServices.valueAt("shell.language", ""));
        if (GlobalConfig.general.language !== lang)
            GlobalConfig.general.language = lang;
    }

    Component.onCompleted: applyFromService()

    Connections {
        target: VeyraServices

        function onAvailableChanged(): void {
            root.applyFromService();
        }

        function onConfigChanged(): void {
            root.applyFromService();
        }
    }
}
