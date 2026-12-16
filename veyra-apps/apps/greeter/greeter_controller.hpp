#pragma once

#include <QObject>
#include <QString>
#include <QStringList>
#include <QVariantList>

namespace veyra::greeter {

/// Clean-room greetd IPC + Wayland handoff controller for `veyra-greeter`.
class GreeterController : public QObject {
    Q_OBJECT

    Q_PROPERTY(QVariantList users READ users NOTIFY usersChanged)
    Q_PROPERTY(QString selectedUser READ selectedUser WRITE setSelectedUser NOTIFY selectedUserChanged)
    Q_PROPERTY(QString wallpaperPath READ wallpaperPath NOTIFY wallpaperPathChanged)
    Q_PROPERTY(QString osName READ osName CONSTANT)
    Q_PROPERTY(bool isChinese READ isChinese CONSTANT)
    Q_PROPERTY(bool authenticating READ authenticating NOTIFY authenticatingChanged)
    Q_PROPERTY(bool handoffPending READ handoffPending NOTIFY handoffPendingChanged)
    Q_PROPERTY(QString errorMessage READ errorMessage NOTIFY errorMessageChanged)
    Q_PROPERTY(QString statusMessage READ statusMessage NOTIFY statusMessageChanged)

public:
    explicit GreeterController(QObject* parent = nullptr);

    [[nodiscard]] QVariantList users() const { return m_users; }
    [[nodiscard]] QString selectedUser() const { return m_selectedUser; }
    [[nodiscard]] QString wallpaperPath() const { return m_wallpaperPath; }
    [[nodiscard]] QString osName() const { return m_osName; }
    [[nodiscard]] bool isChinese() const { return m_isChinese; }
    [[nodiscard]] bool authenticating() const { return m_authenticating; }
    [[nodiscard]] bool handoffPending() const { return m_handoffPending; }
    [[nodiscard]] QString errorMessage() const { return m_errorMessage; }
    [[nodiscard]] QString statusMessage() const { return m_statusMessage; }

    void setGreetdSocketPath(const QString& path);
    void setCompositorIpcSocketPath(const QString& path);
    void setHandoffSocketPath(const QString& path);
    void setSessionCommand(const QStringList& cmd);
    void setWallpaperPath(const QString& path);
    void setQuitOnHandoff(bool quit);

    void loadUsersFromPasswd(
        const QString& passwdPath = QStringLiteral("/etc/passwd"),
        const QString& preferredUser = QString());

    Q_INVOKABLE void setSelectedUser(const QString& username);
    Q_INVOKABLE void clearError();
    Q_INVOKABLE void authenticate(const QString& username, const QString& password);
    Q_INVOKABLE void completeHandoff();
    Q_INVOKABLE void powerAction(const QString& action);
    Q_INVOKABLE QString trBi(const QString& en, const QString& zh) const;

signals:
    void usersChanged();
    void selectedUserChanged();
    void wallpaperPathChanged();
    void authenticatingChanged();
    void handoffPendingChanged();
    void errorMessageChanged();
    void statusMessageChanged();
    void authenticated();
    void authFailed(const QString& message);
    void handoffStarted();

private:
    void detectEnvironment();
    void resolveDefaultWallpaper();
    bool greetdRoundTrip(const QByteArray& requestJson, QByteArray& responseJson, QString& errOut) const;
    void sendCancelSessionBestEffort() const;
    bool notifyCompositorPrepareHandoff(QString& errOut) const;
    void setError(const QString& msg);
    void setStatus(const QString& msg);

    QVariantList m_users;
    QString m_selectedUser;
    QString m_wallpaperPath;
    QString m_osName = QStringLiteral("Nadi OS");
    bool m_isChinese = false;
    bool m_authenticating = false;
    bool m_handoffPending = false;
    bool m_quitOnHandoff = true;
    QString m_errorMessage;
    QString m_statusMessage;

    QString m_greetdSocket;
    QString m_ipcSocket;
    QString m_handoffSocket;
    QStringList m_sessionCmd = { QStringLiteral("veyra-session") };
};

} // namespace veyra::greeter
