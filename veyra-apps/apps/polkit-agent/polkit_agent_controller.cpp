#include "polkit_agent_controller.hpp"

#include <PolkitQt1/Agent/Listener>
#include <PolkitQt1/Agent/Session>
#include <PolkitQt1/Subject>

#include <QDBusArgument>
#include <QDBusConnection>
#include <QDBusMessage>
#include <QDBusObjectPath>
#include <QDBusReply>
#include <QDBusVariant>
#include <QDebug>
#include <QProcessEnvironment>

#include <pwd.h>
#include <unistd.h>

namespace veyra::polkit_agent {

class PolkitListenerBridge final : public PolkitQt1::Agent::Listener {
    Q_OBJECT

public:
    explicit PolkitListenerBridge(PolkitAgentController* owner, QObject* parent = nullptr)
        : PolkitQt1::Agent::Listener(parent)
        , m_owner(owner) {}

public Q_SLOTS:
    void initiateAuthentication(
        const QString& actionId,
        const QString& message,
        const QString& iconName,
        const PolkitQt1::Details& details,
        const QString& cookie,
        const PolkitQt1::Identity::List& identities,
        PolkitQt1::Agent::AsyncResult* result) override {
        m_owner->enqueueAuthentication(actionId, message, iconName, details, cookie, identities, result);
    }

    bool initiateAuthenticationFinish() override {
        return true;
    }

    void cancelAuthentication() override {
        m_owner->handleDaemonCancel();
    }

private:
    PolkitAgentController* m_owner = nullptr;
};

QVariantList buildIdentityChoices(const PolkitQt1::Identity::List& identities) {
    QVariantList out;
    for (int i = 0; i < identities.size(); ++i) {
        PolkitQt1::Identity id = identities.at(i);
        PolkitQt1::UnixUserIdentity unixUser = id.toUnixUserIdentity();
        const uid_t uid = unixUser.isValid() ? unixUser.uid() : static_cast<uid_t>(-1);
        QString username = id.toString();
        if (username.startsWith(QStringLiteral("unix-user:")))
            username = username.mid(10);
        QString fullName;
        if (unixUser.isValid()) {
            if (const passwd* pw = ::getpwuid(uid)) {
                username = QString::fromLocal8Bit(pw->pw_name);
                const QString gecos = QString::fromLocal8Bit(pw->pw_gecos).section(QLatin1Char(','), 0, 0).trimmed();
                if (!gecos.isEmpty() && gecos != username)
                    fullName = gecos;
            }
        }
        const QString label = fullName.isEmpty()
            ? username
            : QStringLiteral("%1 (%2)").arg(fullName, username);
        out.append(QVariantMap{
            { QStringLiteral("index"), i },
            { QStringLiteral("username"), username },
            { QStringLiteral("displayName"), label },
            { QStringLiteral("uid"), static_cast<qint64>(uid) },
        });
    }
    return out;
}

QVariantList buildDetailRows(const QString& actionId, const PolkitQt1::Details& details) {
    QVariantList rows;
    if (!actionId.isEmpty()) {
        rows.append(QVariantMap{
            { QStringLiteral("key"), QStringLiteral("Action ID") },
            { QStringLiteral("value"), actionId },
        });
    }
    const QStringList keys = details.keys();
    for (const QString& k : keys) {
        if (k.startsWith(QStringLiteral("polkit.")) && k != QStringLiteral("polkit.gettext_domain")) {
            // Keep program/command_line/user info when provided, skip opaque internal hints if empty
        }
        const QString val = details.lookup(k);
        if (!val.isEmpty()) {
            rows.append(QVariantMap{
                { QStringLiteral("key"), k },
                { QStringLiteral("value"), val },
            });
        }
    }
    return rows;
}

QString formatPromptLabel(const QString& rawRequest, bool isChinese) {
    const QString trimmed = rawRequest.trimmed();
    if (trimmed.isEmpty()
        || trimmed.compare(QStringLiteral("Password:"), Qt::CaseInsensitive) == 0
        || trimmed.compare(QStringLiteral("Password"), Qt::CaseInsensitive) == 0
        || trimmed == QStringLiteral("密码：")
        || trimmed == QStringLiteral("密码:")) {
        return isChinese ? QStringLiteral("密码") : QStringLiteral("Password");
    }
    if (trimmed.endsWith(QLatin1Char(':')) || trimmed.endsWith(QStringLiteral("：")))
        return trimmed.left(trimmed.size() - 1);
    return trimmed;
}

PolkitAgentController::PolkitAgentController(bool preferChinese, QObject* parent)
    : QObject(parent)
    , m_preferChinese(preferChinese) {
    m_regTimer.setInterval(500);
    connect(&m_regTimer, &QTimer::timeout, this, &PolkitAgentController::attemptRegistration);
}

PolkitAgentController::~PolkitAgentController() {
    disposeSession();
}

void PolkitAgentController::setPreferChinese(bool preferChinese) {
    if (m_preferChinese == preferChinese)
        return;
    m_preferChinese = preferChinese;
    if (m_active && m_session == nullptr && !m_demoMode)
        m_promptLabel = formatPromptLabel({}, m_preferChinese);
}

void PolkitAgentController::setSelectedIdentityIndex(int index) {
    if (index < 0 || index >= m_current.identities.size())
        return;
    if (m_selectedIdentityIndex == index)
        return;
    m_selectedIdentityIndex = index;
    emit selectedIdentityChanged();
    if (m_active && !m_demoMode && m_session != nullptr) {
        m_switchingIdentity = true;
        m_errorMessage.clear();
        m_infoMessage.clear();
        emit feedbackChanged();
        m_session->cancel();
    }
}

QString PolkitAgentController::resolveGraphicalSessionId() {
    QDBusMessage msg = QDBusMessage::createMethodCall(
        QStringLiteral("org.freedesktop.login1"),
        QStringLiteral("/org/freedesktop/login1/user/self"),
        QStringLiteral("org.freedesktop.DBus.Properties"),
        QStringLiteral("Get"));
    msg << QStringLiteral("org.freedesktop.login1.User") << QStringLiteral("Display");

    const QDBusReply<QDBusVariant> reply = QDBusConnection::systemBus().call(msg, QDBus::Block, 2000);
    if (reply.isValid()) {
        const QVariant inner = reply.value().variant();
        if (inner.canConvert<QDBusArgument>()) {
            const auto arg = inner.value<QDBusArgument>();
            QString sessionId;
            QDBusObjectPath sessionPath;
            arg.beginStructure();
            arg >> sessionId >> sessionPath;
            arg.endStructure();
            if (!sessionId.isEmpty())
                return sessionId;
        }
    }

    const QString envSid = qEnvironmentVariable("XDG_SESSION_ID").trimmed();
    if (!envSid.isEmpty())
        return envSid;
    return {};
}

bool PolkitAgentController::startAgent() {
    if (m_listener == nullptr)
        m_listener = new PolkitListenerBridge(this, this);
    m_regAttempts = 0;
    attemptRegistration();
    if (!m_registered) {
        m_regTimer.start();
        return false;
    }
    return true;
}

void PolkitAgentController::attemptRegistration() {
    if (m_registered || m_listener == nullptr) {
        m_regTimer.stop();
        return;
    }
    ++m_regAttempts;
    const QString objectPath = QStringLiteral("/org/veyra/PolicyKit1/AuthenticationAgent");
    const QString sessionId = resolveGraphicalSessionId();

    bool ok = false;
    if (!sessionId.isEmpty()) {
        PolkitQt1::UnixSessionSubject subject(sessionId);
        ok = m_listener->registerListener(subject, objectPath);
    }
    if (!ok) {
        PolkitQt1::UnixSessionSubject pidSubject(static_cast<qint64>(::getpid()));
        ok = m_listener->registerListener(pidSubject, objectPath);
    }

    if (ok) {
        m_registered = true;
        m_regTimer.stop();
        emit registeredChanged();
        qInfo() << "veyra-polkit-agent registered at" << objectPath << "sessionId=" << sessionId;
    } else if (m_regAttempts >= 20) {
        m_regTimer.stop();
        qWarning() << "veyra-polkit-agent failed to register authentication agent after" << m_regAttempts << "attempts";
    }
}

void PolkitAgentController::enqueueAuthentication(
    const QString& actionId,
    const QString& message,
    const QString& iconName,
    const PolkitQt1::Details& details,
    const QString& cookie,
    const PolkitQt1::Identity::List& identities,
    PolkitQt1::Agent::AsyncResult* result) {
    PendingAuthRequest req;
    req.actionId = actionId;
    req.message = message;
    req.iconName = iconName;
    req.details = details;
    req.cookie = cookie;
    req.identities = identities;
    req.result = result;
    m_queue.enqueue(std::move(req));

    if (!m_active)
        beginNextRequest();
}

void PolkitAgentController::beginNextRequest() {
    if (m_queue.isEmpty())
        return;

    m_current = m_queue.dequeue();
    m_demoMode = false;
    m_userCancelled = false;
    m_daemonCancelled = false;
    m_switchingIdentity = false;
    m_resultCompleted = false;
    m_authenticating = false;
    m_waitingForPrompt = true;
    m_echoOn = false;
    m_errorMessage.clear();
    m_infoMessage.clear();
    m_identityChoices = buildIdentityChoices(m_current.identities);
    m_detailRows = buildDetailRows(m_current.actionId, m_current.details);

    int defaultIdx = 0;
    const QString currentUser = qEnvironmentVariable("USER");
    for (int i = 0; i < m_identityChoices.size(); ++i) {
        if (m_identityChoices.at(i).toMap().value(QStringLiteral("username")).toString() == currentUser) {
            defaultIdx = i;
            break;
        }
    }
    m_selectedIdentityIndex = m_identityChoices.isEmpty() ? 0 : defaultIdx;
    m_promptLabel = formatPromptLabel({}, m_preferChinese);
    m_active = true;

    emit requestStateChanged();
    emit selectedIdentityChanged();
    emit sessionStateChanged();
    emit feedbackChanged();

    startAttempt();
}

void PolkitAgentController::startAttempt() {
    disposeSession();

    if (m_current.identities.isEmpty()) {
        m_errorMessage = m_preferChinese
            ? QStringLiteral("未找到可用的管理员授权账户。")
            : QStringLiteral("No administrator identities are available for this action.");
        m_waitingForPrompt = false;
        emit feedbackChanged();
        emit sessionStateChanged();
        return;
    }

    const int idx = qBound(0, m_selectedIdentityIndex, m_current.identities.size() - 1);
    const PolkitQt1::Identity identity = m_current.identities.at(idx);

    m_waitingForPrompt = true;
    m_authenticating = false;
    emit sessionStateChanged();

    m_session = new PolkitQt1::Agent::Session(identity, m_current.cookie, nullptr, this);
    connect(m_session, &PolkitQt1::Agent::Session::request, this, &PolkitAgentController::onSessionRequest);
    connect(m_session, &PolkitQt1::Agent::Session::completed, this, &PolkitAgentController::onSessionCompleted);
    connect(m_session, &PolkitQt1::Agent::Session::showError, this, &PolkitAgentController::onSessionShowError);
    connect(m_session, &PolkitQt1::Agent::Session::showInfo, this, &PolkitAgentController::onSessionShowInfo);
    m_session->initiate();
}

void PolkitAgentController::onSessionRequest(const QString& request, bool echo) {
    m_promptLabel = formatPromptLabel(request, m_preferChinese);
    m_echoOn = echo;
    m_waitingForPrompt = false;
    m_authenticating = false;
    emit sessionStateChanged();
}

void PolkitAgentController::onSessionShowError(const QString& text) {
    if (!text.trimmed().isEmpty()) {
        m_errorMessage = text.trimmed();
        emit feedbackChanged();
    }
}

void PolkitAgentController::onSessionShowInfo(const QString& text) {
    if (!text.trimmed().isEmpty()) {
        m_infoMessage = text.trimmed();
        emit feedbackChanged();
    }
}

void PolkitAgentController::onSessionCompleted(bool gainedAuthorization) {
    disposeSession();

    if (m_switchingIdentity) {
        m_switchingIdentity = false;
        startAttempt();
        return;
    }

    if (m_userCancelled || m_daemonCancelled) {
        finishActiveRequest(true);
        return;
    }

    if (gainedAuthorization) {
        finishActiveRequest(false);
        return;
    }

    m_authenticating = false;
    if (m_errorMessage.isEmpty()) {
        m_errorMessage = m_preferChinese
            ? QStringLiteral("密码不正确或授权失败，请重试。")
            : QStringLiteral("Incorrect password or authentication failed. Please try again.");
    }
    emit feedbackChanged();
    emit sessionStateChanged();
    startAttempt();
}

void PolkitAgentController::handleDaemonCancel() {
    if (!m_active)
        return;
    if (m_demoMode) {
        finishActiveRequest(true);
        return;
    }
    m_daemonCancelled = true;
    if (m_session != nullptr)
        m_session->cancel();
    else
        finishActiveRequest(true);
}

void PolkitAgentController::submitResponse(const QString& response) {
    if (!m_active || m_authenticating)
        return;

    if (m_demoMode) {
        if (response == QStringLiteral("demo")) {
            finishActiveRequest(false);
        } else {
            m_errorMessage = m_preferChinese
                ? QStringLiteral("密码不正确或授权失败，请重试。")
                : QStringLiteral("Incorrect password or authentication failed. Please try again.");
            emit feedbackChanged();
        }
        return;
    }

    if (m_session == nullptr || m_waitingForPrompt)
        return;

    m_errorMessage.clear();
    m_authenticating = true;
    emit feedbackChanged();
    emit sessionStateChanged();
    m_session->setResponse(response);
}

void PolkitAgentController::cancel() {
    if (!m_active)
        return;
    if (m_demoMode) {
        finishActiveRequest(true);
        return;
    }
    m_userCancelled = true;
    if (m_session != nullptr)
        m_session->cancel();
    else
        finishActiveRequest(true);
}

void PolkitAgentController::finishActiveRequest(bool cancelled) {
    disposeSession();
    if (!m_resultCompleted && m_current.result != nullptr) {
        m_resultCompleted = true;
        if (cancelled && m_userCancelled)
            m_current.result->setError(QStringLiteral("Request dismissed"));
        m_current.result->setCompleted();
    }

    m_current = PendingAuthRequest{};
    m_demoMode = false;
    m_active = false;
    m_authenticating = false;
    m_waitingForPrompt = false;
    m_echoOn = false;
    m_userCancelled = false;
    m_daemonCancelled = false;
    m_switchingIdentity = false;
    m_identityChoices.clear();
    m_detailRows.clear();
    m_promptLabel.clear();
    m_errorMessage.clear();
    m_infoMessage.clear();

    emit requestStateChanged();
    emit sessionStateChanged();
    emit feedbackChanged();

    if (!m_queue.isEmpty())
        beginNextRequest();
}

void PolkitAgentController::disposeSession() {
    if (m_session != nullptr) {
        m_session->disconnect(this);
        m_session->deleteLater();
        m_session = nullptr;
    }
}

void PolkitAgentController::triggerDemoRequest() {
    disposeSession();
    m_current = PendingAuthRequest{};
    m_current.actionId = QStringLiteral("org.freedesktop.timedate1.set-timezone");
    m_current.message = m_preferChinese
        ? QStringLiteral("更改系统时区需要管理员授权。")
        : QStringLiteral("Authentication is required to set the system timezone.");
    m_current.iconName = QStringLiteral("preferences-system-time");
    m_demoMode = true;
    m_active = true;
    m_authenticating = false;
    m_waitingForPrompt = false;
    m_echoOn = false;
    m_errorMessage.clear();
    m_infoMessage.clear();
    m_promptLabel = formatPromptLabel({}, m_preferChinese);
    const QString user = qEnvironmentVariable("USER", QStringLiteral("alex"));
    m_identityChoices = {
        QVariantMap{
            { QStringLiteral("index"), 0 },
            { QStringLiteral("username"), user },
            { QStringLiteral("displayName"), user },
            { QStringLiteral("uid"), static_cast<qint64>(::getuid()) },
        }
    };
    m_selectedIdentityIndex = 0;
    m_detailRows = {
        QVariantMap{
            { QStringLiteral("key"), QStringLiteral("Action ID") },
            { QStringLiteral("value"), m_current.actionId },
        },
        QVariantMap{
            { QStringLiteral("key"), QStringLiteral("polkit.vendor") },
            { QStringLiteral("value"), QStringLiteral("The systemd Project") },
        },
    };

    emit requestStateChanged();
    emit selectedIdentityChanged();
    emit sessionStateChanged();
    emit feedbackChanged();
}

} // namespace veyra::polkit_agent

#include "polkit_agent_controller.moc"
