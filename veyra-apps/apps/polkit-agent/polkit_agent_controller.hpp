#pragma once

#include <PolkitQt1/Details>
#include <PolkitQt1/Identity>

#include <QObject>
#include <QQueue>
#include <QString>
#include <QTimer>
#include <QVariantList>

namespace PolkitQt1::Agent {
class AsyncResult;
class Listener;
class Session;
} // namespace PolkitQt1::Agent

namespace veyra::polkit_agent {

struct PendingAuthRequest {
    QString actionId;
    QString message;
    QString iconName;
    PolkitQt1::Details details;
    QString cookie;
    PolkitQt1::Identity::List identities;
    PolkitQt1::Agent::AsyncResult* result = nullptr;
};

struct IdentityOption {
    int index = 0;
    QString username;
    QString displayName;
    qint64 uid = -1;
};

/// Extract displayable user metadata from a Polkit identity list (pure helper for unit tests).
[[nodiscard]] QVariantList buildIdentityChoices(
    const PolkitQt1::Identity::List& identities);

/// Format `PolkitDetails` into display rows `{key, value}` starting with the Action ID.
[[nodiscard]] QVariantList buildDetailRows(
    const QString& actionId,
    const PolkitQt1::Details& details);

/// Map raw PAM prompt strings into clean bilingual labels when standard prompts appear.
[[nodiscard]] QString formatPromptLabel(const QString& rawRequest, bool isChinese);

class PolkitListenerBridge;

/// Native Veyra UI Polkit authentication agent controller (MIT, PolkitQt6-1 backed).
class PolkitAgentController final : public QObject {
    Q_OBJECT

    Q_PROPERTY(bool active READ active NOTIFY requestStateChanged)
    Q_PROPERTY(bool registered READ registered NOTIFY registeredChanged)
    Q_PROPERTY(bool authenticating READ authenticating NOTIFY sessionStateChanged)
    Q_PROPERTY(bool waitingForPrompt READ waitingForPrompt NOTIFY sessionStateChanged)
    Q_PROPERTY(bool echoOn READ echoOn NOTIFY sessionStateChanged)
    Q_PROPERTY(QString actionId READ actionId NOTIFY requestStateChanged)
    Q_PROPERTY(QString message READ message NOTIFY requestStateChanged)
    Q_PROPERTY(QString iconName READ iconName NOTIFY requestStateChanged)
    Q_PROPERTY(QString promptLabel READ promptLabel NOTIFY sessionStateChanged)
    Q_PROPERTY(QString errorMessage READ errorMessage NOTIFY feedbackChanged)
    Q_PROPERTY(QString infoMessage READ infoMessage NOTIFY feedbackChanged)
    Q_PROPERTY(QVariantList identities READ identities NOTIFY requestStateChanged)
    Q_PROPERTY(int selectedIdentityIndex READ selectedIdentityIndex WRITE setSelectedIdentityIndex NOTIFY selectedIdentityChanged)
    Q_PROPERTY(QVariantList detailRows READ detailRows NOTIFY requestStateChanged)

public:
    explicit PolkitAgentController(bool preferChinese = false, QObject* parent = nullptr);
    ~PolkitAgentController() override;

    [[nodiscard]] bool active() const { return m_active; }
    [[nodiscard]] bool registered() const { return m_registered; }
    [[nodiscard]] bool authenticating() const { return m_authenticating; }
    [[nodiscard]] bool waitingForPrompt() const { return m_waitingForPrompt; }
    [[nodiscard]] bool echoOn() const { return m_echoOn; }
    [[nodiscard]] QString actionId() const { return m_current.actionId; }
    [[nodiscard]] QString message() const { return m_current.message; }
    [[nodiscard]] QString iconName() const { return m_current.iconName; }
    [[nodiscard]] QString promptLabel() const { return m_promptLabel; }
    [[nodiscard]] QString errorMessage() const { return m_errorMessage; }
    [[nodiscard]] QString infoMessage() const { return m_infoMessage; }
    [[nodiscard]] QVariantList identities() const { return m_identityChoices; }
    [[nodiscard]] int selectedIdentityIndex() const { return m_selectedIdentityIndex; }
    [[nodiscard]] QVariantList detailRows() const { return m_detailRows; }
    [[nodiscard]] int queuedCount() const { return m_queue.size(); }

    void setPreferChinese(bool preferChinese);
    void setSelectedIdentityIndex(int index);

    /// Start registering `/org/veyra/PolicyKit1/AuthenticationAgent` with `polkitd`.
    bool startAgent();

    /// Enqueue a Polkit authentication request (called by `PolkitListenerBridge`).
    void enqueueAuthentication(
        const QString& actionId,
        const QString& message,
        const QString& iconName,
        const PolkitQt1::Details& details,
        const QString& cookie,
        const PolkitQt1::Identity::List& identities,
        PolkitQt1::Agent::AsyncResult* result);

    /// Cancel active authentication request from daemon side.
    void handleDaemonCancel();

    Q_INVOKABLE void submitResponse(const QString& response);
    Q_INVOKABLE void cancel();
    Q_INVOKABLE void triggerDemoRequest();

signals:
    void requestStateChanged();
    void sessionStateChanged();
    void feedbackChanged();
    void selectedIdentityChanged();
    void registeredChanged();

private slots:
    void attemptRegistration();
    void onSessionRequest(const QString& request, bool echo);
    void onSessionCompleted(bool gainedAuthorization);
    void onSessionShowError(const QString& text);
    void onSessionShowInfo(const QString& text);

private:
    static QString resolveGraphicalSessionId();
    void beginNextRequest();
    void startAttempt();
    void finishActiveRequest(bool cancelled);
    void disposeSession();

    bool m_preferChinese = false;
    bool m_registered = false;
    bool m_active = false;
    bool m_demoMode = false;
    bool m_authenticating = false;
    bool m_waitingForPrompt = false;
    bool m_echoOn = false;
    bool m_userCancelled = false;
    bool m_daemonCancelled = false;
    bool m_switchingIdentity = false;
    bool m_resultCompleted = false;
    int m_regAttempts = 0;

    QTimer m_regTimer;
    PolkitListenerBridge* m_listener = nullptr;
    PolkitQt1::Agent::Session* m_session = nullptr;

    PendingAuthRequest m_current;
    QQueue<PendingAuthRequest> m_queue;
    QVariantList m_identityChoices;
    QVariantList m_detailRows;
    int m_selectedIdentityIndex = 0;
    QString m_promptLabel;
    QString m_errorMessage;
    QString m_infoMessage;
};

} // namespace veyra::polkit_agent
