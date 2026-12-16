// Modified for Veyra (2026-12-05): Add configurable regional date formatting driven by shell.date_format in org.veyra.Services1.
pragma Singleton

import QtQuick
import Quickshell
import Caelestia.I18n
import Caelestia.Services

Singleton {
    property alias enabled: clock.enabled
    readonly property date date: clock.date
    readonly property int hours: clock.hours
    readonly property int minutes: clock.minutes
    readonly property int seconds: clock.seconds

    readonly property string dateFormat: String(VeyraServices.config?.shell?.date_format ?? "ymd")
    readonly property string timeStr: format(Units.twelveHourClock ? "hh:mm:A" : "hh:mm")
    readonly property list<string> timeComponents: timeStr.split(":")
    readonly property string hourStr: timeComponents[0] ?? ""
    readonly property string minuteStr: timeComponents[1] ?? ""
    readonly property string amPmStr: timeComponents[2] ?? ""
    readonly property string shortDateStr: formatDate(clock.date, dateFormat)
    readonly property string lockDateStr: formatLockDate(clock.date, dateFormat)

    function format(fmt: string): string {
        const _tz = VeyraServices.systemTimezone;
        return VeyraServices.formatDateTimeInTimezone(clock.date, Tr.locale.name, fmt);
    }

    function formatDate(d: date, fmtKey: string): string {
        const _tz = VeyraServices.systemTimezone;
        const key = String(fmtKey || dateFormat || "ymd");
        let pat = "";
        if (key === "dmy")
            pat = "dd/MM/yyyy";
        else if (key === "mdy")
            pat = "MM/dd/yyyy";
        else if (key === "iso")
            pat = "yyyy-MM-dd";
        else
            pat = Tr.locale.name.startsWith("zh") ? "yyyy年M月d日" : "yyyy/MM/dd";
        return VeyraServices.formatDateTimeInTimezone(d, Tr.locale.name, pat);
    }

    function formatLockDate(d: date, fmtKey: string): string {
        const _tz = VeyraServices.systemTimezone;
        const key = String(fmtKey || dateFormat || "ymd");
        let pat = "";
        if (key === "dmy")
            pat = "dddd • dd/MM";
        else if (key === "mdy")
            pat = "dddd • MMM d";
        else if (key === "iso")
            pat = "dddd • MM-dd";
        else
            pat = Tr.locale.name.startsWith("zh") ? "dddd • M月d日" : "dddd • MMM d";
        return VeyraServices.formatDateTimeInTimezone(d, Tr.locale.name, pat);
    }

    SystemClock {
        id: clock

        precision: SystemClock.Seconds
    }
}
