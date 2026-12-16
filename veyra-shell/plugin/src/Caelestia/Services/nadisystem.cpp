// Modified for Veyra (2026-12-05): Out-of-process D-Bus bridge from veyra-shell to org.nadios.System1 (Nadi OS M3).
#include "nadisystem.hpp"

#include <qdbusconnection.h>
#include <qdbusinterface.h>
#include <qdbuspendingcall.h>
#include <qdbuspendingreply.h>
#include <qdbusreply.h>
#include <qjsondocument.h>
#include <qjsonobject.h>

namespace caelestia::shell::services {

using Qt::StringLiterals::operator""_s;

namespace {
constexpr auto kBusName = "org.nadios.System1";
constexpr auto kObjectPath = "/org/nadios/System1";
constexpr auto kIfaceName = "org.nadios.System1";

QVariantMap parseJsonObject(const QString& raw, bool* ok = nullptr) {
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
} // namespace

NadiSystem::NadiSystem(QObject* parent)
    : QObject(parent) {
    auto bus = QDBusConnection::systemBus();
    if (bus.isConnected()) {
        bus.connect(
            QString::fromLatin1(kBusName),
            QString::fromLatin1(kObjectPath),
            QString::fromLatin1(kIfaceName),
            u"StateChanged"_s,
            this,
            SLOT(onDbusStateChanged(QString)));

        bus.connect(
            QString::fromLatin1(kBusName),
            QString::fromLatin1(kObjectPath),
            QString::fromLatin1(kIfaceName),
            u"JobUpdated"_s,
            this,
            SLOT(onDbusJobUpdated(QString)));

        bus.connect(
            u"org.freedesktop.DBus"_s,
            u"/org/freedesktop/DBus"_s,
            u"org.freedesktop.DBus"_s,
            u"NameOwnerChanged"_s,
            this,
            SLOT(onDbusNameOwnerChanged(QString, QString, QString)));
    }
    refresh();
}

void NadiSystem::setAvailable(bool available) {
    if (m_available == available)
        return;
    m_available = available;
    emit availableChanged();
}

void NadiSystem::setLastError(const QString& error) {
    if (m_lastError == error)
        return;
    m_lastError = error;
    emit lastErrorChanged();
}

void NadiSystem::applySnapshotMap(const QVariantMap& snapshot) {
    if (snapshot.contains(u"state"_s))
        m_state = snapshot.value(u"state"_s).toMap();
    if (snapshot.contains(u"overrides"_s))
        m_overrides = snapshot.value(u"overrides"_s).toList();
    if (snapshot.contains(u"generations"_s))
        m_generations = snapshot.value(u"generations"_s).toList();
    m_activeGeneration = snapshot.value(u"active_generation"_s).toInt();

    if (snapshot.contains(u"job"_s)) {
        const QVariantMap nextJob = snapshot.value(u"job"_s).toMap();
        if (m_job != nextJob) {
            m_job = nextJob;
            emit jobChanged();
        }
    }

    ++m_revision;
    emit stateChanged();
}

void NadiSystem::refresh() {
    auto bus = QDBusConnection::systemBus();
    if (!bus.isConnected()) {
        setAvailable(false);
        return;
    }

    QDBusInterface iface(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kObjectPath),
        QString::fromLatin1(kIfaceName),
        bus);
    if (!iface.isValid()) {
        setAvailable(false);
        return;
    }

    QDBusReply<QString> reply = iface.call(u"GetState"_s);
    if (!reply.isValid()) {
        setAvailable(false);
        return;
    }

    bool ok = false;
    const QVariantMap snapshot = parseJsonObject(reply.value(), &ok);
    if (!ok) {
        setAvailable(false);
        return;
    }

    setAvailable(true);
    applySnapshotMap(snapshot);
}

bool NadiSystem::isOverridden(const QString& key) const {
    for (const QVariant& item : m_overrides) {
        if (item.toMap().value(u"key"_s).toString() == key)
            return true;
    }
    return false;
}

QString NadiSystem::overrideReason(const QString& key) const {
    for (const QVariant& item : m_overrides) {
        const QVariantMap map = item.toMap();
        if (map.value(u"key"_s).toString() == key)
            return map.value(u"reason"_s).toString();
    }
    return {};
}

QVariantMap NadiSystem::validatePatch(const QVariantMap& patch) const {
    QVariantMap out;
    out.insert(u"valid"_s, false);

    auto bus = QDBusConnection::systemBus();
    if (!bus.isConnected()) {
        out.insert(u"error"_s, u"System D-Bus unavailable"_s);
        return out;
    }

    QDBusInterface iface(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kObjectPath),
        QString::fromLatin1(kIfaceName),
        bus);
    if (!iface.isValid()) {
        out.insert(u"error"_s, u"org.nadios.System1 service unavailable"_s);
        return out;
    }

    const QString patchJson = QString::fromUtf8(
        QJsonDocument(QJsonObject::fromVariantMap(patch)).toJson(QJsonDocument::Compact));
    QDBusReply<QString> reply = iface.call(u"ValidatePatch"_s, patchJson);
    if (!reply.isValid()) {
        out.insert(u"error"_s, reply.error().message());
        return out;
    }

    out.insert(u"valid"_s, true);
    out.insert(u"preview"_s, parseJsonObject(reply.value()));
    return out;
}

bool NadiSystem::applyPatch(const QVariantMap& patch, const QString& mode) {
    auto bus = QDBusConnection::systemBus();
    if (!bus.isConnected()) {
        const QString err = u"System D-Bus unavailable"_s;
        setLastError(err);
        emit callFailed(err);
        return false;
    }

    QDBusInterface iface(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kObjectPath),
        QString::fromLatin1(kIfaceName),
        bus);
    if (!iface.isValid()) {
        const QString err = u"nadi-sysd daemon is unavailable"_s;
        setAvailable(false);
        setLastError(err);
        emit callFailed(err);
        return false;
    }

    setLastError(QString());
    const QString patchJson = QString::fromUtf8(
        QJsonDocument(QJsonObject::fromVariantMap(patch)).toJson(QJsonDocument::Compact));
    const QString effectiveMode = mode.trimmed().isEmpty() ? u"auto"_s : mode.trimmed();

    QDBusPendingCall pending = iface.asyncCall(u"ApplyPatch"_s, patchJson, effectiveMode);
    auto* watcher = new QDBusPendingCallWatcher(pending, this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this, [this](QDBusPendingCallWatcher* w) {
        QDBusPendingReply<QString> reply = *w;
        w->deleteLater();
        if (reply.isError()) {
            const QString err = reply.error().message();
            setLastError(err);
            emit callFailed(err);
            return;
        }
        bool ok = false;
        const QVariantMap job = parseJsonObject(reply.value(), &ok);
        if (ok) {
            m_job = job;
            emit jobChanged();
        }
        refresh();
    });
    return true;
}

bool NadiSystem::rebuild(const QString& mode) {
    auto bus = QDBusConnection::systemBus();
    if (!bus.isConnected()) {
        const QString err = u"System D-Bus unavailable"_s;
        setLastError(err);
        emit callFailed(err);
        return false;
    }

    QDBusInterface iface(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kObjectPath),
        QString::fromLatin1(kIfaceName),
        bus);
    if (!iface.isValid()) {
        const QString err = u"nadi-sysd daemon is unavailable"_s;
        setAvailable(false);
        setLastError(err);
        emit callFailed(err);
        return false;
    }

    setLastError(QString());
    const QString effectiveMode = mode.trimmed().isEmpty() ? u"switch"_s : mode.trimmed();

    QDBusPendingCall pending = iface.asyncCall(u"Rebuild"_s, effectiveMode);
    auto* watcher = new QDBusPendingCallWatcher(pending, this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this, [this](QDBusPendingCallWatcher* w) {
        QDBusPendingReply<QString> reply = *w;
        w->deleteLater();
        if (reply.isError()) {
            const QString err = reply.error().message();
            setLastError(err);
            emit callFailed(err);
            return;
        }
        bool ok = false;
        const QVariantMap job = parseJsonObject(reply.value(), &ok);
        if (ok) {
            m_job = job;
            emit jobChanged();
        }
        refresh();
    });
    return true;
}

bool NadiSystem::rollback(int generation) {
    auto bus = QDBusConnection::systemBus();
    if (!bus.isConnected()) {
        const QString err = u"System D-Bus unavailable"_s;
        setLastError(err);
        emit callFailed(err);
        return false;
    }

    QDBusInterface iface(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kObjectPath),
        QString::fromLatin1(kIfaceName),
        bus);
    if (!iface.isValid()) {
        const QString err = u"nadi-sysd daemon is unavailable"_s;
        setAvailable(false);
        setLastError(err);
        emit callFailed(err);
        return false;
    }

    setLastError(QString());
    const quint64 targetGen = generation > 0 ? static_cast<quint64>(generation) : 0ULL;
    QDBusPendingCall pending = iface.asyncCall(u"Rollback"_s, targetGen);
    auto* watcher = new QDBusPendingCallWatcher(pending, this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this, [this](QDBusPendingCallWatcher* w) {
        QDBusPendingReply<QString> reply = *w;
        w->deleteLater();
        if (reply.isError()) {
            const QString err = reply.error().message();
            setLastError(err);
            emit callFailed(err);
            return;
        }
        bool ok = false;
        const QVariantMap job = parseJsonObject(reply.value(), &ok);
        if (ok) {
            m_job = job;
            emit jobChanged();
        }
        refresh();
    });
    return true;
}

void NadiSystem::onDbusStateChanged(const QString& stateJson) {
    bool ok = false;
    const QVariantMap snapshot = parseJsonObject(stateJson, &ok);
    if (ok) {
        setAvailable(true);
        applySnapshotMap(snapshot);
    }
}

void NadiSystem::onDbusJobUpdated(const QString& jobJson) {
    bool ok = false;
    const QVariantMap nextJob = parseJsonObject(jobJson, &ok);
    if (ok) {
        setAvailable(true);
        if (m_job != nextJob) {
            m_job = nextJob;
            emit jobChanged();
        }
        const QString err = nextJob.value(u"last_error"_s).toString();
        if (!err.isEmpty())
            setLastError(err);
    }
}

void NadiSystem::onDbusNameOwnerChanged(const QString& name, const QString&, const QString& newOwner) {
    if (name != QString::fromLatin1(kBusName))
        return;
    if (newOwner.isEmpty()) {
        setAvailable(false);
    } else {
        refresh();
    }
}

} // namespace caelestia::shell::services
