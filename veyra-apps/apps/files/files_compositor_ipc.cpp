#include "files_compositor_ipc.hpp"

#include <QDir>
#include <QElapsedTimer>
#include <QFileInfo>
#include <QFileInfoList>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QStandardPaths>

namespace veyra::files {

FilesCompositorIpc::FilesCompositorIpc(QObject* parent)
    : QObject(parent) {
    connect(&m_socket, &QLocalSocket::connected, this, [this]() {
        m_socket.write("{\"version\":1,\"cmd\":\"get_state\"}\n");
        m_socket.flush();
    });
    connect(&m_socket, &QLocalSocket::readyRead, this, &FilesCompositorIpc::onReadyRead);
    connect(&m_socket, &QLocalSocket::disconnected, this, &FilesCompositorIpc::onDisconnected);
    connect(&m_socket, &QLocalSocket::errorOccurred, this, [this](QLocalSocket::LocalSocketError) {
        if (m_watching && !m_reconnectTimer.isActive())
            m_reconnectTimer.start();
    });

    m_reconnectTimer.setInterval(1500);
    m_reconnectTimer.setSingleShot(true);
    connect(&m_reconnectTimer, &QTimer::timeout, this, &FilesCompositorIpc::tryConnect);
}

QString FilesCompositorIpc::findSocketPath() {
    const QString explicitSock = qEnvironmentVariable("VEYRA_IPC_SOCKET").trimmed();
    if (!explicitSock.isEmpty() && QFileInfo::exists(explicitSock))
        return explicitSock;

    QString runtimeDir = qEnvironmentVariable("XDG_RUNTIME_DIR").trimmed();
    if (runtimeDir.isEmpty())
        runtimeDir = QStandardPaths::writableLocation(QStandardPaths::RuntimeLocation);
    if (runtimeDir.isEmpty())
        return {};

    const QString waylandDisplay = qEnvironmentVariable("WAYLAND_DISPLAY").trimmed();
    if (!waylandDisplay.isEmpty()) {
        const QString exact = QDir(runtimeDir).filePath(QStringLiteral("veyra-ipc-%1.sock").arg(waylandDisplay));
        if (QFileInfo::exists(exact))
            return exact;
    }

    QDir dir(runtimeDir);
    const QFileInfoList entries = dir.entryInfoList(
        { QStringLiteral("veyra-ipc-*.sock") },
        QDir::System | QDir::Files | QDir::NoDotAndDotDot,
        QDir::Time);
    if (entries.isEmpty())
        return {};
    return entries.first().absoluteFilePath();
}

void FilesCompositorIpc::setPathHint(const QString& path) {
    m_pathHint = path;
}

void FilesCompositorIpc::startWatching() {
    if (m_watching)
        return;
    m_watching = true;
    tryConnect();
}

void FilesCompositorIpc::tryConnect() {
    if (!m_watching)
        return;
    if (m_socket.state() == QLocalSocket::ConnectedState || m_socket.state() == QLocalSocket::ConnectingState)
        return;

    const QString path = findSocketPath();
    if (path.isEmpty()) {
        m_reconnectTimer.start();
        return;
    }

    m_socket.connectToServer(path, QIODevice::ReadWrite);
}

void FilesCompositorIpc::onReadyRead() {
    m_readBuf.append(m_socket.readAll());
    while (true) {
        const int nl = m_readBuf.indexOf('\n');
        if (nl < 0)
            break;
        const QByteArray line = m_readBuf.left(nl).trimmed();
        m_readBuf.remove(0, nl + 1);
        if (!line.isEmpty())
            processLine(line);
    }
}

void FilesCompositorIpc::onDisconnected() {
    m_readBuf.clear();
    if (m_watching && !m_reconnectTimer.isActive())
        m_reconnectTimer.start();
}

void FilesCompositorIpc::processLine(const QByteArray& line) {
    QJsonParseError err{};
    const QJsonDocument doc = QJsonDocument::fromJson(line, &err);
    if (err.error != QJsonParseError::NoError || !doc.isObject())
        return;

    const QJsonObject obj = doc.object();
    if (obj.value(QStringLiteral("version")).toInt() != 1)
        return;
    if (obj.value(QStringLiteral("type")).toString() != QLatin1String("state"))
        return;

    const QJsonArray windows = obj.value(QStringLiteral("windows")).toArray();
    int bestScore = -1;
    bool bestFloating = m_floating;

    for (const QJsonValue& v : windows) {
        const QJsonObject w = v.toObject();
        const QString appId = w.value(QStringLiteral("app_id")).toString();
        if (appId.compare(QLatin1String("org.veyra.Files"), Qt::CaseInsensitive) != 0)
            continue;

        const QString title = w.value(QStringLiteral("title")).toString();
        const bool focused = w.value(QStringLiteral("focused")).toBool(false);
        const bool floating = w.value(QStringLiteral("floating")).toBool(false);

        int score = 1;
        if (!m_pathHint.isEmpty() && title.contains(m_pathHint))
            score += 4;
        if (focused)
            score += 2;
        if (score > bestScore) {
            bestScore = score;
            bestFloating = floating;
        }
    }

    if (bestScore >= 0 && bestFloating != m_floating) {
        m_floating = bestFloating;
        emit floatingChanged(m_floating);
    }
}

FilesCompositorIpc::WindowHit FilesCompositorIpc::queryWindowAtCursor(int timeoutMs) const {
    WindowHit hit;
    const QString path = findSocketPath();
    if (path.isEmpty())
        return hit;

    QLocalSocket sock;
    sock.connectToServer(path, QIODevice::ReadWrite);
    if (!sock.waitForConnected(timeoutMs))
        return hit;

    sock.write("{\"version\":1,\"cmd\":\"get_window_at_cursor\"}\n");
    sock.flush();

    QElapsedTimer timer;
    timer.start();
    QByteArray buf;
    while (timer.elapsed() < timeoutMs) {
        if (!sock.bytesAvailable()) {
            const int rem = qMax(10, timeoutMs - static_cast<int>(timer.elapsed()));
            if (!sock.waitForReadyRead(rem))
                break;
        }
        buf.append(sock.readAll());
        while (true) {
            const int nl = buf.indexOf('\n');
            if (nl < 0)
                break;
            const QByteArray line = buf.left(nl).trimmed();
            buf.remove(0, nl + 1);
            if (line.isEmpty())
                continue;

            QJsonParseError err{};
            const QJsonDocument doc = QJsonDocument::fromJson(line, &err);
            if (err.error != QJsonParseError::NoError || !doc.isObject())
                continue;
            const QJsonObject obj = doc.object();
            if (obj.value(QStringLiteral("version")).toInt() != 1)
                continue;
            if (obj.value(QStringLiteral("type")).toString() != QLatin1String("reply"))
                continue;
            if (!obj.value(QStringLiteral("ok")).toBool(false))
                return hit;

            hit.found = obj.value(QStringLiteral("found")).toBool(false);
            if (hit.found) {
                hit.id = obj.value(QStringLiteral("id")).toString();
                hit.appId = obj.value(QStringLiteral("app_id")).toString();
                hit.title = obj.value(QStringLiteral("title")).toString();
                hit.floating = obj.value(QStringLiteral("floating")).toBool(false);
            }
            return hit;
        }
    }
    return hit;
}

} // namespace veyra::files
