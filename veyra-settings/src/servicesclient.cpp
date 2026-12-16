#include "servicesclient.hpp"

#include <QDBusInterface>
#include <QDBusMessage>
#include <QDBusReply>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QMetaType>

namespace veyra::settings {

namespace {
constexpr auto kBusName = "org.veyra.Services1";
constexpr auto kConfigPath = "/org/veyra/Services1/Config";
constexpr auto kConfigIface = "org.veyra.Services1.Config";
constexpr auto kSystemPath = "/org/veyra/Services1/System";
constexpr auto kSystemIface = "org.veyra.Services1.System";
} // namespace

ServicesClient::ServicesClient(QDBusConnection bus, QObject* parent)
    : QObject(parent)
    , m_bus(std::move(bus)) {
    m_bus.connect(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kConfigPath),
        QString::fromLatin1(kConfigIface),
        QStringLiteral("ConfigChanged"),
        this,
        SLOT(onDbusConfigChanged(QStringList, QString)));

    m_bus.connect(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kConfigPath),
        QString::fromLatin1(kConfigIface),
        QStringLiteral("EffectiveStateChanged"),
        this,
        SLOT(onDbusEffectiveStateChanged(QString)));

    refreshAll();
}

void ServicesClient::setInitialPage(const QString& page) {
    const QString clean = page.trimmed().toLower();
    if (clean.isEmpty() || clean == m_initialPage)
        return;
    m_initialPage = clean;
    emit initialPageChanged();
}

QString ServicesClient::variantToJsonString(const QVariant& value) {
    if (!value.isValid() || value.isNull() || value.metaType().id() == QMetaType::Nullptr)
        return QStringLiteral("null");

    switch (value.metaType().id()) {
    case QMetaType::Bool:
        return value.toBool() ? QStringLiteral("true") : QStringLiteral("false");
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

QVariantMap ServicesClient::parseJsonMap(const QString& raw, bool* ok) {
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

void ServicesClient::setConnected(bool connected) {
    if (m_serviceConnected == connected)
        return;
    m_serviceConnected = connected;
    emit serviceConnectedChanged();
}

void ServicesClient::setLastError(const QString& error) {
    if (m_lastError == error)
        return;
    m_lastError = error;
    emit lastErrorChanged();
}

void ServicesClient::setConfigMap(const QVariantMap& next) {
    if (m_config == next)
        return;
    m_config = next;
    emit configChanged();
}

void ServicesClient::setEffectiveMap(const QVariantMap& next) {
    if (m_effectiveState == next)
        return;
    m_effectiveState = next;
    emit effectiveStateChanged();
}

void ServicesClient::refreshAll() {
    if (!m_bus.isConnected()) {
        setConnected(false);
        setLastError(QStringLiteral("Session D-Bus connection unavailable"));
        return;
    }

    QDBusInterface cfgIface(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kConfigPath),
        QString::fromLatin1(kConfigIface),
        m_bus);
    if (!cfgIface.isValid()) {
        setConnected(false);
        setLastError(QStringLiteral("org.veyra.Services1 is not running on session D-Bus"));
        return;
    }

    QDBusReply<QString> pathReply = cfgIface.call(QStringLiteral("GetConfigPath"));
    if (!pathReply.isValid()) {
        setConnected(false);
        setLastError(pathReply.error().message());
        return;
    }
    if (m_configPath != pathReply.value()) {
        m_configPath = pathReply.value();
        emit configPathChanged();
    }

    QDBusReply<QString> jsonReply = cfgIface.call(QStringLiteral("GetConfigJson"));
    if (jsonReply.isValid()) {
        bool ok = false;
        const QVariantMap parsed = parseJsonMap(jsonReply.value(), &ok);
        if (ok)
            setConfigMap(parsed);
    }

    QDBusReply<QString> effReply = cfgIface.call(QStringLiteral("GetEffectiveStateJson"));
    if (effReply.isValid()) {
        bool ok = false;
        const QVariantMap parsed = parseJsonMap(effReply.value(), &ok);
        if (ok) {
            setEffectiveMap(parsed);
            setLastError(parsed.value(QStringLiteral("last_error")).toString());
        }
    }

    setConnected(true);
    refreshSystem();
}

void ServicesClient::refreshSystem() {
    if (!m_bus.isConnected())
        return;

    QDBusInterface sysIface(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kSystemPath),
        QString::fromLatin1(kSystemIface),
        m_bus);
    if (!sysIface.isValid())
        return;

    QDBusReply<QString> snapReply = sysIface.call(QStringLiteral("GetSystemSnapshotJson"));
    if (snapReply.isValid()) {
        bool ok = false;
        const QVariantMap parsed = parseJsonMap(snapReply.value(), &ok);
        if (ok && m_systemSnapshot != parsed) {
            m_systemSnapshot = parsed;
            emit systemSnapshotChanged();
        }
    }
}

QVariant ServicesClient::valueAt(const QString& dotPath, const QVariant& fallback) const {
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

bool ServicesClient::handleMutationReply(const QString& rawJson) {
    bool okParse = false;
    const QVariantMap reply = parseJsonMap(rawJson, &okParse);
    if (!okParse) {
        setLastError(QStringLiteral("Invalid JSON reply from veyra-services"));
        return false;
    }

    if (reply.contains(QStringLiteral("applied")))
        setConfigMap(reply.value(QStringLiteral("applied")).toMap());
    if (reply.contains(QStringLiteral("effective")))
        setEffectiveMap(reply.value(QStringLiteral("effective")).toMap());

    const bool ok = reply.value(QStringLiteral("ok")).toBool();
    const QString err = reply.value(QStringLiteral("error")).toString();
    setLastError(ok ? QString() : err);
    return ok;
}

bool ServicesClient::setValue(const QString& key, const QVariant& value) {
    QDBusInterface cfgIface(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kConfigPath),
        QString::fromLatin1(kConfigIface),
        m_bus);
    if (!cfgIface.isValid()) {
        setConnected(false);
        setLastError(QStringLiteral("org.veyra.Services1 is unavailable"));
        return false;
    }

    const QString valJson = variantToJsonString(value);
    QDBusReply<QString> reply = cfgIface.call(QStringLiteral("SetValue"), key, valJson);
    if (!reply.isValid()) {
        setLastError(reply.error().message());
        return false;
    }
    setConnected(true);
    return handleMutationReply(reply.value());
}

bool ServicesClient::patchConfig(const QVariantMap& patch) {
    QDBusInterface cfgIface(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kConfigPath),
        QString::fromLatin1(kConfigIface),
        m_bus);
    if (!cfgIface.isValid()) {
        setConnected(false);
        setLastError(QStringLiteral("org.veyra.Services1 is unavailable"));
        return false;
    }

    const QString patchJson = QString::fromUtf8(
        QJsonDocument(QJsonObject::fromVariantMap(patch)).toJson(QJsonDocument::Compact));
    QDBusReply<QString> reply = cfgIface.call(QStringLiteral("PatchConfigJson"), patchJson);
    if (!reply.isValid()) {
        setLastError(reply.error().message());
        return false;
    }
    setConnected(true);
    return handleMutationReply(reply.value());
}

QVariantMap ServicesClient::previewDisplayConfig(const QVariantMap& patch) {
    QVariantMap out {
        { QStringLiteral("ok"), false },
        { QStringLiteral("token"), QString() },
        { QStringLiteral("error"), QString() }
    };
    QDBusInterface cfgIface(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kConfigPath),
        QString::fromLatin1(kConfigIface),
        m_bus);
    if (!cfgIface.isValid()) {
        setConnected(false);
        const QString err = QStringLiteral("org.veyra.Services1 is unavailable");
        setLastError(err);
        out.insert(QStringLiteral("error"), err);
        return out;
    }

    const QString patchJson = QString::fromUtf8(
        QJsonDocument(QJsonObject::fromVariantMap(patch)).toJson(QJsonDocument::Compact));
    QDBusReply<QString> reply = cfgIface.call(QStringLiteral("PreviewDisplayConfig"), patchJson);
    if (!reply.isValid()) {
        setLastError(reply.error().message());
        out.insert(QStringLiteral("error"), reply.error().message());
        return out;
    }

    bool okParse = false;
    const QVariantMap parsed = parseJsonMap(reply.value(), &okParse);
    if (!okParse) {
        const QString err = QStringLiteral("Invalid JSON reply from veyra-services");
        setLastError(err);
        out.insert(QStringLiteral("error"), err);
        return out;
    }

    setConnected(true);
    if (parsed.contains(QStringLiteral("applied")))
        setConfigMap(parsed.value(QStringLiteral("applied")).toMap());
    if (parsed.contains(QStringLiteral("effective")))
        setEffectiveMap(parsed.value(QStringLiteral("effective")).toMap());

    const bool ok = parsed.value(QStringLiteral("ok")).toBool();
    const QString err = parsed.value(QStringLiteral("error")).toString();
    setLastError(ok ? QString() : err);
    out.insert(QStringLiteral("ok"), ok);
    out.insert(QStringLiteral("token"), parsed.value(QStringLiteral("token")).toString());
    out.insert(QStringLiteral("error"), err);
    return out;
}

bool ServicesClient::confirmDisplayConfig(const QString& token) {
    QDBusInterface cfgIface(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kConfigPath),
        QString::fromLatin1(kConfigIface),
        m_bus);
    if (!cfgIface.isValid()) {
        setConnected(false);
        setLastError(QStringLiteral("org.veyra.Services1 is unavailable"));
        return false;
    }
    QDBusReply<QString> reply = cfgIface.call(QStringLiteral("ConfirmDisplayConfig"), token);
    if (!reply.isValid()) {
        setLastError(reply.error().message());
        return false;
    }
    setConnected(true);
    return handleMutationReply(reply.value());
}

bool ServicesClient::revertDisplayConfig() {
    QDBusInterface cfgIface(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kConfigPath),
        QString::fromLatin1(kConfigIface),
        m_bus);
    if (!cfgIface.isValid()) {
        setConnected(false);
        setLastError(QStringLiteral("org.veyra.Services1 is unavailable"));
        return false;
    }
    QDBusReply<QString> reply = cfgIface.call(QStringLiteral("RevertDisplayConfig"));
    if (!reply.isValid()) {
        setLastError(reply.error().message());
        return false;
    }
    setConnected(true);
    return handleMutationReply(reply.value());
}

bool ServicesClient::reloadFromDisk() {
    QDBusInterface cfgIface(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kConfigPath),
        QString::fromLatin1(kConfigIface),
        m_bus);
    if (!cfgIface.isValid()) {
        setConnected(false);
        return false;
    }
    QDBusReply<QString> reply = cfgIface.call(QStringLiteral("ReloadFromDisk"));
    if (!reply.isValid()) {
        setLastError(reply.error().message());
        return false;
    }
    setConnected(true);
    return handleMutationReply(reply.value());
}

bool ServicesClient::resetDefaults() {
    QDBusInterface cfgIface(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kConfigPath),
        QString::fromLatin1(kConfigIface),
        m_bus);
    if (!cfgIface.isValid()) {
        setConnected(false);
        return false;
    }
    QDBusReply<QString> reply = cfgIface.call(QStringLiteral("ResetDefaults"));
    if (!reply.isValid()) {
        setLastError(reply.error().message());
        return false;
    }
    setConnected(true);
    return handleMutationReply(reply.value());
}

bool ServicesClient::handleSystemActionReply(const QString& rawJson) {
    bool okParse = false;
    const QVariantMap reply = parseJsonMap(rawJson, &okParse);
    if (!okParse)
        return false;
    if (reply.contains(QStringLiteral("snapshot"))) {
        const QVariantMap snap = reply.value(QStringLiteral("snapshot")).toMap();
        if (m_systemSnapshot != snap) {
            m_systemSnapshot = snap;
            emit systemSnapshotChanged();
        }
    }
    const bool ok = reply.value(QStringLiteral("ok")).toBool();
    if (!ok)
        setLastError(reply.value(QStringLiteral("error")).toString());
    return ok;
}

bool ServicesClient::setAudioVolume(double volume) {
    QDBusInterface sysIface(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kSystemPath),
        QString::fromLatin1(kSystemIface),
        m_bus);
    if (!sysIface.isValid())
        return false;
    QDBusReply<QString> reply = sysIface.call(QStringLiteral("SetAudioVolume"), volume);
    return reply.isValid() && handleSystemActionReply(reply.value());
}

bool ServicesClient::setAudioMuted(bool muted) {
    QDBusInterface sysIface(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kSystemPath),
        QString::fromLatin1(kSystemIface),
        m_bus);
    if (!sysIface.isValid())
        return false;
    QDBusReply<QString> reply = sysIface.call(QStringLiteral("SetAudioMuted"), muted);
    return reply.isValid() && handleSystemActionReply(reply.value());
}

bool ServicesClient::setWifiEnabled(bool enabled) {
    QDBusInterface sysIface(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kSystemPath),
        QString::fromLatin1(kSystemIface),
        m_bus);
    if (!sysIface.isValid())
        return false;
    QDBusReply<QString> reply = sysIface.call(QStringLiteral("SetWifiEnabled"), enabled);
    return reply.isValid() && handleSystemActionReply(reply.value());
}

bool ServicesClient::setBluetoothEnabled(bool enabled) {
    QDBusInterface sysIface(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kSystemPath),
        QString::fromLatin1(kSystemIface),
        m_bus);
    if (!sysIface.isValid())
        return false;
    QDBusReply<QString> reply = sysIface.call(QStringLiteral("SetBluetoothEnabled"), enabled);
    return reply.isValid() && handleSystemActionReply(reply.value());
}

void ServicesClient::onDbusConfigChanged(const QStringList&, const QString& configJson) {
    bool ok = false;
    const QVariantMap parsed = parseJsonMap(configJson, &ok);
    if (ok) {
        setConnected(true);
        setConfigMap(parsed);
        setLastError(QString());
    }
}

void ServicesClient::onDbusEffectiveStateChanged(const QString& stateJson) {
    bool ok = false;
    const QVariantMap parsed = parseJsonMap(stateJson, &ok);
    if (ok) {
        setConnected(true);
        setEffectiveMap(parsed);
        setLastError(parsed.value(QStringLiteral("last_error")).toString());
    }
}

} // namespace veyra::settings
