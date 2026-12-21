// Modified for Veyra (2026-12-18): Out-of-process D-Bus bridge from veyra-shell to org.nadios.Emily1 (Nadi OS Emily Phase 1B).
#include "nadiemily.hpp"

#include <qclipboard.h>
#include <qdbusconnection.h>
#include <qdbusinterface.h>
#include <qdbuspendingcall.h>
#include <qdbuspendingreply.h>
#include <qdbusreply.h>
#include <qdesktopservices.h>
#include <qguiapplication.h>
#include <qjsondocument.h>
#include <qjsonobject.h>
#include <qprocess.h>
#include <qstandardpaths.h>
#include <qurl.h>

namespace caelestia::shell::services {

using Qt::StringLiterals::operator""_s;

namespace {
constexpr auto kBusName = "org.nadios.Emily1";
constexpr auto kObjectPath = "/org/nadios/Emily1";
constexpr auto kIfaceName = "org.nadios.Emily1";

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

NadiEmily::NadiEmily(QObject* parent)
    : QObject(parent)
    , m_oauthPollTimer(new QTimer(this)) {
    m_oauthPollTimer->setInterval(1500);
    connect(m_oauthPollTimer, &QTimer::timeout, this, &NadiEmily::pollActiveOAuth);

    auto bus = QDBusConnection::sessionBus();
    if (bus.isConnected()) {
        bus.connect(
            QString::fromLatin1(kBusName),
            QString::fromLatin1(kObjectPath),
            QString::fromLatin1(kIfaceName),
            u"StatusChanged"_s,
            this,
            SLOT(onDbusStatusChanged(QString, bool)));

        bus.connect(
            QString::fromLatin1(kBusName),
            QString::fromLatin1(kObjectPath),
            QString::fromLatin1(kIfaceName),
            u"AudioLevelChanged"_s,
            this,
            SLOT(onDbusAudioLevelChanged(double)));

        bus.connect(
            QString::fromLatin1(kBusName),
            QString::fromLatin1(kObjectPath),
            QString::fromLatin1(kIfaceName),
            u"WakeDetected"_s,
            this,
            SLOT(onDbusWakeDetected(QString)));

        bus.connect(
            QString::fromLatin1(kBusName),
            QString::fromLatin1(kObjectPath),
            QString::fromLatin1(kIfaceName),
            u"WakeStateChanged"_s,
            this,
            SLOT(onDbusWakeStateChanged(bool, bool, bool)));

        bus.connect(
            QString::fromLatin1(kBusName),
            QString::fromLatin1(kObjectPath),
            QString::fromLatin1(kIfaceName),
            u"ModelDownloadProgress"_s,
            this,
            SLOT(onDbusModelDownloadProgress(QString, qulonglong, qulonglong, QString, QString)));

        bus.connect(
            QString::fromLatin1(kBusName),
            QString::fromLatin1(kObjectPath),
            QString::fromLatin1(kIfaceName),
            u"TranscriptPartial"_s,
            this,
            SLOT(onDbusTranscriptPartial(QString, QString, bool)));

        bus.connect(
            QString::fromLatin1(kBusName),
            QString::fromLatin1(kObjectPath),
            QString::fromLatin1(kIfaceName),
            u"AssistantChunk"_s,
            this,
            SLOT(onDbusAssistantChunk(QString, QString, bool)));

        bus.connect(
            QString::fromLatin1(kBusName),
            QString::fromLatin1(kObjectPath),
            QString::fromLatin1(kIfaceName),
            u"ToolActivity"_s,
            this,
            SLOT(onDbusToolActivity(QString, QString, QString)));

        bus.connect(
            QString::fromLatin1(kBusName),
            QString::fromLatin1(kObjectPath),
            QString::fromLatin1(kIfaceName),
            u"ApprovalRequested"_s,
            this,
            SLOT(onDbusApprovalRequested(QString, QString, QString, QString)));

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

void NadiEmily::setAvailable(bool available) {
    if (m_available == available)
        return;
    m_available = available;
    emit availableChanged();
}

void NadiEmily::setBusy(bool busy) {
    if (m_busy == busy)
        return;
    m_busy = busy;
    emit statusChanged();
}

void NadiEmily::appendMessage(const QString& role, const QString& text) {
    const QString trimmed = text.trimmed();
    if (trimmed.isEmpty())
        return;
    QVariantMap entry;
    entry.insert(QStringLiteral("role"), role);
    entry.insert(QStringLiteral("text"), trimmed);
    m_messages.append(entry);
    if (m_messages.size() > 100)
        m_messages.removeFirst();
    emit messagesChanged();
}

void NadiEmily::applyStatusMap(const QVariantMap& status) {
    if (status.contains(QStringLiteral("state")))
        m_state = status.value(QStringLiteral("state")).toString();
    if (status.contains(QStringLiteral("mic_active")))
        m_micActive = status.value(QStringLiteral("mic_active")).toBool();
    if (status.contains(QStringLiteral("mic_muted")))
        m_micMuted = status.value(QStringLiteral("mic_muted")).toBool();
    if (status.contains(QStringLiteral("wake_active")))
        m_wakeActive = status.value(QStringLiteral("wake_active")).toBool();
    if (status.contains(QStringLiteral("aec_active")))
        m_aecActive = status.value(QStringLiteral("aec_active")).toBool();
    if (status.contains(QStringLiteral("models_ready")))
        m_modelsReady = status.value(QStringLiteral("models_ready")).toBool();
    if (status.contains(QStringLiteral("speaker_enrolled")))
        m_speakerEnrolled = status.value(QStringLiteral("speaker_enrolled")).toBool();
    if (status.contains(QStringLiteral("speaker_sample_count")))
        m_speakerSampleCount = status.value(QStringLiteral("speaker_sample_count")).toInt();
    if (status.contains(QStringLiteral("speaker_model_ready")))
        m_speakerModelReady = status.value(QStringLiteral("speaker_model_ready")).toBool();
    if (status.contains(QStringLiteral("speaker_capture_mode")))
        m_speakerCaptureMode = status.value(QStringLiteral("speaker_capture_mode")).toString();
    if (status.contains(QStringLiteral("last_speaker_score"))) {
        const QVariant v = status.value(QStringLiteral("last_speaker_score"));
        m_lastSpeakerScore = v.isNull() ? -1.0 : v.toDouble();
    }
    if (status.contains(QStringLiteral("last_speaker_verified"))) {
        const QVariant v = status.value(QStringLiteral("last_speaker_verified"));
        m_lastSpeakerVerified = v.isNull() ? -1 : (v.toBool() ? 1 : 0);
    }
    if (status.contains(QStringLiteral("active_session_id")))
        m_activeSessionId = status.value(QStringLiteral("active_session_id")).toString();
    if (status.contains(QStringLiteral("last_error")))
        m_lastError = status.value(QStringLiteral("last_error")).toString();
    if (status.contains(QStringLiteral("secrets")))
        m_secretSummary = status.value(QStringLiteral("secrets")).toMap();
    if (status.contains(QStringLiteral("models")))
        m_models = status.value(QStringLiteral("models")).toList();
    if (m_state != QStringLiteral("listening") && m_state != QStringLiteral("speaking") && m_audioLevel != 0.0) {
        m_audioLevel = 0.0;
        emit audioLevelChanged();
    }
    emit statusChanged();
}

QVariantMap NadiEmily::callSyncJson(const QString& method, const QVariantList& args, bool* ok) {
    if (ok)
        *ok = false;
    auto bus = QDBusConnection::sessionBus();
    if (!bus.isConnected())
        return {};
    QDBusInterface iface(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kObjectPath),
        QString::fromLatin1(kIfaceName),
        bus);
    if (!iface.isValid()) {
        setAvailable(false);
        return {};
    }
    const QDBusReply<QString> reply = iface.callWithArgumentList(QDBus::Block, method, args);
    if (!reply.isValid()) {
        if (reply.error().type() == QDBusError::ServiceUnknown)
            setAvailable(false);
        m_lastError = reply.error().message();
        emit statusChanged();
        return {};
    }
    setAvailable(true);
    bool parsed = false;
    const QVariantMap map = parseJsonObject(reply.value(), &parsed);
    if (ok)
        *ok = parsed;
    return map;
}

void NadiEmily::callAsyncJson(
    const QString& method,
    const QVariantList& args,
    const std::function<void(bool ok, const QVariantMap& res, const QString& err)>& cb) {
    auto bus = QDBusConnection::sessionBus();
    if (!bus.isConnected()) {
        if (cb)
            cb(false, {}, QStringLiteral("Session D-Bus unavailable"));
        return;
    }
    QDBusInterface iface(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kObjectPath),
        QString::fromLatin1(kIfaceName),
        bus);
    if (!iface.isValid()) {
        setAvailable(false);
        if (cb)
            cb(false, {}, QStringLiteral("nadi-emilyd is not running"));
        return;
    }

    QDBusPendingCall pending = iface.asyncCallWithArgumentList(method, args);
    auto* watcher = new QDBusPendingCallWatcher(pending, this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this, [this, cb](QDBusPendingCallWatcher* w) {
        w->deleteLater();
        QDBusPendingReply<QString> reply = *w;
        if (!reply.isValid()) {
            if (reply.error().type() == QDBusError::ServiceUnknown)
                setAvailable(false);
            const QString errMsg = reply.error().message();
            if (cb)
                cb(false, {}, errMsg);
            return;
        }
        setAvailable(true);
        bool parsed = false;
        const QVariantMap map = parseJsonObject(reply.value(), &parsed);
        if (!parsed) {
            if (cb)
                cb(false, {}, QStringLiteral("Invalid JSON response from nadi-emilyd"));
            return;
        }
        const bool okFlag = map.value(QStringLiteral("ok")).toBool();
        const QString errMsg = map.value(QStringLiteral("error")).toString();
        if (cb)
            cb(okFlag, map, errMsg);
    });
}

void NadiEmily::updateProvidersLoading(int delta) {
    m_providerFetchCount = qMax(0, m_providerFetchCount + delta);
    const bool loading = m_providerFetchCount > 0;
    if (m_providersLoading != loading) {
        m_providersLoading = loading;
        emit providersLoadingChanged();
    }
}

void NadiEmily::refresh() {
    bool ok = false;
    const QVariantMap status = callSyncJson(QStringLiteral("GetStatusJson"), {}, &ok);
    if (!ok) {
        setAvailable(false);
        return;
    }
    setAvailable(true);
    applyStatusMap(status);
}

void NadiEmily::refreshSessions() {
    bool ok = false;
    const QVariantMap res = callSyncJson(QStringLiteral("ListSessions"), {}, &ok);
    if (!ok || !res.value(QStringLiteral("ok")).toBool())
        return;
    m_sessions = res.value(QStringLiteral("sessions")).toList();
    emit sessionsChanged();
}

bool NadiEmily::createSession(const QString& title) {
    bool ok = false;
    const QVariantMap res = callSyncJson(QStringLiteral("CreateSession"), { title }, &ok);
    if (!ok || !res.value(QStringLiteral("ok")).toBool())
        return false;
    const QVariantMap sess = res.value(QStringLiteral("session")).toMap();
    if (!sess.isEmpty()) {
        m_activeSessionId = sess.value(QStringLiteral("id")).toString();
        m_messages.clear();
        emit messagesChanged();
        emit statusChanged();
    }
    refreshSessions();
    return true;
}

bool NadiEmily::selectSession(const QString& sessionId) {
    bool ok = false;
    const QVariantMap res = callSyncJson(QStringLiteral("SelectSession"), { sessionId }, &ok);
    if (!ok || !res.value(QStringLiteral("ok")).toBool())
        return false;
    m_activeSessionId = res.value(QStringLiteral("active_session_id")).toString();
    m_messages.clear();
    emit messagesChanged();
    emit statusChanged();
    return true;
}

bool NadiEmily::deleteSession(const QString& sessionId) {
    bool ok = false;
    const QVariantMap res = callSyncJson(QStringLiteral("DeleteSession"), { sessionId }, &ok);
    if (!ok || !res.value(QStringLiteral("ok")).toBool())
        return false;
    if (m_activeSessionId == sessionId) {
        m_activeSessionId.clear();
        m_messages.clear();
        emit messagesChanged();
        emit statusChanged();
    }
    refreshSessions();
    return true;
}

bool NadiEmily::sendText(const QString& text) {
    const QString clean = text.trimmed();
    if (clean.isEmpty())
        return false;

    auto bus = QDBusConnection::sessionBus();
    if (!bus.isConnected())
        return false;
    QDBusInterface iface(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kObjectPath),
        QString::fromLatin1(kIfaceName),
        bus);
    if (!iface.isValid()) {
        setAvailable(false);
        return false;
    }

    appendMessage(QStringLiteral("user"), clean);
    m_lastError.clear();
    m_streamingAssistant = false;
    m_receivedChunkInTurn = false;
    setBusy(true);

    QDBusPendingCall pending = iface.asyncCall(QStringLiteral("SendText"), clean);
    auto* watcher = new QDBusPendingCallWatcher(pending, this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this, [this](QDBusPendingCallWatcher* w) {
        w->deleteLater();
        QDBusPendingReply<QString> reply = *w;
        setBusy(false);
        if (!reply.isValid()) {
            m_lastError = reply.error().message();
            appendMessage(QStringLiteral("error"), m_lastError);
            emit statusChanged();
            return;
        }
        bool ok = false;
        const QVariantMap res = parseJsonObject(reply.value(), &ok);
        if (!ok || !res.value(QStringLiteral("ok")).toBool()) {
            const QString err = res.value(QStringLiteral("error")).toString();
            m_lastError = err.isEmpty() ? QStringLiteral("Emily request failed") : err;
            appendMessage(QStringLiteral("error"), m_lastError);
            emit statusChanged();
            return;
        }
        const QString sid = res.value(QStringLiteral("session_id")).toString();
        if (!sid.isEmpty() && m_activeSessionId != sid)
            m_activeSessionId = sid;
        if (!m_receivedChunkInTurn) {
            const QString textReply = res.value(QStringLiteral("reply")).toString();
            appendMessage(QStringLiteral("assistant"), textReply);
        }
        m_streamingAssistant = false;
        m_receivedChunkInTurn = false;
        emit statusChanged();
    });
    return true;
}

void NadiEmily::clearMessages() {
    m_messages.clear();
    m_streamingAssistant = false;
    m_receivedChunkInTurn = false;
    emit messagesChanged();
}

bool NadiEmily::startListening() {
    bool ok = false;
    const QVariantMap res = callSyncJson(QStringLiteral("StartListening"), {}, &ok);
    if (!ok || !res.value(QStringLiteral("ok")).toBool()) {
        if (!res.value(QStringLiteral("error")).toString().isEmpty()) {
            m_lastError = res.value(QStringLiteral("error")).toString();
            emit statusChanged();
        }
        return false;
    }
    return true;
}

bool NadiEmily::stopListening() {
    auto bus = QDBusConnection::sessionBus();
    if (!bus.isConnected())
        return false;
    QDBusInterface iface(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kObjectPath),
        QString::fromLatin1(kIfaceName),
        bus);
    if (!iface.isValid())
        return false;

    m_streamingAssistant = false;
    m_receivedChunkInTurn = false;
    setBusy(true);
    QDBusPendingCall pending = iface.asyncCall(QStringLiteral("StopListening"));
    auto* watcher = new QDBusPendingCallWatcher(pending, this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this, [this](QDBusPendingCallWatcher* w) {
        w->deleteLater();
        QDBusPendingReply<QString> reply = *w;
        setBusy(false);
        if (!reply.isValid()) {
            m_lastError = reply.error().message();
            emit statusChanged();
            return;
        }
        bool ok = false;
        const QVariantMap res = parseJsonObject(reply.value(), &ok);
        if (!ok || !res.value(QStringLiteral("ok")).toBool()) {
            m_lastError = res.value(QStringLiteral("error")).toString();
            if (!m_lastError.isEmpty())
                appendMessage(QStringLiteral("error"), m_lastError);
            emit statusChanged();
            return;
        }
        if (!m_receivedChunkInTurn && !res.value(QStringLiteral("reply")).toString().isEmpty())
            appendMessage(QStringLiteral("assistant"), res.value(QStringLiteral("reply")).toString());
        m_streamingAssistant = false;
        m_receivedChunkInTurn = false;
        emit statusChanged();
    });
    return true;
}

bool NadiEmily::interrupt() {
    bool ok = false;
    const QVariantMap res = callSyncJson(QStringLiteral("Interrupt"), {}, &ok);
    setBusy(false);
    return ok && res.value(QStringLiteral("ok")).toBool();
}

bool NadiEmily::setMicMuted(bool muted) {
    bool ok = false;
    const QVariantMap res = callSyncJson(QStringLiteral("SetMicMuted"), { muted }, &ok);
    if (!ok || !res.value(QStringLiteral("ok")).toBool())
        return false;
    m_micMuted = res.value(QStringLiteral("mic_muted")).toBool();
    emit statusChanged();
    return true;
}

bool NadiEmily::setSecret(const QString& kind, const QString& value) {
    bool ok = false;
    const QVariantMap res = callSyncJson(QStringLiteral("SetSecret"), { kind, value }, &ok);
    if (!ok || !res.value(QStringLiteral("ok")).toBool())
        return false;
    m_secretSummary = res.value(QStringLiteral("summary")).toMap();
    emit statusChanged();
    return true;
}

bool NadiEmily::clearSecret(const QString& kind) {
    bool ok = false;
    const QVariantMap res = callSyncJson(QStringLiteral("ClearSecret"), { kind }, &ok);
    if (!ok || !res.value(QStringLiteral("ok")).toBool())
        return false;
    m_secretSummary = res.value(QStringLiteral("summary")).toMap();
    emit statusChanged();
    return true;
}

void NadiEmily::testProviderConnection() {
    auto bus = QDBusConnection::sessionBus();
    if (!bus.isConnected()) {
        emit providerTestFinished(false, QStringLiteral("Session D-Bus unavailable"), 0);
        return;
    }
    QDBusInterface iface(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kObjectPath),
        QString::fromLatin1(kIfaceName),
        bus);
    if (!iface.isValid()) {
        emit providerTestFinished(false, QStringLiteral("nadi-emilyd is not running"), 0);
        return;
    }

    QDBusPendingCall pending = iface.asyncCall(QStringLiteral("TestProviderConnection"));
    auto* watcher = new QDBusPendingCallWatcher(pending, this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this, [this](QDBusPendingCallWatcher* w) {
        w->deleteLater();
        QDBusPendingReply<QString> reply = *w;
        if (!reply.isValid()) {
            emit providerTestFinished(false, reply.error().message(), 0);
            return;
        }
        bool ok = false;
        const QVariantMap res = parseJsonObject(reply.value(), &ok);
        if (!ok) {
            emit providerTestFinished(false, QStringLiteral("Invalid response from nadi-emilyd"), 0);
            return;
        }
        emit providerTestFinished(
            res.value(QStringLiteral("ok")).toBool(),
            res.value(QStringLiteral("message")).toString(),
            res.value(QStringLiteral("latency_ms")).toInt());
    });
}

bool NadiEmily::resolveApproval(const QString& requestId, bool allow) {
    // Unmount the full-screen dimmed approval modal immediately before notifying nadi-emilyd
    // so screen capture tools never capture the modal overlay itself.
    if (m_pendingApproval.value(QStringLiteral("request_id")).toString() == requestId) {
        m_pendingApproval.clear();
        emit pendingApprovalChanged();
    }
    bool ok = false;
    const QVariantMap res = callSyncJson(QStringLiteral("ResolveApproval"), { requestId, allow }, &ok);
    return ok && res.value(QStringLiteral("ok")).toBool();
}

void NadiEmily::enrollSpeakerStart() {
    callAsyncJson(QStringLiteral("EnrollSpeakerStart"), {}, [this](bool ok, const QVariantMap&, const QString& err) {
        refresh();
        if (!ok) {
            emit speakerActionFinished(false, err.isEmpty() ? QStringLiteral("Failed to start voiceprint recording") : err);
        } else {
            emit speakerActionFinished(true, QString());
        }
    });
}

void NadiEmily::enrollSpeakerFinish() {
    callAsyncJson(QStringLiteral("EnrollSpeakerFinish"), {}, [this](bool ok, const QVariantMap& res, const QString& err) {
        refresh();
        if (!ok) {
            emit speakerActionFinished(false, err.isEmpty() ? QStringLiteral("Failed to save voiceprint sample") : err);
        } else {
            const int cnt = res.value(QStringLiteral("sample_count")).toInt();
            const int target = res.value(QStringLiteral("target_samples"), 3).toInt();
            emit speakerActionFinished(true, QStringLiteral("Saved voiceprint sample (%1/%2)").arg(cnt).arg(target));
        }
    });
}

void NadiEmily::testSpeakerStart() {
    callAsyncJson(QStringLiteral("TestSpeakerStart"), {}, [this](bool ok, const QVariantMap&, const QString& err) {
        refresh();
        if (!ok) {
            emit speakerActionFinished(false, err.isEmpty() ? QStringLiteral("Failed to start voiceprint test") : err);
        } else {
            emit speakerActionFinished(true, QString());
        }
    });
}

void NadiEmily::testSpeakerFinish() {
    callAsyncJson(QStringLiteral("TestSpeakerFinish"), {}, [this](bool ok, const QVariantMap& res, const QString& err) {
        refresh();
        if (!ok) {
            emit speakerActionFinished(false, err.isEmpty() ? QStringLiteral("Voiceprint test failed") : err);
        } else {
            const bool matched = res.value(QStringLiteral("matched")).toBool();
            const double score = res.value(QStringLiteral("score")).toDouble();
            const QString msg = matched
                ? QStringLiteral("Voiceprint matched (score %1)").arg(score, 0, 'f', 2)
                : QStringLiteral("Voiceprint not matched (score %1)").arg(score, 0, 'f', 2);
            emit speakerActionFinished(matched, msg);
        }
    });
}

void NadiEmily::cancelSpeakerCapture() {
    callAsyncJson(QStringLiteral("CancelSpeakerCapture"), {}, [this](bool, const QVariantMap&, const QString&) {
        refresh();
    });
}

void NadiEmily::clearSpeakerProfile() {
    callAsyncJson(QStringLiteral("ClearSpeakerProfile"), {}, [this](bool ok, const QVariantMap&, const QString& err) {
        refresh();
        emit speakerActionFinished(ok, ok ? QStringLiteral("Voiceprint profile cleared") : err);
    });
}

void NadiEmily::downloadModels(const QString& bundleId) {
    const QString trimmed = bundleId.trimmed();
    if (trimmed.isEmpty())
        return;
    callAsyncJson(
        QStringLiteral("DownloadModels"),
        { trimmed },
        [this, trimmed](bool ok, const QVariantMap&, const QString& err) {
            if (!ok) {
                QVariantMap entry;
                entry.insert(QStringLiteral("status"), QStringLiteral("failed"));
                entry.insert(QStringLiteral("error"), err.isEmpty() ? QStringLiteral("Failed to start download") : err);
                m_modelDownloads.insert(trimmed, entry);
                emit modelDownloadsChanged();
            }
        });
}

bool NadiEmily::deleteModels(const QString& bundleId) {
    bool ok = false;
    const QVariantMap res = callSyncJson(QStringLiteral("DeleteModels"), { bundleId }, &ok);
    m_modelDownloads.remove(bundleId);
    emit modelDownloadsChanged();
    refresh();
    return ok && res.value(QStringLiteral("ok")).toBool();
}

bool NadiEmily::reloadConfig() {
    bool ok = false;
    const QVariantMap res = callSyncJson(QStringLiteral("ReloadConfig"), {}, &ok);
    refresh();
    return ok && res.value(QStringLiteral("ok")).toBool();
}

void NadiEmily::refreshProviders() {
    if (!m_available) {
        refresh();
        if (!m_available)
            return;
    }

    updateProvidersLoading(3);

    callAsyncJson(QStringLiteral("ListIntegrations"), {}, [this](bool ok, const QVariantMap& res, const QString&) {
        updateProvidersLoading(-1);
        if (!ok)
            return;
        m_integrations = res.value(QStringLiteral("integrations")).toList();
        emit integrationsChanged();
    });

    callAsyncJson(QStringLiteral("ListCredentials"), {}, [this](bool ok, const QVariantMap& res, const QString&) {
        updateProvidersLoading(-1);
        if (!ok)
            return;
        m_credentials = res.value(QStringLiteral("credentials")).toList();
        emit credentialsChanged();
    });

    callAsyncJson(QStringLiteral("ListAvailableModels"), {}, [this](bool ok, const QVariantMap& res, const QString&) {
        updateProvidersLoading(-1);
        if (!ok)
            return;
        m_availableModels = res.value(QStringLiteral("models")).toList();
        const QVariant defVal = res.value(QStringLiteral("default"));
        if (defVal.typeId() == QMetaType::QVariantMap) {
            const QVariantMap defMap = defVal.toMap();
            const QString pid = defMap.value(QStringLiteral("providerID")).toString();
            const QString mid = defMap.value(QStringLiteral("id")).toString();
            m_defaultModelRef = (!pid.isEmpty() && !mid.isEmpty()) ? (pid + QStringLiteral("/") + mid) : mid;
        } else {
            m_defaultModelRef = defVal.toString();
        }
        emit availableModelsChanged();
    });
}

void NadiEmily::startOAuthLogin(
    const QString& integrationId,
    const QString& integrationName,
    const QString& methodId,
    const QString& methodLabel,
    const QVariantMap& answer,
    const QString& label) {
    m_oauthPollTimer->stop();
    m_oauthPollInFlight = false;

    const QString answerJson = answer.isEmpty()
        ? QString()
        : QString::fromUtf8(QJsonDocument(QJsonObject::fromVariantMap(answer)).toJson(QJsonDocument::Compact));

    QVariantMap pendingState;
    pendingState.insert(QStringLiteral("integrationId"), integrationId);
    pendingState.insert(QStringLiteral("integrationName"), integrationName);
    pendingState.insert(QStringLiteral("methodId"), methodId);
    pendingState.insert(QStringLiteral("methodLabel"), methodLabel);
    pendingState.insert(QStringLiteral("status"), QStringLiteral("starting"));
    m_activeOAuth = pendingState;
    emit activeOAuthChanged();

    callAsyncJson(
        QStringLiteral("StartOAuthLogin"),
        { integrationId, methodId, answerJson, label },
        [this, integrationId, integrationName, methodId, methodLabel](bool ok, const QVariantMap& res, const QString& err) {
            if (!ok) {
                QVariantMap failed;
                failed.insert(QStringLiteral("integrationId"), integrationId);
                failed.insert(QStringLiteral("integrationName"), integrationName);
                failed.insert(QStringLiteral("methodId"), methodId);
                failed.insert(QStringLiteral("methodLabel"), methodLabel);
                failed.insert(QStringLiteral("status"), QStringLiteral("failed"));
                failed.insert(QStringLiteral("error"), err.isEmpty() ? QStringLiteral("OAuth start failed") : err);
                m_activeOAuth = failed;
                emit activeOAuthChanged();
                emit oauthFinished(false, integrationId, failed.value(QStringLiteral("error")).toString());
                return;
            }

            const QVariantMap attempt = res.value(QStringLiteral("attempt")).toMap();
            const QString attemptId = attempt.value(QStringLiteral("attemptID")).toString();
            const QString url = attempt.value(QStringLiteral("url")).toString();

            QVariantMap state;
            state.insert(QStringLiteral("integrationId"), integrationId);
            state.insert(QStringLiteral("integrationName"), integrationName);
            state.insert(QStringLiteral("methodId"), methodId);
            state.insert(QStringLiteral("methodLabel"), methodLabel);
            state.insert(QStringLiteral("attemptId"), attemptId);
            state.insert(QStringLiteral("url"), url);
            state.insert(QStringLiteral("instructions"), attempt.value(QStringLiteral("instructions")).toString());
            state.insert(QStringLiteral("mode"), attempt.value(QStringLiteral("mode")).toString());
            state.insert(QStringLiteral("paste"), attempt.value(QStringLiteral("paste")).toBool());
            state.insert(QStringLiteral("status"), QStringLiteral("pending"));
            state.insert(QStringLiteral("error"), QString());
            m_activeOAuth = state;
            emit activeOAuthChanged();

            if (!url.isEmpty())
                openExternalUrl(url);

            if (!attemptId.isEmpty())
                m_oauthPollTimer->start();
        });
}

void NadiEmily::pollActiveOAuth() {
    if (m_oauthPollInFlight)
        return;
    const QString integrationId = m_activeOAuth.value(QStringLiteral("integrationId")).toString();
    const QString attemptId = m_activeOAuth.value(QStringLiteral("attemptId")).toString();
    if (integrationId.isEmpty() || attemptId.isEmpty()) {
        m_oauthPollTimer->stop();
        return;
    }

    m_oauthPollInFlight = true;
    callAsyncJson(
        QStringLiteral("PollOAuthLogin"),
        { integrationId, attemptId },
        [this, integrationId, attemptId](bool ok, const QVariantMap& res, const QString& err) {
            m_oauthPollInFlight = false;
            if (m_activeOAuth.value(QStringLiteral("attemptId")).toString() != attemptId)
                return;

            if (!ok) {
                m_oauthPollTimer->stop();
                QVariantMap next = m_activeOAuth;
                next.insert(QStringLiteral("status"), QStringLiteral("failed"));
                next.insert(QStringLiteral("error"), err);
                m_activeOAuth = next;
                emit activeOAuthChanged();
                emit oauthFinished(false, integrationId, err);
                return;
            }

            const QVariantMap attempt = res.value(QStringLiteral("attempt")).toMap();
            const QString status = attempt.value(QStringLiteral("status")).toString();
            if (status == QStringLiteral("complete")) {
                m_oauthPollTimer->stop();
                const QString name = m_activeOAuth.value(QStringLiteral("integrationName")).toString();
                m_activeOAuth.clear();
                emit activeOAuthChanged();
                emit oauthFinished(
                    true,
                    integrationId,
                    QStringLiteral("Connected to %1").arg(name.isEmpty() ? integrationId : name));
                refreshProviders();
            } else if (status == QStringLiteral("failed") || status == QStringLiteral("expired")) {
                m_oauthPollTimer->stop();
                const QString msg = attempt.value(QStringLiteral("message")).toString();
                QVariantMap next = m_activeOAuth;
                next.insert(QStringLiteral("status"), status);
                next.insert(QStringLiteral("error"), msg.isEmpty() ? status : msg);
                m_activeOAuth = next;
                emit activeOAuthChanged();
                emit oauthFinished(false, integrationId, msg.isEmpty() ? status : msg);
            }
        });
}

void NadiEmily::completeOAuthLogin(const QString& code) {
    const QString integrationId = m_activeOAuth.value(QStringLiteral("integrationId")).toString();
    const QString attemptId = m_activeOAuth.value(QStringLiteral("attemptId")).toString();
    if (integrationId.isEmpty() || attemptId.isEmpty())
        return;

    callAsyncJson(
        QStringLiteral("CompleteOAuthLogin"),
        { integrationId, attemptId, code.trimmed() },
        [this, integrationId](bool ok, const QVariantMap&, const QString& err) {
            if (!ok) {
                QVariantMap next = m_activeOAuth;
                next.insert(QStringLiteral("error"), err.isEmpty() ? QStringLiteral("Code verification failed") : err);
                m_activeOAuth = next;
                emit activeOAuthChanged();
                emit oauthFinished(false, integrationId, err);
                return;
            }
            m_oauthPollTimer->stop();
            m_oauthPollInFlight = false;
            const QString name = m_activeOAuth.value(QStringLiteral("integrationName")).toString();
            m_activeOAuth.clear();
            emit activeOAuthChanged();
            emit oauthFinished(
                true,
                integrationId,
                QStringLiteral("Connected to %1").arg(name.isEmpty() ? integrationId : name));
            refreshProviders();
        });
}

void NadiEmily::cancelOAuthLogin() {
    m_oauthPollTimer->stop();
    m_oauthPollInFlight = false;
    const QString integrationId = m_activeOAuth.value(QStringLiteral("integrationId")).toString();
    const QString attemptId = m_activeOAuth.value(QStringLiteral("attemptId")).toString();
    m_activeOAuth.clear();
    emit activeOAuthChanged();

    if (!integrationId.isEmpty() && !attemptId.isEmpty()) {
        callAsyncJson(
            QStringLiteral("CancelOAuthLogin"),
            { integrationId, attemptId },
            [](bool, const QVariantMap&, const QString&) {});
    }
}

void NadiEmily::connectApiKey(
    const QString& integrationId,
    const QString& apiKey,
    const QVariantMap& answer,
    const QString& label) {
    const QString answerJson = answer.isEmpty()
        ? QString()
        : QString::fromUtf8(QJsonDocument(QJsonObject::fromVariantMap(answer)).toJson(QJsonDocument::Compact));

    callAsyncJson(
        QStringLiteral("ConnectApiKey"),
        { integrationId, apiKey.trimmed(), answerJson, label.trimmed() },
        [this, integrationId](bool ok, const QVariantMap&, const QString& err) {
            if (!ok) {
                emit providerActionFinished(false, err.isEmpty() ? QStringLiteral("Failed to save API key") : err);
                return;
            }
            emit providerActionFinished(true, QStringLiteral("Connected %1").arg(integrationId));
            refreshProviders();
        });
}

void NadiEmily::disconnectCredential(const QString& credentialId) {
    callAsyncJson(
        QStringLiteral("DisconnectCredential"),
        { credentialId },
        [this](bool ok, const QVariantMap&, const QString& err) {
            if (!ok) {
                emit providerActionFinished(false, err.isEmpty() ? QStringLiteral("Failed to disconnect account") : err);
                return;
            }
            emit providerActionFinished(true, QStringLiteral("Account disconnected"));
            refreshProviders();
        });
}

void NadiEmily::activateCredential(const QString& credentialId) {
    callAsyncJson(
        QStringLiteral("ActivateCredential"),
        { credentialId },
        [this](bool ok, const QVariantMap&, const QString& err) {
            if (!ok) {
                emit providerActionFinished(false, err.isEmpty() ? QStringLiteral("Failed to switch account") : err);
                return;
            }
            emit providerActionFinished(true, QStringLiteral("Active account switched"));
            refreshProviders();
        });
}

bool NadiEmily::openAuthCliInTerminal(const QString& integrationId) {
    QString terminalBin;
    const QString envTerm = qEnvironmentVariable("TERMINAL").trimmed();
    QStringList candidates;
    if (!envTerm.isEmpty())
        candidates << envTerm;
    candidates << QStringLiteral("veyra-terminal")
               << QStringLiteral("foot")
               << QStringLiteral("kitty")
               << QStringLiteral("alacritty")
               << QStringLiteral("ghostty")
               << QStringLiteral("xterm");
    for (const QString& cand : std::as_const(candidates)) {
        const QString found = QStandardPaths::findExecutable(cand);
        if (!found.isEmpty()) {
            terminalBin = found;
            break;
        }
    }
    if (terminalBin.isEmpty())
        return false;

    const QString trimmed = integrationId.trimmed();
    const QString emilyOc = QStandardPaths::findExecutable(QStringLiteral("nadi-emily-opencode"));
    QString shellCmd = !emilyOc.isEmpty()
        ? QStringLiteral("nadi-emily-opencode auth login")
        : QStringLiteral("opencode auth login");
    if (!trimmed.isEmpty()) {
        QString quoted = trimmed;
        quoted.replace(u'\'', QStringLiteral("'\\''"));
        shellCmd += QStringLiteral(" '%1'").arg(quoted);
    }
    shellCmd += QStringLiteral("; echo; read -r -p 'Press Enter to close...' _");

    return QProcess::startDetached(terminalBin, { QStringLiteral("bash"), QStringLiteral("-lc"), shellCmd });
}

bool NadiEmily::openExternalUrl(const QString& url) {
    const QUrl parsed = QUrl::fromUserInput(url.trimmed());
    if (!parsed.isValid() || (parsed.scheme() != QStringLiteral("https") && parsed.scheme() != QStringLiteral("http")))
        return false;
    if (QDesktopServices::openUrl(parsed))
        return true;
    return QProcess::startDetached(QStringLiteral("xdg-open"), { parsed.toString() });
}

void NadiEmily::copyText(const QString& text) {
    if (QClipboard* cb = QGuiApplication::clipboard())
        cb->setText(text);
}

void NadiEmily::onDbusStatusChanged(const QString& state, bool micActive) {
    m_state = state;
    m_micActive = micActive;
    if (m_state != QStringLiteral("listening") && m_state != QStringLiteral("speaking") && m_audioLevel != 0.0) {
        m_audioLevel = 0.0;
        emit audioLevelChanged();
    }
    emit statusChanged();
}

void NadiEmily::onDbusAudioLevelChanged(double level) {
    const double clamped = qBound(0.0, level, 1.0);
    if (qAbs(m_audioLevel - clamped) < 0.004 && !(clamped == 0.0 && m_audioLevel != 0.0))
        return;
    m_audioLevel = clamped;
    emit audioLevelChanged();
}

void NadiEmily::onDbusWakeDetected(const QString& keyword) {
    m_streamingAssistant = false;
    m_receivedChunkInTurn = false;
    emit wakeDetected(keyword);
}

void NadiEmily::onDbusWakeStateChanged(bool wakeActive, bool aecActive, bool micMuted) {
    m_wakeActive = wakeActive;
    m_aecActive = aecActive;
    m_micMuted = micMuted;
    emit statusChanged();
}

void NadiEmily::onDbusModelDownloadProgress(
    const QString& bundleId,
    qulonglong bytesDone,
    qulonglong bytesTotal,
    const QString& status,
    const QString& error) {
    QVariantMap entry;
    entry.insert(QStringLiteral("bytesDone"), QVariant::fromValue(bytesDone));
    entry.insert(QStringLiteral("bytesTotal"), QVariant::fromValue(bytesTotal));
    entry.insert(QStringLiteral("status"), status);
    entry.insert(QStringLiteral("error"), error);
    m_modelDownloads.insert(bundleId, entry);
    emit modelDownloadsChanged();
    if (status == QStringLiteral("completed") || status == QStringLiteral("failed"))
        refresh();
}

void NadiEmily::onDbusTranscriptPartial(const QString& sessionId, const QString& text, bool isFinal) {
    if (!sessionId.isEmpty() && m_activeSessionId != sessionId)
        m_activeSessionId = sessionId;
    if (isFinal) {
        m_streamingAssistant = false;
        if (!text.trimmed().isEmpty())
            appendMessage(QStringLiteral("user"), text);
    }
    emit statusChanged();
}

void NadiEmily::onDbusAssistantChunk(const QString& sessionId, const QString& textDelta, bool done) {
    if (!sessionId.isEmpty() && m_activeSessionId != sessionId)
        m_activeSessionId = sessionId;
    if (!textDelta.isEmpty()) {
        m_receivedChunkInTurn = true;
        if (m_streamingAssistant && !m_messages.isEmpty() && m_messages.last().toMap().value(QStringLiteral("role")).toString() == QStringLiteral("assistant")) {
            QVariantMap last = m_messages.last().toMap();
            last.insert(QStringLiteral("text"), last.value(QStringLiteral("text")).toString() + textDelta);
            m_messages[m_messages.size() - 1] = last;
            emit messagesChanged();
        } else {
            appendMessage(QStringLiteral("assistant"), textDelta);
            m_streamingAssistant = true;
        }
    }
    if (done)
        m_streamingAssistant = false;
    emit statusChanged();
}

void NadiEmily::onDbusToolActivity(const QString& sessionId, const QString& toolName, const QString& status) {
    emit toolActivity(sessionId, toolName, status);
}

void NadiEmily::onDbusApprovalRequested(const QString& requestId, const QString& toolName, const QString& summary, const QString& argumentsJson) {
    QVariantMap req;
    req.insert(QStringLiteral("request_id"), requestId);
    req.insert(QStringLiteral("tool_name"), toolName);
    req.insert(QStringLiteral("summary"), summary);
    req.insert(QStringLiteral("arguments_json"), argumentsJson);
    m_pendingApproval = req;
    emit pendingApprovalChanged();
}

void NadiEmily::onDbusNameOwnerChanged(const QString& name, const QString&, const QString& newOwner) {
    if (name != QString::fromLatin1(kBusName))
        return;
    if (newOwner.isEmpty()) {
        setAvailable(false);
        m_micActive = false;
        m_wakeActive = false;
        m_aecActive = false;
        m_modelsReady = false;
        m_speakerEnrolled = false;
        m_speakerSampleCount = 0;
        m_speakerModelReady = false;
        m_speakerCaptureMode.clear();
        m_lastSpeakerScore = -1.0;
        m_lastSpeakerVerified = -1;
        m_state = QStringLiteral("offline");
        if (m_audioLevel != 0.0) {
            m_audioLevel = 0.0;
            emit audioLevelChanged();
        }
        m_pendingApproval.clear();
        m_modelDownloads.clear();
        emit pendingApprovalChanged();
        emit modelDownloadsChanged();
        emit statusChanged();
    } else {
        refresh();
    }
}

} // namespace caelestia::shell::services
