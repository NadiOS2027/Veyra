#include "veyra_app_bridge.hpp"

#include <QCoreApplication>
#include <QDBusConnectionInterface>
#include <QDBusInterface>
#include <QDBusMessage>
#include <QDBusReply>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLocale>
#include <QMetaType>
#include <QProcess>
#include <QStandardPaths>

#include <algorithm>
#include <cmath>

namespace veyra::apps {

namespace {
constexpr auto kBusName = "org.veyra.Services1";
constexpr auto kConfigPath = "/org/veyra/Services1/Config";
constexpr auto kConfigIface = "org.veyra.Services1.Config";
} // namespace

VeyraAppBridge::VeyraAppBridge(QDBusConnection bus, QObject* parent)
    : QObject(parent)
    , m_bus(std::move(bus)) {
    detectOsRelease();
    m_palette = synthesizeFallbackPalette(m_accentColor, m_darkMode);
    initSchemeWatcher();
    if (m_bus.isConnected()) {
        m_bus.connect(
            QStringLiteral("org.freedesktop.DBus"),
            QStringLiteral("/org/freedesktop/DBus"),
            QStringLiteral("org.freedesktop.DBus"),
            QStringLiteral("NameOwnerChanged"),
            this,
            SLOT(onDbusNameOwnerChanged(QString, QString, QString)));
        m_bus.connect(
            QString::fromLatin1(kBusName),
            QString::fromLatin1(kConfigPath),
            QStringLiteral("org.veyra.Services1.Config"),
            QStringLiteral("ConfigChanged"),
            this,
            SLOT(onDbusConfigChanged(QStringList, QString)));
        refresh();
    }
}

QString VeyraAppBridge::resolveSchemeFilePath() {
    const QString xdgState = qEnvironmentVariable("XDG_STATE_HOME");
    const QString base = !xdgState.isEmpty()
        ? xdgState
        : QStandardPaths::writableLocation(QStandardPaths::GenericStateLocation);
    if (!base.isEmpty())
        return QDir(base).filePath(QStringLiteral("veyra/scheme.json"));
    return QDir::home().filePath(QStringLiteral(".local/state/veyra/scheme.json"));
}

QVariantMap VeyraAppBridge::synthesizeFallbackPalette(const QColor& seed, bool darkMode) {
    const QColor baseSeed = seed.isValid() ? seed : QColor(darkMode ? QStringLiteral("#ffb0ca") : QStringLiteral("#8b4a62"));
    const float hue = baseSeed.hslHueF() >= 0.0f ? baseSeed.hslHueF() : 0.94f;
    const float sat = std::clamp(baseSeed.hslSaturationF(), 0.25f, 0.85f);

    auto tone = [&](float h, float s, float l) -> QString {
        return QColor::fromHslF(
            std::fmod(h + 1.0f, 1.0f),
            std::clamp(s, 0.0f, 1.0f),
            std::clamp(l, 0.0f, 1.0f))
            .name(QColor::HexRgb);
    };

    QVariantMap p;
    if (darkMode) {
        p.insert(QStringLiteral("surface"), tone(hue, sat * 0.22f, 0.085f));
        p.insert(QStringLiteral("surfaceContainerLowest"), tone(hue, sat * 0.24f, 0.06f));
        p.insert(QStringLiteral("surfaceContainerLow"), tone(hue, sat * 0.20f, 0.115f));
        p.insert(QStringLiteral("surfaceContainer"), tone(hue, sat * 0.19f, 0.14f));
        p.insert(QStringLiteral("surfaceContainerHigh"), tone(hue, sat * 0.17f, 0.18f));
        p.insert(QStringLiteral("surfaceContainerHighest"), tone(hue, sat * 0.16f, 0.22f));
        p.insert(QStringLiteral("onSurface"), tone(hue, sat * 0.14f, 0.91f));
        p.insert(QStringLiteral("onSurfaceVariant"), tone(hue, sat * 0.16f, 0.78f));
        p.insert(QStringLiteral("outline"), tone(hue, sat * 0.14f, 0.58f));
        p.insert(QStringLiteral("outlineVariant"), tone(hue, sat * 0.16f, 0.30f));

        p.insert(QStringLiteral("primary"), tone(hue, sat, 0.80f));
        p.insert(QStringLiteral("onPrimary"), tone(hue, sat * 0.85f, 0.22f));
        p.insert(QStringLiteral("primaryContainer"), tone(hue, sat * 0.72f, 0.30f));
        p.insert(QStringLiteral("onPrimaryContainer"), tone(hue, sat * 0.90f, 0.92f));

        p.insert(QStringLiteral("secondary"), tone(hue, sat * 0.38f, 0.79f));
        p.insert(QStringLiteral("onSecondary"), tone(hue, sat * 0.45f, 0.21f));
        p.insert(QStringLiteral("secondaryContainer"), tone(hue, sat * 0.34f, 0.29f));
        p.insert(QStringLiteral("onSecondaryContainer"), tone(hue, sat * 0.48f, 0.91f));

        p.insert(QStringLiteral("tertiary"), tone(hue + 0.14f, sat * 0.55f, 0.77f));
        p.insert(QStringLiteral("onTertiary"), tone(hue + 0.14f, sat * 0.60f, 0.18f));
        p.insert(QStringLiteral("tertiaryContainer"), tone(hue + 0.14f, sat * 0.50f, 0.27f));
        p.insert(QStringLiteral("onTertiaryContainer"), tone(hue + 0.14f, sat * 0.65f, 0.90f));
    } else {
        p.insert(QStringLiteral("surface"), tone(hue, sat * 0.18f, 0.985f));
        p.insert(QStringLiteral("surfaceContainerLowest"), QStringLiteral("#ffffff"));
        p.insert(QStringLiteral("surfaceContainerLow"), tone(hue, sat * 0.22f, 0.96f));
        p.insert(QStringLiteral("surfaceContainer"), tone(hue, sat * 0.20f, 0.935f));
        p.insert(QStringLiteral("surfaceContainerHigh"), tone(hue, sat * 0.18f, 0.91f));
        p.insert(QStringLiteral("surfaceContainerHighest"), tone(hue, sat * 0.16f, 0.88f));
        p.insert(QStringLiteral("onSurface"), tone(hue, sat * 0.22f, 0.12f));
        p.insert(QStringLiteral("onSurfaceVariant"), tone(hue, sat * 0.18f, 0.31f));
        p.insert(QStringLiteral("outline"), tone(hue, sat * 0.15f, 0.48f));
        p.insert(QStringLiteral("outlineVariant"), tone(hue, sat * 0.18f, 0.80f));

        p.insert(QStringLiteral("primary"), tone(hue, sat * 0.75f, 0.41f));
        p.insert(QStringLiteral("onPrimary"), QStringLiteral("#ffffff"));
        p.insert(QStringLiteral("primaryContainer"), tone(hue, sat * 0.85f, 0.91f));
        p.insert(QStringLiteral("onPrimaryContainer"), tone(hue, sat * 0.80f, 0.15f));

        p.insert(QStringLiteral("secondary"), tone(hue, sat * 0.34f, 0.42f));
        p.insert(QStringLiteral("onSecondary"), QStringLiteral("#ffffff"));
        p.insert(QStringLiteral("secondaryContainer"), tone(hue, sat * 0.45f, 0.91f));
        p.insert(QStringLiteral("onSecondaryContainer"), tone(hue, sat * 0.48f, 0.15f));

        p.insert(QStringLiteral("tertiary"), tone(hue + 0.14f, sat * 0.50f, 0.38f));
        p.insert(QStringLiteral("onTertiary"), QStringLiteral("#ffffff"));
        p.insert(QStringLiteral("tertiaryContainer"), tone(hue + 0.14f, sat * 0.60f, 0.90f));
        p.insert(QStringLiteral("onTertiaryContainer"), tone(hue + 0.14f, sat * 0.55f, 0.14f));
    }
    return p;
}

void VeyraAppBridge::initSchemeWatcher() {
    m_schemePath = resolveSchemeFilePath();
    m_schemeReloadTimer.setSingleShot(true);
    m_schemeReloadTimer.setInterval(40);
    connect(&m_schemeReloadTimer, &QTimer::timeout, this, [this]() {
        ensureSchemeWatchPaths();
        loadSchemeFile();
    });
    connect(&m_schemeWatcher, &QFileSystemWatcher::fileChanged, this, &VeyraAppBridge::onSchemePathChanged);
    connect(&m_schemeWatcher, &QFileSystemWatcher::directoryChanged, this, &VeyraAppBridge::onSchemePathChanged);

    ensureSchemeWatchPaths();
    loadSchemeFile();
}

void VeyraAppBridge::ensureSchemeWatchPaths() {
    if (m_schemePath.isEmpty())
        return;
    const QFileInfo fi(m_schemePath);
    const QString veyraDir = fi.absolutePath();
    const QString stateRootDir = QFileInfo(veyraDir).absolutePath();
    if (QDir(stateRootDir).exists() && !m_schemeWatcher.directories().contains(stateRootDir))
        m_schemeWatcher.addPath(stateRootDir);
    if (QDir(veyraDir).exists() && !m_schemeWatcher.directories().contains(veyraDir))
        m_schemeWatcher.addPath(veyraDir);
    if (fi.exists() && !m_schemeWatcher.files().contains(m_schemePath))
        m_schemeWatcher.addPath(m_schemePath);
}

void VeyraAppBridge::onSchemePathChanged() {
    m_schemeReloadTimer.start();
}

bool VeyraAppBridge::loadSchemeFile() {
    if (m_schemePath.isEmpty())
        return false;
    QFile file(m_schemePath);
    if (!file.exists() || !file.open(QIODevice::ReadOnly))
        return false;

    QJsonParseError err{};
    const QJsonDocument doc = QJsonDocument::fromJson(file.readAll(), &err);
    if (err.error != QJsonParseError::NoError || !doc.isObject())
        return false;

    const QJsonObject obj = doc.object();
    const QJsonObject coloursObj = obj.value(QStringLiteral("colours")).toObject();
    if (coloursObj.isEmpty())
        return false;

    QVariantMap nextPalette;
    for (auto it = coloursObj.constBegin(); it != coloursObj.constEnd(); ++it) {
        QString val = it.value().toString().trimmed();
        if (val.isEmpty())
            continue;
        if (!val.startsWith(QLatin1Char('#')))
            val.prepend(QLatin1Char('#'));
        const QColor c(val);
        if (c.isValid())
            nextPalette.insert(it.key(), c.name(QColor::HexRgb));
    }
    if (nextPalette.isEmpty())
        return false;

    const bool nextDark = obj.value(QStringLiteral("mode")).toString(QStringLiteral("dark")) != QStringLiteral("light");
    const QString nextName = obj.value(QStringLiteral("name")).toString(QStringLiteral("veyra"));
    const bool nextDyn = obj.contains(QStringLiteral("dynamic"))
        ? obj.value(QStringLiteral("dynamic")).toBool()
        : m_dynamicWallpaperColors;
    const QColor nextPrimary(nextPalette.value(QStringLiteral("primary")).toString());

    bool changed = false;
    if (nextPalette != m_palette) {
        m_palette = nextPalette;
        changed = true;
    }
    if (nextDark != m_darkMode) {
        m_darkMode = nextDark;
        changed = true;
    }
    if (!nextName.isEmpty() && nextName != m_schemeName) {
        m_schemeName = nextName;
        changed = true;
    }
    if (nextDyn != m_dynamicWallpaperColors) {
        m_dynamicWallpaperColors = nextDyn;
        changed = true;
    }
    if (nextPrimary.isValid() && nextPrimary != m_accentColor) {
        m_accentColor = nextPrimary;
        changed = true;
    }

    m_hasSchemeFile = true;
    m_schemeDarkMode = nextDark;

    if (changed)
        emit stateChanged();
    return true;
}

bool VeyraAppBridge::isChinese() const {
    if (!m_language.isEmpty())
        return m_language.startsWith(QStringLiteral("zh"), Qt::CaseInsensitive);
    return QLocale::system().name().startsWith(QStringLiteral("zh"), Qt::CaseInsensitive);
}

QString VeyraAppBridge::trBi(const QString& en, const QString& zh) const {
    return isChinese() ? zh : en;
}

bool VeyraAppBridge::isNadiOs() const {
    return m_osId.compare(QStringLiteral("nadios"), Qt::CaseInsensitive) == 0
        || m_osName.trimmed() == QStringLiteral("Nadi OS");
}

QString VeyraAppBridge::appTitle(const QString& en, const QString& zh) const {
    const QString localized = trBi(en, zh);
    return isNadiOs() ? localized : (QStringLiteral("Veyra ") + localized);
}

void VeyraAppBridge::detectOsRelease() {
    m_osId = qEnvironmentVariable("VEYRA_OS_ID").trimmed();
    m_osName = qEnvironmentVariable("VEYRA_OS_NAME").trimmed();
    if (!m_osId.isEmpty() || !m_osName.isEmpty())
        return;

    QFile file(QStringLiteral("/etc/os-release"));
    if (!file.open(QIODevice::ReadOnly | QIODevice::Text))
        return;

    auto unquote = [](QString v) {
        v = v.trimmed();
        if (v.size() >= 2 && ((v.startsWith(QLatin1Char('"')) && v.endsWith(QLatin1Char('"')))
                                 || (v.startsWith(QLatin1Char('\'')) && v.endsWith(QLatin1Char('\''))))) {
            v = v.mid(1, v.size() - 2);
        }
        return v;
    };

    while (!file.atEnd()) {
        const QString line = QString::fromUtf8(file.readLine()).trimmed();
        if (line.startsWith(QStringLiteral("ID="))) {
            m_osId = unquote(line.mid(3));
        } else if (line.startsWith(QStringLiteral("NAME="))) {
            m_osName = unquote(line.mid(5));
        }
    }
}

bool VeyraAppBridge::openFileChooser(const QString& requestId, const QVariantMap& options) {
    QString helper = QCoreApplication::applicationDirPath() + QStringLiteral("/veyra-files");
    if (!QFileInfo(helper).isExecutable()) {
        helper = QStandardPaths::findExecutable(QStringLiteral("veyra-files"));
    }
    if (helper.isEmpty()) {
        setError(trBi(QStringLiteral("veyra-files chooser executable not found"),
            QStringLiteral("未找到 veyra-files 文件选择器可执行程序")));
        emit fileChooserFinished(requestId, false, {});
        return false;
    }

    const QByteArray jsonReq = QJsonDocument::fromVariant(options).toJson(QJsonDocument::Compact);
    auto* proc = new QProcess(this);
    connect(proc, &QProcess::finished, this, [this, proc, requestId](int exitCode, QProcess::ExitStatus exitStatus) {
        const QString out = QString::fromUtf8(proc->readAllStandardOutput());
        proc->deleteLater();
        QStringList paths;
        const QStringList lines = out.split(QLatin1Char('\n'), Qt::SkipEmptyParts);
        for (const QString& line : lines) {
            const QString trimmed = line.trimmed();
            if (!trimmed.isEmpty())
                paths.append(trimmed);
        }
        const bool ok = (exitStatus == QProcess::NormalExit && exitCode == 0 && !paths.isEmpty());
        emit fileChooserFinished(requestId, ok, paths);
    });
    connect(proc, &QProcess::errorOccurred, this, [this, proc, requestId](QProcess::ProcessError) {
        if (proc->state() == QProcess::NotRunning) {
            proc->deleteLater();
            emit fileChooserFinished(requestId, false, {});
        }
    });

    proc->start(helper, { QStringLiteral("--chooser"), QStringLiteral("--req"), QString::fromUtf8(jsonReq) });
    if (!proc->waitForStarted(2000)) {
        setError(trBi(QStringLiteral("Failed to launch Veyra file chooser"),
            QStringLiteral("启动 Veyra 文件选择器失败")));
        proc->deleteLater();
        emit fileChooserFinished(requestId, false, {});
        return false;
    }
    return true;
}

QString VeyraAppBridge::variantToJsonString(const QVariant& value) {
    if (!value.isValid() || value.isNull() || value.metaType().id() == QMetaType::Nullptr)
        return QStringLiteral("null");

    switch (value.metaType().id()) {
    case QMetaType::Bool:
        return value.toBool() ? QStringLiteral("true") : QStringLiteral("false");
    case QMetaType::Int:
    case QMetaType::LongLong:
    case QMetaType::UInt:
    case QMetaType::ULongLong:
        return QString::number(value.toLongLong());
    case QMetaType::Float:
    case QMetaType::Double:
        return QString::number(value.toDouble(), 'g', 12);
    case QMetaType::QString: {
        const QByteArray arr = QJsonDocument(QJsonArray{ value.toString() }).toJson(QJsonDocument::Compact);
        return QString::fromUtf8(arr.mid(1, arr.size() - 2));
    }
    default: {
        const QJsonDocument doc = QJsonDocument::fromVariant(value);
        if (!doc.isNull())
            return QString::fromUtf8(doc.toJson(QJsonDocument::Compact));
        const QByteArray arr = QJsonDocument(QJsonArray{ value.toString() }).toJson(QJsonDocument::Compact);
        return QString::fromUtf8(arr.mid(1, arr.size() - 2));
    }
    }
}

void VeyraAppBridge::refresh() {
    if (!m_bus.isConnected() || !m_bus.interface()
        || !m_bus.interface()->isServiceRegistered(QString::fromLatin1(kBusName))) {
        if (m_available) {
            m_available = false;
            emit availableChanged();
        }
        return;
    }

    QDBusMessage req = QDBusMessage::createMethodCall(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kConfigPath),
        QString::fromLatin1(kConfigIface),
        QStringLiteral("GetConfigJson"));
    const QDBusReply<QString> reply = m_bus.call(req);
    if (!reply.isValid()) {
        setError(reply.error().message());
        if (m_available) {
            m_available = false;
            emit availableChanged();
        }
        return;
    }

    QJsonParseError err{};
    const QJsonDocument doc = QJsonDocument::fromJson(reply.value().toUtf8(), &err);
    if (err.error != QJsonParseError::NoError || !doc.isObject()) {
        setError(QStringLiteral("Invalid JSON from org.veyra.Services1"));
        return;
    }

    if (!m_available) {
        m_available = true;
        emit availableChanged();
    }
    applyConfigMap(doc.object().toVariantMap());
    setError(QString());
}

bool VeyraAppBridge::setConfigValue(const QString& key, const QVariant& value) {
    if (!m_bus.isConnected() || !m_bus.interface()
        || !m_bus.interface()->isServiceRegistered(QString::fromLatin1(kBusName))) {
        setError(trBi(
            QStringLiteral("org.veyra.Services1 is not running"),
            QStringLiteral("org.veyra.Services1 服务未运行")));
        return false;
    }

    QDBusMessage req = QDBusMessage::createMethodCall(
        QString::fromLatin1(kBusName),
        QString::fromLatin1(kConfigPath),
        QString::fromLatin1(kConfigIface),
        QStringLiteral("SetValue"));
    req << key << variantToJsonString(value);

    const QDBusReply<QString> reply = m_bus.call(req);
    if (!reply.isValid()) {
        setError(reply.error().message());
        return false;
    }

    QJsonParseError err{};
    const QJsonDocument doc = QJsonDocument::fromJson(reply.value().toUtf8(), &err);
    if (err.error != QJsonParseError::NoError || !doc.isObject()) {
        setError(QStringLiteral("Invalid JSON reply from org.veyra.Services1 SetValue"));
        return false;
    }

    const QJsonObject obj = doc.object();
    if (obj.contains(QStringLiteral("ok")) && !obj.value(QStringLiteral("ok")).toBool()) {
        setError(obj.value(QStringLiteral("error")).toString(QStringLiteral("Config mutation rejected")));
        return false;
    }

    const QJsonObject applied = obj.value(QStringLiteral("applied")).toObject();
    if (!applied.isEmpty()) {
        applyConfigMap(applied.toVariantMap());
    } else {
        applyConfigMap(obj.toVariantMap());
    }
    if (!m_available) {
        m_available = true;
        emit availableChanged();
    }
    setError(QString());
    return true;
}

void VeyraAppBridge::onDbusConfigChanged(const QStringList& /*changedKeys*/, const QString& configJson) {
    QJsonParseError err{};
    const QJsonDocument doc = QJsonDocument::fromJson(configJson.toUtf8(), &err);
    if (err.error != QJsonParseError::NoError || !doc.isObject())
        return;
    if (!m_available) {
        m_available = true;
        emit availableChanged();
    }
    applyConfigMap(doc.object().toVariantMap());
    ensureSchemeWatchPaths();
    m_schemeReloadTimer.start();
}

void VeyraAppBridge::applyConfigMap(const QVariantMap& map) {
    bool changed = false;

    const QVariantMap app = map.value(QStringLiteral("appearance")).toMap();
    const bool nextDark = app.value(QStringLiteral("color_scheme"), QStringLiteral("dark")).toString() != QStringLiteral("light");
    const QColor nextAccent(app.value(QStringLiteral("accent_color"), QStringLiteral("#F48FB1")).toString());
    const bool nextDyn = app.value(QStringLiteral("dynamic_wallpaper_colors"), m_dynamicWallpaperColors).toBool();

    if (nextDyn != m_dynamicWallpaperColors) {
        m_dynamicWallpaperColors = nextDyn;
        changed = true;
    }

    // Re-sync from scheme.json if available; otherwise synthesize cohesive M3 fallback palette
    const bool schemeValid = loadSchemeFile();
    if (!schemeValid || m_schemeDarkMode != nextDark) {
        if (nextDark != m_darkMode) {
            m_darkMode = nextDark;
            changed = true;
        }
        if (nextAccent.isValid() && nextAccent != m_accentColor) {
            m_accentColor = nextAccent;
            changed = true;
        }
        const QVariantMap fallback = synthesizeFallbackPalette(m_accentColor, m_darkMode);
        if (fallback != m_palette) {
            m_palette = fallback;
            changed = true;
        }
    }

    const QString nextFont = app.value(QStringLiteral("font_family"), QStringLiteral("Inter")).toString();
    if (!nextFont.isEmpty() && nextFont != m_fontFamily) {
        m_fontFamily = nextFont;
        changed = true;
    }

    const QString nextMono = app.value(QStringLiteral("mono_font_family"), QStringLiteral("JetBrains Mono")).toString();
    if (!nextMono.isEmpty() && nextMono != m_monoFontFamily) {
        m_monoFontFamily = nextMono;
        changed = true;
    }

    const QVariantMap shell = map.value(QStringLiteral("shell")).toMap();
    const QString nextLang = shell.value(QStringLiteral("language")).toString();
    if (nextLang != m_language) {
        m_language = nextLang;
        changed = true;
    }

    const QString nextWall = shell.value(QStringLiteral("wallpaper_path")).toString();
    if (nextWall != m_wallpaperPath) {
        m_wallpaperPath = nextWall;
        changed = true;
    }

    const QVariantMap defaults = shell.value(QStringLiteral("default_apps")).toMap();
    if (defaults != m_defaultApps) {
        m_defaultApps = defaults;
        changed = true;
    }
    const QString nextTerm = defaults.value(QStringLiteral("terminal"), QStringLiteral("kitty")).toString();
    if (!nextTerm.isEmpty() && nextTerm != m_defaultTerminal) {
        m_defaultTerminal = nextTerm;
        changed = true;
    }

    const QVariantMap nextKb = map.value(QStringLiteral("keybindings")).toMap();
    if (nextKb != m_keybindings) {
        m_keybindings = nextKb;
        changed = true;
    }

    if (changed)
        emit stateChanged();
}

void VeyraAppBridge::onDbusNameOwnerChanged(
    const QString& name,
    const QString& /*oldOwner*/,
    const QString& newOwner) {
    if (name != QLatin1String(kBusName))
        return;
    if (!newOwner.isEmpty()) {
        refresh();
    } else if (m_available) {
        m_available = false;
        emit availableChanged();
    }
}

void VeyraAppBridge::setError(const QString& message) {
    if (m_lastError == message)
        return;
    m_lastError = message;
    emit errorChanged();
}

} // namespace veyra::apps
