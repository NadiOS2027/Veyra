#include "greeter_controller.hpp"

#include <QCoreApplication>
#include <QFile>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QProcess>
#include <QRegularExpression>
#include <QTextStream>
#include <QVariantMap>

#include <cerrno>
#include <cstdint>
#include <cstring>
#include <sys/socket.h>
#include <sys/time.h>
#include <sys/un.h>
#include <unistd.h>

namespace veyra::greeter {

namespace {

bool writeExact(int fd, const void* data, size_t len) {
    const auto* ptr = static_cast<const char*>(data);
    size_t sent = 0;
    while (sent < len) {
        const ssize_t n = ::write(fd, ptr + sent, len - sent);
        if (n < 0) {
            if (errno == EINTR)
                continue;
            return false;
        }
        sent += static_cast<size_t>(n);
    }
    return true;
}

bool readExact(int fd, void* data, size_t len) {
    auto* ptr = static_cast<char*>(data);
    size_t recvd = 0;
    while (recvd < len) {
        const ssize_t n = ::read(fd, ptr + recvd, len - recvd);
        if (n < 0) {
            if (errno == EINTR)
                continue;
            return false;
        }
        if (n == 0)
            return false;
        recvd += static_cast<size_t>(n);
    }
    return true;
}

int connectUnixSocket(const QString& path, int timeoutMs, QString& errOut) {
    const QByteArray utf8 = path.toUtf8();
    sockaddr_un addr{};
    if (utf8.isEmpty() || static_cast<size_t>(utf8.size()) >= sizeof(addr.sun_path)) {
        errOut = QStringLiteral("Invalid Unix socket path: %1").arg(path);
        return -1;
    }

    const int fd = ::socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
    if (fd < 0) {
        errOut = QStringLiteral("socket() failed: %1").arg(QString::fromLocal8Bit(std::strerror(errno)));
        return -1;
    }

    timeval tv{};
    tv.tv_sec = timeoutMs / 1000;
    tv.tv_usec = (timeoutMs % 1000) * 1000;
    ::setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &tv, sizeof(tv));
    ::setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &tv, sizeof(tv));

    addr.sun_family = AF_UNIX;
    std::memcpy(addr.sun_path, utf8.constData(), static_cast<size_t>(utf8.size()) + 1);

    if (::connect(fd, reinterpret_cast<const sockaddr*>(&addr), sizeof(addr)) != 0) {
        errOut = QStringLiteral("connect(%1) failed: %2")
                     .arg(path, QString::fromLocal8Bit(std::strerror(errno)));
        ::close(fd);
        return -1;
    }
    return fd;
}

bool isValidLoginShell(const QString& shell) {
    if (shell.isEmpty())
        return false;
    return !shell.endsWith(QStringLiteral("/nologin"))
        && !shell.endsWith(QStringLiteral("/false"));
}

} // namespace

GreeterController::GreeterController(QObject* parent)
    : QObject(parent)
    , m_greetdSocket(qEnvironmentVariable("GREETD_SOCK"))
    , m_ipcSocket(qEnvironmentVariable("VEYRA_IPC_SOCKET"))
    , m_handoffSocket(qEnvironmentVariable("VEYRA_HANDOFF_SOCKET")) {
    detectEnvironment();
    resolveDefaultWallpaper();
    loadUsersFromPasswd();
}

void GreeterController::detectEnvironment() {
    QFile osRelease(QStringLiteral("/etc/os-release"));
    if (osRelease.open(QIODevice::ReadOnly | QIODevice::Text)) {
        QTextStream in(&osRelease);
        while (!in.atEnd()) {
            const QString line = in.readLine().trimmed();
            if (line.startsWith(QStringLiteral("NAME="))) {
                QString val = line.mid(5).trimmed();
                if (val.startsWith(QLatin1Char('"')) && val.endsWith(QLatin1Char('"')) && val.size() >= 2)
                    val = val.mid(1, val.size() - 2);
                if (!val.isEmpty())
                    m_osName = val;
            }
        }
    }

    QString lang = qEnvironmentVariable("LC_ALL");
    if (lang.isEmpty())
        lang = qEnvironmentVariable("LANG");
    if (lang.isEmpty()) {
        QFile localeConf(QStringLiteral("/etc/locale.conf"));
        if (localeConf.open(QIODevice::ReadOnly | QIODevice::Text)) {
            QTextStream in(&localeConf);
            while (!in.atEnd()) {
                const QString line = in.readLine().trimmed();
                if (line.startsWith(QStringLiteral("LANG="))) {
                    lang = line.mid(5).trimmed().remove(QLatin1Char('"'));
                    break;
                }
            }
        }
    }
    m_isChinese = lang.toLower().startsWith(QStringLiteral("zh"));
}

void GreeterController::resolveDefaultWallpaper() {
    const QString envWp = qEnvironmentVariable("VEYRA_GREETER_WALLPAPER").trimmed();
    if (!envWp.isEmpty() && QFileInfo::exists(envWp)) {
        m_wallpaperPath = envWp;
        return;
    }

    const QStringList candidates = {
        QStringLiteral("/run/current-system/sw/share/backgrounds/veyra/veyra-prism-dark.png"),
        QStringLiteral("/usr/share/backgrounds/veyra/veyra-prism-dark.png"),
        QStringLiteral("/run/current-system/sw/share/veyra/wallpapers/veyra-prism-dark.png"),
        QStringLiteral("/usr/share/veyra/wallpapers/veyra-prism-dark.png"),
    };
    for (const QString& candidate : candidates) {
        if (QFileInfo::exists(candidate)) {
            m_wallpaperPath = candidate;
            return;
        }
    }
}

void GreeterController::setGreetdSocketPath(const QString& path) {
    m_greetdSocket = path.trimmed();
}

void GreeterController::setCompositorIpcSocketPath(const QString& path) {
    m_ipcSocket = path.trimmed();
}

void GreeterController::setHandoffSocketPath(const QString& path) {
    m_handoffSocket = path.trimmed();
}

void GreeterController::setSessionCommand(const QStringList& cmd) {
    if (!cmd.isEmpty())
        m_sessionCmd = cmd;
}

void GreeterController::setWallpaperPath(const QString& path) {
    if (m_wallpaperPath != path) {
        m_wallpaperPath = path;
        emit wallpaperPathChanged();
    }
}

void GreeterController::setQuitOnHandoff(bool quit) {
    m_quitOnHandoff = quit;
}

void GreeterController::loadUsersFromPasswd(const QString& passwdPath, const QString& preferredUser) {
    QVariantList found;
    QFile file(passwdPath);
    if (file.open(QIODevice::ReadOnly | QIODevice::Text)) {
        QTextStream in(&file);
        while (!in.atEnd()) {
            const QString line = in.readLine().trimmed();
            if (line.isEmpty() || line.startsWith(QLatin1Char('#')))
                continue;
            const QStringList parts = line.split(QLatin1Char(':'));
            if (parts.size() < 7)
                continue;
            bool ok = false;
            const int uid = parts[2].toInt(&ok);
            if (!ok || uid < 1000 || uid >= 65534)
                continue;
            const QString& username = parts[0];
            if (username == QStringLiteral("greeter") || username == QStringLiteral("nobody"))
                continue;
            if (!isValidLoginShell(parts[6]))
                continue;
            QString gecos = parts[4].section(QLatin1Char(','), 0, 0).trimmed();
            if (gecos.isEmpty())
                gecos = username;
            QVariantMap entry;
            entry.insert(QStringLiteral("username"), username);
            entry.insert(QStringLiteral("displayName"), gecos);
            entry.insert(QStringLiteral("homeDir"), parts[5]);
            found.append(entry);
        }
    }

    m_users = found;
    emit usersChanged();

    QString nextSelected;
    if (!preferredUser.isEmpty()) {
        nextSelected = preferredUser;
    } else if (!found.isEmpty()) {
        nextSelected = found.first().toMap().value(QStringLiteral("username")).toString();
    }
    setSelectedUser(nextSelected);
}

void GreeterController::setSelectedUser(const QString& username) {
    const QString trimmed = username.trimmed();
    if (m_selectedUser != trimmed) {
        m_selectedUser = trimmed;
        emit selectedUserChanged();
    }
}

void GreeterController::clearError() {
    setError(QString());
}

void GreeterController::setError(const QString& msg) {
    if (m_errorMessage != msg) {
        m_errorMessage = msg;
        emit errorMessageChanged();
    }
}

void GreeterController::setStatus(const QString& msg) {
    if (m_statusMessage != msg) {
        m_statusMessage = msg;
        emit statusMessageChanged();
    }
}

QString GreeterController::trBi(const QString& en, const QString& zh) const {
    return m_isChinese ? zh : en;
}

bool GreeterController::greetdRoundTrip(
    const QByteArray& requestJson,
    QByteArray& responseJson,
    QString& errOut) const {
    if (m_greetdSocket.isEmpty()) {
        errOut = trBi(
            QStringLiteral("GREETD_SOCK is not set"),
            QStringLiteral("未设置 GREETD_SOCK"));
        return false;
    }

    const int fd = connectUnixSocket(m_greetdSocket, 10000, errOut);
    if (fd < 0)
        return false;

    const auto len = static_cast<uint32_t>(requestJson.size());
    bool ok = writeExact(fd, &len, sizeof(len))
        && writeExact(fd, requestJson.constData(), static_cast<size_t>(requestJson.size()));
    if (!ok) {
        errOut = trBi(
            QStringLiteral("Failed writing to greetd socket"),
            QStringLiteral("写入 greetd 套接字失败"));
        ::close(fd);
        return false;
    }

    uint32_t replyLen = 0;
    if (!readExact(fd, &replyLen, sizeof(replyLen)) || replyLen == 0 || replyLen > 1024 * 1024) {
        errOut = trBi(
            QStringLiteral("Invalid or empty reply from greetd"),
            QStringLiteral("greetd 返回了无效响应"));
        ::close(fd);
        return false;
    }

    responseJson.resize(static_cast<int>(replyLen));
    ok = readExact(fd, responseJson.data(), replyLen);
    ::close(fd);
    if (!ok) {
        errOut = trBi(
            QStringLiteral("Failed reading reply payload from greetd"),
            QStringLiteral("读取 greetd 响应失败"));
        return false;
    }
    return true;
}

void GreeterController::sendCancelSessionBestEffort() const {
    if (m_greetdSocket.isEmpty())
        return;
    const QByteArray payload = QJsonDocument(QJsonObject{
        { QStringLiteral("type"), QStringLiteral("cancel_session") },
    }).toJson(QJsonDocument::Compact);
    QByteArray ignored;
    QString err;
    (void)greetdRoundTrip(payload, ignored, err);
}

bool GreeterController::notifyCompositorPrepareHandoff(QString& errOut) const {
    if (m_ipcSocket.isEmpty())
        return true;

    const int fd = connectUnixSocket(m_ipcSocket, 2000, errOut);
    if (fd < 0)
        return false;

    const QByteArray cmd = "{\"version\":1,\"cmd\":\"prepare_handoff\"}\n";
    if (!writeExact(fd, cmd.constData(), static_cast<size_t>(cmd.size()))) {
        errOut = QStringLiteral("Failed sending prepare_handoff to compositor IPC");
        ::close(fd);
        return false;
    }

    // Read newline-delimited JSON lines until we receive the reply for prepare_handoff
    // (the compositor pushes an initial state snapshot line upon accept()).
    QByteArray buffer;
    char chunk[1024];
    for (int iter = 0; iter < 32; ++iter) {
        const ssize_t n = ::read(fd, chunk, sizeof(chunk));
        if (n <= 0)
            break;
        buffer.append(chunk, static_cast<int>(n));
        int nl = -1;
        while ((nl = buffer.indexOf('\n')) >= 0) {
            const QByteArray line = buffer.left(nl).trimmed();
            buffer.remove(0, nl + 1);
            if (line.isEmpty())
                continue;
            const QJsonDocument doc = QJsonDocument::fromJson(line);
            if (!doc.isObject())
                continue;
            const QJsonObject obj = doc.object();
            if (obj.value(QStringLiteral("type")).toString() == QStringLiteral("reply")) {
                const bool ok = obj.value(QStringLiteral("ok")).toBool(false);
                if (!ok) {
                    errOut = QStringLiteral("Compositor rejected prepare_handoff: %1")
                                 .arg(obj.value(QStringLiteral("error")).toString());
                }
                ::close(fd);
                return ok;
            }
        }
    }
    ::close(fd);
    errOut = QStringLiteral("Timed out waiting for compositor prepare_handoff reply");
    return false;
}

void GreeterController::authenticate(const QString& username, const QString& password) {
    if (m_authenticating || m_handoffPending)
        return;

    const QString user = username.trimmed().isEmpty() ? m_selectedUser : username.trimmed();
    if (user.isEmpty()) {
        const QString msg = trBi(QStringLiteral("Select or enter a user"), QStringLiteral("请选择或输入用户名"));
        setError(msg);
        emit authFailed(msg);
        return;
    }

    setSelectedUser(user);
    clearError();
    setStatus(trBi(QStringLiteral("Authenticating..."), QStringLiteral("正在验证...")));
    m_authenticating = true;
    emit authenticatingChanged();

    auto fail = [this](const QString& msg) {
        sendCancelSessionBestEffort();
        m_authenticating = false;
        emit authenticatingChanged();
        setStatus(QString());
        setError(msg);
        emit authFailed(msg);
    };

    QByteArray req = QJsonDocument(QJsonObject{
        { QStringLiteral("type"), QStringLiteral("create_session") },
        { QStringLiteral("username"), user },
    }).toJson(QJsonDocument::Compact);

    QByteArray respBytes;
    QString err;
    if (!greetdRoundTrip(req, respBytes, err)) {
        fail(err);
        return;
    }

    for (int step = 0; step < 8; ++step) {
        const QJsonDocument doc = QJsonDocument::fromJson(respBytes);
        if (!doc.isObject()) {
            fail(trBi(QStringLiteral("Malformed greetd response"), QStringLiteral("greetd 响应格式错误")));
            return;
        }
        const QJsonObject obj = doc.object();
        const QString type = obj.value(QStringLiteral("type")).toString();
        if (type == QStringLiteral("success")) {
            m_authenticating = false;
            emit authenticatingChanged();
            m_handoffPending = true;
            emit handoffPendingChanged();
            setStatus(trBi(QStringLiteral("Entering desktop..."), QStringLiteral("正在进入桌面...")));
            emit authenticated();
            return;
        }
        if (type == QStringLiteral("error")) {
            const QString errType = obj.value(QStringLiteral("error_type")).toString();
            const QString desc = obj.value(QStringLiteral("description")).toString();
            if (errType == QStringLiteral("auth_error")) {
                fail(trBi(
                    QStringLiteral("Incorrect password, please try again"),
                    QStringLiteral("密码错误，请重试")));
            } else {
                fail(desc.isEmpty() ? trBi(QStringLiteral("Authentication failed"), QStringLiteral("认证失败")) : desc);
            }
            return;
        }
        if (type == QStringLiteral("auth_message")) {
            const QString msgType = obj.value(QStringLiteral("auth_message_type")).toString();
            QJsonObject replyObj{
                { QStringLiteral("type"), QStringLiteral("post_auth_message_response") },
            };
            if (msgType == QStringLiteral("secret") || msgType == QStringLiteral("visible")) {
                replyObj.insert(QStringLiteral("response"), password);
            } else {
                if (msgType == QStringLiteral("error"))
                    setError(obj.value(QStringLiteral("auth_message")).toString());
                replyObj.insert(QStringLiteral("response"), QJsonValue::Null);
            }
            req = QJsonDocument(replyObj).toJson(QJsonDocument::Compact);
            if (!greetdRoundTrip(req, respBytes, err)) {
                fail(err);
                return;
            }
            continue;
        }
        fail(trBi(QStringLiteral("Unexpected greetd state"), QStringLiteral("greetd 返回未知状态")));
        return;
    }

    fail(trBi(QStringLiteral("Authentication exceeded maximum prompts"), QStringLiteral("认证步骤过多")));
}

void GreeterController::completeHandoff() {
    QJsonArray cmdArr;
    for (const QString& part : m_sessionCmd)
        cmdArr.append(part);

    QJsonArray envArr;
    envArr.append(QStringLiteral("VEYRA_HANDOFF_ENTRANCE=1"));
    if (!m_handoffSocket.isEmpty())
        envArr.append(QStringLiteral("VEYRA_HANDOFF_SOCKET=%1").arg(m_handoffSocket));

    const QByteArray req = QJsonDocument(QJsonObject{
        { QStringLiteral("type"), QStringLiteral("start_session") },
        { QStringLiteral("cmd"), cmdArr },
        { QStringLiteral("env"), envArr },
    }).toJson(QJsonDocument::Compact);

    QByteArray respBytes;
    QString err;
    if (!greetdRoundTrip(req, respBytes, err)) {
        m_handoffPending = false;
        emit handoffPendingChanged();
        sendCancelSessionBestEffort();
        setError(err);
        emit authFailed(err);
        return;
    }

    const QJsonObject obj = QJsonDocument::fromJson(respBytes).object();
    if (obj.value(QStringLiteral("type")).toString() != QStringLiteral("success")) {
        const QString desc = obj.value(QStringLiteral("description")).toString();
        m_handoffPending = false;
        emit handoffPendingChanged();
        sendCancelSessionBestEffort();
        const QString msg = desc.isEmpty()
            ? trBi(QStringLiteral("Failed starting session"), QStringLiteral("启动会话失败"))
            : desc;
        setError(msg);
        emit authFailed(msg);
        return;
    }

    QString ipcErr;
    if (!notifyCompositorPrepareHandoff(ipcErr))
        qWarning("veyra-greeter: %s", qPrintable(ipcErr));

    emit handoffStarted();
    if (m_quitOnHandoff)
        QCoreApplication::quit();
}

void GreeterController::powerAction(const QString& action) {
    if (action != QStringLiteral("suspend")
        && action != QStringLiteral("reboot")
        && action != QStringLiteral("poweroff")) {
        return;
    }
    QProcess::startDetached(QStringLiteral("systemctl"), { action });
}

} // namespace veyra::greeter
