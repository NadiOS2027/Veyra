// Modified for Veyra (2026-12-18): Out-of-process D-Bus bridge from veyra-shell to org.nadios.Emily1 (Nadi OS Emily Phase 1B).
#pragma once

#include <qobject.h>
#include <qqmlintegration.h>
#include <qstring.h>
#include <qtimer.h>
#include <qvariant.h>
#include <functional>

namespace caelestia::shell::services {

class NadiEmily : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_SINGLETON

    Q_PROPERTY(bool available READ available NOTIFY availableChanged)
    Q_PROPERTY(QString state READ state NOTIFY statusChanged)
    Q_PROPERTY(bool micActive READ micActive NOTIFY statusChanged)
    Q_PROPERTY(bool micMuted READ micMuted NOTIFY statusChanged)
    Q_PROPERTY(bool wakeActive READ wakeActive NOTIFY statusChanged)
    Q_PROPERTY(bool aecActive READ aecActive NOTIFY statusChanged)
    Q_PROPERTY(bool modelsReady READ modelsReady NOTIFY statusChanged)
    Q_PROPERTY(bool speakerEnrolled READ speakerEnrolled NOTIFY statusChanged)
    Q_PROPERTY(int speakerSampleCount READ speakerSampleCount NOTIFY statusChanged)
    Q_PROPERTY(bool speakerModelReady READ speakerModelReady NOTIFY statusChanged)
    Q_PROPERTY(QString speakerCaptureMode READ speakerCaptureMode NOTIFY statusChanged)
    Q_PROPERTY(double lastSpeakerScore READ lastSpeakerScore NOTIFY statusChanged)
    Q_PROPERTY(int lastSpeakerVerified READ lastSpeakerVerified NOTIFY statusChanged)
    Q_PROPERTY(double audioLevel READ audioLevel NOTIFY audioLevelChanged)
    Q_PROPERTY(QString activeSessionId READ activeSessionId NOTIFY statusChanged)
    Q_PROPERTY(QString lastError READ lastError NOTIFY statusChanged)
    Q_PROPERTY(bool busy READ busy NOTIFY statusChanged)
    Q_PROPERTY(QVariantMap secretSummary READ secretSummary NOTIFY statusChanged)
    Q_PROPERTY(QVariantList models READ models NOTIFY statusChanged)
    Q_PROPERTY(QVariantMap modelDownloads READ modelDownloads NOTIFY modelDownloadsChanged)
    Q_PROPERTY(QVariantList sessions READ sessions NOTIFY sessionsChanged)
    Q_PROPERTY(QVariantMap pendingApproval READ pendingApproval NOTIFY pendingApprovalChanged)
    Q_PROPERTY(QVariantList messages READ messages NOTIFY messagesChanged)
    Q_PROPERTY(QVariantList integrations READ integrations NOTIFY integrationsChanged)
    Q_PROPERTY(QVariantList credentials READ credentials NOTIFY credentialsChanged)
    Q_PROPERTY(QVariantList availableModels READ availableModels NOTIFY availableModelsChanged)
    Q_PROPERTY(QString defaultModelRef READ defaultModelRef NOTIFY availableModelsChanged)
    Q_PROPERTY(bool providersLoading READ providersLoading NOTIFY providersLoadingChanged)
    Q_PROPERTY(QVariantMap activeOAuth READ activeOAuth NOTIFY activeOAuthChanged)

public:
    explicit NadiEmily(QObject* parent = nullptr);

    [[nodiscard]] bool available() const { return m_available; }
    [[nodiscard]] QString state() const { return m_state; }
    [[nodiscard]] bool micActive() const { return m_micActive; }
    [[nodiscard]] bool micMuted() const { return m_micMuted; }
    [[nodiscard]] bool wakeActive() const { return m_wakeActive; }
    [[nodiscard]] bool aecActive() const { return m_aecActive; }
    [[nodiscard]] bool modelsReady() const { return m_modelsReady; }
    [[nodiscard]] bool speakerEnrolled() const { return m_speakerEnrolled; }
    [[nodiscard]] int speakerSampleCount() const { return m_speakerSampleCount; }
    [[nodiscard]] bool speakerModelReady() const { return m_speakerModelReady; }
    [[nodiscard]] QString speakerCaptureMode() const { return m_speakerCaptureMode; }
    [[nodiscard]] double lastSpeakerScore() const { return m_lastSpeakerScore; }
    [[nodiscard]] int lastSpeakerVerified() const { return m_lastSpeakerVerified; }
    [[nodiscard]] double audioLevel() const { return m_audioLevel; }
    [[nodiscard]] QString activeSessionId() const { return m_activeSessionId; }
    [[nodiscard]] QString lastError() const { return m_lastError; }
    [[nodiscard]] bool busy() const {
        return m_busy || m_state == QStringLiteral("transcribing") || m_state == QStringLiteral("thinking");
    }
    [[nodiscard]] QVariantMap secretSummary() const { return m_secretSummary; }
    [[nodiscard]] QVariantList models() const { return m_models; }
    [[nodiscard]] QVariantMap modelDownloads() const { return m_modelDownloads; }
    [[nodiscard]] QVariantList sessions() const { return m_sessions; }
    [[nodiscard]] QVariantMap pendingApproval() const { return m_pendingApproval; }
    [[nodiscard]] QVariantList messages() const { return m_messages; }
    [[nodiscard]] QVariantList integrations() const { return m_integrations; }
    [[nodiscard]] QVariantList credentials() const { return m_credentials; }
    [[nodiscard]] QVariantList availableModels() const { return m_availableModels; }
    [[nodiscard]] QString defaultModelRef() const { return m_defaultModelRef; }
    [[nodiscard]] bool providersLoading() const { return m_providersLoading; }
    [[nodiscard]] QVariantMap activeOAuth() const { return m_activeOAuth; }

    Q_INVOKABLE void refresh();
    Q_INVOKABLE void refreshSessions();
    Q_INVOKABLE bool createSession(const QString& title = QString());
    Q_INVOKABLE bool selectSession(const QString& sessionId);
    Q_INVOKABLE bool deleteSession(const QString& sessionId);
    Q_INVOKABLE bool sendText(const QString& text);
    Q_INVOKABLE void clearMessages();
    Q_INVOKABLE bool startListening();
    Q_INVOKABLE bool stopListening();
    Q_INVOKABLE bool interrupt();
    Q_INVOKABLE bool setMicMuted(bool muted);
    Q_INVOKABLE bool setSecret(const QString& kind, const QString& value);
    Q_INVOKABLE bool clearSecret(const QString& kind);
    Q_INVOKABLE void testProviderConnection();
    Q_INVOKABLE bool resolveApproval(const QString& requestId, bool allow);
    Q_INVOKABLE void enrollSpeakerStart();
    Q_INVOKABLE void enrollSpeakerFinish();
    Q_INVOKABLE void testSpeakerStart();
    Q_INVOKABLE void testSpeakerFinish();
    Q_INVOKABLE void cancelSpeakerCapture();
    Q_INVOKABLE void clearSpeakerProfile();
    Q_INVOKABLE void downloadModels(const QString& bundleId);
    Q_INVOKABLE bool deleteModels(const QString& bundleId);
    Q_INVOKABLE bool reloadConfig();
    Q_INVOKABLE void refreshProviders();
    Q_INVOKABLE void startOAuthLogin(
        const QString& integrationId,
        const QString& integrationName,
        const QString& methodId,
        const QString& methodLabel,
        const QVariantMap& answer = QVariantMap(),
        const QString& label = QString());
    Q_INVOKABLE void completeOAuthLogin(const QString& code);
    Q_INVOKABLE void cancelOAuthLogin();
    Q_INVOKABLE void connectApiKey(
        const QString& integrationId,
        const QString& apiKey,
        const QVariantMap& answer = QVariantMap(),
        const QString& label = QString());
    Q_INVOKABLE void disconnectCredential(const QString& credentialId);
    Q_INVOKABLE void activateCredential(const QString& credentialId);
    Q_INVOKABLE bool openAuthCliInTerminal(const QString& integrationId = QString());
    Q_INVOKABLE bool openExternalUrl(const QString& url);
    Q_INVOKABLE void copyText(const QString& text);

signals:
    void availableChanged();
    void statusChanged();
    void audioLevelChanged();
    void sessionsChanged();
    void pendingApprovalChanged();
    void messagesChanged();
    void integrationsChanged();
    void credentialsChanged();
    void availableModelsChanged();
    void providersLoadingChanged();
    void activeOAuthChanged();
    void modelDownloadsChanged();
    void wakeDetected(const QString& keyword);
    void providerTestFinished(bool ok, const QString& message, int latencyMs);
    void providerActionFinished(bool ok, const QString& message);
    void speakerActionFinished(bool ok, const QString& message);
    void oauthFinished(bool ok, const QString& integrationId, const QString& message);
    void toolActivity(const QString& sessionId, const QString& toolName, const QString& status);

private slots:
    void pollActiveOAuth();
    void onDbusStatusChanged(const QString& state, bool micActive);
    void onDbusAudioLevelChanged(double level);
    void onDbusWakeDetected(const QString& keyword);
    void onDbusWakeStateChanged(bool wakeActive, bool aecActive, bool micMuted);
    void onDbusModelDownloadProgress(
        const QString& bundleId,
        qulonglong bytesDone,
        qulonglong bytesTotal,
        const QString& status,
        const QString& error);
    void onDbusTranscriptPartial(const QString& sessionId, const QString& text, bool isFinal);
    void onDbusAssistantChunk(const QString& sessionId, const QString& textDelta, bool done);
    void onDbusToolActivity(const QString& sessionId, const QString& toolName, const QString& status);
    void onDbusApprovalRequested(const QString& requestId, const QString& toolName, const QString& summary, const QString& argumentsJson);
    void onDbusNameOwnerChanged(const QString& name, const QString& oldOwner, const QString& newOwner);

private:
    QVariantMap callSyncJson(const QString& method, const QVariantList& args, bool* ok = nullptr);
    void callAsyncJson(
        const QString& method,
        const QVariantList& args,
        const std::function<void(bool ok, const QVariantMap& res, const QString& err)>& cb);
    void setAvailable(bool available);
    void setBusy(bool busy);
    void updateProvidersLoading(int delta);
    void appendMessage(const QString& role, const QString& text);
    void applyStatusMap(const QVariantMap& status);

    bool m_available = false;
    QString m_state = QStringLiteral("idle");
    bool m_micActive = false;
    bool m_micMuted = false;
    bool m_wakeActive = false;
    bool m_aecActive = false;
    bool m_modelsReady = false;
    bool m_speakerEnrolled = false;
    int m_speakerSampleCount = 0;
    bool m_speakerModelReady = false;
    QString m_speakerCaptureMode;
    double m_lastSpeakerScore = -1.0;
    int m_lastSpeakerVerified = -1;
    double m_audioLevel = 0.0;
    QString m_activeSessionId;
    QString m_lastError;
    bool m_busy = false;
    bool m_streamingAssistant = false;
    bool m_receivedChunkInTurn = false;
    QVariantMap m_secretSummary;
    QVariantList m_models;
    QVariantMap m_modelDownloads;
    QVariantList m_sessions;
    QVariantMap m_pendingApproval;
    QVariantList m_messages;
    QVariantList m_integrations;
    QVariantList m_credentials;
    QVariantList m_availableModels;
    QString m_defaultModelRef;
    int m_providerFetchCount = 0;
    bool m_providersLoading = false;
    QVariantMap m_activeOAuth;
    QTimer* m_oauthPollTimer = nullptr;
    bool m_oauthPollInFlight = false;
};

} // namespace caelestia::shell::services
