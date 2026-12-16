// Added for Veyra (2026-12-11): Out-of-process session D-Bus bridge from veyra-shell to org.nadios.Link1 (Link to Nadi OS).
#pragma once

#include <qobject.h>
#include <qqmlintegration.h>
#include <qstring.h>
#include <qstringlist.h>
#include <qvariant.h>

namespace caelestia::shell::services {

class NadiLink : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_SINGLETON

    Q_PROPERTY(bool available READ available NOTIFY availableChanged)
    Q_PROPERTY(bool enabled READ enabled NOTIFY stateChanged)
    Q_PROPERTY(bool syncPaused READ syncPaused NOTIFY stateChanged)
    Q_PROPERTY(QString deviceId READ deviceId NOTIFY stateChanged)
    Q_PROPERTY(QString deviceName READ deviceName NOTIFY stateChanged)
    Q_PROPERTY(QString fingerprint READ fingerprint NOTIFY stateChanged)
    Q_PROPERTY(QString receiveDir READ receiveDir NOTIFY stateChanged)
    Q_PROPERTY(QStringList lanIps READ lanIps NOTIFY stateChanged)
    Q_PROPERTY(int tlsPort READ tlsPort NOTIFY stateChanged)
    Q_PROPERTY(QString qrUri READ qrUri NOTIFY stateChanged)
    Q_PROPERTY(int qrSize READ qrSize NOTIFY stateChanged)
    Q_PROPERTY(QVariantList qrModules READ qrModules NOTIFY stateChanged)
    Q_PROPERTY(QVariantList discoveredPeers READ discoveredPeers NOTIFY stateChanged)
    Q_PROPERTY(QVariantList pairedPeers READ pairedPeers NOTIFY stateChanged)
    Q_PROPERTY(QVariantList pendingPairs READ pendingPairs NOTIFY stateChanged)
    Q_PROPERTY(QVariantList transfers READ transfers NOTIFY stateChanged)
    Q_PROPERTY(QVariantMap lastClipboard READ lastClipboard NOTIFY stateChanged)
    Q_PROPERTY(QString lastError READ lastError NOTIFY lastErrorChanged)
    Q_PROPERTY(bool rootExecBusy READ rootExecBusy NOTIFY rootExecBusyChanged)
    Q_PROPERTY(QVariantMap lastRootExecResult READ lastRootExecResult NOTIFY lastRootExecResultChanged)
    Q_PROPERTY(int revision READ revision NOTIFY stateChanged)

public:
    explicit NadiLink(QObject* parent = nullptr);

    [[nodiscard]] bool available() const { return m_available; }
    [[nodiscard]] bool enabled() const { return m_enabled; }
    [[nodiscard]] bool syncPaused() const { return m_syncPaused; }
    [[nodiscard]] QString deviceId() const { return m_deviceId; }
    [[nodiscard]] QString deviceName() const { return m_deviceName; }
    [[nodiscard]] QString fingerprint() const { return m_fingerprint; }
    [[nodiscard]] QString receiveDir() const { return m_receiveDir; }
    [[nodiscard]] QStringList lanIps() const { return m_lanIps; }
    [[nodiscard]] int tlsPort() const { return m_tlsPort; }
    [[nodiscard]] QString qrUri() const { return m_qrUri; }
    [[nodiscard]] int qrSize() const { return m_qrSize; }
    [[nodiscard]] QVariantList qrModules() const { return m_qrModules; }
    [[nodiscard]] QVariantList discoveredPeers() const { return m_discoveredPeers; }
    [[nodiscard]] QVariantList pairedPeers() const { return m_pairedPeers; }
    [[nodiscard]] QVariantList pendingPairs() const { return m_pendingPairs; }
    [[nodiscard]] QVariantList transfers() const { return m_transfers; }
    [[nodiscard]] QVariantMap lastClipboard() const { return m_lastClipboard; }
    [[nodiscard]] QString lastError() const { return m_lastError; }
    [[nodiscard]] bool rootExecBusy() const { return m_rootExecBusy; }
    [[nodiscard]] QVariantMap lastRootExecResult() const { return m_lastRootExecResult; }
    [[nodiscard]] int revision() const { return m_revision; }

    Q_INVOKABLE void refresh();
    Q_INVOKABLE bool setEnabled(bool enabled);
    Q_INVOKABLE bool setDeviceName(const QString& name);
    Q_INVOKABLE bool setSyncPaused(bool paused);
    Q_INVOKABLE bool setDownloadDir(const QString& dir);
    Q_INVOKABLE bool setPeerClipboardEnabled(const QString& deviceId, bool enabled);
    Q_INVOKABLE bool startPair(const QString& deviceId);
    Q_INVOKABLE bool startPairDirect(const QString& host, int port);
    Q_INVOKABLE bool approvePair(const QString& sessionId);
    Q_INVOKABLE bool rejectPair(const QString& sessionId);
    Q_INVOKABLE bool unpair(const QString& deviceId);
    Q_INVOKABLE bool sendFiles(const QString& deviceId, const QStringList& paths);
    Q_INVOKABLE bool cancelTransfer(const QString& transferId);
    Q_INVOKABLE bool clearTransfers();
    Q_INVOKABLE bool execRootCommand(const QString& deviceId, const QString& command, int timeoutSecs = 15);
    Q_INVOKABLE bool triggerRescan();
    Q_INVOKABLE bool openReceiveDir();

signals:
    void availableChanged();
    void stateChanged();
    void lastErrorChanged();
    void rootExecBusyChanged();
    void lastRootExecResultChanged();
    void pairingRequested(const QVariantMap& pairView);
    void transferFinished(const QVariantMap& record);
    void callFailed(const QString& error);

private slots:
    void onDbusStateChanged(const QString& stateJson);
    void onDbusPairingRequested(const QString& pairJson);
    void onDbusTransferFinished(const QString& recordJson);
    void onDbusNameOwnerChanged(const QString& name, const QString& oldOwner, const QString& newOwner);

private:
    bool invokeSimpleAsync(const QString& method, const QVariantList& args = {}, bool isRootExec = false);
    void applySnapshotMap(const QVariantMap& snapshot);
    void setAvailable(bool available);
    void setLastError(const QString& error);
    void setRootExecBusy(bool busy);

    bool m_available = false;
    bool m_enabled = true;
    bool m_syncPaused = false;
    QString m_deviceId;
    QString m_deviceName;
    QString m_fingerprint;
    QString m_receiveDir;
    QStringList m_lanIps;
    int m_tlsPort = 45887;
    QString m_qrUri;
    int m_qrSize = 0;
    QVariantList m_qrModules;
    QVariantList m_discoveredPeers;
    QVariantList m_pairedPeers;
    QVariantList m_pendingPairs;
    QVariantList m_transfers;
    QVariantMap m_lastClipboard;
    QString m_lastError;
    bool m_rootExecBusy = false;
    QVariantMap m_lastRootExecResult;
    int m_revision = 0;
};

} // namespace caelestia::shell::services
