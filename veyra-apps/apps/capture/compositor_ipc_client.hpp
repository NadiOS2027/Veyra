// SPDX-License-Identifier: MIT
#pragma once

#include <QLocalSocket>
#include <QObject>
#include <QRectF>
#include <QString>
#include <QTimer>
#include <QVector>

namespace veyra::capture {

/// Tracks active compositor outputs, window rects (for snapping), and screenshot shortcut events.
class CompositorIpcClient : public QObject {
    Q_OBJECT

public:
    explicit CompositorIpcClient(bool listenEvents, QObject* parent = nullptr);

    [[nodiscard]] bool connected() const { return m_socket.state() == QLocalSocket::ConnectedState; }
    [[nodiscard]] QString activeOutputName() const { return m_activeOutputName; }
    [[nodiscard]] qreal outputScale() const { return m_outputScale; }
    [[nodiscard]] QRectF logicalOutputRect() const { return m_logicalOutputRect; }
    [[nodiscard]] QVector<QRectF> windowRects() const { return m_windowRects; }
    [[nodiscard]] bool locked() const { return m_locked; }

    void refreshSync(int timeoutMs = 150);

signals:
    void captureRegionTriggered();
    void captureFullscreenTriggered();
    void stateUpdated();

private slots:
    void tryConnect();
    void onReadyRead();
    void onDisconnected();

private:
    void processLine(const QByteArray& line);
    static QString findSocketPath();

    bool m_listenEvents = true;
    QLocalSocket m_socket;
    QTimer m_reconnectTimer;
    QByteArray m_readBuf;
    QString m_activeOutputName;
    qreal m_outputScale = 1.0;
    QRectF m_logicalOutputRect;
    QVector<QRectF> m_windowRects;
    bool m_locked = false;
};

} // namespace veyra::capture
