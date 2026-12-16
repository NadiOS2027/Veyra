// Added for Veyra (2026-12-11): Out-of-process session D-Bus bridge from veyra-shell to org.nadios.Link1 (Link to Nadi OS).
#include "nadilink.hpp"

#include <qdbusconnection.h>
#include <qdbusinterface.h>
#include <qdbuspendingcall.h>
#include <qdbuspendingreply.h>
#include <qdbusreply.h>
#include <qdir.h>
#include <qfileinfo.h>
#include <qjsondocument.h>
#include <qjsonobject.h>
#include <qprocess.h>
#include <qurl.h>

namespace caelestia::shell::services {

using Qt::StringLiterals::operator""_s;

namespace {
constexpr auto kBusName = "org.nadios.Link1";
constexpr auto kObjectPath = "/org/nadios/Link1";
constexpr auto kIfaceName = "org.nadios.Link1";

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

QString normalizeLocalPath(const QString& raw) {
    QString trimmed = raw.trimmed();
    if (trimmed.startsWith(u"file://"_s)) {
        const QString local = QUrl(trimmed).toLocalFile();
        if (!local.isEmpty())
            return local;
    }
    return trimmed;
}
} // namespace

NadiLink::NadiLink(QObject* parent)
    : QObject(parent) {
    auto bus = QDBusConnection::sessionBus();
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
            u"PairingRequested"_s,
            this,
            SLOT(onDbusPairingRequested(QString)));

        bus.connect(
            QString::fromLatin1(kBusName),
            QString::fromLatin1(kObjectPath),
            QString::fromLatin1(kIfaceName),
            u"TransferFinished"_s,
            this,
            SLOT(onDbusTransferFinished(QString)));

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

void NadiLink::setAvailable(bool available) {
    if (m_available == available)
        return;
    m_available = available;
    emit availableChanged();
}

void NadiLink::setLastError(const QString& error) {
    if (m_lastError == error)
        return;
    m_lastError = error;
    emit lastErrorChanged();
}

void NadiLink::setRootExecBusy(bool busy) {
    if (m_rootExecBusy == busy)
        return;
    m_rootExecBusy = busy;
    emit rootExecBusyChanged();
}

void NadiLink::applySnapshotMap(const QVariantMap& snapshot) {
    m_enabled = snapshot.value(u"enabled"_s, true).toBool();
    m_syncPaused = snapshot.value(u"sync_paused"_s, false).toBool();
    m_deviceId = snapshot.value(u"device_id"_s).toString();
    m_deviceName = snapshot.value(u"device_name"_s).toString();
    m_fingerprint = snapshot.value(u"fingerprint"_s).toString();
    m_receiveDir = snapshot.value(u"receive_dir"_s).toString();
    m_lanIps = snapshot.value(u"lan_ips"_s).toStringList();
    m_tlsPort = snapshot.value(u"tls_port"_s, 45887).toInt();
    m_qrUri = snapshot.value(u"qr_uri"_s).toString();
    m_qrSize = snapshot.value(u"qr_size"_s, 0).toInt();
    m_qrModules = snapshot.value(u"qr_modules"_s).toList();
    m_discoveredPeers = snapshot.value(u"discovered_peers"_s).toList();
    m_pairedPeers = snapshot.value(u"paired_peers"_s).toList();
    m_pendingPairs = snapshot.value(u"pending_pairs"_s).toList();
    m_transfers = snapshot.value(u"transfers"_s).toList();
    m_lastClipboard = snapshot.value(u"last_clipboard"_s).toMap();

    ++m_revision;
    emit stateChanged();
}

void NadiLink::refresh() {
    auto bus = QDBusConnection::sessionBus();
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

    QDBusPendingCall pending = iface.asyncCall(u"GetStateJson"_s);
    auto* watcher = new QDBusPendingCallWatcher(pending, this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this, [this](QDBusPendingCallWatcher* w) {
        QDBusPendingReply<QString> reply = *w;
        w->deleteLater();
        if (reply.isError()) {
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
    });
}

bool NadiLink::invokeSimpleAsync(const QString& method, const QVariantList& args, bool isRootExec) {
    auto bus = QDBusConnection::sessionBus();
    if (!bus.isConnected()) {
        const QString err = u"Session D-Bus unavailable"_s;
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
        const QString err = u"nadi-link daemon is unavailable"_s;
        setAvailable(false);
        setLastError(err);
        emit callFailed(err);
        return false;
    }

    setLastError(QString());
    if (isRootExec)
        setRootExecBusy(true);

    QDBusPendingCall pending = iface.asyncCallWithArgumentList(method, args);
    auto* watcher = new QDBusPendingCallWatcher(pending, this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this, [this, isRootExec](QDBusPendingCallWatcher* w) {
        QDBusPendingReply<QString> reply = *w;
        w->deleteLater();
        if (isRootExec)
            setRootExecBusy(false);

        if (reply.isError()) {
            const QString err = reply.error().message();
            setLastError(err);
            emit callFailed(err);
            return;
        }

        bool ok = false;
        const QVariantMap res = parseJsonObject(reply.value(), &ok);
        if (!ok) {
            const QString err = u"Invalid response from nadi-link"_s;
            setLastError(err);
            emit callFailed(err);
            return;
        }

        if (!res.value(u"ok"_s, false).toBool()) {
            const QString err = res.value(u"error"_s).toString();
            const QString msg = err.isEmpty() ? u"Operation failed"_s : err;
            setLastError(msg);
            emit callFailed(msg);
            return;
        }

        if (isRootExec && res.contains(u"result"_s)) {
            m_lastRootExecResult = res.value(u"result"_s).toMap();
            emit lastRootExecResultChanged();
        }

        refresh();
    });
    return true;
}

bool NadiLink::setEnabled(bool enabled) {
    return invokeSimpleAsync(u"SetEnabled"_s, { enabled });
}

bool NadiLink::setDeviceName(const QString& name) {
    const QString trimmed = name.trimmed();
    if (trimmed.isEmpty()) {
        const QString err = u"Device name cannot be empty"_s;
        setLastError(err);
        emit callFailed(err);
        return false;
    }
    return invokeSimpleAsync(u"SetDeviceName"_s, { trimmed });
}

bool NadiLink::setSyncPaused(bool paused) {
    return invokeSimpleAsync(u"SetSyncPaused"_s, { paused });
}

bool NadiLink::setDownloadDir(const QString& dir) {
    const QString local = normalizeLocalPath(dir);
    if (local.isEmpty()) {
        const QString err = u"Download directory cannot be empty"_s;
        setLastError(err);
        emit callFailed(err);
        return false;
    }
    return invokeSimpleAsync(u"SetDownloadDir"_s, { local });
}

bool NadiLink::setPeerClipboardEnabled(const QString& deviceId, bool enabled) {
    return invokeSimpleAsync(u"SetPeerClipboardEnabled"_s, { deviceId.trimmed(), enabled });
}

bool NadiLink::startPair(const QString& deviceId) {
    return invokeSimpleAsync(u"StartPair"_s, { deviceId.trimmed() });
}

bool NadiLink::startPairDirect(const QString& host, int port) {
    const QString trimmed = host.trimmed();
    if (trimmed.isEmpty()) {
        const QString err = u"Target IP or host cannot be empty"_s;
        setLastError(err);
        emit callFailed(err);
        return false;
    }
    const quint16 clampedPort = static_cast<quint16>(qBound(1, port, 65535));
    return invokeSimpleAsync(u"StartPairDirect"_s, { trimmed, QVariant::fromValue(clampedPort) });
}

bool NadiLink::approvePair(const QString& sessionId) {
    return invokeSimpleAsync(u"ApprovePair"_s, { sessionId.trimmed() });
}

bool NadiLink::rejectPair(const QString& sessionId) {
    return invokeSimpleAsync(u"RejectPair"_s, { sessionId.trimmed() });
}

bool NadiLink::unpair(const QString& deviceId) {
    return invokeSimpleAsync(u"Unpair"_s, { deviceId.trimmed() });
}

bool NadiLink::sendFiles(const QString& deviceId, const QStringList& paths) {
    QStringList cleaned;
    cleaned.reserve(paths.size());
    for (const QString& p : paths) {
        const QString local = normalizeLocalPath(p);
        if (!local.isEmpty())
            cleaned.append(local);
    }
    if (cleaned.isEmpty()) {
        const QString err = u"No files selected to send"_s;
        setLastError(err);
        emit callFailed(err);
        return false;
    }
    return invokeSimpleAsync(u"SendFiles"_s, { deviceId.trimmed(), cleaned });
}

bool NadiLink::cancelTransfer(const QString& transferId) {
    return invokeSimpleAsync(u"CancelTransfer"_s, { transferId.trimmed() });
}

bool NadiLink::clearTransfers() {
    return invokeSimpleAsync(u"ClearTransfers"_s, {});
}

bool NadiLink::execRootCommand(const QString& deviceId, const QString& command, int timeoutSecs) {
    const QString cmd = command.trimmed();
    if (cmd.isEmpty()) {
        const QString err = u"Command cannot be empty"_s;
        setLastError(err);
        emit callFailed(err);
        return false;
    }
    const quint64 clampedTimeout = static_cast<quint64>(qBound(1, timeoutSecs, 300));
    return invokeSimpleAsync(
        u"ExecRootCommand"_s,
        { deviceId.trimmed(), cmd, QVariant::fromValue(clampedTimeout) },
        true);
}

bool NadiLink::triggerRescan() {
    return invokeSimpleAsync(u"TriggerRescan"_s, {});
}

bool NadiLink::openReceiveDir() {
    if (m_receiveDir.isEmpty())
        return false;
    QDir().mkpath(m_receiveDir);
    if (!QFileInfo::exists(m_receiveDir))
        return false;
    return QProcess::startDetached(u"xdg-open"_s, { m_receiveDir });
}

void NadiLink::onDbusStateChanged(const QString& stateJson) {
    bool ok = false;
    const QVariantMap snapshot = parseJsonObject(stateJson, &ok);
    if (ok) {
        setAvailable(true);
        applySnapshotMap(snapshot);
    }
}

void NadiLink::onDbusPairingRequested(const QString& pairJson) {
    bool ok = false;
    const QVariantMap view = parseJsonObject(pairJson, &ok);
    if (ok) {
        emit pairingRequested(view);
        refresh();
    }
}

void NadiLink::onDbusTransferFinished(const QString& recordJson) {
    bool ok = false;
    const QVariantMap record = parseJsonObject(recordJson, &ok);
    if (ok) {
        emit transferFinished(record);
        refresh();
    }
}

void NadiLink::onDbusNameOwnerChanged(const QString& name, const QString&, const QString& newOwner) {
    if (name != QString::fromLatin1(kBusName))
        return;
    if (newOwner.isEmpty()) {
        setAvailable(false);
    } else {
        refresh();
    }
}

} // namespace caelestia::shell::services
