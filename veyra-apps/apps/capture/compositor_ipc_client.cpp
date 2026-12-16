// SPDX-License-Identifier: MIT
#include "compositor_ipc_client.hpp"

#include <QDir>
#include <QFileInfoList>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QStandardPaths>

#include <algorithm>

namespace veyra::capture {

CompositorIpcClient::CompositorIpcClient(bool listenEvents, QObject* parent)
    : QObject(parent)
    , m_listenEvents(listenEvents) {
    connect(&m_socket, &QLocalSocket::readyRead, this, &CompositorIpcClient::onReadyRead);
    connect(&m_socket, &QLocalSocket::disconnected, this, &CompositorIpcClient::onDisconnected);
    connect(&m_socket, &QLocalSocket::errorOccurred, this, [this](QLocalSocket::LocalSocketError) {
        if (m_listenEvents && !m_reconnectTimer.isActive())
            m_reconnectTimer.start();
    });

    m_reconnectTimer.setInterval(1500);
    m_reconnectTimer.setSingleShot(true);
    connect(&m_reconnectTimer, &QTimer::timeout, this, &CompositorIpcClient::tryConnect);

    tryConnect();
}

QString CompositorIpcClient::findSocketPath() {
    QString runtimeDir = qEnvironmentVariable("XDG_RUNTIME_DIR");
    if (runtimeDir.isEmpty())
        runtimeDir = QStandardPaths::writableLocation(QStandardPaths::RuntimeLocation);
    if (runtimeDir.isEmpty())
        return {};

    QDir dir(runtimeDir);
    const QFileInfoList entries = dir.entryInfoList(
        { QStringLiteral("veyra-ipc-*.sock") },
        QDir::System | QDir::Files | QDir::NoDotAndDotDot,
        QDir::Time);
    if (entries.isEmpty())
        return {};
    return entries.first().absoluteFilePath();
}

void CompositorIpcClient::tryConnect() {
    if (m_socket.state() == QLocalSocket::ConnectedState || m_socket.state() == QLocalSocket::ConnectingState)
        return;

    const QString path = findSocketPath();
    if (path.isEmpty()) {
        if (m_listenEvents)
            m_reconnectTimer.start();
        return;
    }

    m_socket.connectToServer(path, QIODevice::ReadWrite);
}

void CompositorIpcClient::refreshSync(int timeoutMs) {
    if (m_socket.state() != QLocalSocket::ConnectedState) {
        const QString path = findSocketPath();
        if (path.isEmpty())
            return;
        m_socket.connectToServer(path, QIODevice::ReadWrite);
        if (!m_socket.waitForConnected(timeoutMs))
            return;
    }
    m_socket.write("{\"version\":1,\"cmd\":\"get_state\"}\n");
    m_socket.flush();
    if (m_socket.waitForReadyRead(timeoutMs))
        onReadyRead();
}

void CompositorIpcClient::onReadyRead() {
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

void CompositorIpcClient::onDisconnected() {
    m_readBuf.clear();
    if (m_listenEvents)
        m_reconnectTimer.start();
}

void CompositorIpcClient::processLine(const QByteArray& line) {
    QJsonParseError err{};
    const QJsonDocument doc = QJsonDocument::fromJson(line, &err);
    if (err.error != QJsonParseError::NoError || !doc.isObject())
        return;

    const QJsonObject obj = doc.object();
    if (obj.value(QStringLiteral("version")).toInt() != 1)
        return;

    const QString type = obj.value(QStringLiteral("type")).toString();
    if (type == QLatin1String("state")) {
        m_locked = obj.value(QStringLiteral("locked")).toBool(false);
        const int activeWs = obj.value(QStringLiteral("active_workspace")).toInt(0);

        const QJsonObject outObj = obj.value(QStringLiteral("output")).toObject();
        m_activeOutputName = outObj.value(QStringLiteral("name")).toString();
        m_outputScale = std::max<qreal>(0.5, outObj.value(QStringLiteral("scale")).toDouble(1.0));
        const qreal logW = outObj.value(QStringLiteral("logical_w")).toDouble(0.0);
        const qreal logH = outObj.value(QStringLiteral("logical_h")).toDouble(0.0);
        m_logicalOutputRect = QRectF(0.0, 0.0, logW, logH);

        QVector<QRectF> focusedRects;
        QVector<QRectF> otherRects;
        const QJsonArray wins = obj.value(QStringLiteral("windows")).toArray();
        for (const QJsonValue& v : wins) {
            const QJsonObject w = v.toObject();
            if (w.value(QStringLiteral("workspace")).toInt(-1) != activeWs)
                continue;
            const qreal ww = w.value(QStringLiteral("w")).toDouble(0.0);
            const qreal wh = w.value(QStringLiteral("h")).toDouble(0.0);
            if (ww < 16.0 || wh < 16.0)
                continue;
            const QRectF r(w.value(QStringLiteral("x")).toDouble(0.0),
                           w.value(QStringLiteral("y")).toDouble(0.0),
                           ww,
                           wh);
            if (w.value(QStringLiteral("focused")).toBool(false))
                focusedRects.append(r);
            else
                otherRects.append(r);
        }
        m_windowRects = focusedRects + otherRects;
        emit stateUpdated();
    } else if (m_listenEvents && type == QLatin1String("capture_region")) {
        emit captureRegionTriggered();
    } else if (m_listenEvents && type == QLatin1String("capture_fullscreen")) {
        emit captureFullscreenTriggered();
    }
}

} // namespace veyra::capture
