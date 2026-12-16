#pragma once

#include <QColor>
#include <QDBusConnection>
#include <QFileSystemWatcher>
#include <QObject>
#include <QString>
#include <QTimer>
#include <QVariant>
#include <QVariantMap>

namespace veyra::apps {

/// Out-of-process D-Bus bridge binding clean-room Veyra utilities to `org.veyra.Services1`.
class VeyraAppBridge : public QObject {
    Q_OBJECT

    Q_PROPERTY(bool available READ available NOTIFY availableChanged)
    Q_PROPERTY(bool darkMode READ darkMode NOTIFY stateChanged)
    Q_PROPERTY(QColor accentColor READ accentColor NOTIFY stateChanged)
    Q_PROPERTY(QVariantMap palette READ palette NOTIFY stateChanged)
    Q_PROPERTY(QString schemeName READ schemeName NOTIFY stateChanged)
    Q_PROPERTY(bool dynamicWallpaperColors READ dynamicWallpaperColors NOTIFY stateChanged)
    Q_PROPERTY(QString fontFamily READ fontFamily NOTIFY stateChanged)
    Q_PROPERTY(QString monoFontFamily READ monoFontFamily NOTIFY stateChanged)
    Q_PROPERTY(QString language READ language NOTIFY stateChanged)
    Q_PROPERTY(bool isChinese READ isChinese NOTIFY stateChanged)
    Q_PROPERTY(QString wallpaperPath READ wallpaperPath NOTIFY stateChanged)
    Q_PROPERTY(QString defaultTerminal READ defaultTerminal NOTIFY stateChanged)
    Q_PROPERTY(QVariantMap defaultApps READ defaultApps NOTIFY stateChanged)
    Q_PROPERTY(QVariantMap keybindings READ keybindings NOTIFY stateChanged)
    Q_PROPERTY(QString osId READ osId CONSTANT)
    Q_PROPERTY(QString osName READ osName CONSTANT)
    Q_PROPERTY(bool isNadiOs READ isNadiOs CONSTANT)
    Q_PROPERTY(QString lastError READ lastError NOTIFY errorChanged)

public:
    explicit VeyraAppBridge(
        QDBusConnection bus = QDBusConnection::sessionBus(),
        QObject* parent = nullptr);

    [[nodiscard]] bool available() const { return m_available; }
    [[nodiscard]] bool darkMode() const { return m_darkMode; }
    [[nodiscard]] QColor accentColor() const { return m_accentColor; }
    [[nodiscard]] QVariantMap palette() const { return m_palette; }
    [[nodiscard]] QString schemeName() const { return m_schemeName; }
    [[nodiscard]] bool dynamicWallpaperColors() const { return m_dynamicWallpaperColors; }
    [[nodiscard]] QString fontFamily() const { return m_fontFamily; }

    static QString resolveSchemeFilePath();
    static QVariantMap synthesizeFallbackPalette(const QColor& seed, bool darkMode);
    [[nodiscard]] QString monoFontFamily() const { return m_monoFontFamily; }
    [[nodiscard]] QString language() const { return m_language; }
    [[nodiscard]] bool isChinese() const;
    [[nodiscard]] QString wallpaperPath() const { return m_wallpaperPath; }
    [[nodiscard]] QString defaultTerminal() const { return m_defaultTerminal; }
    [[nodiscard]] QVariantMap defaultApps() const { return m_defaultApps; }
    [[nodiscard]] QVariantMap keybindings() const { return m_keybindings; }
    [[nodiscard]] QString osId() const { return m_osId; }
    [[nodiscard]] QString osName() const { return m_osName; }
    [[nodiscard]] bool isNadiOs() const;
    [[nodiscard]] QString lastError() const { return m_lastError; }

    [[nodiscard]] QDBusConnection bus() const { return m_bus; }

    Q_INVOKABLE void refresh();
    Q_INVOKABLE bool setConfigValue(const QString& key, const QVariant& value);
    Q_INVOKABLE QString trBi(const QString& en, const QString& zh) const;
    Q_INVOKABLE QString appTitle(const QString& en, const QString& zh) const;
    Q_INVOKABLE bool openFileChooser(const QString& requestId, const QVariantMap& options);

signals:
    void availableChanged();
    void stateChanged();
    void errorChanged();
    void fileChooserFinished(const QString& requestId, bool accepted, const QStringList& paths);

private slots:
    void onDbusConfigChanged(const QStringList& changedKeys, const QString& configJson);
    void onDbusNameOwnerChanged(const QString& name, const QString& oldOwner, const QString& newOwner);
    void onSchemePathChanged();

private:
    static QString variantToJsonString(const QVariant& value);
    void detectOsRelease();
    void initSchemeWatcher();
    void ensureSchemeWatchPaths();
    bool loadSchemeFile();
    void applyConfigMap(const QVariantMap& map);
    void setError(const QString& message);

    QDBusConnection m_bus;
    QFileSystemWatcher m_schemeWatcher;
    QTimer m_schemeReloadTimer;
    QString m_schemePath;
    bool m_hasSchemeFile = false;
    bool m_schemeDarkMode = true;
    bool m_available = false;
    bool m_darkMode = true;
    QColor m_accentColor = QColor(QStringLiteral("#F48FB1"));
    QVariantMap m_palette;
    QString m_schemeName = QStringLiteral("veyra");
    bool m_dynamicWallpaperColors = false;
    QString m_fontFamily = QStringLiteral("Inter");
    QString m_monoFontFamily = QStringLiteral("JetBrains Mono");
    QString m_language;
    QString m_wallpaperPath;
    QString m_defaultTerminal = QStringLiteral("kitty");
    QVariantMap m_defaultApps;
    QVariantMap m_keybindings;
    QString m_osId;
    QString m_osName;
    QString m_lastError;
};

} // namespace veyra::apps
