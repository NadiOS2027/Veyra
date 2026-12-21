// Modified for Veyra (2026-12-03): Out-of-process D-Bus bridge from veyra-shell to org.veyra.Services1 and veyra-settings launcher (ADR-014).
// Modified for Veyra (2026-12-05): Replace blocking xdg-mime subprocess calls with direct XDG mimeapps.list lookup/persistence and add async org.freedesktop.timedate1 timezone bridge.
#pragma once

#include <qdatetime.h>
#include <qobject.h>
#include <qqmlintegration.h>
#include <qstring.h>
#include <qstringlist.h>
#include <qvariant.h>

namespace caelestia::shell::services {

class VeyraServices : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_SINGLETON

    Q_PROPERTY(bool available READ available NOTIFY availableChanged)
    Q_PROPERTY(QVariantMap config READ config NOTIFY configChanged)
    Q_PROPERTY(QVariantMap effectiveState READ effectiveState NOTIFY effectiveStateChanged)
    Q_PROPERTY(int revision READ revision NOTIFY configChanged)
    Q_PROPERTY(QString systemTimezone READ systemTimezone NOTIFY systemTimezoneChanged)
    Q_PROPERTY(QVariantList clipboardHistory READ clipboardHistory NOTIFY clipboardHistoryChanged)
    Q_PROPERTY(QVariantList bluetoothAdapters READ bluetoothAdapters NOTIFY bluetoothAdaptersChanged)
    Q_PROPERTY(QString activeBluetoothAdapterPath READ activeBluetoothAdapterPath NOTIFY bluetoothAdaptersChanged)
    Q_PROPERTY(QString configuredBluetoothAdapter READ configuredBluetoothAdapter NOTIFY bluetoothAdaptersChanged)
    Q_PROPERTY(QString busyBluetoothDevicePath READ busyBluetoothDevicePath NOTIFY busyBluetoothDevicePathChanged)

public:
    explicit VeyraServices(QObject* parent = nullptr);

    [[nodiscard]] bool available() const { return m_available; }
    [[nodiscard]] QVariantMap config() const { return m_config; }
    [[nodiscard]] QVariantMap effectiveState() const { return m_effectiveState; }
    [[nodiscard]] int revision() const { return m_revision; }
    [[nodiscard]] QString systemTimezone() const { return m_systemTimezone; }
    [[nodiscard]] QVariantList clipboardHistory() const { return m_clipboardHistory; }
    [[nodiscard]] QVariantList bluetoothAdapters() const { return m_bluetoothAdapters; }
    [[nodiscard]] QString activeBluetoothAdapterPath() const { return m_activeBluetoothAdapterPath; }
    [[nodiscard]] QString configuredBluetoothAdapter() const { return m_configuredBluetoothAdapter; }
    [[nodiscard]] QString busyBluetoothDevicePath() const { return m_busyBluetoothDevicePath; }

    Q_INVOKABLE void refresh();
    Q_INVOKABLE QVariant valueAt(const QString& dotPath, const QVariant& fallback = {}) const;
    Q_INVOKABLE bool setValue(const QString& key, const QVariant& value);
    Q_INVOKABLE bool patchConfig(const QVariantMap& patch);
    Q_INVOKABLE QVariantMap previewDisplayConfig(const QVariantMap& patch);
    Q_INVOKABLE bool confirmDisplayConfig(const QString& token = {});
    Q_INVOKABLE bool revertDisplayConfig();
    Q_INVOKABLE QVariantMap createVirtualOutput(const QString& name, int width, int height, int refreshMhz, double scale, bool exclusive);
    Q_INVOKABLE QVariantMap destroyVirtualOutput(const QString& name);
    Q_INVOKABLE QVariantMap setRemoteConfig(int physicalDpmsOff, int allowLockScreen);
    Q_INVOKABLE bool openSettings(const QString& page = {});
    Q_INVOKABLE QString queryDefaultApp(const QString& mimeType) const;
    Q_INVOKABLE QVariantMap queryDefaultApps(const QStringList& mimeTypes) const;
    Q_INVOKABLE bool setDefaultAppForMimes(const QString& desktopId, const QStringList& mimeTypes);
    Q_INVOKABLE void refreshTimezone();
    Q_INVOKABLE bool setSystemTimezone(const QString& ianaTimezone);
    Q_INVOKABLE QString formatDateTimeInTimezone(const QDateTime& dt, const QString& localeName, const QString& format) const;
    Q_INVOKABLE void refreshClipboardHistory();
    Q_INVOKABLE bool copyClipboardEntry(const QString& id);
    Q_INVOKABLE bool setClipboardEntryPinned(const QString& id, bool pinned);
    Q_INVOKABLE bool deleteClipboardEntry(const QString& id);
    Q_INVOKABLE bool clearClipboardHistory(bool keepPinned = true);
    Q_INVOKABLE bool syncFcitx5Theme(const QString& mode, const QVariantMap& palette);
    Q_INVOKABLE void refreshBluetoothAdapters();
    Q_INVOKABLE void setBluetoothPower(bool enabled);
    Q_INVOKABLE void selectBluetoothAdapter(const QString& address);
    Q_INVOKABLE void pairAndConnectBluetooth(const QString& devicePath);
    Q_INVOKABLE void connectBluetoothDevice(const QString& devicePath);

signals:
    void availableChanged();
    void configChanged();
    void effectiveStateChanged();
    void systemTimezoneChanged();
    void clipboardHistoryChanged();
    void timezoneChangeFinished(bool ok, const QString& error);
    void bluetoothAdaptersChanged();
    void busyBluetoothDevicePathChanged();
    void bluetoothActionFinished(const QString& devicePath, const QString& action, bool ok, const QString& error);

private slots:
    void onDbusConfigChanged(const QStringList& changedKeys, const QString& configJson);
    void onDbusEffectiveStateChanged(const QString& effectiveJson);
    void onDbusClipboardHistoryChanged(const QString& historyJson);
    void onDbusNameOwnerChanged(const QString& name, const QString& oldOwner, const QString& newOwner);
    void onTimedatePropertiesChanged(const QString& interfaceName, const QVariantMap& changedProps, const QStringList& invalidated);
    void onBluezTopologyChanged();
    void onBluezPropertiesChanged(const QString& interfaceName, const QVariantMap& changedProps, const QStringList& invalidated);

private:
    static QString variantToJsonString(const QVariant& value);
    static QVariantMap parseJsonMap(const QString& raw, bool* ok = nullptr);
    static QVariantList parseJsonArray(const QString& raw, bool* ok = nullptr);
    void setAvailable(bool available);
    void setConfig(const QVariantMap& next);
    void setEffectiveState(const QVariantMap& next);
    void setClipboardHistory(const QVariantList& next);
    void setSystemTimezoneValue(const QString& tz);
    void applyBluetoothAdaptersPayload(const QVariantMap& payload);
    void setBusyBluetoothDevicePath(const QString& path);
    void reloadFcitx5ClassicUi() const;
    QVariantMap callSystemMethod(const QString& method, const QVariantList& args);

    bool m_available = false;
    bool m_fcitx5ThemeSynced = false;
    QVariantMap m_config;
    QVariantMap m_effectiveState;
    QVariantList m_clipboardHistory;
    QVariantList m_bluetoothAdapters;
    QString m_activeBluetoothAdapterPath;
    QString m_configuredBluetoothAdapter;
    QString m_busyBluetoothDevicePath;
    int m_revision = 0;
    QString m_systemTimezone;
};

} // namespace caelestia::shell::services
