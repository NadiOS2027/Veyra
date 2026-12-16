#pragma once

#include <QLocalSocket>
#include <QObject>
#include <QString>
#include <QTimer>

namespace veyra::files {

class FilesCompositorIpc : public QObject {
    Q_OBJECT

public:
    struct WindowHit {
        bool found = false;
        QString id;
        QString appId;
        QString title;
        bool floating = false;
    };

    explicit FilesCompositorIpc(QObject* parent = nullptr);

    [[nodiscard]] bool isFloating() const { return m_floating; }
    void setPathHint(const QString& path);
    void startWatching();

    [[nodiscard]] WindowHit queryWindowAtCursor(int timeoutMs = 400) const;
    [[nodiscard]] static QString findSocketPath();

signals:
    void floatingChanged(bool floating);

private slots:
    void tryConnect();
    void onReadyRead();
    void onDisconnected();

private:
    void processLine(const QByteArray& line);

    QLocalSocket m_socket;
    QByteArray m_readBuf;
    QTimer m_reconnectTimer;
    QString m_pathHint;
    bool m_watching = false;
    bool m_floating = false;
};

} // namespace veyra::files
