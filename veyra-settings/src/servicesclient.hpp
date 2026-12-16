#pragma once

#include <QDBusConnection>
#include <QObject>
#include <QString>
#include <QStringList>
#include <QVariant>
#include <QVariantMap>

namespace veyra::settings {

/// Authoritative D-Bus client connecting `veyra-settings` to `org.veyra.Services1`.
class ServicesClient : public QObject {
    Q_OBJECT

    Q_PROPERTY(bool serviceConnected READ serviceConnected NOTIFY serviceConnectedChanged)
    Q_PROPERTY(QString configPath READ configPath NOTIFY configPathChanged)
    Q_PROPERTY(QVariantMap config READ config NOTIFY configChanged)
    Q_PROPERTY(QVariantMap effectiveState READ effectiveState NOTIFY effectiveStateChanged)
    Q_PROPERTY(QVariantMap systemSnapshot READ systemSnapshot NOTIFY systemSnapshotChanged)
    Q_PROPERTY(QString lastError READ lastError NOTIFY lastErrorChanged)
    Q_PROPERTY(QString initialPage READ initialPage WRITE setInitialPage NOTIFY initialPageChanged)

public:
    explicit ServicesClient(
        QDBusConnection bus = QDBusConnection::sessionBus(),
        QObject* parent = nullptr);

    [[nodiscard]] bool serviceConnected() const { return m_serviceConnected; }
    [[nodiscard]] QString configPath() const { return m_configPath; }
    [[nodiscard]] QVariantMap config() const { return m_config; }
    [[nodiscard]] QVariantMap effectiveState() const { return m_effectiveState; }
    [[nodiscard]] QVariantMap systemSnapshot() const { return m_systemSnapshot; }
    [[nodiscard]] QString lastError() const { return m_lastError; }
    [[nodiscard]] QString initialPage() const { return m_initialPage; }

    void setInitialPage(const QString& page);

    Q_INVOKABLE void refreshAll();
    Q_INVOKABLE void refreshSystem();
    Q_INVOKABLE QVariant valueAt(const QString& dotPath, const QVariant& fallback = {}) const;
    Q_INVOKABLE bool setValue(const QString& key, const QVariant& value);
    Q_INVOKABLE bool patchConfig(const QVariantMap& patch);
    Q_INVOKABLE QVariantMap previewDisplayConfig(const QVariantMap& patch);
    Q_INVOKABLE bool confirmDisplayConfig(const QString& token = {});
    Q_INVOKABLE bool revertDisplayConfig();
    Q_INVOKABLE bool reloadFromDisk();
    Q_INVOKABLE bool resetDefaults();

    Q_INVOKABLE bool setAudioVolume(double volume);
    Q_INVOKABLE bool setAudioMuted(bool muted);
    Q_INVOKABLE bool setWifiEnabled(bool enabled);
    Q_INVOKABLE bool setBluetoothEnabled(bool enabled);

signals:
    void serviceConnectedChanged();
    void configPathChanged();
    void configChanged();
    void effectiveStateChanged();
    void systemSnapshotChanged();
    void lastErrorChanged();
    void initialPageChanged();

private slots:
    void onDbusConfigChanged(const QStringList& changedKeys, const QString& configJson);
    void onDbusEffectiveStateChanged(const QString& stateJson);

private:
    static QString variantToJsonString(const QVariant& value);
    static QVariantMap parseJsonMap(const QString& raw, bool* ok = nullptr);

    bool handleMutationReply(const QString& rawJson);
    bool handleSystemActionReply(const QString& rawJson);
    void setConnected(bool connected);
    void setLastError(const QString& error);
    void setConfigMap(const QVariantMap& next);
    void setEffectiveMap(const QVariantMap& next);

    QDBusConnection m_bus;
    bool m_serviceConnected = false;
    QString m_configPath;
    QVariantMap m_config;
    QVariantMap m_effectiveState;
    QVariantMap m_systemSnapshot;
    QString m_lastError;
    QString m_initialPage = QStringLiteral("display");
};

} // namespace veyra::settings
