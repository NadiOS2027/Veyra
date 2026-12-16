// Modified for Veyra (2026-12-05): Unify language, region presets, regional cascade defaults (timezone/date/clock/weather), Nadi OS generation prompt, and non-Nadi OS scope notice.
import QtQuick
import QtQuick.Layouts
import QtQuick.Window
import Quickshell
import Caelestia
import Caelestia.Config
import Caelestia.I18n
import Caelestia.Services
import qs.components
import qs.components.controls
import qs.services
import qs.utils
import qs.modules.nexus.common
import "../../../utils/WorldCities.js" as WorldCities

PageBase {
    id: root

    readonly property var shellCfg: VeyraServices.config?.shell ?? ({})
    readonly property string cityQuery: citySearchField.text
    property string selectedCountryCode: ""
    property var remoteCities: []
    property bool remoteSearching: false

    readonly property bool isNadiOS: (SysInfo.osId ?? "").toLowerCase() === "nadios" || (SysInfo.osName ?? "").trim() === "Nadi OS"
    readonly property string configuredLocation: String(root.shellCfg.weather_location ?? GlobalConfig.services.weatherLocation ?? "")
    readonly property var matchedCity: WorldCities.findByCoords(configuredLocation)
    readonly property var countryList: WorldCities.countries()

    readonly property string currentLanguage: String((VeyraServices.available ? root.shellCfg.language : "") || Tr.language || "zh_CN")
    readonly property string currentRegion: String(root.shellCfg.region ?? "CN").toUpperCase() || "CN"
    readonly property string currentDateFormat: String(root.shellCfg.date_format ?? "ymd")
    readonly property string currentSystemTimezone: String(VeyraServices.systemTimezone || "UTC")

    readonly property var osState: NadiSystem.state ?? ({})
    readonly property var osJob: NadiSystem.job ?? ({})
    readonly property string osJobStatus: String(osJob.status ?? "idle")
    readonly property bool hasSysdError: osJobStatus === "failed" || NadiSystem.lastError.length > 0
    readonly property string currentOsLocale: String(osState.locale ?? "")
    readonly property bool localeOverridden: NadiSystem.revision >= 0 && NadiSystem.isOverridden("locale")
    readonly property string targetSystemLocale: resolvedSystemLocale(currentLanguage, currentRegion)
    readonly property bool localeNeedsRebuild: isNadiOS && currentOsLocale.length > 0 && targetSystemLocale !== currentOsLocale

    property bool promptOpen: false
    property string promptProfileLabel: ""
    property string promptTargetLocale: ""
    property string promptTimezone: ""
    property string promptDateExample: ""
    property string timezoneError: ""

    Component.onCompleted: VeyraServices.refreshTimezone()

    readonly property var regionProfiles: [
        { code: "CN", zh: "中国大陆", name: "China", timezone: "Asia/Shanghai", dateFormat: "ymd", use24h: true, weatherUnit: "celsius", zhLocale: "zh_CN.UTF-8", enLocale: "en_US.UTF-8" },
        { code: "MY", zh: "马来西亚", name: "Malaysia", timezone: "Asia/Kuala_Lumpur", dateFormat: "dmy", use24h: true, weatherUnit: "celsius", zhLocale: "zh_SG.UTF-8", enLocale: "en_GB.UTF-8" },
        { code: "SG", zh: "新加坡", name: "Singapore", timezone: "Asia/Singapore", dateFormat: "dmy", use24h: true, weatherUnit: "celsius", zhLocale: "zh_SG.UTF-8", enLocale: "en_SG.UTF-8" },
        { code: "TW", zh: "中国台湾", name: "Taiwan", timezone: "Asia/Taipei", dateFormat: "ymd", use24h: true, weatherUnit: "celsius", zhLocale: "zh_TW.UTF-8", enLocale: "en_US.UTF-8" },
        { code: "HK", zh: "中国香港", name: "Hong Kong", timezone: "Asia/Hong_Kong", dateFormat: "dmy", use24h: true, weatherUnit: "celsius", zhLocale: "zh_HK.UTF-8", enLocale: "en_HK.UTF-8" },
        { code: "US", zh: "美国", name: "United States", timezone: "America/New_York", dateFormat: "mdy", use24h: false, weatherUnit: "fahrenheit", zhLocale: "zh_CN.UTF-8", enLocale: "en_US.UTF-8" },
        { code: "GB", zh: "英国", name: "United Kingdom", timezone: "Europe/London", dateFormat: "dmy", use24h: true, weatherUnit: "celsius", zhLocale: "zh_CN.UTF-8", enLocale: "en_GB.UTF-8" },
        { code: "JP", zh: "日本", name: "Japan", timezone: "Asia/Tokyo", dateFormat: "ymd", use24h: true, weatherUnit: "celsius", zhLocale: "zh_CN.UTF-8", enLocale: "en_US.UTF-8" },
        { code: "AU", zh: "澳大利亚", name: "Australia", timezone: "Australia/Sydney", dateFormat: "dmy", use24h: false, weatherUnit: "celsius", zhLocale: "zh_CN.UTF-8", enLocale: "en_AU.UTF-8" },
        { code: "CA", zh: "加拿大", name: "Canada", timezone: "America/Toronto", dateFormat: "iso", use24h: false, weatherUnit: "celsius", zhLocale: "zh_CN.UTF-8", enLocale: "en_CA.UTF-8" },
        { code: "DE", zh: "德国", name: "Germany", timezone: "Europe/Berlin", dateFormat: "dmy", use24h: true, weatherUnit: "celsius", zhLocale: "zh_CN.UTF-8", enLocale: "en_GB.UTF-8" },
        { code: "FR", zh: "法国", name: "France", timezone: "Europe/Paris", dateFormat: "dmy", use24h: true, weatherUnit: "celsius", zhLocale: "zh_CN.UTF-8", enLocale: "en_GB.UTF-8" }
    ]

    readonly property var timezoneCatalog: {
        const list = [
            { id: "Asia/Shanghai", label: "Asia/Shanghai (UTC+8)" },
            { id: "Asia/Kuala_Lumpur", label: "Asia/Kuala_Lumpur (UTC+8)" },
            { id: "Asia/Singapore", label: "Asia/Singapore (UTC+8)" },
            { id: "Asia/Taipei", label: "Asia/Taipei (UTC+8)" },
            { id: "Asia/Hong_Kong", label: "Asia/Hong_Kong (UTC+8)" },
            { id: "Asia/Tokyo", label: "Asia/Tokyo (UTC+9)" },
            { id: "Asia/Seoul", label: "Asia/Seoul (UTC+9)" },
            { id: "America/New_York", label: "America/New_York (ET)" },
            { id: "America/Chicago", label: "America/Chicago (CT)" },
            { id: "America/Los_Angeles", label: "America/Los_Angeles (PT)" },
            { id: "America/Toronto", label: "America/Toronto (ET)" },
            { id: "Europe/London", label: "Europe/London (GMT/BST)" },
            { id: "Europe/Berlin", label: "Europe/Berlin (CET)" },
            { id: "Europe/Paris", label: "Europe/Paris (CET)" },
            { id: "Australia/Sydney", label: "Australia/Sydney (AEST)" },
            { id: "UTC", label: "UTC" }
        ];
        const cur = root.currentSystemTimezone;
        if (cur.length > 0 && !list.some(t => t.id === cur))
            list.unshift({ id: cur, label: cur });
        return list;
    }

    function findRegionProfile(code: string): var {
        const upper = String(code || "CN").toUpperCase();
        return regionProfiles.find(r => r.code === upper) ?? regionProfiles[0];
    }

    function effectiveLangCode(langCode: string): string {
        const raw = String(langCode || "").trim();
        if (raw.length > 0)
            return raw;
        return Tr.locale.name || "zh_CN";
    }

    function languageDisplayName(langCode: string): string {
        const eff = effectiveLangCode(langCode);
        if (eff.startsWith("zh"))
            return Tr.tr("Simplified Chinese");
        if (eff.startsWith("en"))
            return "English";
        const loc = Qt.locale(eff);
        return loc.name === "C" ? eff : (loc.nativeLanguageName || loc.name);
    }

    function regionDisplayName(profile: var): string {
        const isZh = effectiveLangCode(currentLanguage).startsWith("zh");
        return isZh ? profile.zh : profile.name;
    }

    function combinedProfileLabel(langCode: string, regionCode: string): string {
        const profile = findRegionProfile(regionCode);
        return `${languageDisplayName(langCode)} - ${regionDisplayName(profile)}`;
    }

    function resolvedSystemLocale(langCode: string, regionCode: string): string {
        const profile = findRegionProfile(regionCode);
        const eff = effectiveLangCode(langCode);
        return eff.startsWith("en") ? profile.enLocale : profile.zhLocale;
    }

    function openLocalePrompt(langCode: string, regionCode: string): void {
        const profile = findRegionProfile(regionCode);
        const nextLocale = resolvedSystemLocale(langCode, regionCode);
        if (isNadiOS && currentOsLocale.length > 0 && nextLocale === currentOsLocale)
            return;
        promptProfileLabel = combinedProfileLabel(langCode, regionCode);
        promptTargetLocale = nextLocale;
        promptTimezone = profile.timezone;
        promptDateExample = Time.formatDate(Time.date, profile.dateFormat);
        promptOpen = true;
    }

    function applyRegionProfile(code: string): void {
        const profile = findRegionProfile(code);
        if (VeyraServices.available) {
            VeyraServices.patchConfig({
                shell: {
                    region: profile.code,
                    date_format: profile.dateFormat,
                    use_24h_clock: profile.use24h,
                    weather_unit: profile.weatherUnit
                }
            });
        }
        GlobalConfig.services.weatherUnits = profile.weatherUnit === "fahrenheit" ? TemperatureUnit.Fahrenheit : TemperatureUnit.Celsius;
        GlobalConfig.services.clockFormat = profile.use24h ? ClockFormat.TwentyFourHour : ClockFormat.TwelveHour;
        selectedCountryCode = profile.code;

        if (isNadiOS)
            VeyraServices.setSystemTimezone(profile.timezone);

        openLocalePrompt(currentLanguage, profile.code);
    }

    function applyLanguageSelection(nextLang: string): void {
        Tr.language = nextLang; // qmllint disable missing-property
        if (VeyraServices.available)
            VeyraServices.setValue("shell.language", nextLang);
        openLocalePrompt(nextLang, currentRegion);
    }

    readonly property var filteredCities: {
        const local = WorldCities.searchCities(cityQuery, selectedCountryCode);
        if (!remoteCities || remoteCities.length === 0)
            return local;
        const out = [...local];
        const seen = {};
        for (let i = 0; i < local.length; i++) {
            const key = `${Math.round(local[i].lat * 50)},${Math.round(local[i].lon * 50)}`;
            seen[key] = true;
        }
        for (let j = 0; j < remoteCities.length; j++) {
            const r = remoteCities[j];
            const rKey = `${Math.round(r.lat * 50)},${Math.round(r.lon * 50)}`;
            if (!seen[rKey]) {
                seen[rKey] = true;
                out.push(r);
            }
        }
        return out;
    }

    function selectWeatherLocation(locStr: string, cachedName: string): void {
        if (cachedName.length > 0 && locStr.indexOf(",") !== -1)
            Weather.cacheCity(locStr, cachedName);
        GlobalConfig.services.weatherLocation = locStr;
        if (VeyraServices.available)
            VeyraServices.setValue("shell.weather_location", locStr);
    }

    function triggerGlobalCitySearch(): void {
        const q = cityQuery.trim();
        if (q.length < 2 || looksLikeCoords(q)) {
            remoteCities = [];
            remoteSearching = false;
            return;
        }
        remoteSearching = true;
        const lang = Tr.locale.name.split("_")[0] || "en";
        const url = `https://geocoding-api.open-meteo.com/v1/search?name=${encodeURIComponent(q)}&count=25&language=${encodeURIComponent(lang)}&format=json`;
        const targetQuery = q;
        const ccFilter = selectedCountryCode;
        Requests.get(url, text => {
            if (root.cityQuery.trim() !== targetQuery || root.selectedCountryCode !== ccFilter)
                return;
            root.remoteSearching = false;
            try {
                const parsed = JSON.parse(text);
                const list = [];
                for (const r of (parsed.results ?? [])) {
                    const cc = String(r.country_code ?? "").toUpperCase();
                    if (ccFilter.length > 0 && cc !== ccFilter)
                        continue;
                    list.push({
                        name: String(r.name ?? ""),
                        zh: String(r.name ?? ""),
                        cc: cc,
                        country: [r.admin1, r.country].filter(Boolean).join(", ") || String(r.country ?? ""),
                        lat: Number(r.latitude),
                        lon: Number(r.longitude),
                        remote: true
                    });
                }
                root.remoteCities = list;
            } catch (e) {
                root.remoteCities = [];
            }
        }, () => {
            root.remoteSearching = false;
        });
    }

    onCityQueryChanged: remoteSearchTimer.restart()
    onSelectedCountryCodeChanged: {
        remoteCities = [];
        if (cityQuery.trim().length >= 2)
            remoteSearchTimer.restart();
    }

    function looksLikeCoords(s: string): bool {
        const parts = String(s || "").trim().split(",");
        if (parts.length !== 2)
            return false;
        const lat = parseFloat(parts[0]);
        const lon = parseFloat(parts[1]);
        return Number.isFinite(lat) && Number.isFinite(lon) && lat >= -90 && lat <= 90 && lon >= -180 && lon <= 180;
    }

    // Temperature units (there must be one for each value of the TemperatureUnit enum)
    readonly property list<MenuItem> tempItems: [
        MenuItem {
            text: Tr.tr("Auto")
            value: TemperatureUnit.Auto
        },
        MenuItem {
            text: Tr.tr("°C")
            value: TemperatureUnit.Celsius
        },
        MenuItem {
            text: Tr.tr("°F")
            value: TemperatureUnit.Fahrenheit
        },
        MenuItem {
            text: Tr.tr("K")
            value: TemperatureUnit.Kelvin
        }
    ]

    // Data size units (there must be one for each value of the DataUnit enum)
    readonly property list<MenuItem> dataItems: [
        MenuItem {
            text: Tr.tr("Binary (KiB, MiB)")
            value: DataUnit.Binary
        },
        MenuItem {
            text: Tr.tr("Decimal (KB, MB)")
            value: DataUnit.Decimal
        }
    ]

    // Clock formats (there must be one for each value of the ClockFormat enum)
    readonly property list<MenuItem> clockItems: [
        MenuItem {
            text: Tr.tr("Auto")
            value: ClockFormat.Auto
        },
        MenuItem {
            text: Tr.tr("12-hour")
            value: ClockFormat.TwelveHour
        },
        MenuItem {
            text: Tr.tr("24-hour")
            value: ClockFormat.TwentyFourHour
        }
    ]

    readonly property list<MenuItem> dateFormatItems: [
        MenuItem {
            text: `${Tr.tr("Year-Month-Day")} (${Time.formatDate(Time.date, "ymd")})`
            value: "ymd"
        },
        MenuItem {
            text: `${Tr.tr("Day/Month/Year")} (${Time.formatDate(Time.date, "dmy")})`
            value: "dmy"
        },
        MenuItem {
            text: `${Tr.tr("Month/Day/Year")} (${Time.formatDate(Time.date, "mdy")})`
            value: "mdy"
        },
        MenuItem {
            text: `ISO (${Time.formatDate(Time.date, "iso")})`
            value: "iso"
        }
    ]

    title: Tr.tr("Language & region")

    Item {
        id: pageBody

        anchors.horizontalCenter: parent.horizontalCenter
        anchors.top: parent.top
        width: root.cappedWidth
        implicitHeight: mainCol.implicitHeight

        ColumnLayout {
            id: mainCol

            anchors.left: parent.left
            anchors.right: parent.right
            spacing: Tokens.spacing.extraSmall / 2

        Timer {
            id: remoteSearchTimer

            interval: 350
            repeat: false
            onTriggered: root.triggerGlobalCitySearch()
        }

        // Language & region
        SectionHeader {
            first: true
            text: Tr.tr("Language & region")
        }

        SelectRow {
            id: langRow

            first: true
            label: Tr.tr("UI language")
            subtext: Tr.tr("The language used in the shell UI")
            onSelected: item => root.applyLanguageSelection(item.modelData ?? "")

            menuItems: [autoLang, ...langItems.instances]

            MenuItem {
                id: autoLang

                text: Tr.tr("Auto")
            }

            Variants {
                id: langItems

                model: Tr.supportedLanguages

                MenuItem {
                    required property string modelData

                    text: {
                        const locale = Qt.locale(modelData);
                        return locale.name === "C" ? modelData : locale.nativeLanguageName || locale.name;
                    }
                }
            }
        }

        SelectRow {
            id: regionRow

            readonly property bool showBannerBelow: !root.isNadiOS || root.localeNeedsRebuild || NadiSystem.busy || root.hasSysdError

            last: !showBannerBelow
            label: Tr.tr("Region")
            subtext: Tr.tr("Active profile: %1 (preset updates timezone, date format & units)").arg(root.combinedProfileLabel(root.currentLanguage, root.currentRegion))
            menuItems: [...regionItems.instances]
            onSelected: item => root.applyRegionProfile(String(item.value ?? "CN"))

            Variants {
                id: regionItems

                model: root.regionProfiles

                MenuItem {
                    required property var modelData

                    value: modelData.code
                    text: modelData.zh && modelData.zh !== modelData.name ? `${modelData.zh} · ${modelData.name}` : modelData.name
                }
            }
        }

        Binding {
            target: regionRow
            property: "active"
            value: regionRow.menuItems.find(i => i.value === root.currentRegion) ?? regionRow.menuItems[0] ?? null
        }

        ConnectedRect {
            visible: root.isNadiOS && (root.localeNeedsRebuild || NadiSystem.busy || root.hasSysdError)
            last: true
            Layout.fillWidth: true
            color: root.hasSysdError ? Colours.tPalette.m3errorContainer : Colours.tPalette.m3primaryContainer
            implicitHeight: nadiLocaleBanner.implicitHeight + Tokens.padding.medium * 2

            RowLayout {
                id: nadiLocaleBanner

                anchors.fill: parent
                anchors.margins: Tokens.padding.medium
                anchors.leftMargin: Tokens.padding.largeIncreased
                anchors.rightMargin: Tokens.padding.largeIncreased
                spacing: Tokens.spacing.medium

                MaterialIcon {
                    text: root.hasSysdError ? "error" : (NadiSystem.busy ? "sync" : "system_update")
                    color: root.hasSysdError ? Colours.palette.m3onErrorContainer : Colours.palette.m3onPrimaryContainer
                    fontStyle: Tokens.font.icon.medium
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2

                    StyledText {
                        Layout.fillWidth: true
                        text: {
                            if (NadiSystem.busy)
                                return Tr.tr("Updating Nadi OS system generation...");
                            if (root.hasSysdError)
                                return Tr.tr("Failed to update system locale generation");
                            return Tr.tr("System generation update required for global locale");
                        }
                        color: root.hasSysdError ? Colours.palette.m3onErrorContainer : Colours.palette.m3onPrimaryContainer
                        font: Tokens.font.body.small
                        wrapMode: Text.WordWrap
                    }

                    StyledText {
                        Layout.fillWidth: true
                        text: {
                            if (root.localeOverridden)
                                return `${Tr.tr("Managed by custom.nix")}: ${NadiSystem.overrideReason("locale")}`;
                            if (root.hasSysdError && (NadiSystem.lastError || root.osJob.last_error))
                                return NadiSystem.lastError || String(root.osJob.last_error);
                            return Tr.tr("Desktop already uses %1. Current system locale is %2; rebuild generation to apply %3 globally.").arg(root.combinedProfileLabel(root.currentLanguage, root.currentRegion)).arg(root.currentOsLocale || "zh_CN.UTF-8").arg(root.targetSystemLocale);
                        }
                        color: root.hasSysdError ? Colours.palette.m3onErrorContainer : Colours.palette.m3onPrimaryContainer
                        font: Tokens.font.label.small
                        wrapMode: Text.WordWrap
                    }
                }

                IconTextButton {
                    visible: root.localeNeedsRebuild || root.hasSysdError
                    text: Tr.tr("Update generation")
                    icon: "system_update_alt"
                    type: IconTextButton.Filled
                    disabled: !NadiSystem.available || NadiSystem.busy || root.localeOverridden
                    onClicked: NadiSystem.applyPatch({ locale: root.targetSystemLocale }, "switch")
                }
            }
        }

        ConnectedRect {
            visible: !root.isNadiOS
            last: true
            Layout.fillWidth: true
            color: Colours.tPalette.m3secondaryContainer
            implicitHeight: distroWarnLayout.implicitHeight + Tokens.padding.medium * 2

            RowLayout {
                id: distroWarnLayout

                anchors.fill: parent
                anchors.margins: Tokens.padding.medium
                anchors.leftMargin: Tokens.padding.largeIncreased
                anchors.rightMargin: Tokens.padding.largeIncreased
                spacing: Tokens.spacing.medium

                MaterialIcon {
                    text: "info"
                    color: Colours.palette.m3onSecondaryContainer
                    fontStyle: Tokens.font.icon.medium
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2

                    StyledText {
                        Layout.fillWidth: true
                        text: Tr.tr("Desktop-only language & region scope (non-Nadi OS)")
                        color: Colours.palette.m3onSecondaryContainer
                        font: Tokens.font.body.small
                        wrapMode: Text.WordWrap
                    }

                    StyledText {
                        Layout.fillWidth: true
                        text: Tr.tr("Global system locale and timezone switching are reserved for Nadi OS. On %1, changes only affect Veyra Desktop's language, region formats, and units.").arg(SysInfo.osPrettyName || SysInfo.osName || "this distribution")
                        color: Colours.palette.m3onSecondaryContainer
                        font: Tokens.font.label.small
                        wrapMode: Text.WordWrap
                    }
                }
            }
        }

        // Time & date
        SectionHeader {
            text: Tr.tr("Time & date")
        }

        SelectRow {
            id: timezoneRow

            first: true
            label: Tr.tr("Timezone")
            subtext: root.timezoneError.length > 0
                ? root.timezoneError
                : (root.isNadiOS
                    ? Tr.tr("System timezone via systemd-timedated (takes effect immediately)")
                    : Tr.tr("Current: %1 (system-wide changes reserved for Nadi OS)").arg(root.currentSystemTimezone))
            disabled: !root.isNadiOS
            menuItems: [...tzItems.instances]
            onSelected: item => {
                if (root.isNadiOS)
                    VeyraServices.setSystemTimezone(String(item.value ?? ""));
            }

            Variants {
                id: tzItems

                model: root.timezoneCatalog

                MenuItem {
                    required property var modelData

                    value: modelData.id
                    text: modelData.label
                }
            }
        }

        Binding {
            target: timezoneRow
            property: "active"
            value: timezoneRow.menuItems.find(i => i.value === root.currentSystemTimezone) ?? timezoneRow.menuItems[0] ?? null
        }

        SelectRow {
            id: dateFormatRow

            label: Tr.tr("Date format")
            subtext: Tr.tr("Preview: %1").arg(Time.shortDateStr)
            menuItems: root.dateFormatItems
            onSelected: item => {
                if (VeyraServices.available)
                    VeyraServices.setValue("shell.date_format", String(item.value ?? "ymd"));
            }
        }

        Binding {
            target: dateFormatRow
            property: "active"
            value: root.dateFormatItems.find(i => i.value === root.currentDateFormat) ?? root.dateFormatItems[0]
        }

        SelectRow {
            id: clockRow

            last: true
            label: Tr.tr("Clock format")
            subtext: Tr.tr("How times are shown across the shell")
            menuItems: root.clockItems
            onSelected: item => {
                GlobalConfig.services.clockFormat = item.value;
                if (VeyraServices.available && (item.value === ClockFormat.TwentyFourHour || item.value === ClockFormat.TwelveHour))
                    VeyraServices.setValue("shell.use_24h_clock", item.value === ClockFormat.TwentyFourHour);
            }
        }

        Binding {
            target: clockRow
            property: "active"
            value: {
                const target = VeyraServices.available
                    ? (Boolean(root.shellCfg.use_24h_clock ?? true) ? ClockFormat.TwentyFourHour : ClockFormat.TwelveHour)
                    : GlobalConfig.services.clockFormat;
                return root.clockItems.find(i => i.value === target) ?? root.clockItems[2];
            }
        }

        // Units
        SectionHeader {
            text: Tr.tr("Units")
        }

        SelectRow {
            id: tempRow

            first: true
            label: Tr.tr("Temperature")
            subtext: Tr.tr("Units for weather temperatures")
            menuItems: root.tempItems
            onSelected: item => {
                GlobalConfig.services.weatherUnits = item.value;
                if (VeyraServices.available && (item.value === TemperatureUnit.Celsius || item.value === TemperatureUnit.Fahrenheit))
                    VeyraServices.setValue("shell.weather_unit", item.value === TemperatureUnit.Fahrenheit ? "fahrenheit" : "celsius");
            }
        }

        Binding {
            target: tempRow
            property: "active"
            value: {
                const target = VeyraServices.available
                    ? (String(root.shellCfg.weather_unit ?? "celsius") === "fahrenheit" ? TemperatureUnit.Fahrenheit : TemperatureUnit.Celsius)
                    : GlobalConfig.services.weatherUnits;
                return root.tempItems.find(i => i.value === target) ?? root.tempItems[1];
            }
        }

        SelectRow {
            label: Tr.tr("System temperatures")
            subtext: Tr.tr("Units for CPU and GPU temperatures")
            menuItems: root.tempItems
            active: root.tempItems.find(i => i.value === GlobalConfig.services.sensorUnits)
            onSelected: item => GlobalConfig.services.sensorUnits = item.value
        }

        SelectRow {
            last: true
            label: Tr.tr("Data sizes")
            subtext: Tr.tr("Units for data sizes and network speeds")
            menuItems: root.dataItems
            active: root.dataItems.find(i => i.value === GlobalConfig.services.dataUnits)
            onSelected: item => GlobalConfig.services.dataUnits = item.value
        }

        // Weather
        SectionHeader {
            text: Tr.tr("Weather")
        }

        ConnectedRect {
            first: true
            Layout.fillWidth: true
            implicitHeight: currentLocLayout.implicitHeight + Tokens.padding.medium * 2

            RowLayout {
                id: currentLocLayout

                anchors.fill: parent
                anchors.margins: Tokens.padding.medium
                anchors.leftMargin: Tokens.padding.largeIncreased
                anchors.rightMargin: Tokens.padding.largeIncreased
                spacing: Tokens.spacing.medium

                MaterialIcon {
                    text: "location_on"
                    color: Colours.palette.m3primary
                    fontStyle: Tokens.font.icon.medium
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 0

                    StyledText {
                        Layout.fillWidth: true
                        text: {
                            if (!root.configuredLocation)
                                return Tr.tr("Auto-detect (IP)");
                            if (root.matchedCity)
                                return `${root.matchedCity.zh} · ${root.matchedCity.name} (${root.matchedCity.country})`;
                            return Weather.city ? `${Weather.city} (${root.configuredLocation})` : root.configuredLocation;
                        }
                        font: Tokens.font.body.small
                        elide: Text.ElideRight
                    }

                    StyledText {
                        Layout.fillWidth: true
                        text: root.configuredLocation
                            ? Tr.tr("Manual coordinates: %1").arg(root.configuredLocation)
                            : (Weather.city ? Tr.tr("Detected: %1").arg(Weather.city) : Tr.tr("Uses approximate IP location"))
                        color: Colours.palette.m3outline
                        font: Tokens.font.label.small
                        elide: Text.ElideRight
                    }
                }

                IconTextButton {
                    text: Tr.tr("Auto")
                    icon: "my_location"
                    type: IconTextButton.Tonal
                    disabled: root.configuredLocation === ""
                    onClicked: {
                        citySearchField.clear();
                        root.selectWeatherLocation("", "");
                    }
                }
            }
        }

        SelectRow {
            id: countryRow

            Layout.fillWidth: true
            label: Tr.tr("Country / region")
            subtext: Tr.tr("Filter cities by country or search worldwide via Open-Meteo")
            menuItems: [allCountriesItem, ...countryItems.instances]
            onSelected: item => {
                root.selectedCountryCode = String(item.value ?? "");
            }

            MenuItem {
                id: allCountriesItem

                text: Tr.tr("All countries / regions")
                value: ""
            }

            Variants {
                id: countryItems

                model: root.countryList

                MenuItem {
                    required property var modelData
                    value: modelData.code

                    text: modelData.zh && modelData.zh !== modelData.name ? `${modelData.zh} · ${modelData.name} (${modelData.count})` : `${modelData.name} (${modelData.count})`
                }
            }
        }

        Binding {
            target: countryRow
            property: "active"
            value: countryRow.menuItems.find(i => i.value === root.selectedCountryCode) ?? allCountriesItem
        }

        ConnectedRect {
            last: true
            Layout.fillWidth: true
            implicitHeight: cityPickerLayout.implicitHeight + Tokens.padding.medium * 2

            ColumnLayout {
                id: cityPickerLayout

                anchors.fill: parent
                anchors.margins: Tokens.padding.medium
                anchors.leftMargin: Tokens.padding.largeIncreased
                anchors.rightMargin: Tokens.padding.largeIncreased
                spacing: Tokens.spacing.small

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Tokens.spacing.small

                    StyledTextField {
                        id: citySearchField

                        Layout.fillWidth: true
                        leadingIcon: "search"
                        placeholderText: Tr.tr("Search city (e.g. Shanghai, Tokyo) or lat,lon")
                        verticalPadding: Tokens.padding.small
                    }

                    IconTextButton {
                        text: Tr.tr("Apply")
                        icon: "check"
                        type: IconTextButton.Tonal
                        visible: root.looksLikeCoords(root.cityQuery) || (root.cityQuery.trim().length > 0 && root.filteredCities.length === 0)
                        onClicked: {
                            const clean = root.cityQuery.trim();
                            if (clean.length > 0)
                                root.selectWeatherLocation(clean, "");
                        }
                    }
                }

                ListView {
                    id: cityList

                    Layout.fillWidth: true
                    Layout.preferredHeight: 220
                    clip: true
                    spacing: 2
                    model: root.filteredCities

                    delegate: StyledRect {
                        id: cityDelegate

                        required property var modelData
                        required property int index

                        readonly property string targetCoords: WorldCities.coordsString(modelData)
                        readonly property bool active: root.configuredLocation === targetCoords
                        readonly property string localizedCity: Tr.locale.name.startsWith("zh") ? (modelData.zh || modelData.name) : modelData.name

                        width: cityList.width
                        height: Math.max(36, Math.round(Tokens.font.body.small.pointSize * 2.6) + Tokens.padding.small * 2)
                        radius: Tokens.rounding.small
                        color: active ? Colours.tPalette.m3secondaryContainer : "transparent"

                        StateLayer {
                            radius: parent.radius
                            onClicked: root.selectWeatherLocation(cityDelegate.targetCoords, cityDelegate.localizedCity)
                        }

                        RowLayout {
                            id: cityItemRow

                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.verticalCenter: parent.verticalCenter
                            anchors.leftMargin: Tokens.padding.small
                            anchors.rightMargin: Tokens.padding.small
                            spacing: Tokens.spacing.small

                            StyledText {
                                Layout.fillWidth: true
                                text: cityDelegate.modelData.zh && cityDelegate.modelData.zh !== cityDelegate.modelData.name ? `${cityDelegate.modelData.zh} · ${cityDelegate.modelData.name}` : cityDelegate.modelData.name
                                color: cityDelegate.active ? Colours.palette.m3onSecondaryContainer : Colours.palette.m3onSurface
                                font: Tokens.font.body.small
                                elide: Text.ElideRight
                            }

                            StyledText {
                                text: cityDelegate.modelData.country
                                color: Colours.palette.m3outline
                                font: Tokens.font.label.small
                            }

                            MaterialIcon {
                                visible: cityDelegate.active
                                text: "check"
                                color: Colours.palette.m3primary
                                fontStyle: Tokens.font.icon.small
                            }
                        }
                    }
                }
            }
        }

        Binding {
            target: langRow
            property: "active"
            value: {
                const cur = String((VeyraServices.available ? root.shellCfg.language : "") || Tr.language || "");
                return langRow.menuItems.find(i => i.modelData === cur) ?? autoLang;
            }
        }
        }

        Connections {
            target: VeyraServices

            function onTimezoneChangeFinished(ok: bool, error: string): void {
                root.timezoneError = ok ? "" : error;
            }
        }

        Loader {
            id: promptLoader

            active: root.promptOpen

        sourceComponent: Item {
            parent: root.Window.contentItem
            anchors.fill: parent
            z: 999
            focus: true

            Keys.onEscapePressed: root.promptOpen = false

            Rectangle {
                anchors.fill: parent
                color: Qt.rgba(0, 0, 0, 0.45)

                MouseArea {
                    anchors.fill: parent
                    onClicked: root.promptOpen = false
                }
            }

            StyledRect {
                anchors.centerIn: parent
                width: Math.min(parent.width - Tokens.padding.extraLarge * 2, 460)
                implicitHeight: modalCol.implicitHeight + Tokens.padding.extraLarge * 2
                radius: Tokens.rounding.extraLarge
                color: Colours.palette.m3surfaceContainerHigh

                MouseArea {
                    anchors.fill: parent
                    onClicked: {}
                }

                ColumnLayout {
                    id: modalCol

                    anchors.fill: parent
                    anchors.margins: Tokens.padding.extraLarge
                    spacing: Tokens.spacing.medium

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: Tokens.spacing.medium

                        MaterialIcon {
                            text: root.isNadiOS ? "system_update_alt" : "public"
                            color: Colours.palette.m3primary
                            fontStyle: Tokens.font.icon.large
                        }

                        StyledText {
                            Layout.fillWidth: true
                            text: root.isNadiOS
                                ? Tr.tr("Update Nadi OS system generation?")
                                : Tr.tr("Desktop-only language & region change")
                            font: Tokens.font.title.medium
                            wrapMode: Text.WordWrap
                        }
                    }

                    StyledText {
                        Layout.fillWidth: true
                        text: {
                            if (root.isNadiOS) {
                                if (root.localeOverridden) {
                                    return Tr.tr("Selected \"%1\" (%2). Desktop language, timezone (%3), date format (%4), and units have been updated immediately, while global OS locale is pinned in custom.nix (%5).")
                                        .arg(root.promptProfileLabel)
                                        .arg(root.promptTargetLocale)
                                        .arg(root.promptTimezone)
                                        .arg(root.promptDateExample)
                                        .arg(NadiSystem.overrideReason("locale"));
                                }
                                return Tr.tr("Selected \"%1\". Veyra Desktop has switched timezone (%2), date format (%3), and weather units immediately. To apply locale %4 globally across Nadi OS, update the system generation now.")
                                    .arg(root.promptProfileLabel)
                                    .arg(root.promptTimezone)
                                    .arg(root.promptDateExample)
                                    .arg(root.promptTargetLocale);
                            }
                            return Tr.tr("Selected \"%1\". Global OS locale and system timezone switching apply exclusively to Nadi OS. On %2, this updates only Veyra Desktop's language, regional date/clock formats (%3), and weather units.")
                                .arg(root.promptProfileLabel)
                                .arg(SysInfo.osPrettyName || SysInfo.osName || "this distribution")
                                .arg(root.promptDateExample);
                        }
                        color: Colours.palette.m3onSurfaceVariant
                        font: Tokens.font.body.small
                        wrapMode: Text.WordWrap
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        Layout.topMargin: Tokens.spacing.small
                        spacing: Tokens.spacing.small

                        Item {
                            Layout.fillWidth: true
                        }

                        TextButton {
                            visible: root.isNadiOS
                            type: TextButton.Text
                            isRound: true
                            horizontalPadding: Tokens.padding.large
                            verticalPadding: Tokens.padding.small
                            text: Tr.tr("Desktop only")
                            onClicked: root.promptOpen = false
                        }

                        IconTextButton {
                            visible: root.isNadiOS && !root.localeOverridden
                            text: Tr.tr("Update system generation")
                            icon: "system_update_alt"
                            type: IconTextButton.Filled
                            disabled: !NadiSystem.available || NadiSystem.busy
                            onClicked: {
                                NadiSystem.applyPatch({ locale: root.promptTargetLocale }, "switch");
                                root.promptOpen = false;
                            }
                        }

                        IconTextButton {
                            visible: !root.isNadiOS || root.localeOverridden
                            text: Tr.tr("Got it")
                            icon: "check"
                            type: IconTextButton.Filled
                            onClicked: root.promptOpen = false
                        }
                    }
                }
            }
        }
        }
    }
}
