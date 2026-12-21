// Modified for Veyra (2026-12-03): Out-of-process D-Bus bridge from veyra-shell to org.veyra.Services1 and veyra-settings launcher (ADR-014).
// Modified for Veyra (2026-12-05): Replace blocking xdg-mime subprocess calls with direct XDG mimeapps.list lookup/persistence, activate org.freedesktop.timedate1 directly via D-Bus method calls, and format time/date in active systemTimezone.
#include "veyraservices.hpp"

#include <ctime>

#include <qcoreapplication.h>
#include <qdatetime.h>
#include <qdbusconnection.h>
#include <qdbusconnectioninterface.h>
#include <qdbusextratypes.h>
#include <qdbusinterface.h>
#include <qdbusmessage.h>
#include <qdbuspendingcall.h>
#include <qdbuspendingreply.h>
#include <qdbusreply.h>
#include <qdir.h>
#include <qfile.h>
#include <qfileinfo.h>
#include <qhash.h>
#include <qjsonarray.h>
#include <qjsondocument.h>
#include <qjsonobject.h>
#include <qlocale.h>
#include <qmetatype.h>
#include <qprocess.h>
#include <qsavefile.h>
#include <qset.h>
#include <qstandardpaths.h>
#include <qtimezone.h>

namespace caelestia::shell::services {

using Qt::StringLiterals::operator""_s;

namespace {
constexpr auto kBusName = "org.veyra.Services1";
constexpr auto kConfigPath = "/org/veyra/Services1/Config";
constexpr auto kConfigIface = "org.veyra.Services1.Config";
constexpr auto kSystemPath = "/org/veyra/Services1/System";
constexpr auto kSystemIface = "org.veyra.Services1.System";
constexpr auto kClipboardPath = "/org/veyra/Services1/Clipboard";
constexpr auto kClipboardIface = "org.veyra.Services1.Clipboard";

constexpr auto kTimedateBusName = "org.freedesktop.timedate1";
constexpr auto kTimedatePath = "/org/freedesktop/timedate1";
constexpr auto kTimedateIface = "org.freedesktop.timedate1";
constexpr auto kDbusPropsIface = "org.freedesktop.DBus.Properties";
constexpr auto kFcitxBusName = "org.fcitx.Fcitx5";
constexpr auto kFcitxControllerPath = "/controller";
constexpr auto kFcitxControllerIface = "org.fcitx.Fcitx.Controller1";
constexpr auto kBluezBusName = "org.bluez";
constexpr auto kBluezAdapterIface = "org.bluez.Adapter1";
constexpr auto kDbusObjectManagerIface = "org.freedesktop.DBus.ObjectManager";

QString resolveSettingsBinary() {
    const QString envBin = qEnvironmentVariable("VEYRA_SETTINGS_BIN");
    if (!envBin.isEmpty() && QFileInfo::exists(envBin) && QFileInfo(envBin).isExecutable()) {
        return envBin;
    }

    const QString appSibling = QDir(QCoreApplication::applicationDirPath()).filePath(u"veyra-settings"_s);
    if (QFileInfo::exists(appSibling) && QFileInfo(appSibling).isExecutable()) {
        return appSibling;
    }

    return QStandardPaths::findExecutable(u"veyra-settings"_s);
}

QString xdgConfigHome() {
    const QString env = qEnvironmentVariable("XDG_CONFIG_HOME").trimmed();
    return env.isEmpty() ? QDir::home().filePath(u".config"_s) : env;
}

QStringList xdgConfigDirs() {
    const QString env = qEnvironmentVariable("XDG_CONFIG_DIRS").trimmed();
    const QString raw = env.isEmpty() ? u"/etc/xdg"_s : env;
    return raw.split(u':', Qt::SkipEmptyParts);
}

QString xdgDataHome() {
    const QString env = qEnvironmentVariable("XDG_DATA_HOME").trimmed();
    return env.isEmpty() ? QDir::home().filePath(u".local/share"_s) : env;
}

QStringList xdgDataDirs() {
    const QString env = qEnvironmentVariable("XDG_DATA_DIRS").trimmed();
    const QString raw = env.isEmpty() ? u"/usr/local/share:/usr/share"_s : env;
    return raw.split(u':', Qt::SkipEmptyParts);
}

QStringList currentDesktopPrefixes() {
    QStringList out;
    const QString raw = qEnvironmentVariable("XDG_CURRENT_DESKTOP");
    for (const QString& part : raw.split(u':', Qt::SkipEmptyParts)) {
        const QString lower = part.trimmed().toLower();
        if (!lower.isEmpty() && !out.contains(lower))
            out << lower;
    }
    return out;
}

QStringList xdgApplicationDirs() {
    QStringList dirs;
    dirs << QDir(xdgDataHome()).filePath(u"applications"_s);
    for (const QString& d : xdgDataDirs()) {
        const QString appDir = QDir(d).filePath(u"applications"_s);
        if (!dirs.contains(appDir))
            dirs << appDir;
    }
    return dirs;
}

QStringList orderedMimeAppsFiles() {
    const QStringList desktops = currentDesktopPrefixes();
    QStringList searchDirs;
    searchDirs << xdgConfigHome();
    searchDirs << xdgConfigDirs();
    searchDirs << QDir(xdgDataHome()).filePath(u"applications"_s);
    for (const QString& d : xdgDataDirs())
        searchDirs << QDir(d).filePath(u"applications"_s);

    QStringList files;
    for (const QString& dir : searchDirs) {
        if (dir.isEmpty())
            continue;
        for (const QString& desk : desktops) {
            const QString candidate = QDir(dir).filePath(desk + u"-mimeapps.list"_s);
            if (!files.contains(candidate))
                files << candidate;
        }
        const QString baseCandidate = QDir(dir).filePath(u"mimeapps.list"_s);
        if (!files.contains(baseCandidate))
            files << baseCandidate;
    }
    return files;
}

bool desktopIdExistsInAppDirs(const QString& desktopId, const QStringList& appDirs, QHash<QString, bool>& cache) {
    auto it = cache.constFind(desktopId);
    if (it != cache.constEnd())
        return it.value();

    bool found = false;
    for (const QString& dir : appDirs) {
        if (QFileInfo::exists(QDir(dir).filePath(desktopId))) {
            found = true;
            break;
        }
        // Per XDG Desktop Entry spec, vendor dashes in desktop IDs can map to subdirectories.
        if (desktopId.contains(u'-')) {
            QString nested = desktopId;
            nested.replace(u'-', u'/');
            if (QFileInfo::exists(QDir(dir).filePath(nested))) {
                found = true;
                break;
            }
        }
    }
    cache.insert(desktopId, found);
    return found;
}

struct MimeAppsData {
    QHash<QString, QStringList> defaults;
    QHash<QString, QStringList> added;
    QHash<QString, QStringList> removed;
};

MimeAppsData parseMimeAppsFile(const QString& path) {
    MimeAppsData data;
    QFile f(path);
    if (!f.exists() || !f.open(QIODevice::ReadOnly | QIODevice::Text))
        return data;

    enum class Section { None, Default, Added, Removed };
    Section section = Section::None;

    while (!f.atEnd()) {
        const QString line = QString::fromUtf8(f.readLine()).trimmed();
        if (line.isEmpty() || line.startsWith(u'#') || line.startsWith(u';'))
            continue;
        if (line.startsWith(u'[') && line.endsWith(u']')) {
            const QString secName = line.mid(1, line.size() - 2).trimmed();
            if (secName == u"Default Applications"_s)
                section = Section::Default;
            else if (secName == u"Added Associations"_s)
                section = Section::Added;
            else if (secName == u"Removed Associations"_s)
                section = Section::Removed;
            else
                section = Section::None;
            continue;
        }
        if (section == Section::None)
            continue;

        const qsizetype eq = line.indexOf(u'=');
        if (eq <= 0)
            continue;
        const QString mime = line.left(eq).trimmed();
        const QString rhs = line.mid(eq + 1).trimmed();
        if (mime.isEmpty() || rhs.isEmpty())
            continue;

        QStringList ids;
        for (const QString& rawId : rhs.split(u';', Qt::SkipEmptyParts)) {
            const QString id = rawId.trimmed();
            if (!id.isEmpty())
                ids << id;
        }
        if (ids.isEmpty())
            continue;

        if (section == Section::Default)
            data.defaults[mime].append(ids);
        else if (section == Section::Added)
            data.added[mime].append(ids);
        else if (section == Section::Removed)
            data.removed[mime].append(ids);
    }
    return data;
}

QHash<QString, QStringList> parseMimeInfoCache(const QString& path) {
    QHash<QString, QStringList> out;
    QFile f(path);
    if (!f.exists() || !f.open(QIODevice::ReadOnly | QIODevice::Text))
        return out;

    bool inCache = false;
    while (!f.atEnd()) {
        const QString line = QString::fromUtf8(f.readLine()).trimmed();
        if (line.isEmpty() || line.startsWith(u'#'))
            continue;
        if (line.startsWith(u'[') && line.endsWith(u']')) {
            inCache = (line == u"[MIME Cache]"_s);
            continue;
        }
        if (!inCache)
            continue;
        const qsizetype eq = line.indexOf(u'=');
        if (eq <= 0)
            continue;
        const QString mime = line.left(eq).trimmed();
        const QString rhs = line.mid(eq + 1).trimmed();
        if (mime.isEmpty() || rhs.isEmpty())
            continue;
        QStringList ids;
        for (const QString& rawId : rhs.split(u';', Qt::SkipEmptyParts)) {
            const QString id = rawId.trimmed();
            if (!id.isEmpty())
                ids << id;
        }
        if (!ids.isEmpty())
            out[mime].append(ids);
    }
    return out;
}

bool isSafeIanaTimezone(const QString& tz) {
    if (tz.isEmpty() || tz.size() > 64 || tz.startsWith(u'/') || tz.endsWith(u'/') || tz.contains(u".."))
        return false;
    for (const QChar ch : tz) {
        const ushort u = ch.unicode();
        const bool ok = (u >= 'A' && u <= 'Z')
            || (u >= 'a' && u <= 'z')
            || (u >= '0' && u <= '9')
            || u == '/' || u == '_' || u == '-' || u == '+';
        if (!ok)
            return false;
    }
    return true;
}

QString normalizeHexColor(const QVariant& value, const QString& fallback) {
    const QString raw = value.toString();
    QString hex;
    hex.reserve(6);
    for (const QChar ch : raw) {
        const ushort u = ch.unicode();
        const bool isHex = (u >= '0' && u <= '9')
            || (u >= 'a' && u <= 'f')
            || (u >= 'A' && u <= 'F');
        if (isHex) {
            hex.append(ch.toLower());
            if (hex.size() == 6)
                return u'#' + hex;
        }
    }
    return fallback;
}

bool writeTextAtomically(const QString& path, const QString& content) {
    const QFileInfo fi(path);
    if (!QDir().mkpath(fi.absolutePath()))
        return false;
    QSaveFile save(path);
    if (!save.open(QIODevice::WriteOnly | QIODevice::Text))
        return false;
    const QByteArray bytes = content.toUtf8();
    if (save.write(bytes) != bytes.size()) {
        save.cancelWriting();
        return false;
    }
    return save.commit();
}
} // namespace

VeyraServices::VeyraServices(QObject* parent)
    : QObject(parent)
    , m_systemTimezone(QString::fromUtf8(QTimeZone::systemTimeZoneId())) {
    auto bus = QDBusConnection::sessionBus();
    if (bus.isConnected()) {
        bus.connect(
            QString::fromLatin1(kBusName),
            QString::fromLatin1(kConfigPath),
            QString::fromLatin1(kConfigIface),
            u"ConfigChanged"_s,
            this,
            SLOT(onDbusConfigChanged(QStringList, QString)));

        bus.connect(
            QString::fromLatin1(kBusName),
            QString::fromLatin1(kConfigPath),
            QString::fromLatin1(kConfigIface),
            u"EffectiveStateChanged"_s,
            this,
            SLOT(onDbusEffectiveStateChanged(QString)));

        bus.connect(
            QString::fromLatin1(kBusName),
            QString::fromLatin1(kClipboardPath),
            QString::fromLatin1(kClipboardIface),
            u"HistoryChanged"_s,
            this,
            SLOT(onDbusClipboardHistoryChanged(QString)));

        bus.connect(
            u"org.freedesktop.DBus"_s,
            u"/org/freedesktop/DBus"_s,
            u"org.freedesktop.DBus"_s,
            u"NameOwnerChanged"_s,
            this,
            SLOT(onDbusNameOwnerChanged(QString, QString, QString)));
    }

    auto sysBus = QDBusConnection::systemBus();
    if (sysBus.isConnected()) {
        sysBus.connect(
            QString::fromLatin1(kTimedateBusName),
            QString::fromLatin1(kTimedatePath),
            QString::fromLatin1(kDbusPropsIface),
            u"PropertiesChanged"_s,
            this,
            SLOT(onTimedatePropertiesChanged(QString, QVariantMap, QStringList)));

        sysBus.connect(
            QString::fromLatin1(kBluezBusName),
            u"/"_s,
            QString::fromLatin1(kDbusObjectManagerIface),
            u"InterfacesAdded"_s,
            this,
            SLOT(onBluezTopologyChanged()));

        sysBus.connect(
            QString::fromLatin1(kBluezBusName),
            u"/"_s,
            QString::fromLatin1(kDbusObjectManagerIface),
            u"InterfacesRemoved"_s,
            this,
            SLOT(onBluezTopologyChanged()));

        sysBus.connect(
            QString::fromLatin1(kBluezBusName),
            QString(),
            QString::fromLatin1(kDbusPropsIface),
            u"PropertiesChanged"_s,
            this,
            SLOT(onBluezPropertiesChanged(QString, QVariantMap, QStringList)));
    }

    refresh();
    refreshTimezone();
    refreshBluetoothAdapters();
}

void VeyraServices::setAvailable(bool available) {
    if (m_available == available)
        return;
    m_available = available;
    emit availableChanged();
}

void VeyraServices::setConfig(const QVariantMap& next) {
    if (m_config == next)
        return;
    m_config = next;
    ++m_revision;
    emit configChanged();
}

void VeyraServices::setEffectiveState(const QVariantMap& next) {
    if (m_effectiveState == next)
        return;
    m_effectiveState = next;
    emit effectiveStateChanged();
}

void VeyraServices::setClipboardHistory(const QVariantList& next) {
    if (m_clipboardHistory == next)
        return;
    m_clipboardHistory = next;
    emit clipboardHistoryChanged();
}

QString VeyraServices::variantToJsonString(const QVariant& value) {
    if (!value.isValid() || value.isNull() || value.metaType().id() == QMetaType::Nullptr) {
        return u"null"_s;
    }
    switch (value.metaType().id()) {
    case QMetaType::Bool:
        return value.toBool() ? u"true"_s : u"false"_s;
    case QMetaType::Int:
    case QMetaType::LongLong:
    case QMetaType::UInt:
    case QMetaType::ULongLong:
        return QString::number(value.toLongLong());
    case QMetaType::Float:
    case QMetaType::Double:
        return QString::number(value.toDouble(), 'g', 12);
    case QMetaType::QString: {
        const QByteArray arr = QJsonDocument(QJsonArray{ value.toString() }).toJson(QJsonDocument::Compact);
        return QString::fromUtf8(arr.mid(1, arr.size() - 2));
    }
    default: {
        const QJsonDocument doc = QJsonDocument::fromVariant(value);
        if (!doc.isNull())
            return QString::fromUtf8(doc.toJson(QJsonDocument::Compact));
        const QByteArray arr = QJsonDocument(QJsonArray{ value.toString() }).toJson(QJsonDocument::Compact);
        return QString::fromUtf8(arr.mid(1, arr.size() - 2));
    }
    }
}

QVariantMap VeyraServices::parseJsonMap(const QString& raw, bool* ok) {
    QJsonParseError err{};
    const QJsonDocument doc = QJsonDocument::fromJson(raw.toUtf8(), &err);
    if (err.error != QJsonParseError::NoError || !doc.isObject()) {
        if (ok)
            *ok = false;
        return {};
    }
    if (ok)
        *ok = true;
    return doc.object().toVariantMap();
}

QVariantList VeyraServices::parseJsonArray(const QString& raw, bool* ok) {
    QJsonParseError err{};
    const QJsonDocument doc = QJsonDocument::fromJson(raw.toUtf8(), &err);
    if (err.error != QJsonParseError::NoError || !doc.isArray()) {
        if (ok)
            *ok = false;
        return {};
    }
    if (ok)
        *ok = true;
    return doc.array().toVariantList();
}

void VeyraServices::refresh() {
    auto bus = QDBusConnection::sessionBus();
    if (!bus.isConnected()) {
        setAvailable(false);
        return;
    }

    QDBusInterface iface(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kConfigPath),
        QString::fromLatin1(kConfigIface),
        bus);
    if (!iface.isValid()) {
        setAvailable(false);
        return;
    }

    QDBusReply<QString> reply = iface.call(u"GetConfigJson"_s);
    if (!reply.isValid()) {
        setAvailable(false);
        return;
    }

    bool ok = false;
    const QVariantMap parsed = parseJsonMap(reply.value(), &ok);
    if (!ok) {
        setAvailable(false);
        return;
    }

    setAvailable(true);
    setConfig(parsed);

    QDBusReply<QString> effReply = iface.call(u"GetEffectiveStateJson"_s);
    if (effReply.isValid()) {
        bool effOk = false;
        const QVariantMap effParsed = parseJsonMap(effReply.value(), &effOk);
        if (effOk)
            setEffectiveState(effParsed);
    }

    refreshClipboardHistory();
    refreshBluetoothAdapters();
}

void VeyraServices::refreshClipboardHistory() {
    auto bus = QDBusConnection::sessionBus();
    if (!bus.isConnected())
        return;

    QDBusMessage msg = QDBusMessage::createMethodCall(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kClipboardPath),
        QString::fromLatin1(kClipboardIface),
        u"GetHistoryJson"_s);

    QDBusPendingCall pending = bus.asyncCall(msg);
    auto* watcher = new QDBusPendingCallWatcher(pending, this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this, [this](QDBusPendingCallWatcher* w) {
        QDBusPendingReply<QString> reply = *w;
        w->deleteLater();
        if (reply.isError())
            return;
        bool ok = false;
        const QVariantList arr = parseJsonArray(reply.value(), &ok);
        if (ok)
            setClipboardHistory(arr);
    });
}

bool VeyraServices::copyClipboardEntry(const QString& id) {
    auto bus = QDBusConnection::sessionBus();
    if (!bus.isConnected() || id.trimmed().isEmpty())
        return false;

    QDBusInterface iface(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kClipboardPath),
        QString::fromLatin1(kClipboardIface),
        bus);
    if (!iface.isValid())
        return false;

    QDBusReply<QString> reply = iface.call(u"CopyEntry"_s, id);
    if (!reply.isValid())
        return false;

    bool ok = false;
    const QVariantMap map = parseJsonMap(reply.value(), &ok);
    if (!ok)
        return false;
    if (map.contains(u"history_json"_s)) {
        bool arrOk = false;
        const QVariantList arr = parseJsonArray(map.value(u"history_json"_s).toString(), &arrOk);
        if (arrOk)
            setClipboardHistory(arr);
    }
    return map.value(u"ok"_s).toBool();
}

bool VeyraServices::setClipboardEntryPinned(const QString& id, bool pinned) {
    auto bus = QDBusConnection::sessionBus();
    if (!bus.isConnected() || id.trimmed().isEmpty())
        return false;

    QDBusInterface iface(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kClipboardPath),
        QString::fromLatin1(kClipboardIface),
        bus);
    if (!iface.isValid())
        return false;

    QDBusReply<QString> reply = iface.call(u"SetPinned"_s, id, pinned);
    if (!reply.isValid())
        return false;

    bool ok = false;
    const QVariantMap map = parseJsonMap(reply.value(), &ok);
    if (!ok)
        return false;
    if (map.contains(u"history_json"_s)) {
        bool arrOk = false;
        const QVariantList arr = parseJsonArray(map.value(u"history_json"_s).toString(), &arrOk);
        if (arrOk)
            setClipboardHistory(arr);
    }
    return map.value(u"ok"_s).toBool();
}

bool VeyraServices::deleteClipboardEntry(const QString& id) {
    auto bus = QDBusConnection::sessionBus();
    if (!bus.isConnected() || id.trimmed().isEmpty())
        return false;

    QDBusInterface iface(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kClipboardPath),
        QString::fromLatin1(kClipboardIface),
        bus);
    if (!iface.isValid())
        return false;

    QDBusReply<QString> reply = iface.call(u"DeleteEntry"_s, id);
    if (!reply.isValid())
        return false;

    bool ok = false;
    const QVariantMap map = parseJsonMap(reply.value(), &ok);
    if (!ok)
        return false;
    if (map.contains(u"history_json"_s)) {
        bool arrOk = false;
        const QVariantList arr = parseJsonArray(map.value(u"history_json"_s).toString(), &arrOk);
        if (arrOk)
            setClipboardHistory(arr);
    }
    return map.value(u"ok"_s).toBool();
}

bool VeyraServices::clearClipboardHistory(bool keepPinned) {
    auto bus = QDBusConnection::sessionBus();
    if (!bus.isConnected())
        return false;

    QDBusInterface iface(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kClipboardPath),
        QString::fromLatin1(kClipboardIface),
        bus);
    if (!iface.isValid())
        return false;

    QDBusReply<QString> reply = iface.call(u"ClearHistory"_s, keepPinned);
    if (!reply.isValid())
        return false;

    bool ok = false;
    const QVariantMap map = parseJsonMap(reply.value(), &ok);
    if (!ok)
        return false;
    if (map.contains(u"history_json"_s)) {
        bool arrOk = false;
        const QVariantList arr = parseJsonArray(map.value(u"history_json"_s).toString(), &arrOk);
        if (arrOk)
            setClipboardHistory(arr);
    }
    return map.value(u"ok"_s).toBool();
}

QVariant VeyraServices::valueAt(const QString& dotPath, const QVariant& fallback) const {
    const QStringList parts = dotPath.split(u'.', Qt::SkipEmptyParts);
    if (parts.isEmpty())
        return fallback;

    QVariant current = m_config;
    for (const QString& seg : parts) {
        if (current.metaType().id() != QMetaType::QVariantMap)
            return fallback;
        const QVariantMap map = current.toMap();
        if (!map.contains(seg))
            return fallback;
        current = map.value(seg);
    }
    return current.isValid() ? current : fallback;
}

bool VeyraServices::setValue(const QString& key, const QVariant& value) {
    auto bus = QDBusConnection::sessionBus();
    if (!bus.isConnected())
        return false;

    QDBusInterface iface(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kConfigPath),
        QString::fromLatin1(kConfigIface),
        bus);
    if (!iface.isValid()) {
        setAvailable(false);
        return false;
    }

    QDBusReply<QString> reply = iface.call(u"SetValue"_s, key, variantToJsonString(value));
    if (!reply.isValid())
        return false;

    bool ok = false;
    const QVariantMap map = parseJsonMap(reply.value(), &ok);
    if (!ok)
        return false;

    if (map.contains(u"applied"_s))
        setConfig(map.value(u"applied"_s).toMap());
    if (map.contains(u"effective"_s))
        setEffectiveState(map.value(u"effective"_s).toMap());
    setAvailable(true);
    return map.value(u"ok"_s).toBool();
}

bool VeyraServices::patchConfig(const QVariantMap& patch) {
    auto bus = QDBusConnection::sessionBus();
    if (!bus.isConnected())
        return false;

    QDBusInterface iface(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kConfigPath),
        QString::fromLatin1(kConfigIface),
        bus);
    if (!iface.isValid()) {
        setAvailable(false);
        return false;
    }

    const QString patchJson = QString::fromUtf8(
        QJsonDocument(QJsonObject::fromVariantMap(patch)).toJson(QJsonDocument::Compact));
    QDBusReply<QString> reply = iface.call(u"PatchConfigJson"_s, patchJson);
    if (!reply.isValid())
        return false;

    bool ok = false;
    const QVariantMap map = parseJsonMap(reply.value(), &ok);
    if (!ok)
        return false;

    if (map.contains(u"applied"_s))
        setConfig(map.value(u"applied"_s).toMap());
    if (map.contains(u"effective"_s))
        setEffectiveState(map.value(u"effective"_s).toMap());
    setAvailable(true);
    return map.value(u"ok"_s).toBool();
}

QVariantMap VeyraServices::previewDisplayConfig(const QVariantMap& patch) {
    QVariantMap result {
        { u"ok"_s, false },
        { u"token"_s, QString() },
        { u"error"_s, QString() }
    };
    auto bus = QDBusConnection::sessionBus();
    if (!bus.isConnected()) {
        result.insert(u"error"_s, u"Session D-Bus unavailable"_s);
        return result;
    }

    QDBusInterface iface(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kConfigPath),
        QString::fromLatin1(kConfigIface),
        bus);
    if (!iface.isValid()) {
        setAvailable(false);
        result.insert(u"error"_s, u"org.veyra.Services1 unavailable"_s);
        return result;
    }

    const QString patchJson = QString::fromUtf8(
        QJsonDocument(QJsonObject::fromVariantMap(patch)).toJson(QJsonDocument::Compact));
    QDBusReply<QString> reply = iface.call(u"PreviewDisplayConfig"_s, patchJson);
    if (!reply.isValid()) {
        result.insert(u"error"_s, reply.error().message());
        return result;
    }

    bool ok = false;
    const QVariantMap map = parseJsonMap(reply.value(), &ok);
    if (!ok) {
        result.insert(u"error"_s, u"Invalid JSON reply from veyra-services"_s);
        return result;
    }

    if (map.contains(u"applied"_s))
        setConfig(map.value(u"applied"_s).toMap());
    if (map.contains(u"effective"_s))
        setEffectiveState(map.value(u"effective"_s).toMap());
    setAvailable(true);
    result.insert(u"ok"_s, map.value(u"ok"_s).toBool());
    result.insert(u"token"_s, map.value(u"token"_s).toString());
    result.insert(u"error"_s, map.value(u"error"_s).toString());
    return result;
}

bool VeyraServices::confirmDisplayConfig(const QString& token) {
    auto bus = QDBusConnection::sessionBus();
    if (!bus.isConnected())
        return false;

    QDBusInterface iface(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kConfigPath),
        QString::fromLatin1(kConfigIface),
        bus);
    if (!iface.isValid()) {
        setAvailable(false);
        return false;
    }

    QDBusReply<QString> reply = iface.call(u"ConfirmDisplayConfig"_s, token);
    if (!reply.isValid())
        return false;

    bool ok = false;
    const QVariantMap map = parseJsonMap(reply.value(), &ok);
    if (!ok)
        return false;

    if (map.contains(u"applied"_s))
        setConfig(map.value(u"applied"_s).toMap());
    if (map.contains(u"effective"_s))
        setEffectiveState(map.value(u"effective"_s).toMap());
    setAvailable(true);
    return map.value(u"ok"_s).toBool();
}

bool VeyraServices::revertDisplayConfig() {
    auto bus = QDBusConnection::sessionBus();
    if (!bus.isConnected())
        return false;

    QDBusInterface iface(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kConfigPath),
        QString::fromLatin1(kConfigIface),
        bus);
    if (!iface.isValid()) {
        setAvailable(false);
        return false;
    }

    QDBusReply<QString> reply = iface.call(u"RevertDisplayConfig"_s);
    if (!reply.isValid())
        return false;

    bool ok = false;
    const QVariantMap map = parseJsonMap(reply.value(), &ok);
    if (!ok)
        return false;

    if (map.contains(u"applied"_s))
        setConfig(map.value(u"applied"_s).toMap());
    if (map.contains(u"effective"_s))
        setEffectiveState(map.value(u"effective"_s).toMap());
    setAvailable(true);
    return map.value(u"ok"_s).toBool();
}

QVariantMap VeyraServices::callSystemMethod(const QString& method, const QVariantList& args) {
    QVariantMap result {
        { u"ok"_s, false },
        { u"error"_s, QString() }
    };
    auto bus = QDBusConnection::sessionBus();
    if (!bus.isConnected()) {
        result.insert(u"error"_s, u"Session D-Bus unavailable"_s);
        return result;
    }

    QDBusInterface iface(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kSystemPath),
        QString::fromLatin1(kSystemIface),
        bus);
    if (!iface.isValid()) {
        setAvailable(false);
        result.insert(u"error"_s, u"org.veyra.Services1 unavailable"_s);
        return result;
    }

    QDBusReply<QString> reply = iface.callWithArgumentList(QDBus::Block, method, args);
    if (!reply.isValid()) {
        result.insert(u"error"_s, reply.error().message());
        return result;
    }

    bool ok = false;
    const QVariantMap map = parseJsonMap(reply.value(), &ok);
    if (!ok) {
        result.insert(u"error"_s, u"Invalid JSON reply from veyra-services"_s);
        return result;
    }

    setAvailable(true);
    if (map.value(u"ok"_s).toBool())
        refresh();
    return map;
}

QVariantMap VeyraServices::createVirtualOutput(const QString& name, int width, int height, int refreshMhz, double scale, bool exclusive) {
    return callSystemMethod(u"CreateVirtualOutput"_s, { name, width, height, refreshMhz, scale, exclusive });
}

QVariantMap VeyraServices::destroyVirtualOutput(const QString& name) {
    return callSystemMethod(u"DestroyVirtualOutput"_s, { name });
}

QVariantMap VeyraServices::setRemoteConfig(int physicalDpmsOff, int allowLockScreen) {
    return callSystemMethod(u"SetRemoteConfig"_s, { physicalDpmsOff, allowLockScreen });
}

bool VeyraServices::openSettings(const QString& page) {
    const QString bin = resolveSettingsBinary();
    if (bin.isEmpty())
        return false;

    QStringList args;
    const QString clean = page.trimmed().toLower();
    if (!clean.isEmpty()) {
        args << u"--page"_s << clean;
    }
    return QProcess::startDetached(bin, args);
}

QVariantMap VeyraServices::queryDefaultApps(const QStringList& mimeTypes) const {
    QStringList cleanMimes;
    cleanMimes.reserve(mimeTypes.size());
    for (const QString& raw : mimeTypes) {
        const QString m = raw.trimmed();
        if (!m.isEmpty() && !cleanMimes.contains(m))
            cleanMimes << m;
    }

    QVariantMap result;
    if (cleanMimes.isEmpty())
        return result;

    const QStringList mimeFiles = orderedMimeAppsFiles();
    const QStringList appDirs = xdgApplicationDirs();
    QList<MimeAppsData> parsedFiles;
    parsedFiles.reserve(mimeFiles.size());
    for (const QString& filePath : mimeFiles) {
        if (QFileInfo::exists(filePath))
            parsedFiles.append(parseMimeAppsFile(filePath));
    }

    QHash<QString, bool> existsCache;
    QStringList unresolved;

    for (const QString& mime : cleanMimes) {
        QSet<QString> removed;
        QString resolved;
        QString unverifiedDefaultFallback;

        for (const MimeAppsData& fileData : parsedFiles) {
            const QStringList defIds = fileData.defaults.value(mime);
            for (const QString& id : defIds) {
                if (removed.contains(id))
                    continue;
                if (desktopIdExistsInAppDirs(id, appDirs, existsCache)) {
                    resolved = id;
                    break;
                }
                if (unverifiedDefaultFallback.isEmpty())
                    unverifiedDefaultFallback = id;
            }
            if (!resolved.isEmpty())
                break;

            const QStringList remIds = fileData.removed.value(mime);
            for (const QString& id : remIds)
                removed.insert(id);
        }

        if (resolved.isEmpty() && !unverifiedDefaultFallback.isEmpty())
            resolved = unverifiedDefaultFallback;

        if (resolved.isEmpty()) {
            QSet<QString> removedInAdded;
            for (const MimeAppsData& fileData : parsedFiles) {
                const QStringList addIds = fileData.added.value(mime);
                for (const QString& id : addIds) {
                    if (removedInAdded.contains(id))
                        continue;
                    if (desktopIdExistsInAppDirs(id, appDirs, existsCache)) {
                        resolved = id;
                        break;
                    }
                }
                if (!resolved.isEmpty())
                    break;
                const QStringList remIds = fileData.removed.value(mime);
                for (const QString& id : remIds)
                    removedInAdded.insert(id);
            }
        }

        if (!resolved.isEmpty())
            result.insert(mime, resolved);
        else
            unresolved << mime;
    }

    if (!unresolved.isEmpty()) {
        QList<QHash<QString, QStringList>> caches;
        for (const QString& dir : appDirs) {
            const QString cachePath = QDir(dir).filePath(u"mimeinfo.cache"_s);
            if (QFileInfo::exists(cachePath))
                caches.append(parseMimeInfoCache(cachePath));
        }
        for (const QString& mime : unresolved) {
            QString resolved;
            for (const auto& cacheMap : caches) {
                const QStringList ids = cacheMap.value(mime);
                for (const QString& id : ids) {
                    if (desktopIdExistsInAppDirs(id, appDirs, existsCache)) {
                        resolved = id;
                        break;
                    }
                }
                if (!resolved.isEmpty())
                    break;
            }
            result.insert(mime, resolved);
        }
    }

    return result;
}

QString VeyraServices::queryDefaultApp(const QString& mimeType) const {
    const QString clean = mimeType.trimmed();
    if (clean.isEmpty())
        return {};
    return queryDefaultApps({ clean }).value(clean).toString();
}

bool VeyraServices::setDefaultAppForMimes(const QString& desktopId, const QStringList& mimeTypes) {
    const QString cleanId = desktopId.trimmed();
    if (cleanId.isEmpty() || mimeTypes.isEmpty())
        return false;

    QStringList mimes;
    mimes.reserve(mimeTypes.size());
    for (const QString& mime : mimeTypes) {
        const QString m = mime.trimmed();
        if (!m.isEmpty() && !mimes.contains(m))
            mimes << m;
    }
    if (mimes.isEmpty())
        return false;

    const QString configDir = xdgConfigHome();
    QDir().mkpath(configDir);
    const QString mimeAppsPath = QDir(configDir).filePath(u"mimeapps.list"_s);

    QStringList lines;
    {
        QFile existing(mimeAppsPath);
        if (existing.exists()) {
            if (!existing.open(QIODevice::ReadOnly | QIODevice::Text))
                return false;
            const QString content = QString::fromUtf8(existing.readAll());
            lines = content.split(u'\n');
            if (!lines.isEmpty() && lines.last().isEmpty())
                lines.removeLast();
        }
    }

    const QSet<QString> targetSet(mimes.cbegin(), mimes.cend());
    QSet<QString> writtenMimes;
    QStringList outLines;
    outLines.reserve(lines.size() + mimes.size() + 2);

    bool hasDefaultSection = false;
    bool inDefaultSection = false;

    auto appendMissingTargets = [&]() {
        for (const QString& m : mimes) {
            if (!writtenMimes.contains(m)) {
                outLines << QString(m + u'=' + cleanId + u';');
                writtenMimes.insert(m);
            }
        }
    };

    for (const QString& rawLine : lines) {
        const QString trimmed = rawLine.trimmed();
        if (trimmed.startsWith(u'[') && trimmed.endsWith(u']')) {
            if (inDefaultSection)
                appendMissingTargets();
            inDefaultSection = (trimmed == u"[Default Applications]"_s);
            if (inDefaultSection)
                hasDefaultSection = true;
            outLines << rawLine;
            continue;
        }

        if (inDefaultSection && !trimmed.isEmpty() && !trimmed.startsWith(u'#') && !trimmed.startsWith(u';')) {
            const qsizetype eq = trimmed.indexOf(u'=');
            if (eq > 0) {
                const QString key = trimmed.left(eq).trimmed();
                if (targetSet.contains(key)) {
                    if (!writtenMimes.contains(key)) {
                        outLines << QString(key + u'=' + cleanId + u';');
                        writtenMimes.insert(key);
                    }
                    continue;
                }
            }
        }
        outLines << rawLine;
    }

    if (inDefaultSection) {
        appendMissingTargets();
    } else if (!hasDefaultSection) {
        if (!outLines.isEmpty() && !outLines.last().isEmpty())
            outLines << QString();
        outLines << u"[Default Applications]"_s;
        appendMissingTargets();
    }

    QSaveFile save(mimeAppsPath);
    if (!save.open(QIODevice::WriteOnly | QIODevice::Text))
        return false;
    const QByteArray payload = (outLines.join(u'\n') + u'\n').toUtf8();
    if (save.write(payload) != payload.size()) {
        save.cancelWriting();
        return false;
    }
    return save.commit();
}

void VeyraServices::setSystemTimezoneValue(const QString& tz) {
    const QString clean = tz.trimmed();
    ::tzset();
    if (clean.isEmpty() || m_systemTimezone == clean)
        return;
    m_systemTimezone = clean;
    emit systemTimezoneChanged();
}

void VeyraServices::refreshTimezone() {
    auto sysBus = QDBusConnection::systemBus();
    if (!sysBus.isConnected()) {
        setSystemTimezoneValue(QString::fromUtf8(QTimeZone::systemTimeZoneId()));
        return;
    }

    QDBusMessage msg = QDBusMessage::createMethodCall(
        QString::fromLatin1(kTimedateBusName),
        QString::fromLatin1(kTimedatePath),
        QString::fromLatin1(kDbusPropsIface),
        u"Get"_s);
    msg << QString::fromLatin1(kTimedateIface) << u"Timezone"_s;

    QDBusPendingCall pending = sysBus.asyncCall(msg);
    auto* watcher = new QDBusPendingCallWatcher(pending, this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this, [this](QDBusPendingCallWatcher* w) {
        QDBusPendingReply<QDBusVariant> reply = *w;
        w->deleteLater();
        if (reply.isError()) {
            setSystemTimezoneValue(QString::fromUtf8(QTimeZone::systemTimeZoneId()));
            return;
        }
        const QString tz = reply.value().variant().toString().trimmed();
        if (!tz.isEmpty())
            setSystemTimezoneValue(tz);
    });
}

bool VeyraServices::setSystemTimezone(const QString& ianaTimezone) {
    const QString clean = ianaTimezone.trimmed();
    if (!isSafeIanaTimezone(clean)) {
        emit timezoneChangeFinished(false, u"Invalid timezone identifier"_s);
        return false;
    }

    auto sysBus = QDBusConnection::systemBus();
    if (!sysBus.isConnected()) {
        emit timezoneChangeFinished(false, u"System D-Bus unavailable"_s);
        return false;
    }

    QDBusMessage msg = QDBusMessage::createMethodCall(
        QString::fromLatin1(kTimedateBusName),
        QString::fromLatin1(kTimedatePath),
        QString::fromLatin1(kTimedateIface),
        u"SetTimezone"_s);
    msg << clean << true;

    QDBusPendingCall pending = sysBus.asyncCall(msg);
    auto* watcher = new QDBusPendingCallWatcher(pending, this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this, [this, clean](QDBusPendingCallWatcher* w) {
        QDBusPendingReply<> reply = *w;
        w->deleteLater();
        if (reply.isError()) {
            emit timezoneChangeFinished(false, reply.error().message());
            return;
        }
        ::tzset();
        setSystemTimezoneValue(clean);
        refreshTimezone();
        emit timezoneChangeFinished(true, QString());
    });
    return true;
}

QString VeyraServices::formatDateTimeInTimezone(
    const QDateTime& dt,
    const QString& localeName,
    const QString& format) const {
    const QDateTime validDt = dt.isValid() ? dt : QDateTime::currentDateTimeUtc();
    const QTimeZone tz(m_systemTimezone.toUtf8());
    const QDateTime zoned = tz.isValid() ? validDt.toTimeZone(tz) : validDt.toLocalTime();
    const QString cleanLocale = localeName.trimmed();
    const QLocale loc = cleanLocale.isEmpty() ? QLocale::system() : QLocale(cleanLocale);
    return loc.toString(zoned, format);
}

void VeyraServices::onTimedatePropertiesChanged(
    const QString& interfaceName,
    const QVariantMap& changedProps,
    const QStringList& invalidated) {
    if (interfaceName != QString::fromLatin1(kTimedateIface))
        return;
    if (changedProps.contains(u"Timezone"_s)) {
        setSystemTimezoneValue(changedProps.value(u"Timezone"_s).toString());
    } else if (invalidated.contains(u"Timezone"_s)) {
        refreshTimezone();
    }
}

void VeyraServices::onDbusConfigChanged(const QStringList& changedKeys, const QString& configJson) {
    bool ok = false;
    const QVariantMap parsed = parseJsonMap(configJson, &ok);
    if (ok) {
        setAvailable(true);
        setConfig(parsed);
        if (changedKeys.contains(u"services.bluetooth_adapter"_s))
            refreshBluetoothAdapters();
    }
}

void VeyraServices::onBluezTopologyChanged() {
    refreshBluetoothAdapters();
}

void VeyraServices::onBluezPropertiesChanged(
    const QString& interfaceName,
    const QVariantMap& changedProps,
    const QStringList&) {
    if (interfaceName != QString::fromLatin1(kBluezAdapterIface))
        return;
    if (changedProps.contains(u"Powered"_s)
        || changedProps.contains(u"Pairable"_s)
        || changedProps.contains(u"Connectable"_s)
        || changedProps.contains(u"Alias"_s)) {
        refreshBluetoothAdapters();
    }
}

void VeyraServices::applyBluetoothAdaptersPayload(const QVariantMap& payload) {
    if (!payload.contains(u"adapters"_s))
        return;
    const QVariantList nextAdapters = payload.value(u"adapters"_s).toList();
    const QString nextActive = payload.value(u"active_adapter_path"_s).toString();
    const QString nextConfigured = payload.value(u"configured_adapter"_s).toString();
    if (m_bluetoothAdapters == nextAdapters
        && m_activeBluetoothAdapterPath == nextActive
        && m_configuredBluetoothAdapter == nextConfigured) {
        return;
    }
    m_bluetoothAdapters = nextAdapters;
    m_activeBluetoothAdapterPath = nextActive;
    m_configuredBluetoothAdapter = nextConfigured;
    emit bluetoothAdaptersChanged();
}

void VeyraServices::setBusyBluetoothDevicePath(const QString& path) {
    if (m_busyBluetoothDevicePath == path)
        return;
    m_busyBluetoothDevicePath = path;
    emit busyBluetoothDevicePathChanged();
}

void VeyraServices::refreshBluetoothAdapters() {
    auto bus = QDBusConnection::sessionBus();
    if (!bus.isConnected())
        return;

    QDBusMessage msg = QDBusMessage::createMethodCall(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kSystemPath),
        QString::fromLatin1(kSystemIface),
        u"GetBluetoothAdaptersJson"_s);

    QDBusPendingCall pending = bus.asyncCall(msg, 8000);
    auto* watcher = new QDBusPendingCallWatcher(pending, this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this, [this](QDBusPendingCallWatcher* w) {
        QDBusPendingReply<QString> reply = *w;
        w->deleteLater();
        if (reply.isError())
            return;
        bool ok = false;
        const QVariantMap map = parseJsonMap(reply.value(), &ok);
        if (ok)
            applyBluetoothAdaptersPayload(map);
    });
}

void VeyraServices::setBluetoothPower(bool enabled) {
    auto bus = QDBusConnection::sessionBus();
    if (!bus.isConnected()) {
        emit bluetoothActionFinished(QString(), u"power"_s, false, u"Session D-Bus unavailable"_s);
        return;
    }

    QDBusMessage msg = QDBusMessage::createMethodCall(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kSystemPath),
        QString::fromLatin1(kSystemIface),
        u"SetBluetoothEnabled"_s);
    msg << enabled;

    QDBusPendingCall pending = bus.asyncCall(msg, 12000);
    auto* watcher = new QDBusPendingCallWatcher(pending, this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this, [this](QDBusPendingCallWatcher* w) {
        QDBusPendingReply<QString> reply = *w;
        w->deleteLater();
        if (reply.isError()) {
            emit bluetoothActionFinished(QString(), u"power"_s, false, reply.error().message());
            return;
        }
        bool ok = false;
        const QVariantMap map = parseJsonMap(reply.value(), &ok);
        if (!ok) {
            emit bluetoothActionFinished(QString(), u"power"_s, false, u"Invalid reply from veyra-services"_s);
            return;
        }
        if (map.contains(u"bluetooth"_s))
            applyBluetoothAdaptersPayload(map.value(u"bluetooth"_s).toMap());
        else
            refreshBluetoothAdapters();
        emit bluetoothActionFinished(
            QString(),
            u"power"_s,
            map.value(u"ok"_s).toBool(),
            map.value(u"error"_s).toString());
    });
}

void VeyraServices::selectBluetoothAdapter(const QString& address) {
    auto bus = QDBusConnection::sessionBus();
    if (!bus.isConnected()) {
        emit bluetoothActionFinished(address, u"select"_s, false, u"Session D-Bus unavailable"_s);
        return;
    }

    QDBusMessage msg = QDBusMessage::createMethodCall(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kSystemPath),
        QString::fromLatin1(kSystemIface),
        u"SelectBluetoothAdapter"_s);
    msg << address;

    QDBusPendingCall pending = bus.asyncCall(msg, 12000);
    auto* watcher = new QDBusPendingCallWatcher(pending, this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this, [this, address](QDBusPendingCallWatcher* w) {
        QDBusPendingReply<QString> reply = *w;
        w->deleteLater();
        if (reply.isError()) {
            emit bluetoothActionFinished(address, u"select"_s, false, reply.error().message());
            return;
        }
        bool ok = false;
        const QVariantMap map = parseJsonMap(reply.value(), &ok);
        if (!ok) {
            emit bluetoothActionFinished(address, u"select"_s, false, u"Invalid reply from veyra-services"_s);
            return;
        }
        applyBluetoothAdaptersPayload(map);
        emit bluetoothActionFinished(
            address,
            u"select"_s,
            map.value(u"ok"_s).toBool(),
            map.value(u"error"_s).toString());
    });
}

void VeyraServices::pairAndConnectBluetooth(const QString& devicePath) {
    if (devicePath.trimmed().isEmpty()) {
        emit bluetoothActionFinished(devicePath, u"pair"_s, false, u"Empty device path"_s);
        return;
    }
    auto bus = QDBusConnection::sessionBus();
    if (!bus.isConnected()) {
        emit bluetoothActionFinished(devicePath, u"pair"_s, false, u"Session D-Bus unavailable"_s);
        return;
    }

    setBusyBluetoothDevicePath(devicePath);

    QDBusMessage msg = QDBusMessage::createMethodCall(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kSystemPath),
        QString::fromLatin1(kSystemIface),
        u"PairAndConnectBluetoothDevice"_s);
    msg << devicePath;

    QDBusPendingCall pending = bus.asyncCall(msg, 45000);
    auto* watcher = new QDBusPendingCallWatcher(pending, this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this, [this, devicePath](QDBusPendingCallWatcher* w) {
        QDBusPendingReply<QString> reply = *w;
        w->deleteLater();
        if (m_busyBluetoothDevicePath == devicePath)
            setBusyBluetoothDevicePath(QString());
        if (reply.isError()) {
            emit bluetoothActionFinished(devicePath, u"pair"_s, false, reply.error().message());
            return;
        }
        bool ok = false;
        const QVariantMap map = parseJsonMap(reply.value(), &ok);
        if (!ok) {
            emit bluetoothActionFinished(devicePath, u"pair"_s, false, u"Invalid reply from veyra-services"_s);
            return;
        }
        if (map.contains(u"bluetooth"_s))
            applyBluetoothAdaptersPayload(map.value(u"bluetooth"_s).toMap());
        else
            refreshBluetoothAdapters();
        emit bluetoothActionFinished(
            devicePath,
            u"pair"_s,
            map.value(u"ok"_s).toBool(),
            map.value(u"error"_s).toString());
    });
}

void VeyraServices::connectBluetoothDevice(const QString& devicePath) {
    if (devicePath.trimmed().isEmpty()) {
        emit bluetoothActionFinished(devicePath, u"connect"_s, false, u"Empty device path"_s);
        return;
    }
    auto bus = QDBusConnection::sessionBus();
    if (!bus.isConnected()) {
        emit bluetoothActionFinished(devicePath, u"connect"_s, false, u"Session D-Bus unavailable"_s);
        return;
    }

    setBusyBluetoothDevicePath(devicePath);

    QDBusMessage msg = QDBusMessage::createMethodCall(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kSystemPath),
        QString::fromLatin1(kSystemIface),
        u"ConnectBluetoothDevice"_s);
    msg << devicePath;

    QDBusPendingCall pending = bus.asyncCall(msg, 25000);
    auto* watcher = new QDBusPendingCallWatcher(pending, this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this, [this, devicePath](QDBusPendingCallWatcher* w) {
        QDBusPendingReply<QString> reply = *w;
        w->deleteLater();
        if (m_busyBluetoothDevicePath == devicePath)
            setBusyBluetoothDevicePath(QString());
        if (reply.isError()) {
            emit bluetoothActionFinished(devicePath, u"connect"_s, false, reply.error().message());
            return;
        }
        bool ok = false;
        const QVariantMap map = parseJsonMap(reply.value(), &ok);
        if (!ok) {
            emit bluetoothActionFinished(devicePath, u"connect"_s, false, u"Invalid reply from veyra-services"_s);
            return;
        }
        if (map.contains(u"bluetooth"_s))
            applyBluetoothAdaptersPayload(map.value(u"bluetooth"_s).toMap());
        else
            refreshBluetoothAdapters();
        emit bluetoothActionFinished(
            devicePath,
            u"connect"_s,
            map.value(u"ok"_s).toBool(),
            map.value(u"error"_s).toString());
    });
}

void VeyraServices::onDbusEffectiveStateChanged(const QString& effectiveJson) {
    bool ok = false;
    const QVariantMap parsed = parseJsonMap(effectiveJson, &ok);
    if (ok) {
        setAvailable(true);
        setEffectiveState(parsed);
    }
}

void VeyraServices::onDbusClipboardHistoryChanged(const QString& historyJson) {
    bool ok = false;
    const QVariantList parsed = parseJsonArray(historyJson, &ok);
    if (ok)
        setClipboardHistory(parsed);
}

void VeyraServices::onDbusNameOwnerChanged(const QString& name, const QString&, const QString& newOwner) {
    if (name == QString::fromLatin1(kFcitxBusName)) {
        if (!newOwner.isEmpty() && m_fcitx5ThemeSynced)
            reloadFcitx5ClassicUi();
        return;
    }
    if (name != QString::fromLatin1(kBusName))
        return;
    if (newOwner.isEmpty()) {
        setAvailable(false);
    } else {
        refresh();
    }
}

void VeyraServices::reloadFcitx5ClassicUi() const {
    auto bus = QDBusConnection::sessionBus();
    if (!bus.isConnected() || !bus.interface()
        || !bus.interface()->isServiceRegistered(QString::fromLatin1(kFcitxBusName))) {
        return;
    }
    QDBusMessage msg = QDBusMessage::createMethodCall(
        QString::fromLatin1(kFcitxBusName),
        QString::fromLatin1(kFcitxControllerPath),
        QString::fromLatin1(kFcitxControllerIface),
        u"ReloadAddonConfig"_s);
    msg << u"classicui"_s;
    bus.asyncCall(msg);
}

bool VeyraServices::syncFcitx5Theme(const QString& mode, const QVariantMap& palette) {
    const bool isLight = mode.trimmed().compare(u"light"_s, Qt::CaseInsensitive) == 0;
    const QString panelBg = normalizeHexColor(
        palette.value(isLight ? u"surfaceContainerLowest"_s : u"surfaceContainerHigh"_s),
        isLight ? u"#ffffff"_s : u"#31282a"_s);
    const QString panelBorder = normalizeHexColor(
        palette.value(u"outlineVariant"_s),
        isLight ? u"#acb3ba"_s : u"#514347"_s);
    const QString textNormal = normalizeHexColor(
        palette.value(u"onSurface"_s),
        isLight ? u"#2d3339"_s : u"#efdfe2"_s);
    const QString textMuted = normalizeHexColor(
        palette.value(u"onSurfaceVariant"_s),
        isLight ? u"#596066"_s : u"#d5c2c6"_s);
    const QString accent = normalizeHexColor(
        palette.value(u"primary"_s),
        isLight ? u"#346484"_s : u"#ffb0ca"_s);
    const QString onAccent = normalizeHexColor(
        palette.value(u"onPrimary"_s),
        isLight ? u"#f5f9ff"_s : u"#541d34"_s);
    const QString panelOpacity = isLight ? u"0.97"_s : u"0.96"_s;
    const QString shadowOpacity = isLight ? u"0.16"_s : u"0.34"_s;

    const QString themeDir = QDir(xdgDataHome()).filePath(u"fcitx5/themes/veyra-monet"_s);
    if (!QDir().mkpath(themeDir))
        return false;

    const QString themeConf = QStringLiteral(
        "[Metadata]\n"
        "Name=Veyra Monet\n"
        "Name[zh_CN]=Veyra 莫奈\n"
        "Version=1\n"
        "Author=Veyra\n"
        "Description=Mellow-inspired Material You (Monet) theme for Veyra Desktop\n"
        "ScaleWithDPI=True\n"
        "\n"
        "[InputPanel]\n"
        "Font=Sans 11\n"
        "NormalColor=%1\n"
        "HighlightCandidateColor=%2\n"
        "HighlightColor=%3\n"
        "HighlightBackgroundColor=#00000000\n"
        "FullWidthHighlight=True\n"
        "PageButtonAlignment=Last Candidate\n"
        "\n"
        "[InputPanel/ShadowMargin]\n"
        "Left=8\n"
        "Right=8\n"
        "Top=6\n"
        "Bottom=10\n"
        "\n"
        "[InputPanel/Background]\n"
        "Image=panel.svg\n"
        "\n"
        "[InputPanel/Background/Margin]\n"
        "Left=22\n"
        "Right=22\n"
        "Top=20\n"
        "Bottom=24\n"
        "\n"
        "[InputPanel/ContentMargin]\n"
        "Left=12\n"
        "Right=12\n"
        "Top=14\n"
        "Bottom=18\n"
        "\n"
        "[InputPanel/TextMargin]\n"
        "Left=10\n"
        "Right=10\n"
        "Top=6\n"
        "Bottom=6\n"
        "\n"
        "[InputPanel/Highlight]\n"
        "Image=highlight.svg\n"
        "\n"
        "[InputPanel/Highlight/Margin]\n"
        "Left=8\n"
        "Right=8\n"
        "Top=8\n"
        "Bottom=8\n"
        "\n"
        "[InputPanel/PrevPage]\n"
        "Image=prev.svg\n"
        "\n"
        "[InputPanel/PrevPage/ClickMargin]\n"
        "Left=5\n"
        "Right=5\n"
        "Top=4\n"
        "Bottom=4\n"
        "\n"
        "[InputPanel/NextPage]\n"
        "Image=next.svg\n"
        "\n"
        "[InputPanel/NextPage/ClickMargin]\n"
        "Left=5\n"
        "Right=5\n"
        "Top=4\n"
        "Bottom=4\n"
        "\n"
        "[Menu]\n"
        "Font=Sans 11\n"
        "NormalColor=%1\n"
        "HighlightCandidateColor=%2\n"
        "\n"
        "[Menu/Background]\n"
        "Image=panel.svg\n"
        "\n"
        "[Menu/Background/Margin]\n"
        "Left=22\n"
        "Right=22\n"
        "Top=20\n"
        "Bottom=24\n"
        "\n"
        "[Menu/ContentMargin]\n"
        "Left=12\n"
        "Right=12\n"
        "Top=14\n"
        "Bottom=18\n"
        "\n"
        "[Menu/CheckBox]\n"
        "Image=radio.svg\n"
        "\n"
        "[Menu/SubMenu]\n"
        "Image=arrow.svg\n"
        "\n"
        "[Menu/Highlight]\n"
        "Image=highlight.svg\n"
        "\n"
        "[Menu/Highlight/Margin]\n"
        "Left=8\n"
        "Right=8\n"
        "Top=8\n"
        "Bottom=8\n"
        "\n"
        "[Menu/Separator]\n"
        "Color=%4\n"
        "\n"
        "[Menu/TextMargin]\n"
        "Left=10\n"
        "Right=10\n"
        "Top=6\n"
        "Bottom=6\n")
                                  .arg(textNormal, onAccent, accent, panelBorder);

    const QString panelSvg = QStringLiteral(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"64\" height=\"64\" viewBox=\"0 0 64 64\">\n"
        "  <defs>\n"
        "    <filter id=\"panelShadow\" x=\"-30%\" y=\"-30%\" width=\"160%\" height=\"160%\">\n"
        "      <feGaussianBlur in=\"SourceAlpha\" stdDeviation=\"3.2\"/>\n"
        "      <feOffset dx=\"0\" dy=\"2\"/>\n"
        "      <feComponentTransfer>\n"
        "        <feFuncA type=\"linear\" slope=\"%1\"/>\n"
        "      </feComponentTransfer>\n"
        "    </filter>\n"
        "  </defs>\n"
        "  <rect x=\"8.5\" y=\"6.5\" width=\"47\" height=\"47\" rx=\"13.5\" ry=\"13.5\" fill=\"#000000\" filter=\"url(#panelShadow)\"/>\n"
        "  <rect x=\"8.5\" y=\"6.5\" width=\"47\" height=\"47\" rx=\"13.5\" ry=\"13.5\" fill=\"%2\" fill-opacity=\"%3\" stroke=\"%4\" stroke-opacity=\"0.88\" stroke-width=\"1\"/>\n"
        "</svg>\n")
                                 .arg(shadowOpacity, panelBg, panelOpacity, panelBorder);

    const QString highlightSvg = QStringLiteral(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"40\" height=\"40\" viewBox=\"0 0 40 40\">\n"
        "  <rect x=\"0\" y=\"0\" width=\"40\" height=\"40\" rx=\"8\" ry=\"8\" fill=\"%1\"/>\n"
        "</svg>\n")
                                     .arg(accent);

    const QString prevSvg = QStringLiteral(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"16\" height=\"20\" viewBox=\"0 0 16 20\">\n"
        "  <path d=\"M10.5 5.5L5.5 10l5 4.5\" fill=\"none\" stroke=\"%1\" stroke-width=\"1.8\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>\n"
        "</svg>\n")
                                .arg(textMuted);

    const QString nextSvg = QStringLiteral(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"16\" height=\"20\" viewBox=\"0 0 16 20\">\n"
        "  <path d=\"M5.5 5.5L10.5 10l-5 4.5\" fill=\"none\" stroke=\"%1\" stroke-width=\"1.8\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>\n"
        "</svg>\n")
                                .arg(textMuted);

    const QString arrowSvg = QStringLiteral(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"14\" viewBox=\"0 0 10 14\">\n"
        "  <path d=\"M3 3l4 4-4 4\" fill=\"none\" stroke=\"%1\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>\n"
        "</svg>\n")
                                 .arg(textMuted);

    const QString radioSvg = QStringLiteral(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"18\" height=\"18\" viewBox=\"0 0 18 18\">\n"
        "  <circle cx=\"9\" cy=\"9\" r=\"4\" fill=\"%1\"/>\n"
        "</svg>\n")
                                 .arg(accent);

    bool ok = true;
    ok &= writeTextAtomically(QDir(themeDir).filePath(u"theme.conf"_s), themeConf);
    ok &= writeTextAtomically(QDir(themeDir).filePath(u"panel.svg"_s), panelSvg);
    ok &= writeTextAtomically(QDir(themeDir).filePath(u"highlight.svg"_s), highlightSvg);
    ok &= writeTextAtomically(QDir(themeDir).filePath(u"prev.svg"_s), prevSvg);
    ok &= writeTextAtomically(QDir(themeDir).filePath(u"next.svg"_s), nextSvg);
    ok &= writeTextAtomically(QDir(themeDir).filePath(u"arrow.svg"_s), arrowSvg);
    ok &= writeTextAtomically(QDir(themeDir).filePath(u"radio.svg"_s), radioSvg);

    const QString classicUiConf = QDir(xdgConfigHome()).filePath(u"fcitx5/conf/classicui.conf"_s);
    if (!QFileInfo::exists(classicUiConf)) {
        const QString defaultClassicUi = QStringLiteral(
            "Vertical Candidate List=False\n"
            "WheelForPaging=True\n"
            "Font=\"Sans 11\"\n"
            "MenuFont=\"Sans 11\"\n"
            "TrayFont=\"Sans Bold 11\"\n"
            "Theme=veyra-monet\n"
            "DarkTheme=veyra-monet\n"
            "UseDarkTheme=False\n"
            "UseAccentColor=False\n"
            "PerScreenDPI=True\n"
            "ForceWaylandDPI=0\n"
            "EnableFractionalScale=True\n");
        writeTextAtomically(classicUiConf, defaultClassicUi);
    }

    if (ok) {
        m_fcitx5ThemeSynced = true;
        reloadFcitx5ClassicUi();
    }
    return ok;
}

} // namespace caelestia::shell::services
