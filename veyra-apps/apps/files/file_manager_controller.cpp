#include "file_manager_controller.hpp"
#include "thumbnail_provider.hpp"

#include <QClipboard>
#include <QCoreApplication>
#include <QDateTime>
#include <QDBusArgument>
#include <QDBusConnection>
#include <QDBusInterface>
#include <QDBusMessage>
#include <QDBusObjectPath>
#include <QDBusReply>
#include <QDBusVariant>
#include <QDesktopServices>
#include <QDir>
#include <QDirIterator>
#include <QDrag>
#include <QFile>
#include <QFileInfo>
#include <QGuiApplication>
#include <QHash>
#include <QIcon>
#include <QImage>
#include <QImageReader>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QMimeData>
#include <QMimeDatabase>
#include <QPainter>
#include <QPixmap>
#include <QProcess>
#include <QSaveFile>
#include <QScopeGuard>
#include <QSet>
#include <QStandardPaths>
#include <QStorageInfo>
#include <QUrl>

#include <algorithm>
#include <cstdio>

namespace veyra::files {

FileManagerController::FileManagerController(QObject* parent)
    : QObject(parent) {
    connect(&m_model, &FileListModel::modelChanged, this, &FileManagerController::selectionChanged);
    connect(&m_compositorIpc, &FilesCompositorIpc::floatingChanged, this, [this](bool floating) {
        if (m_floatingMode != floating) {
            m_floatingMode = floating;
            emit floatingModeChanged();
        }
    });
    if (QClipboard* cb = QGuiApplication::clipboard()) {
        connect(cb, &QClipboard::dataChanged, this, &FileManagerController::syncFromSystemClipboard);
        syncFromSystemClipboard();
    }
    loadPinnedDirectories();
    setupPlaceWatchers();
    setupRemovableWatchers();
    setupTrashWatcher();
    refreshRemovableDevices();
    refreshTrashCount();
    navigateTo(QDir::homePath());
}

void FileManagerController::enableCompositorSync() {
    m_compositorIpc.setPathHint(currentPath());
    m_compositorIpc.startWatching();
}

QString FileManagerController::trashBaseDir() {
    const QString xdgData = qEnvironmentVariable("XDG_DATA_HOME").trimmed();
    const QString dataHome = xdgData.isEmpty()
        ? QDir::home().filePath(QStringLiteral(".local/share"))
        : QDir(xdgData).absolutePath();
    return QDir(dataHome).filePath(QStringLiteral("Trash"));
}

QString FileManagerController::trashFilesDir() {
    return QDir(trashBaseDir()).filePath(QStringLiteral("files"));
}

QString FileManagerController::trashInfoDir() {
    return QDir(trashBaseDir()).filePath(QStringLiteral("info"));
}

bool FileManagerController::isInTrash() const {
    const QString cur = QDir::cleanPath(currentPath());
    const QString root = QDir::cleanPath(trashFilesDir());
    return !cur.isEmpty()
        && (cur == root || cur.startsWith(root + QLatin1Char('/')));
}

bool FileManagerController::isTrashRoot() const {
    const QString cur = QDir::cleanPath(currentPath());
    const QString root = QDir::cleanPath(trashFilesDir());
    return !cur.isEmpty() && cur == root;
}

bool FileManagerController::canGoUp() const {
    if (isTrashRoot())
        return false;
    QDir d(currentPath());
    return !currentPath().isEmpty() && d.cdUp();
}

QVariantList FileManagerController::breadcrumbs() const {
    QVariantList out;
    const QString path = QDir::cleanPath(currentPath());
    if (path.isEmpty())
        return out;

    const QString trashRoot = QDir::cleanPath(trashFilesDir());
    if (path == trashRoot || path.startsWith(trashRoot + QLatin1Char('/'))) {
        out.push_back(QVariantMap{
            { QStringLiteral("name"), QStringLiteral("Trash") },
            { QStringLiteral("path"), trashRoot },
            { QStringLiteral("isTrash"), true },
        });
        if (path != trashRoot) {
            const QString rel = path.mid(trashRoot.size() + 1);
            const QStringList parts = rel.split(QLatin1Char('/'), Qt::SkipEmptyParts);
            QString acc = trashRoot;
            for (const QString& p : parts) {
                acc += QLatin1Char('/') + p;
                out.push_back(QVariantMap{
                    { QStringLiteral("name"), p },
                    { QStringLiteral("path"), acc },
                    { QStringLiteral("isTrash"), false },
                });
            }
        }
        return out;
    }

    out.push_back(QVariantMap{
        { QStringLiteral("name"), QStringLiteral("/") },
        { QStringLiteral("path"), QStringLiteral("/") },
        { QStringLiteral("isTrash"), false },
    });

    if (path == QLatin1String("/"))
        return out;

    const QStringList parts = path.split(QLatin1Char('/'), Qt::SkipEmptyParts);
    QString acc;
    for (const QString& p : parts) {
        acc += QLatin1Char('/') + p;
        out.push_back(QVariantMap{
            { QStringLiteral("name"), p },
            { QStringLiteral("path"), acc },
            { QStringLiteral("isTrash"), false },
        });
    }
    return out;
}

QVariantList FileManagerController::places() const {
    QVariantList out;
    auto addPlace = [&](const QString& en, const QString& zh, const QString& icon, const QString& path) {
        if (path.isEmpty() || !QFileInfo::exists(path))
            return;
        out.push_back(QVariantMap{
            { QStringLiteral("en"), en },
            { QStringLiteral("zh"), zh },
            { QStringLiteral("icon"), icon },
            { QStringLiteral("path"), path },
        });
    };

    addPlace(QStringLiteral("Home"), QStringLiteral("主目录"), QStringLiteral("home"), QDir::homePath());
    addPlace(QStringLiteral("Desktop"), QStringLiteral("桌面"), QStringLiteral("desktop_windows"),
        QStandardPaths::writableLocation(QStandardPaths::DesktopLocation));
    addPlace(QStringLiteral("Documents"), QStringLiteral("文档"), QStringLiteral("description"),
        QStandardPaths::writableLocation(QStandardPaths::DocumentsLocation));
    addPlace(QStringLiteral("Downloads"), QStringLiteral("下载"), QStringLiteral("download"),
        QStandardPaths::writableLocation(QStandardPaths::DownloadLocation));
    addPlace(QStringLiteral("Pictures"), QStringLiteral("图片"), QStringLiteral("photo_library"),
        QStandardPaths::writableLocation(QStandardPaths::PicturesLocation));
    addPlace(QStringLiteral("Music"), QStringLiteral("音乐"), QStringLiteral("library_music"),
        QStandardPaths::writableLocation(QStandardPaths::MusicLocation));
    addPlace(QStringLiteral("Videos"), QStringLiteral("视频"), QStringLiteral("video_library"),
        QStandardPaths::writableLocation(QStandardPaths::MoviesLocation));

    addPlace(QStringLiteral("Trash"), QStringLiteral("回收站"), QStringLiteral("delete"), trashFilesDir());
    addPlace(QStringLiteral("File System"), QStringLiteral("根目录"), QStringLiteral("hard_drive"), QStringLiteral("/"));

    for (const QStorageInfo& vol : QStorageInfo::mountedVolumes()) {
        if (!vol.isValid() || !vol.isReady())
            continue;
        const QString root = vol.rootPath();
        if (root == QLatin1String("/") || root.startsWith(QLatin1String("/proc"))
            || root.startsWith(QLatin1String("/sys")) || root.startsWith(QLatin1String("/run/user")))
            continue;
        const QString label = vol.displayName().isEmpty() ? root : vol.displayName();
        out.push_back(QVariantMap{
            { QStringLiteral("en"), label },
            { QStringLiteral("zh"), label },
            { QStringLiteral("icon"), QStringLiteral("storage") },
            { QStringLiteral("path"), root },
        });
    }
    return out;
}

QString FileManagerController::resolvePinsFilePath() {
    const QString xdgCfg = qEnvironmentVariable("XDG_CONFIG_HOME");
    const QString base = !xdgCfg.isEmpty()
        ? xdgCfg
        : QStandardPaths::writableLocation(QStandardPaths::GenericConfigLocation);
    if (!base.isEmpty())
        return QDir(base).filePath(QStringLiteral("veyra/files-pins.json"));
    return QDir::home().filePath(QStringLiteral(".config/veyra/files-pins.json"));
}

QString FileManagerController::formatStorageBytes(qint64 bytes) {
    if (bytes < 0)
        bytes = 0;
    const double d = static_cast<double>(bytes);
    if (d >= 1024.0 * 1024.0 * 1024.0 * 1024.0)
        return QStringLiteral("%1 TiB").arg(d / (1024.0 * 1024.0 * 1024.0 * 1024.0), 0, 'f', 2);
    if (d >= 1024.0 * 1024.0 * 1024.0)
        return QStringLiteral("%1 GiB").arg(d / (1024.0 * 1024.0 * 1024.0), 0, 'f', 1);
    if (d >= 1024.0 * 1024.0)
        return QStringLiteral("%1 MiB").arg(d / (1024.0 * 1024.0), 0, 'f', 0);
    return QStringLiteral("%1 KiB").arg(d / 1024.0, 0, 'f', 0);
}

QStringList FileManagerController::defaultStandardDirectories() {
    QStringList out;
    const QStringList candidates = {
        QDir::homePath(),
        QStandardPaths::writableLocation(QStandardPaths::DesktopLocation),
        QStandardPaths::writableLocation(QStandardPaths::DocumentsLocation),
        QStandardPaths::writableLocation(QStandardPaths::DownloadLocation),
        QStandardPaths::writableLocation(QStandardPaths::PicturesLocation),
        QStandardPaths::writableLocation(QStandardPaths::MusicLocation),
        QStandardPaths::writableLocation(QStandardPaths::MoviesLocation),
    };
    for (const QString& candidate : candidates) {
        if (candidate.trimmed().isEmpty())
            continue;
        const QString clean = QDir(candidate).absolutePath();
        if (!out.contains(clean))
            out.push_back(clean);
    }
    return out;
}

QStringList FileManagerController::visiblePinnedPathList() const {
    QStringList visible;
    for (const QString& p : m_pinnedPaths) {
        const QFileInfo info(p);
        if (info.exists() && info.isDir())
            visible.push_back(p);
    }
    return visible;
}

void FileManagerController::loadPinnedDirectories() {
    m_pinnedPaths.clear();
    m_dismissedDefaults.clear();
    m_viewMode = QStringLiteral("list");

    const QString path = resolvePinsFilePath();
    QFile file(path);
    if (!file.exists()) {
        // Seed initial editable user pins on first launch; deleting any/all saves explicit list
        for (const QString& clean : defaultStandardDirectories()) {
            if (QFileInfo(clean).isDir() && !m_pinnedPaths.contains(clean))
                m_pinnedPaths.push_back(clean);
        }
        m_lastVisiblePinnedPaths = visiblePinnedPathList();
        return;
    }

    if (!file.open(QIODevice::ReadOnly)) {
        m_lastVisiblePinnedPaths = visiblePinnedPathList();
        return;
    }

    QJsonParseError err{};
    const QJsonDocument doc = QJsonDocument::fromJson(file.readAll(), &err);
    if (err.error != QJsonParseError::NoError || !doc.isObject()) {
        m_lastVisiblePinnedPaths = visiblePinnedPathList();
        return;
    }

    const QJsonObject obj = doc.object();
    const QString savedViewMode = obj.value(QStringLiteral("viewMode")).toString().trimmed().toLower();
    if (savedViewMode == QLatin1String("list")
        || savedViewMode == QLatin1String("grid")
        || savedViewMode == QLatin1String("preview")) {
        m_viewMode = savedViewMode;
    } else if (obj.value(QStringLiteral("gridView")).toBool(false)) {
        m_viewMode = QStringLiteral("grid");
    }

    const QJsonArray arr = obj.value(QStringLiteral("pins")).toArray();
    for (const QJsonValue& val : arr) {
        const QString raw = val.toString().trimmed();
        if (raw.isEmpty())
            continue;
        const QString clean = QDir(raw).absolutePath();
        if (!m_pinnedPaths.contains(clean))
            m_pinnedPaths.push_back(clean);
    }

    if (obj.contains(QStringLiteral("dismissedDefaults"))) {
        const QJsonArray dismissedArr = obj.value(QStringLiteral("dismissedDefaults")).toArray();
        for (const QJsonValue& val : dismissedArr) {
            const QString raw = val.toString().trimmed();
            if (raw.isEmpty())
                continue;
            const QString clean = QDir(raw).absolutePath();
            if (!m_dismissedDefaults.contains(clean))
                m_dismissedDefaults.push_back(clean);
        }
    } else if (obj.contains(QStringLiteral("pins"))) {
        // Backward compatibility: existing standard dirs omitted from legacy pins stay unpinned
        for (const QString& d : defaultStandardDirectories()) {
            if (QFileInfo(d).isDir() && !m_pinnedPaths.contains(d) && !m_dismissedDefaults.contains(d))
                m_dismissedDefaults.push_back(d);
        }
    }

    syncStandardDirectories(false);
    m_lastVisiblePinnedPaths = visiblePinnedPathList();
}

void FileManagerController::savePinnedDirectories() const {
    const QString path = resolvePinsFilePath();
    const QFileInfo fi(path);
    QDir().mkpath(fi.absolutePath());

    QJsonArray arr;
    for (const QString& p : m_pinnedPaths)
        arr.append(p);
    QJsonArray dismissedArr;
    for (const QString& p : m_dismissedDefaults)
        dismissedArr.append(p);

    QJsonObject obj;
    obj.insert(QStringLiteral("pins"), arr);
    obj.insert(QStringLiteral("dismissedDefaults"), dismissedArr);
    obj.insert(QStringLiteral("gridView"), gridView());
    obj.insert(QStringLiteral("viewMode"), m_viewMode);

    QSaveFile save(path);
    if (!save.open(QIODevice::WriteOnly | QIODevice::Text))
        return;
    save.write(QJsonDocument(obj).toJson(QJsonDocument::Indented));
    save.commit();
}

void FileManagerController::setupPlaceWatchers() {
    QStringList watchDirs;
    const QString home = QDir(QDir::homePath()).absolutePath();
    if (QFileInfo(home).isDir())
        watchDirs.push_back(home);

    for (const QString& d : defaultStandardDirectories()) {
        const QString parentDir = QFileInfo(d).absolutePath();
        if (!parentDir.isEmpty() && QFileInfo(parentDir).isDir() && !watchDirs.contains(parentDir))
            watchDirs.push_back(parentDir);
    }

    if (!watchDirs.isEmpty())
        m_placesWatcher.addPaths(watchDirs);

    connect(&m_placesWatcher, &QFileSystemWatcher::directoryChanged, this, [this](const QString&) {
        syncStandardDirectories(true);
    });
}

void FileManagerController::syncStandardDirectories(bool emitIfChanged) {
    const QStringList defaults = defaultStandardDirectories();
    bool pinsMutated = false;

    for (int i = 0; i < defaults.size(); ++i) {
        const QString& candidate = defaults.at(i);
        if (!QFileInfo(candidate).isDir())
            continue;
        if (m_pinnedPaths.contains(candidate) || m_dismissedDefaults.contains(candidate))
            continue;

        int highestPrevIdx = -1;
        for (int j = 0; j < i; ++j) {
            const int idx = m_pinnedPaths.indexOf(defaults.at(j));
            if (idx > highestPrevIdx)
                highestPrevIdx = idx;
        }
        const int insertIdx = highestPrevIdx >= 0 ? (highestPrevIdx + 1) : 0;
        m_pinnedPaths.insert(insertIdx, candidate);
        pinsMutated = true;
    }

    if (pinsMutated && QFileInfo::exists(resolvePinsFilePath()))
        savePinnedDirectories();

    const QStringList visibleNow = visiblePinnedPathList();
    if (pinsMutated || visibleNow != m_lastVisiblePinnedPaths) {
        m_lastVisiblePinnedPaths = visibleNow;
        if (emitIfChanged)
            emit pinnedPlacesChanged();
    }
}

void FileManagerController::setGridView(bool grid) {
    setViewMode(grid ? QStringLiteral("grid") : QStringLiteral("list"));
}

void FileManagerController::setViewMode(const QString& mode) {
    const QString normalized = mode.trimmed().toLower();
    if (normalized != QLatin1String("list")
        && normalized != QLatin1String("grid")
        && normalized != QLatin1String("preview")) {
        return;
    }
    if (m_viewMode == normalized)
        return;
    const bool prevGrid = gridView();
    m_viewMode = normalized;
    savePinnedDirectories();
    emit viewModeChanged();
    if (prevGrid != gridView())
        emit gridViewChanged();
}

QString FileManagerController::thumbnailUrl(
    const QString& path,
    qint64 modifiedMs,
    const QString& iconCategory,
    int maxPx) const {
    return ThumbnailImageProvider::makeThumbnailUrl(path, modifiedMs, iconCategory, maxPx);
}

QString FileManagerController::readTextPreview(const QString& path, int maxBytes) const {
    if (path.isEmpty() || maxBytes <= 0)
        return {};
    const QFileInfo fi(path);
    if (!fi.exists() || !fi.isFile() || !fi.isReadable())
        return {};

    QFile file(path);
    if (!file.open(QIODevice::ReadOnly))
        return {};
    const QByteArray bytes = file.read(maxBytes);
    if (bytes.contains('\0'))
        return {};
    return QString::fromUtf8(bytes);
}

void FileManagerController::setDefaultApps(const QVariantMap& defaultApps) {
    m_defaultApps = defaultApps;
}

void FileManagerController::setDefaultTerminal(const QString& terminalCmd) {
    const QString clean = terminalCmd.trimmed();
    if (!clean.isEmpty())
        m_defaultTerminal = clean;
}

QVariantMap FileManagerController::localizedPlaceEntry(const QString& absPath) {
    const QString clean = QDir(absPath).absolutePath();
    auto matchKnown = [&](QStandardPaths::StandardLocation loc, const QString& en, const QString& zh, const QString& icon) -> QVariantMap {
        const QString target = QStandardPaths::writableLocation(loc);
        if (!target.isEmpty() && QDir(target).absolutePath() == clean) {
            return {
                { QStringLiteral("en"), en },
                { QStringLiteral("zh"), zh },
                { QStringLiteral("name"), en },
                { QStringLiteral("icon"), icon },
                { QStringLiteral("path"), clean },
            };
        }
        return {};
    };

    if (clean == QDir(QDir::homePath()).absolutePath()) {
        return {
            { QStringLiteral("en"), QStringLiteral("Home") },
            { QStringLiteral("zh"), QStringLiteral("家目录") },
            { QStringLiteral("name"), QStringLiteral("Home") },
            { QStringLiteral("icon"), QStringLiteral("home") },
            { QStringLiteral("path"), clean },
        };
    }

    for (const QVariantMap& hit : {
             matchKnown(QStandardPaths::DesktopLocation, QStringLiteral("Desktop"), QStringLiteral("桌面"), QStringLiteral("desktop_windows")),
             matchKnown(QStandardPaths::DocumentsLocation, QStringLiteral("Documents"), QStringLiteral("文档"), QStringLiteral("description")),
             matchKnown(QStandardPaths::DownloadLocation, QStringLiteral("Downloads"), QStringLiteral("下载"), QStringLiteral("download")),
             matchKnown(QStandardPaths::PicturesLocation, QStringLiteral("Pictures"), QStringLiteral("图片"), QStringLiteral("photo_library")),
             matchKnown(QStandardPaths::MusicLocation, QStringLiteral("Music"), QStringLiteral("音乐"), QStringLiteral("library_music")),
             matchKnown(QStandardPaths::MoviesLocation, QStringLiteral("Videos"), QStringLiteral("视频"), QStringLiteral("video_library")),
         }) {
        if (!hit.isEmpty())
            return hit;
    }

    const QString trashFiles = QDir(trashFilesDir()).absolutePath();
    if (clean == trashFiles) {
        return {
            { QStringLiteral("en"), QStringLiteral("Trash") },
            { QStringLiteral("zh"), QStringLiteral("回收站") },
            { QStringLiteral("name"), QStringLiteral("Trash") },
            { QStringLiteral("icon"), QStringLiteral("delete") },
            { QStringLiteral("path"), clean },
        };
    }

    if (clean == QLatin1String("/")) {
        return {
            { QStringLiteral("en"), QStringLiteral("File System") },
            { QStringLiteral("zh"), QStringLiteral("根目录") },
            { QStringLiteral("name"), QStringLiteral("File System") },
            { QStringLiteral("icon"), QStringLiteral("hard_drive") },
            { QStringLiteral("path"), clean },
        };
    }

    const QFileInfo fi(clean);
    const QString label = fi.fileName().isEmpty() ? clean : fi.fileName();
    return {
        { QStringLiteral("en"), label },
        { QStringLiteral("zh"), label },
        { QStringLiteral("name"), label },
        { QStringLiteral("icon"), QStringLiteral("keep") },
        { QStringLiteral("path"), clean },
    };
}

QVariantList FileManagerController::pinnedPlaces() const {
    QVariantList out;
    for (const QString& p : m_pinnedPaths) {
        const QFileInfo info(p);
        if (!info.exists() || !info.isDir())
            continue;
        out.push_back(localizedPlaceEntry(p));
    }
    return out;
}

QVariantList FileManagerController::removableDevices() const {
    return m_removableDevices;
}

QString FileManagerController::decodeUdisksByteArray(const QByteArray& raw) {
    QByteArray clean = raw;
    while (clean.endsWith('\0'))
        clean.chop(1);
    return QString::fromUtf8(clean).trimmed();
}

namespace {

QStringList extractUdisksMountPoints(const QVariant& val) {
    QStringList out;
    if (!val.isValid())
        return out;
    if (val.canConvert<QDBusArgument>()) {
        const QDBusArgument arg = val.value<QDBusArgument>();
        if (arg.currentType() == QDBusArgument::ArrayType) {
            arg.beginArray();
            while (!arg.atEnd()) {
                QByteArray mpBytes;
                arg >> mpBytes;
                const QString mp = FileManagerController::decodeUdisksByteArray(mpBytes);
                if (!mp.isEmpty())
                    out.push_back(QDir::cleanPath(mp));
            }
            arg.endArray();
        }
    }
    return out;
}

QVariantMap decodeDbusPropMap(const QDBusArgument& arg) {
    QVariantMap props;
    if (arg.currentType() != QDBusArgument::MapType)
        return props;
    arg.beginMap();
    while (!arg.atEnd()) {
        arg.beginMapEntry();
        QString key;
        QDBusVariant val;
        arg >> key >> val;
        props.insert(key, val.variant());
        arg.endMapEntry();
    }
    arg.endMap();
    return props;
}

QString extractDbusObjectPath(const QVariant& val) {
    if (!val.isValid())
        return {};
    if (val.canConvert<QDBusObjectPath>())
        return val.value<QDBusObjectPath>().path();
    return val.toString();
}

} // namespace

void FileManagerController::setupRemovableWatchers() {
    m_removableRefreshTimer.setSingleShot(true);
    m_removableRefreshTimer.setInterval(150);
    connect(&m_removableRefreshTimer, &QTimer::timeout, this, &FileManagerController::refreshRemovableDevices);

    QStringList watchDirs;
    const QString user = qEnvironmentVariable("USER").trimmed();
    for (const QString& candidate : {
             QStringLiteral("/run/media"),
             user.isEmpty() ? QString() : QStringLiteral("/run/media/") + user,
             QStringLiteral("/media"),
         }) {
        if (!candidate.isEmpty() && QFileInfo(candidate).isDir() && !watchDirs.contains(candidate))
            watchDirs.push_back(candidate);
    }
    if (!watchDirs.isEmpty())
        m_mediaWatcher.addPaths(watchDirs);

    connect(&m_mediaWatcher, &QFileSystemWatcher::directoryChanged, this, [this](const QString& dir) {
        const QString userName = qEnvironmentVariable("USER").trimmed();
        if (!userName.isEmpty() && dir == QLatin1String("/run/media")) {
            const QString userMedia = QStringLiteral("/run/media/") + userName;
            if (QFileInfo(userMedia).isDir() && !m_mediaWatcher.directories().contains(userMedia))
                m_mediaWatcher.addPath(userMedia);
        }
        scheduleRemovableRefresh();
    });

    QDBusConnection bus = QDBusConnection::systemBus();
    if (bus.isConnected()) {
        bus.connect(
            QStringLiteral("org.freedesktop.UDisks2"),
            QStringLiteral("/org/freedesktop/UDisks2"),
            QStringLiteral("org.freedesktop.DBus.ObjectManager"),
            QStringLiteral("InterfacesAdded"),
            this,
            SLOT(refreshRemovableDevices()));
        bus.connect(
            QStringLiteral("org.freedesktop.UDisks2"),
            QStringLiteral("/org/freedesktop/UDisks2"),
            QStringLiteral("org.freedesktop.DBus.ObjectManager"),
            QStringLiteral("InterfacesRemoved"),
            this,
            SLOT(refreshRemovableDevices()));
        bus.connect(
            QStringLiteral("org.freedesktop.UDisks2"),
            QString(),
            QStringLiteral("org.freedesktop.DBus.Properties"),
            QStringLiteral("PropertiesChanged"),
            this,
            SLOT(refreshRemovableDevices()));
    }
}

void FileManagerController::scheduleRemovableRefresh() {
    if (!m_removableRefreshTimer.isActive())
        m_removableRefreshTimer.start();
}

void FileManagerController::refreshRemovableDevices() {
    struct DriveMeta {
        QString name;
        QString connectionBus;
        bool removable = false;
        bool mediaRemovable = false;
        bool ejectable = false;
        bool optical = false;
    };
    struct FsCandidate {
        QString objectPath;
        QString drivePath;
        QString devicePath;
        QString label;
        QString fsType;
        qint64 sizeBytes = 0;
        bool hintIgnore = false;
        bool hintSystem = false;
        QStringList mountPoints;
    };

    QHash<QString, DriveMeta> drives;
    QVector<FsCandidate> fsList;

    QDBusConnection bus = QDBusConnection::systemBus();
    if (bus.isConnected()) {
        QDBusMessage msg = QDBusMessage::createMethodCall(
            QStringLiteral("org.freedesktop.UDisks2"),
            QStringLiteral("/org/freedesktop/UDisks2"),
            QStringLiteral("org.freedesktop.DBus.ObjectManager"),
            QStringLiteral("GetManagedObjects"));
        const QDBusMessage reply = bus.call(msg, QDBus::Block, 1500);
        if (reply.type() == QDBusMessage::ReplyMessage && !reply.arguments().isEmpty()
            && reply.arguments().at(0).canConvert<QDBusArgument>()) {
            const QDBusArgument rootArg = reply.arguments().at(0).value<QDBusArgument>();
            if (rootArg.currentType() == QDBusArgument::MapType) {
                rootArg.beginMap();
                while (!rootArg.atEnd()) {
                    rootArg.beginMapEntry();
                    QDBusObjectPath objPath;
                    rootArg >> objPath;

                    const QString pathStr = objPath.path();
                    QHash<QString, QVariantMap> ifaces;
                    if (rootArg.currentType() == QDBusArgument::MapType) {
                        rootArg.beginMap();
                        while (!rootArg.atEnd()) {
                            rootArg.beginMapEntry();
                            QString ifaceName;
                            rootArg >> ifaceName;
                            ifaces.insert(ifaceName, decodeDbusPropMap(rootArg));
                            rootArg.endMapEntry();
                        }
                        rootArg.endMap();
                    }
                    rootArg.endMapEntry();

                    if (ifaces.contains(QStringLiteral("org.freedesktop.UDisks2.Drive"))) {
                        const QVariantMap d = ifaces.value(QStringLiteral("org.freedesktop.UDisks2.Drive"));
                        DriveMeta meta;
                        const QString vendor = d.value(QStringLiteral("Vendor")).toString().trimmed();
                        const QString model = d.value(QStringLiteral("Model")).toString().trimmed();
                        meta.name = (vendor + QLatin1Char(' ') + model).trimmed();
                        meta.connectionBus = d.value(QStringLiteral("ConnectionBus")).toString().trimmed();
                        meta.removable = d.value(QStringLiteral("Removable")).toBool();
                        meta.mediaRemovable = d.value(QStringLiteral("MediaRemovable")).toBool();
                        meta.ejectable = d.value(QStringLiteral("Ejectable")).toBool()
                            || d.value(QStringLiteral("CanPowerOff")).toBool();
                        meta.optical = d.value(QStringLiteral("Optical")).toBool();
                        drives.insert(pathStr, meta);
                    }

                    if (ifaces.contains(QStringLiteral("org.freedesktop.UDisks2.Block"))
                        && ifaces.contains(QStringLiteral("org.freedesktop.UDisks2.Filesystem"))) {
                        const QVariantMap b = ifaces.value(QStringLiteral("org.freedesktop.UDisks2.Block"));
                        const QVariantMap fs = ifaces.value(QStringLiteral("org.freedesktop.UDisks2.Filesystem"));
                        FsCandidate cand;
                        cand.objectPath = pathStr;
                        cand.drivePath = extractDbusObjectPath(b.value(QStringLiteral("Drive")));
                        cand.devicePath = decodeUdisksByteArray(b.value(QStringLiteral("Device")).toByteArray());
                        cand.label = b.value(QStringLiteral("IdLabel")).toString().trimmed();
                        cand.fsType = b.value(QStringLiteral("IdType")).toString().trimmed();
                        cand.sizeBytes = b.value(QStringLiteral("Size")).toLongLong();
                        cand.hintIgnore = b.value(QStringLiteral("HintIgnore")).toBool();
                        cand.hintSystem = b.value(QStringLiteral("HintSystem")).toBool();
                        cand.mountPoints = extractUdisksMountPoints(fs.value(QStringLiteral("MountPoints")));
                        fsList.push_back(cand);
                    }
                }
                rootArg.endMap();
            }
        }
    }

    QVariantList nextList;
    QSet<QString> coveredMounts;
    QSet<QString> coveredDevices;

    for (const FsCandidate& cand : fsList) {
        if (cand.hintIgnore)
            continue;

        const QString mountPath = cand.mountPoints.isEmpty() ? QString() : cand.mountPoints.first();
        const bool isMediaMount = mountPath.startsWith(QLatin1String("/run/media/"))
            || mountPath.startsWith(QLatin1String("/media/"));
        const DriveMeta drive = drives.value(cand.drivePath);
        const bool isUsbOrRemovable = drive.connectionBus == QLatin1String("usb")
            || drive.removable || drive.mediaRemovable || drive.ejectable || isMediaMount;
        if (!isUsbOrRemovable)
            continue;
        if (cand.hintSystem && !isMediaMount)
            continue;

        const bool mounted = !mountPath.isEmpty() && QFileInfo(mountPath).isDir();
        QString displayName = cand.label;
        if (displayName.isEmpty())
            displayName = drive.name;
        if (displayName.isEmpty()) {
            const QString base = QFileInfo(cand.devicePath).fileName();
            displayName = base.isEmpty() ? QStringLiteral("USB Drive") : base;
        }

        qint64 totalBytes = cand.sizeBytes;
        qint64 availBytes = 0;
        double usedRatio = 0.0;
        if (mounted) {
            QStorageInfo st(mountPath);
            if (st.isValid() && st.isReady() && st.bytesTotal() > 0) {
                totalBytes = st.bytesTotal();
                availBytes = st.bytesAvailable();
                const qint64 usedBytes = std::max<qint64>(0, totalBytes - availBytes);
                usedRatio = std::clamp(static_cast<double>(usedBytes) / static_cast<double>(totalBytes), 0.0, 1.0);
            }
            coveredMounts.insert(mountPath);
        }
        if (!cand.devicePath.isEmpty())
            coveredDevices.insert(cand.devicePath);

        nextList.push_back(QVariantMap{
            { QStringLiteral("objectPath"), cand.objectPath },
            { QStringLiteral("drivePath"), cand.drivePath },
            { QStringLiteral("device"), cand.devicePath },
            { QStringLiteral("name"), displayName },
            { QStringLiteral("fsType"), cand.fsType },
            { QStringLiteral("mountPath"), mountPath },
            { QStringLiteral("mounted"), mounted },
            { QStringLiteral("ejectable"), mounted || drive.ejectable },
            { QStringLiteral("sizeBytes"), totalBytes },
            { QStringLiteral("sizeText"), totalBytes > 0 ? formatStorageBytes(totalBytes) : QStringLiteral("-") },
            { QStringLiteral("totalText"), totalBytes > 0 ? formatStorageBytes(totalBytes) : QStringLiteral("-") },
            { QStringLiteral("freeText"), mounted ? formatStorageBytes(availBytes) : QStringLiteral("-") },
            { QStringLiteral("usedRatio"), usedRatio },
            { QStringLiteral("icon"), drive.optical ? QStringLiteral("album") : QStringLiteral("usb") },
        });
    }

    for (const QStorageInfo& vol : QStorageInfo::mountedVolumes()) {
        if (!vol.isValid() || !vol.isReady())
            continue;
        const QString root = QDir::cleanPath(vol.rootPath());
        if (!(root.startsWith(QLatin1String("/run/media/")) || root.startsWith(QLatin1String("/media/"))))
            continue;
        const QString dev = QString::fromUtf8(vol.device()).trimmed();
        if (coveredMounts.contains(root) || (!dev.isEmpty() && coveredDevices.contains(dev)))
            continue;

        const qint64 total = vol.bytesTotal();
        const qint64 avail = vol.bytesAvailable();
        const qint64 used = std::max<qint64>(0, total - avail);
        const double ratio = total > 0
            ? std::clamp(static_cast<double>(used) / static_cast<double>(total), 0.0, 1.0)
            : 0.0;
        const QString name = vol.name().trimmed().isEmpty()
            ? resolveDiskDisplayName(vol)
            : vol.name().trimmed();

        nextList.push_back(QVariantMap{
            { QStringLiteral("objectPath"), QString() },
            { QStringLiteral("drivePath"), QString() },
            { QStringLiteral("device"), dev },
            { QStringLiteral("name"), name },
            { QStringLiteral("fsType"), QString::fromUtf8(vol.fileSystemType()) },
            { QStringLiteral("mountPath"), root },
            { QStringLiteral("mounted"), true },
            { QStringLiteral("ejectable"), false },
            { QStringLiteral("sizeBytes"), total },
            { QStringLiteral("sizeText"), total > 0 ? formatStorageBytes(total) : QStringLiteral("-") },
            { QStringLiteral("totalText"), total > 0 ? formatStorageBytes(total) : QStringLiteral("-") },
            { QStringLiteral("freeText"), total > 0 ? formatStorageBytes(avail) : QStringLiteral("-") },
            { QStringLiteral("usedRatio"), ratio },
            { QStringLiteral("icon"), QStringLiteral("usb") },
        });
    }

    std::sort(nextList.begin(), nextList.end(), [](const QVariant& lhs, const QVariant& rhs) {
        const QVariantMap a = lhs.toMap();
        const QVariantMap b = rhs.toMap();
        const bool ma = a.value(QStringLiteral("mounted")).toBool();
        const bool mb = b.value(QStringLiteral("mounted")).toBool();
        if (ma != mb)
            return ma;
        const int cmp = QString::localeAwareCompare(
            a.value(QStringLiteral("name")).toString(),
            b.value(QStringLiteral("name")).toString());
        if (cmp != 0)
            return cmp < 0;
        return a.value(QStringLiteral("device")).toString() < b.value(QStringLiteral("device")).toString();
    });

    const bool changed = nextList != m_removableDevices;
    if (changed) {
        m_removableDevices = std::move(nextList);
        emit removableDevicesChanged();
        emit pinnedPlacesChanged();
    }

    const QString cur = currentPath();
    if (!cur.isEmpty() && !QFileInfo(cur).isDir())
        navigateTo(QDir::homePath());
}

bool FileManagerController::openOrMountDevice(const QString& objectPath, const QString& mountPath) {
    setError(QString());
    const QString cleanMount = mountPath.trimmed();
    if (!cleanMount.isEmpty() && QFileInfo(cleanMount).isDir())
        return navigateTo(cleanMount);

    const QString cleanObj = objectPath.trimmed();
    if (cleanObj.isEmpty()) {
        setError(QStringLiteral("Device is not mounted and has no UDisks2 object path"));
        return false;
    }

    QDBusInterface iface(
        QStringLiteral("org.freedesktop.UDisks2"),
        cleanObj,
        QStringLiteral("org.freedesktop.UDisks2.Filesystem"),
        QDBusConnection::systemBus());
    if (!iface.isValid()) {
        setError(QStringLiteral("UDisks2 filesystem interface unavailable"));
        return false;
    }

    const QDBusReply<QString> reply = iface.call(QStringLiteral("Mount"), QVariantMap{});
    if (!reply.isValid()) {
        setError(reply.error().message().isEmpty()
            ? QStringLiteral("Failed to mount removable device")
            : reply.error().message());
        return false;
    }

    const QString mountedAt = reply.value().trimmed();
    refreshRemovableDevices();
    if (!mountedAt.isEmpty() && QFileInfo(mountedAt).isDir())
        return navigateTo(mountedAt);
    return true;
}

bool FileManagerController::ejectDevice(const QString& objectPath, const QString& mountPath) {
    setError(QString());
    const QString cleanObj = objectPath.trimmed();
    const QString cleanMount = QDir::cleanPath(mountPath.trimmed());
    if (!cleanMount.isEmpty() && cleanMount != QLatin1String(".")) {
        const QString cur = QDir::cleanPath(currentPath());
        if (cur == cleanMount || cur.startsWith(cleanMount + QLatin1Char('/')))
            navigateTo(QDir::homePath());
    }

    if (cleanObj.isEmpty()) {
        setError(QStringLiteral("Cannot eject device without UDisks2 object path"));
        return false;
    }

    QString targetDrivePath;
    for (const QVariant& item : std::as_const(m_removableDevices)) {
        const QVariantMap m = item.toMap();
        if (m.value(QStringLiteral("objectPath")).toString() == cleanObj) {
            targetDrivePath = m.value(QStringLiteral("drivePath")).toString();
            break;
        }
    }

    if (!cleanMount.isEmpty() && QFileInfo(cleanMount).isDir()) {
        QDBusInterface fsIface(
            QStringLiteral("org.freedesktop.UDisks2"),
            cleanObj,
            QStringLiteral("org.freedesktop.UDisks2.Filesystem"),
            QDBusConnection::systemBus());
        if (!fsIface.isValid()) {
            setError(QStringLiteral("UDisks2 filesystem interface unavailable"));
            return false;
        }
        const QDBusReply<void> unmountReply = fsIface.call(QStringLiteral("Unmount"), QVariantMap{});
        if (!unmountReply.isValid()) {
            setError(unmountReply.error().message().isEmpty()
                ? QStringLiteral("Failed to unmount device (volume may be busy)")
                : unmountReply.error().message());
            return false;
        }
    }

    bool otherMountedOnSameDrive = false;
    if (!targetDrivePath.isEmpty()) {
        for (const QVariant& item : std::as_const(m_removableDevices)) {
            const QVariantMap m = item.toMap();
            if (m.value(QStringLiteral("objectPath")).toString() == cleanObj)
                continue;
            if (m.value(QStringLiteral("drivePath")).toString() == targetDrivePath
                && m.value(QStringLiteral("mounted")).toBool()) {
                otherMountedOnSameDrive = true;
                break;
            }
        }
        if (!otherMountedOnSameDrive) {
            QDBusInterface driveIface(
                QStringLiteral("org.freedesktop.UDisks2"),
                targetDrivePath,
                QStringLiteral("org.freedesktop.UDisks2.Drive"),
                QDBusConnection::systemBus());
            if (driveIface.isValid())
                driveIface.call(QStringLiteral("PowerOff"), QVariantMap{});
        }
    }

    refreshRemovableDevices();
    setStatus(QStringLiteral("Device safely ejected"));
    return true;
}

QVariantList FileManagerController::recommendedPlaces() const {
    QVariantList out;
    QStringList seen = m_pinnedPaths;
    auto pushIfNew = [&](const QString& candidate, const QString& overrideIcon = {}) {
        if (candidate.trimmed().isEmpty())
            return;
        const QFileInfo info(candidate);
        if (!info.exists() || !info.isDir())
            return;
        const QString clean = QDir(info.absoluteFilePath()).absolutePath();
        if (seen.contains(clean))
            return;
        seen.push_back(clean);
        QVariantMap entry = localizedPlaceEntry(clean);
        if (!overrideIcon.isEmpty())
            entry.insert(QStringLiteral("icon"), overrideIcon);
        out.push_back(entry);
    };

    pushIfNew(QDir::homePath());
    pushIfNew(QStandardPaths::writableLocation(QStandardPaths::DesktopLocation));
    pushIfNew(QStandardPaths::writableLocation(QStandardPaths::DocumentsLocation));
    pushIfNew(QStandardPaths::writableLocation(QStandardPaths::DownloadLocation));
    pushIfNew(QStandardPaths::writableLocation(QStandardPaths::PicturesLocation));
    pushIfNew(QStandardPaths::writableLocation(QStandardPaths::MusicLocation));
    pushIfNew(QStandardPaths::writableLocation(QStandardPaths::MoviesLocation));
    pushIfNew(QStringLiteral("/"));

    for (const QStorageInfo& vol : QStorageInfo::mountedVolumes()) {
        if (!vol.isValid() || !vol.isReady())
            continue;
        const QString root = vol.rootPath();
        if (root.startsWith(QLatin1String("/run/media/"))
            || root.startsWith(QLatin1String("/media/"))
            || root.startsWith(QLatin1String("/mnt/"))) {
            pushIfNew(root, QStringLiteral("usb"));
        }
    }
    return out;
}

bool FileManagerController::isPinned(const QString& path) const {
    if (path.trimmed().isEmpty())
        return false;
    const QString clean = QDir(path).absolutePath();
    return m_pinnedPaths.contains(clean);
}

bool FileManagerController::pinDirectory(const QString& path) {
    setError(QString());
    const QFileInfo info(path);
    if (!info.exists() || !info.isDir()) {
        setError(QStringLiteral("Only existing directories can be pinned"));
        return false;
    }
    const QString clean = QDir(info.absoluteFilePath()).absolutePath();
    const bool removedDismissed = m_dismissedDefaults.removeAll(clean) > 0;
    if (m_pinnedPaths.contains(clean)) {
        if (removedDismissed)
            savePinnedDirectories();
        return true;
    }

    m_pinnedPaths.push_back(clean);
    m_lastVisiblePinnedPaths = visiblePinnedPathList();
    savePinnedDirectories();
    emit pinnedPlacesChanged();
    setStatus(QStringLiteral("Pinned: %1").arg(clean));
    return true;
}

bool FileManagerController::unpinDirectory(const QString& path) {
    const QString clean = QDir(path).absolutePath();
    if (!m_pinnedPaths.removeAll(clean))
        return false;
    if (defaultStandardDirectories().contains(clean) && !m_dismissedDefaults.contains(clean))
        m_dismissedDefaults.push_back(clean);
    m_lastVisiblePinnedPaths = visiblePinnedPathList();
    savePinnedDirectories();
    emit pinnedPlacesChanged();
    setStatus(QStringLiteral("Unpinned: %1").arg(clean));
    return true;
}

bool FileManagerController::movePinned(int fromIndex, int toIndex) {
    if (fromIndex < 0 || fromIndex >= m_pinnedPaths.size()
        || toIndex < 0 || toIndex >= m_pinnedPaths.size()
        || fromIndex == toIndex) {
        return false;
    }
    m_pinnedPaths.move(fromIndex, toIndex);
    m_lastVisiblePinnedPaths = visiblePinnedPathList();
    savePinnedDirectories();
    emit pinnedPlacesChanged();
    return true;
}

QString FileManagerController::resolveDiskDisplayName(const QStorageInfo& vol) {
    const QString fsLabel = vol.name().trimmed();
    if (!fsLabel.isEmpty())
        return fsLabel;

    QString dev = QString::fromUtf8(vol.device()).trimmed();
    const qsizetype bracket = dev.indexOf(QLatin1Char('['));
    if (bracket > 0)
        dev = dev.left(bracket);

    auto readSysModel = [](const QString& sysNode) -> QString {
        QFile f(sysNode + QStringLiteral("/device/model"));
        if (f.open(QIODevice::ReadOnly)) {
            const QString s = QString::fromUtf8(f.readAll()).trimmed();
            if (!s.isEmpty())
                return s;
        }
        return {};
    };

    if (dev.startsWith(QLatin1String("/dev/"))) {
        const QFileInfo devInfo(dev);
        const QString realDev = devInfo.canonicalFilePath().isEmpty() ? dev : devInfo.canonicalFilePath();
        const QString blockName = QFileInfo(realDev).fileName();
        const QString sysBlock = QFileInfo(QStringLiteral("/sys/class/block/") + blockName).canonicalFilePath();
        if (!sysBlock.isEmpty()) {
            const QString directModel = readSysModel(sysBlock);
            if (!directModel.isEmpty())
                return directModel;
            const QString parentBlock = QFileInfo(sysBlock).absolutePath();
            const QString parentModel = readSysModel(parentBlock);
            if (!parentModel.isEmpty())
                return parentModel;

            // Follow dm-crypt / LVM slave devices
            const QStringList slaves = QDir(sysBlock + QStringLiteral("/slaves"))
                                           .entryList(QDir::AllEntries | QDir::NoDotAndDotDot);
            if (!slaves.isEmpty()) {
                const QString slaveSys = QFileInfo(QStringLiteral("/sys/class/block/") + slaves.first()).canonicalFilePath();
                if (!slaveSys.isEmpty()) {
                    const QString sm = readSysModel(slaveSys);
                    if (!sm.isEmpty())
                        return sm;
                    const QString spm = readSysModel(QFileInfo(slaveSys).absolutePath());
                    if (!spm.isEmpty())
                        return spm;
                }
            }
        }
        if (!blockName.isEmpty())
            return blockName;
    }

    return dev.isEmpty() ? vol.rootPath() : dev;
}

QVariantMap FileManagerController::storageInfo() const {
    const QString target = currentPath().isEmpty() ? QDir::homePath() : currentPath();
    QStorageInfo vol(target);
    if (!vol.isValid() || !vol.isReady() || vol.bytesTotal() <= 0) {
        return {
            { QStringLiteral("valid"), false },
            { QStringLiteral("mountPath"), QStringLiteral("/") },
            { QStringLiteral("displayName"), QStringLiteral("Disk") },
            { QStringLiteral("totalBytes"), 0LL },
            { QStringLiteral("availableBytes"), 0LL },
            { QStringLiteral("usedBytes"), 0LL },
            { QStringLiteral("usedRatio"), 0.0 },
            { QStringLiteral("usedText"), QStringLiteral("-") },
            { QStringLiteral("totalText"), QStringLiteral("-") },
            { QStringLiteral("freeText"), QStringLiteral("-") },
        };
    }

    const qint64 total = vol.bytesTotal();
    const qint64 avail = vol.bytesAvailable();
    const qint64 used = std::max<qint64>(0, total - avail);
    const double ratio = std::clamp(static_cast<double>(used) / static_cast<double>(total), 0.0, 1.0);
    return {
        { QStringLiteral("valid"), true },
        { QStringLiteral("mountPath"), vol.rootPath() },
        { QStringLiteral("displayName"), resolveDiskDisplayName(vol) },
        { QStringLiteral("totalBytes"), total },
        { QStringLiteral("availableBytes"), avail },
        { QStringLiteral("usedBytes"), used },
        { QStringLiteral("usedRatio"), ratio },
        { QStringLiteral("usedText"), formatStorageBytes(used) },
        { QStringLiteral("totalText"), formatStorageBytes(total) },
        { QStringLiteral("freeText"), formatStorageBytes(avail) },
    };
}

void FileManagerController::setSelectedPath(const QString& path) {
    if (m_selectedPath == path)
        return;
    m_selectedPath = path;
    emit selectionChanged();
}

QVariantMap FileManagerController::selectedInfo() const {
    const QString target = m_selectedPath.isEmpty() ? currentPath() : m_selectedPath;
    const QFileInfo info(target);
    if (!info.exists() && !info.isSymLink())
        return {};

    QMimeDatabase mimeDb;
    const QString mime = info.isDir()
        ? QStringLiteral("inode/directory")
        : mimeDb.mimeTypeForFile(info).name();

    int childCount = -1;
    if (info.isDir()) {
        childCount = QDir(target).entryList(QDir::AllEntries | QDir::NoDotAndDotDot | QDir::Hidden).size();
    }

    QString perms;
    const QFile::Permissions p = info.permissions();
    perms += info.isDir() ? QLatin1Char('d') : QLatin1Char('-');
    perms += (p & QFile::ReadOwner) ? QLatin1Char('r') : QLatin1Char('-');
    perms += (p & QFile::WriteOwner) ? QLatin1Char('w') : QLatin1Char('-');
    perms += (p & QFile::ExeOwner) ? QLatin1Char('x') : QLatin1Char('-');
    perms += (p & QFile::ReadGroup) ? QLatin1Char('r') : QLatin1Char('-');
    perms += (p & QFile::WriteGroup) ? QLatin1Char('w') : QLatin1Char('-');
    perms += (p & QFile::ExeGroup) ? QLatin1Char('x') : QLatin1Char('-');
    perms += (p & QFile::ReadOther) ? QLatin1Char('r') : QLatin1Char('-');
    perms += (p & QFile::WriteOther) ? QLatin1Char('w') : QLatin1Char('-');
    perms += (p & QFile::ExeOther) ? QLatin1Char('x') : QLatin1Char('-');

    const auto iconSpec = FileListModel::iconSpecForEntry(info, mime);
    const QString iconName = iconSpec.first;
    const QString iconCategory = iconSpec.second;
    const qint64 modifiedMs = info.lastModified().isValid() ? info.lastModified().toMSecsSinceEpoch() : 0;
    const qint64 fileSize = info.isDir() ? 0 : info.size();

    QString imageDimensions;
    if (iconCategory == QLatin1String("image") && info.isFile()) {
        QImageReader reader(target);
        reader.setAutoTransform(true);
        const QSize dim = reader.size();
        if (dim.isValid())
            imageDimensions = QStringLiteral("%1 × %2").arg(dim.width()).arg(dim.height());
    }

    QVariantMap out = {
        { QStringLiteral("name"), info.fileName().isEmpty() ? QStringLiteral("/") : info.fileName() },
        { QStringLiteral("path"), info.absoluteFilePath() },
        { QStringLiteral("isDir"), info.isDir() },
        { QStringLiteral("isSymlink"), info.isSymLink() },
        { QStringLiteral("symlinkTarget"), info.symLinkTarget() },
        { QStringLiteral("mimeType"), mime },
        { QStringLiteral("size"), fileSize },
        { QStringLiteral("sizeText"), FileListModel::formatSize(fileSize, info.isDir()) },
        { QStringLiteral("modifiedMs"), modifiedMs },
        { QStringLiteral("modifiedText"), info.lastModified().toString(QStringLiteral("yyyy-MM-dd HH:mm:ss")) },
        { QStringLiteral("permissions"), perms },
        { QStringLiteral("childCount"), childCount },
        { QStringLiteral("iconName"), iconName },
        { QStringLiteral("iconCategory"), iconCategory },
        { QStringLiteral("imageDimensions"), imageDimensions },
        { QStringLiteral("inTrash"), isInTrash() },
    };

    if (isInTrash() && target != currentPath()) {
        const QVariantMap meta = trashItemMeta(target);
        if (meta.value(QStringLiteral("valid")).toBool()) {
            out.insert(QStringLiteral("originalPath"), meta.value(QStringLiteral("originalPath")).toString());
            out.insert(QStringLiteral("deletionDate"), meta.value(QStringLiteral("deletionDate")).toString());
        }
    }
    return out;
}

bool FileManagerController::navigateTo(const QString& rawPath) {
    setError(QString());
    QString resolved = rawPath.trimmed();
    if (resolved.startsWith(QLatin1String("file://")))
        resolved = QUrl(resolved).toLocalFile();
    if (resolved.startsWith(QLatin1String("~/")))
        resolved = QDir::homePath() + resolved.mid(1);
    if (resolved == QLatin1String("~"))
        resolved = QDir::homePath();

    const QFileInfo info(resolved);
    if (!info.exists() || !info.isDir()) {
        setError(QStringLiteral("Directory does not exist: %1").arg(rawPath));
        return false;
    }

    const QString canonical = QDir(info.absoluteFilePath()).absolutePath();
    if (canonical == currentPath() && m_historyIndex >= 0) {
        refresh();
        return true;
    }

    if (m_historyIndex >= 0 && m_historyIndex + 1 < m_history.size())
        m_history.erase(m_history.begin() + m_historyIndex + 1, m_history.end());
    m_history.push_back(canonical);
    m_historyIndex = m_history.size() - 1;

    m_model.setDirectory(canonical);
    m_compositorIpc.setPathHint(canonical);
    setSelectedPath(QString());
    emit currentPathChanged();
    emit historyChanged();
    return true;
}

bool FileManagerController::goBack() {
    if (!canGoBack())
        return false;
    --m_historyIndex;
    m_model.setDirectory(m_history.at(m_historyIndex));
    m_compositorIpc.setPathHint(m_model.directory());
    setSelectedPath(QString());
    emit currentPathChanged();
    emit historyChanged();
    return true;
}

bool FileManagerController::goForward() {
    if (!canGoForward())
        return false;
    ++m_historyIndex;
    m_model.setDirectory(m_history.at(m_historyIndex));
    m_compositorIpc.setPathHint(m_model.directory());
    setSelectedPath(QString());
    emit currentPathChanged();
    emit historyChanged();
    return true;
}

bool FileManagerController::goUp() {
    QDir d(currentPath());
    if (!d.cdUp())
        return false;
    return navigateTo(d.absolutePath());
}

void FileManagerController::refresh() {
    m_model.reload();
    syncStandardDirectories(true);
}

void FileManagerController::cycleSortField() {
    const QString cur = m_model.sortField();
    if (cur == QLatin1String("name"))
        m_model.setSortField(QStringLiteral("modified"));
    else if (cur == QLatin1String("modified"))
        m_model.setSortField(QStringLiteral("size"));
    else if (cur == QLatin1String("size"))
        m_model.setSortField(QStringLiteral("type"));
    else
        m_model.setSortField(QStringLiteral("name"));
}

bool FileManagerController::createFolder(const QString& name) {
    setError(QString());
    const QString clean = name.trimmed();
    if (clean.isEmpty() || clean == QLatin1String(".") || clean == QLatin1String("..")
        || clean.contains(QLatin1Char('/'))) {
        setError(QStringLiteral("Invalid folder name"));
        return false;
    }

    QDir dir(currentPath());
    if (dir.exists(clean)) {
        setError(QStringLiteral("Already exists: %1").arg(clean));
        return false;
    }
    if (!dir.mkdir(clean)) {
        setError(QStringLiteral("Failed to create folder: %1").arg(clean));
        return false;
    }
    m_model.reload();
    syncStandardDirectories(true);
    setSelectedPath(dir.filePath(clean));
    setStatus(QStringLiteral("Created folder %1").arg(clean));
    return true;
}

bool FileManagerController::renameItem(const QString& oldPath, const QString& newName) {
    setError(QString());
    const QString clean = newName.trimmed();
    if (clean.isEmpty() || clean == QLatin1String(".") || clean == QLatin1String("..")
        || clean.contains(QLatin1Char('/'))) {
        setError(QStringLiteral("Invalid target name"));
        return false;
    }

    const QFileInfo srcInfo(oldPath);
    if (!srcInfo.exists() && !srcInfo.isSymLink()) {
        setError(QStringLiteral("Source does not exist"));
        return false;
    }

    const QString dstPath = srcInfo.dir().filePath(clean);
    if (QFileInfo::exists(dstPath)) {
        setError(QStringLiteral("Target already exists: %1").arg(clean));
        return false;
    }

    if (!QFile::rename(oldPath, dstPath)) {
        setError(QStringLiteral("Failed to rename to %1").arg(clean));
        return false;
    }

    m_model.reload();
    syncStandardDirectories(true);
    if (m_selectedPath == oldPath)
        setSelectedPath(dstPath);
    setStatus(QStringLiteral("Renamed to %1").arg(clean));
    return true;
}

void FileManagerController::copyItem(const QString& path) {
    copyItems({ path });
}

void FileManagerController::cutItem(const QString& path) {
    cutItems({ path });
}

void FileManagerController::copyItems(const QStringList& paths) {
    storeClipboardItems(paths, false);
}

void FileManagerController::cutItems(const QStringList& paths) {
    storeClipboardItems(paths, true);
}

void FileManagerController::storeClipboardItems(const QStringList& paths, bool isCut) {
    QStringList valid;
    for (const QString& raw : paths) {
        const QString clean = raw.trimmed();
        if (clean.isEmpty())
            continue;
        const QFileInfo fi(clean);
        if (!fi.exists() && !fi.isSymLink())
            continue;
        const QString abs = QDir::cleanPath(fi.absoluteFilePath());
        if (!valid.contains(abs))
            valid.push_back(abs);
    }
    if (valid.isEmpty())
        return;

    m_clipboardPaths = valid;
    m_clipboardCut = isCut;
    writeSystemFileClipboard(valid, isCut);
    emit clipboardChanged();
    if (isCut) {
        setStatus(valid.size() == 1
                      ? QStringLiteral("Cut %1").arg(QFileInfo(valid.first()).fileName())
                      : QStringLiteral("Cut %1 items").arg(valid.size()));
    } else {
        setStatus(valid.size() == 1
                      ? QStringLiteral("Copied %1").arg(QFileInfo(valid.first()).fileName())
                      : QStringLiteral("Copied %1 items").arg(valid.size()));
    }
}

void FileManagerController::writeSystemFileClipboard(const QStringList& paths, bool isCut) {
    QClipboard* cb = QGuiApplication::clipboard();
    if (!cb)
        return;

    m_updatingClipboard = true;
    const auto resetGuard = qScopeGuard([&]() { m_updatingClipboard = false; });

    auto* mime = new QMimeData();
    QList<QUrl> urls;
    urls.reserve(paths.size());
    QStringList uriLines;
    uriLines.reserve(paths.size());
    for (const QString& abs : paths) {
        const QUrl url = QUrl::fromLocalFile(abs);
        urls.push_back(url);
        uriLines.push_back(QString::fromUtf8(url.toEncoded()));
    }
    mime->setUrls(urls);
    const QByteArray gnomePayload =
        (isCut ? QByteArrayLiteral("cut\n") : QByteArrayLiteral("copy\n")) + uriLines.join(QLatin1Char('\n')).toUtf8();
    mime->setData(QStringLiteral("x-special/gnome-copied-files"), gnomePayload);
    mime->setData(QStringLiteral("application/x-kde-cutselection"),
                  isCut ? QByteArrayLiteral("1") : QByteArrayLiteral("0"));
    mime->setText(paths.join(QLatin1Char('\n')));
    cb->setMimeData(mime, QClipboard::Clipboard);
}

bool FileManagerController::parseSystemFileClipboard(QStringList* pathsOut, bool* isCutOut) const {
    if (!pathsOut || !isCutOut)
        return false;
    pathsOut->clear();
    *isCutOut = false;

    const QClipboard* cb = QGuiApplication::clipboard();
    const QMimeData* mime = cb ? cb->mimeData(QClipboard::Clipboard) : nullptr;
    if (!mime)
        return false;

    auto appendUrlIfLocal = [&](const QUrl& url) {
        if (!url.isValid() || !url.isLocalFile())
            return;
        const QString clean = QDir::cleanPath(url.toLocalFile());
        if (!clean.isEmpty() && !pathsOut->contains(clean))
            pathsOut->push_back(clean);
    };

    if (mime->hasFormat(QStringLiteral("x-special/gnome-copied-files"))) {
        const QString raw = QString::fromUtf8(mime->data(QStringLiteral("x-special/gnome-copied-files")));
        const QStringList lines = raw.split(QLatin1Char('\n'), Qt::SkipEmptyParts);
        if (!lines.isEmpty()) {
            const QString op = lines.first().trimmed().toLower();
            *isCutOut = (op == QLatin1String("cut"));
            for (qsizetype i = 1; i < lines.size(); ++i) {
                const QString line = lines.at(i).trimmed();
                if (line.isEmpty())
                    continue;
                QUrl url = QUrl::fromEncoded(line.toUtf8());
                if (!url.isValid() || url.scheme().isEmpty())
                    url = QUrl::fromLocalFile(line);
                appendUrlIfLocal(url);
            }
            return !pathsOut->isEmpty();
        }
    }

    if (mime->hasUrls()) {
        *isCutOut = mime->data(QStringLiteral("application/x-kde-cutselection")).trimmed() == QByteArrayLiteral("1");
        for (const QUrl& url : mime->urls())
            appendUrlIfLocal(url);
        return !pathsOut->isEmpty();
    }

    return false;
}

void FileManagerController::syncFromSystemClipboard() {
    if (m_updatingClipboard)
        return;

    const QClipboard* cb = QGuiApplication::clipboard();
    if (!cb)
        return;

    const QMimeData* mime = cb->mimeData(QClipboard::Clipboard);
    if (!mime || mime->formats().isEmpty())
        return;

    QStringList parsedPaths;
    bool parsedCut = false;
    if (parseSystemFileClipboard(&parsedPaths, &parsedCut)) {
        if (parsedPaths != m_clipboardPaths || parsedCut != m_clipboardCut) {
            m_clipboardPaths = parsedPaths;
            m_clipboardCut = parsedCut;
            emit clipboardChanged();
        }
    } else if (!m_clipboardPaths.isEmpty() || m_clipboardCut) {
        m_clipboardPaths.clear();
        m_clipboardCut = false;
        emit clipboardChanged();
    }
}

void FileManagerController::clearClipboard() {
    const bool hadLocal = !m_clipboardPaths.isEmpty() || m_clipboardCut;
    m_clipboardPaths.clear();
    m_clipboardCut = false;

    if (QClipboard* cb = QGuiApplication::clipboard()) {
        QStringList sysPaths;
        bool sysCut = false;
        if (parseSystemFileClipboard(&sysPaths, &sysCut)) {
            m_updatingClipboard = true;
            const auto resetGuard = qScopeGuard([&]() { m_updatingClipboard = false; });
            cb->clear(QClipboard::Clipboard);
        }
    }

    if (hadLocal)
        emit clipboardChanged();
}

bool FileManagerController::isCtrlModifierActive() const {
    return (QGuiApplication::queryKeyboardModifiers() & Qt::ControlModifier) != 0;
}

int FileManagerController::currentModifiers() const {
    return static_cast<int>(QGuiApplication::queryKeyboardModifiers());
}

QString FileManagerController::uniqueDestinationPath(const QString& destDir, const QString& baseName, bool isDir) {
    QDir dir(destDir);
    QString candidate = dir.filePath(baseName);
    if (!QFileInfo::exists(candidate))
        return candidate;

    QString stem = baseName;
    QString ext;
    if (!isDir) {
        const qsizetype dot = baseName.lastIndexOf(QLatin1Char('.'));
        if (dot > 0) {
            stem = baseName.left(dot);
            ext = baseName.mid(dot);
        }
    }

    for (int n = 1; n < 10000; ++n) {
        const QString numbered = QStringLiteral("%1 (%2)%3").arg(stem).arg(n).arg(ext);
        candidate = dir.filePath(numbered);
        if (!QFileInfo::exists(candidate))
            return candidate;
    }
    return candidate;
}

bool FileManagerController::copyRecursively(const QString& srcPath, const QString& dstPath, QString* errOut) {
    const QFileInfo srcInfo(srcPath);
    if (srcInfo.isSymLink()) {
        if (!QFile::link(srcInfo.symLinkTarget(), dstPath)) {
            if (errOut)
                *errOut = QStringLiteral("Failed to create symlink %1").arg(dstPath);
            return false;
        }
        return true;
    }
    if (!srcInfo.isDir()) {
        if (!QFile::copy(srcPath, dstPath)) {
            if (errOut)
                *errOut = QStringLiteral("Failed to copy file %1").arg(srcPath);
            return false;
        }
        return true;
    }

    if (!QDir().mkpath(dstPath)) {
        if (errOut)
            *errOut = QStringLiteral("Failed to create directory %1").arg(dstPath);
        return false;
    }

    const QDir srcDir(srcPath);
    const QFileInfoList entries = srcDir.entryInfoList(QDir::AllEntries | QDir::NoDotAndDotDot | QDir::Hidden);
    for (const QFileInfo& entry : entries) {
        const QString childDst = QDir(dstPath).filePath(entry.fileName());
        if (!copyRecursively(entry.absoluteFilePath(), childDst, errOut))
            return false;
    }
    return true;
}

bool FileManagerController::transferItemsToDirectory(const QStringList& sourcePaths, const QString& destDir, bool move, QString* lastDstOut) {
    setError(QString());
    const QFileInfo destInfo(destDir);
    if (!destInfo.exists() || !destInfo.isDir()) {
        setError(QStringLiteral("Destination folder does not exist"));
        return false;
    }
    const QString cleanDest = QDir(destInfo.absoluteFilePath()).absolutePath();

    QStringList cleanedSources;
    for (const QString& raw : sourcePaths) {
        const QString t = raw.trimmed();
        if (t.isEmpty())
            continue;
        const QFileInfo fi(t);
        if (!fi.exists() && !fi.isSymLink())
            continue;
        const QString abs = QDir::cleanPath(fi.absoluteFilePath());
        if (!cleanedSources.contains(abs))
            cleanedSources.push_back(abs);
    }
    if (cleanedSources.isEmpty()) {
        setError(QStringLiteral("Source no longer exists"));
        return false;
    }

    int transferred = 0;
    QString lastDst;
    for (const QString& cleanSrc : cleanedSources) {
        const QFileInfo srcInfo(cleanSrc);
        if (move && QDir::cleanPath(srcInfo.absolutePath()) == cleanDest)
            continue;

        if (srcInfo.isDir() && !srcInfo.isSymLink()
            && (cleanDest == cleanSrc || cleanDest.startsWith(cleanSrc + QLatin1Char('/')))) {
            setError(move ? QStringLiteral("Cannot move a folder into itself")
                          : QStringLiteral("Cannot recursively copy a folder into itself"));
            if (transferred > 0) {
                m_model.reload();
                syncStandardDirectories(true);
            }
            return false;
        }

        const QString dstPath = uniqueDestinationPath(cleanDest, srcInfo.fileName(), srcInfo.isDir());
        if (move) {
            bool moved = QFile::rename(cleanSrc, dstPath);
            if (!moved) {
                QString err;
                if (!copyRecursively(cleanSrc, dstPath, &err)) {
                    setError(err);
                    if (transferred > 0) {
                        m_model.reload();
                        syncStandardDirectories(true);
                    }
                    return false;
                }
                if (srcInfo.isDir() && !srcInfo.isSymLink())
                    QDir(cleanSrc).removeRecursively();
                else
                    QFile::remove(cleanSrc);
            }
            if (m_selectedPath == cleanSrc && cleanDest != QDir::cleanPath(currentPath()))
                setSelectedPath(QString());
        } else {
            QString err;
            if (!copyRecursively(cleanSrc, dstPath, &err)) {
                setError(err);
                if (transferred > 0) {
                    m_model.reload();
                    syncStandardDirectories(true);
                }
                return false;
            }
        }
        lastDst = dstPath;
        ++transferred;
    }

    if (transferred == 0)
        return false;

    if (lastDstOut)
        *lastDstOut = lastDst;

    m_model.reload();
    syncStandardDirectories(true);
    if (cleanDest == QDir::cleanPath(currentPath()) && !lastDst.isEmpty())
        setSelectedPath(lastDst);

    if (move) {
        setStatus(transferred == 1
                      ? QStringLiteral("Moved %1 to %2").arg(QFileInfo(lastDst).fileName(), QFileInfo(cleanDest).fileName())
                      : QStringLiteral("Moved %1 items to %2").arg(transferred).arg(QFileInfo(cleanDest).fileName()));
    } else {
        setStatus(transferred == 1
                      ? QStringLiteral("Copied %1").arg(QFileInfo(lastDst).fileName())
                      : QStringLiteral("Copied %1 items").arg(transferred));
    }
    return true;
}

bool FileManagerController::moveItemsToDirectory(const QStringList& sourcePaths, const QString& destDir) {
    return transferItemsToDirectory(sourcePaths, destDir, true);
}

bool FileManagerController::copyItemsToDirectory(const QStringList& sourcePaths, const QString& destDir) {
    return transferItemsToDirectory(sourcePaths, destDir, false);
}

bool FileManagerController::pasteHere() {
    setError(QString());
    syncFromSystemClipboard();
    if (m_clipboardPaths.isEmpty())
        return false;

    const bool wasCut = m_clipboardCut;
    const QStringList items = m_clipboardPaths;
    QString lastDst;
    if (!transferItemsToDirectory(items, currentPath(), wasCut, &lastDst))
        return false;

    if (wasCut)
        clearClipboard();
    if (!lastDst.isEmpty())
        setSelectedPath(lastDst);
    return true;
}

bool FileManagerController::trashItem(const QString& path) {
    return trashItems({ path });
}

bool FileManagerController::trashItems(const QStringList& paths) {
    setError(QString());
    QStringList cleaned;
    const QString trashRoot = QDir::cleanPath(trashFilesDir());
    for (const QString& p : paths) {
        const QString t = QDir::cleanPath(p.trimmed());
        if (t == trashRoot || t.startsWith(trashRoot + QLatin1Char('/'))) {
            setError(QStringLiteral("Items already in Trash cannot be trashed again."));
            continue;
        }
        if (!t.isEmpty() && !cleaned.contains(t))
            cleaned.push_back(t);
    }
    if (cleaned.isEmpty())
        return false;

    int moved = 0;
    QString lastName;
    for (const QString& path : cleaned) {
        if (!QFile::moveToTrash(path)) {
            setError(QStringLiteral("Failed to move to trash: %1").arg(QFileInfo(path).fileName()));
            break;
        }
        if (m_selectedPath == path)
            setSelectedPath(QString());
        lastName = QFileInfo(path).fileName();
        ++moved;
    }

    if (moved == 0)
        return false;

    m_model.reload();
    refreshTrashCount();
    syncStandardDirectories(true);
    setStatus(moved == 1
                  ? QStringLiteral("Moved to Trash: %1").arg(lastName)
                  : QStringLiteral("Moved %1 items to Trash").arg(moved));
    return moved == cleaned.size();
}

bool FileManagerController::deletePermanently(const QString& path) {
    return deleteItemsPermanently({ path });
}

bool FileManagerController::deleteItemsPermanently(const QStringList& paths) {
    setError(QString());
    QStringList cleaned;
    for (const QString& p : paths) {
        const QString t = p.trimmed();
        if (!t.isEmpty() && !cleaned.contains(t))
            cleaned.push_back(t);
    }
    if (cleaned.isEmpty())
        return false;

    const QString trashRoot = QDir::cleanPath(trashFilesDir());
    const QString infoRoot = trashInfoDir();

    int deleted = 0;
    QString lastName;
    for (const QString& path : cleaned) {
        const QFileInfo info(path);
        const bool isDirectTrashChild = (QDir::cleanPath(info.absolutePath()) == trashRoot);
        const QString infoSidecar = isDirectTrashChild
            ? QDir(infoRoot).filePath(info.fileName() + QStringLiteral(".trashinfo"))
            : QString();

        const bool ok = info.isDir() && !info.isSymLink()
            ? QDir(path).removeRecursively()
            : QFile::remove(path);
        if (!ok) {
            setError(QStringLiteral("Failed to delete: %1").arg(info.fileName()));
            break;
        }
        if (!infoSidecar.isEmpty() && QFileInfo::exists(infoSidecar))
            QFile::remove(infoSidecar);
        if (m_selectedPath == path)
            setSelectedPath(QString());
        lastName = info.fileName();
        ++deleted;
    }

    if (deleted == 0)
        return false;

    m_model.reload();
    refreshTrashCount();
    syncStandardDirectories(true);
    setStatus(deleted == 1
                  ? QStringLiteral("Deleted %1").arg(lastName)
                  : QStringLiteral("Deleted %1 items").arg(deleted));
    return deleted == cleaned.size();
}

QVariantMap FileManagerController::parseTrashInfoFile(const QString& trashInfoPath, const QString& trashBase) {
    QVariantMap out = {
        { QStringLiteral("valid"), false },
        { QStringLiteral("originalPath"), QString() },
        { QStringLiteral("deletionDate"), QString() },
    };
    QFile f(trashInfoPath);
    if (!f.exists() || !f.open(QIODevice::ReadOnly | QIODevice::Text))
        return out;

    bool inSection = false;
    QString rawPath;
    QString rawDate;
    while (!f.atEnd()) {
        const QString line = QString::fromUtf8(f.readLine()).trimmed();
        if (line.isEmpty() || line.startsWith(QLatin1Char('#')))
            continue;
        if (line.startsWith(QLatin1Char('[')) && line.endsWith(QLatin1Char(']'))) {
            inSection = (line == QLatin1String("[Trash Info]"));
            continue;
        }
        if (!inSection)
            continue;
        const qsizetype eq = line.indexOf(QLatin1Char('='));
        if (eq <= 0)
            continue;
        const QString key = line.left(eq).trimmed();
        const QString val = line.mid(eq + 1).trimmed();
        if (key == QLatin1String("Path"))
            rawPath = val;
        else if (key == QLatin1String("DeletionDate"))
            rawDate = val;
    }

    if (rawPath.isEmpty())
        return out;

    QString decoded = QUrl::fromPercentEncoding(rawPath.toUtf8());
    if (!QDir::isAbsolutePath(decoded) && !trashBase.isEmpty()) {
        const QString baseTop = QFileInfo(QDir::cleanPath(trashBase)).absolutePath();
        decoded = QDir(baseTop).filePath(decoded);
    }

    QString formattedDate = rawDate;
    if (formattedDate.size() >= 19 && formattedDate.at(10) == QLatin1Char('T'))
        formattedDate[10] = QLatin1Char(' ');

    out.insert(QStringLiteral("valid"), true);
    out.insert(QStringLiteral("originalPath"), QDir::cleanPath(decoded));
    out.insert(QStringLiteral("deletionDate"), formattedDate);
    return out;
}

QVariantMap FileManagerController::trashItemMeta(const QString& path) const {
    const QFileInfo fi(path.trimmed());
    const QString trashRoot = QDir::cleanPath(trashFilesDir());
    if (QDir::cleanPath(fi.absolutePath()) != trashRoot || fi.fileName().isEmpty()) {
        return {
            { QStringLiteral("valid"), false },
            { QStringLiteral("originalPath"), QString() },
            { QStringLiteral("deletionDate"), QString() },
        };
    }
    const QString infoPath = QDir(trashInfoDir()).filePath(fi.fileName() + QStringLiteral(".trashinfo"));
    return parseTrashInfoFile(infoPath, trashBaseDir());
}

void FileManagerController::setupTrashWatcher() {
    connect(&m_trashWatcher, &QFileSystemWatcher::directoryChanged, this, [this]() {
        refreshTrashCount();
        if (isInTrash())
            m_model.reload();
    });
}

void FileManagerController::refreshTrashCount() {
    if (!m_trashWatcher.directories().isEmpty())
        m_trashWatcher.removePaths(m_trashWatcher.directories());

    const QString filesDir = trashFilesDir();
    const QString baseDir = trashBaseDir();
    const QString dataParent = QFileInfo(baseDir).absolutePath();
    if (QFileInfo::exists(filesDir)) {
        m_trashWatcher.addPath(filesDir);
    } else if (QFileInfo::exists(baseDir)) {
        m_trashWatcher.addPath(baseDir);
    } else if (QFileInfo::exists(dataParent)) {
        m_trashWatcher.addPath(dataParent);
    }

    int nextCount = 0;
    if (QFileInfo::exists(filesDir)) {
        nextCount = QDir(filesDir).entryList(QDir::AllEntries | QDir::NoDotAndDotDot | QDir::Hidden | QDir::System).size();
    }
    if (nextCount != m_trashItemCount) {
        m_trashItemCount = nextCount;
        emit trashChanged();
    }
}

bool FileManagerController::openTrash() {
    setError(QString());
    const QString filesDir = trashFilesDir();
    const QString infoDir = trashInfoDir();
    if (!QDir().mkpath(filesDir) || !QDir().mkpath(infoDir)) {
        setError(QStringLiteral("Failed to initialize Trash directories."));
        return false;
    }
    refreshTrashCount();
    return navigateTo(filesDir);
}

bool FileManagerController::restoreTrashItems(const QStringList& paths) {
    setError(QString());
    QStringList cleaned;
    const QString trashRoot = QDir::cleanPath(trashFilesDir());
    for (const QString& p : paths) {
        const QString clean = QDir::cleanPath(p.trimmed());
        if (!clean.isEmpty() && !cleaned.contains(clean))
            cleaned.push_back(clean);
    }
    if (cleaned.isEmpty())
        return false;

    int restored = 0;
    QString lastName;
    const QString infoDir = trashInfoDir();
    for (const QString& srcPath : cleaned) {
        const QFileInfo srcInfo(srcPath);
        if ((!srcInfo.exists() && !srcInfo.isSymLink()) || QDir::cleanPath(srcInfo.absolutePath()) != trashRoot) {
            setError(QStringLiteral("Only top-level Trash items can be restored: %1").arg(srcInfo.fileName()));
            break;
        }

        const QVariantMap meta = trashItemMeta(srcPath);
        QString desiredTarget = meta.value(QStringLiteral("originalPath")).toString().trimmed();
        if (desiredTarget.isEmpty())
            desiredTarget = QDir::home().filePath(srcInfo.fileName());

        const QFileInfo targetInfo(desiredTarget);
        const QString destParent = targetInfo.absolutePath();
        if (!QDir().mkpath(destParent)) {
            setError(QStringLiteral("Failed to recreate parent folder: %1").arg(destParent));
            break;
        }

        const bool isDir = srcInfo.isDir() && !srcInfo.isSymLink();
        const QString finalDest = uniqueDestinationPath(destParent, targetInfo.fileName(), isDir);

        bool moved = QDir().rename(srcPath, finalDest);
        if (!moved) {
            QString copyErr;
            if (copyRecursively(srcPath, finalDest, &copyErr)) {
                const bool removedSrc = isDir ? QDir(srcPath).removeRecursively() : QFile::remove(srcPath);
                if (!removedSrc) {
                    if (isDir)
                        QDir(finalDest).removeRecursively();
                    else
                        QFile::remove(finalDest);
                    setError(QStringLiteral("Failed to clean up Trash source: %1").arg(srcInfo.fileName()));
                    break;
                }
                moved = true;
            } else {
                setError(copyErr.isEmpty() ? QStringLiteral("Failed to restore: %1").arg(srcInfo.fileName()) : copyErr);
                break;
            }
        }

        if (moved) {
            const QString infoSidecar = QDir(infoDir).filePath(srcInfo.fileName() + QStringLiteral(".trashinfo"));
            if (QFileInfo::exists(infoSidecar))
                QFile::remove(infoSidecar);
            if (m_selectedPath == srcPath)
                setSelectedPath(QString());
            lastName = QFileInfo(finalDest).fileName();
            ++restored;
        }
    }

    if (restored == 0)
        return false;

    m_model.reload();
    refreshTrashCount();
    syncStandardDirectories(true);
    setStatus(restored == 1
                  ? QStringLiteral("Restored: %1").arg(lastName)
                  : QStringLiteral("Restored %1 items").arg(restored));
    return restored == cleaned.size();
}

bool FileManagerController::emptyTrash() {
    setError(QString());
    auto clearDirContents = [](const QString& dirPath, QString* errOut) -> bool {
        const QDir dir(dirPath);
        if (!dir.exists())
            return true;
        const QFileInfoList entries = dir.entryInfoList(
            QDir::AllEntries | QDir::NoDotAndDotDot | QDir::Hidden | QDir::System,
            QDir::NoSort);
        for (const QFileInfo& fi : entries) {
            const bool ok = fi.isDir() && !fi.isSymLink()
                ? QDir(fi.absoluteFilePath()).removeRecursively()
                : QFile::remove(fi.absoluteFilePath());
            if (!ok) {
                if (errOut)
                    *errOut = QStringLiteral("Failed to remove: %1").arg(fi.fileName());
                return false;
            }
        }
        return true;
    };

    QString err;
    if (!clearDirContents(trashFilesDir(), &err) || !clearDirContents(trashInfoDir(), &err)) {
        setError(err.isEmpty() ? QStringLiteral("Failed to empty Trash.") : err);
        refreshTrashCount();
        m_model.reload();
        return false;
    }

    if (isInTrash())
        setSelectedPath(QString());
    m_model.reload();
    refreshTrashCount();
    setStatus(QStringLiteral("Trash emptied"));
    return true;
}

namespace {

QString xdgConfigHomePath() {
    const QString env = qEnvironmentVariable("XDG_CONFIG_HOME").trimmed();
    return env.isEmpty() ? QDir::home().filePath(QStringLiteral(".config")) : env;
}

QStringList xdgConfigDirPaths() {
    const QString env = qEnvironmentVariable("XDG_CONFIG_DIRS").trimmed();
    const QString raw = env.isEmpty() ? QStringLiteral("/etc/xdg") : env;
    return raw.split(QLatin1Char(':'), Qt::SkipEmptyParts);
}

QString xdgDataHomePath() {
    const QString env = qEnvironmentVariable("XDG_DATA_HOME").trimmed();
    return env.isEmpty() ? QDir::home().filePath(QStringLiteral(".local/share")) : env;
}

QStringList xdgDataDirPaths() {
    const QString env = qEnvironmentVariable("XDG_DATA_DIRS").trimmed();
    const QString raw = env.isEmpty() ? QStringLiteral("/usr/local/share:/usr/share") : env;
    return raw.split(QLatin1Char(':'), Qt::SkipEmptyParts);
}

QStringList xdgApplicationDirs() {
    QStringList dirs;
    auto addAppDir = [&](const QString& dir) {
        if (dir.isEmpty())
            return;
        if (!dirs.contains(dir))
            dirs << dir;
    };
    addAppDir(QDir(xdgDataHomePath()).filePath(QStringLiteral("applications")));
    for (const QString& d : xdgDataDirPaths())
        addAppDir(QDir(d).filePath(QStringLiteral("applications")));
    addAppDir(QDir::home().filePath(QStringLiteral(".local/share/flatpak/exports/share/applications")));
    addAppDir(QStringLiteral("/var/lib/flatpak/exports/share/applications"));
    addAppDir(QStringLiteral("/run/current-system/sw/share/applications"));
    addAppDir(QStringLiteral("/usr/local/share/applications"));
    addAppDir(QStringLiteral("/usr/share/applications"));
    return dirs;
}

QStringList currentDesktopPrefixes() {
    QStringList out;
    const QString raw = qEnvironmentVariable("XDG_CURRENT_DESKTOP");
    for (const QString& part : raw.split(QLatin1Char(':'), Qt::SkipEmptyParts)) {
        const QString lower = part.trimmed().toLower();
        if (!lower.isEmpty() && !out.contains(lower))
            out << lower;
    }
    return out;
}

void collectMimeAppsForDirs(const QStringList& dirs, const QStringList& desktops, QStringList& outFiles) {
    for (const QString& dir : dirs) {
        if (dir.isEmpty())
            continue;
        for (const QString& desk : desktops) {
            const QString candidate = QDir(dir).filePath(desk + QStringLiteral("-mimeapps.list"));
            if (!outFiles.contains(candidate))
                outFiles << candidate;
        }
        const QString base = QDir(dir).filePath(QStringLiteral("mimeapps.list"));
        if (!outFiles.contains(base))
            outFiles << base;
    }
}

struct MimeAppsData {
    QHash<QString, QStringList> defaults;
    QHash<QString, QStringList> added;
    QHash<QString, QStringList> removed;
};

MimeAppsData parseMimeAppsFile(const QString& path) {
    MimeAppsData data;
    QFile f(path);
    if (!f.exists() || !f.open(QIODevice::ReadOnly | QIODevice::Text))
        return data;

    enum class Section { None, Default, Added, Removed };
    Section section = Section::None;

    while (!f.atEnd()) {
        const QString line = QString::fromUtf8(f.readLine()).trimmed();
        if (line.isEmpty() || line.startsWith(QLatin1Char('#')) || line.startsWith(QLatin1Char(';')))
            continue;
        if (line.startsWith(QLatin1Char('[')) && line.endsWith(QLatin1Char(']'))) {
            const QString secName = line.mid(1, line.size() - 2).trimmed();
            if (secName == QLatin1String("Default Applications"))
                section = Section::Default;
            else if (secName == QLatin1String("Added Associations"))
                section = Section::Added;
            else if (secName == QLatin1String("Removed Associations"))
                section = Section::Removed;
            else
                section = Section::None;
            continue;
        }
        if (section == Section::None)
            continue;

        const qsizetype eq = line.indexOf(QLatin1Char('='));
        if (eq <= 0)
            continue;
        const QString mime = line.left(eq).trimmed();
        const QString rhs = line.mid(eq + 1).trimmed();
        if (mime.isEmpty() || rhs.isEmpty())
            continue;

        QStringList ids;
        for (const QString& rawId : rhs.split(QLatin1Char(';'), Qt::SkipEmptyParts)) {
            const QString id = rawId.trimmed();
            if (!id.isEmpty())
                ids << id;
        }
        if (ids.isEmpty())
            continue;

        if (section == Section::Default)
            data.defaults[mime].append(ids);
        else if (section == Section::Added)
            data.added[mime].append(ids);
        else if (section == Section::Removed)
            data.removed[mime].append(ids);
    }
    return data;
}

QHash<QString, QStringList> parseMimeInfoCacheFile(const QString& path) {
    QHash<QString, QStringList> out;
    QFile f(path);
    if (!f.exists() || !f.open(QIODevice::ReadOnly | QIODevice::Text))
        return out;

    bool inCache = false;
    while (!f.atEnd()) {
        const QString line = QString::fromUtf8(f.readLine()).trimmed();
        if (line.isEmpty() || line.startsWith(QLatin1Char('#')))
            continue;
        if (line.startsWith(QLatin1Char('[')) && line.endsWith(QLatin1Char(']'))) {
            inCache = (line == QLatin1String("[MIME Cache]"));
            continue;
        }
        if (!inCache)
            continue;

        const qsizetype eq = line.indexOf(QLatin1Char('='));
        if (eq <= 0)
            continue;
        const QString mime = line.left(eq).trimmed();
        const QString rhs = line.mid(eq + 1).trimmed();
        if (mime.isEmpty() || rhs.isEmpty())
            continue;

        QStringList ids;
        for (const QString& rawId : rhs.split(QLatin1Char(';'), Qt::SkipEmptyParts)) {
            const QString id = rawId.trimmed();
            if (!id.isEmpty())
                ids << id;
        }
        if (!ids.isEmpty())
            out[mime].append(ids);
    }
    return out;
}

QString normalizeDesktopId(const QString& rawId) {
    QString clean = rawId.trimmed();
    if (clean.isEmpty())
        return {};
    if (!clean.endsWith(QLatin1String(".desktop"), Qt::CaseInsensitive))
        clean += QStringLiteral(".desktop");
    return clean;
}

QString firstAvailableInMimeFiles(
    const QList<MimeAppsData>& files,
    const QString& mime,
    bool useAdded,
    QHash<QString, QString>& desktopPathCache) {
    QSet<QString> removed;
    for (const MimeAppsData& fileData : files) {
        const QStringList candidates = useAdded ? fileData.added.value(mime) : fileData.defaults.value(mime);
        for (const QString& id : candidates) {
            if (removed.contains(id))
                continue;
            const QString norm = normalizeDesktopId(id);
            if (!desktopPathCache.contains(norm))
                desktopPathCache.insert(norm, FileManagerController::findDesktopFile(norm));
            if (!desktopPathCache.value(norm).isEmpty())
                return norm;
        }
        const QStringList remIds = fileData.removed.value(mime);
        for (const QString& id : remIds)
            removed.insert(id);
    }
    return {};
}

QStringList tokenizeDesktopExec(const QString& execLine) {
    QStringList tokens;
    QString current;
    bool inToken = false;
    bool inDoubleQuote = false;
    bool inSingleQuote = false;

    for (qsizetype i = 0; i < execLine.size(); ++i) {
        const QChar ch = execLine.at(i);
        if (inDoubleQuote) {
            if (ch == QLatin1Char('\\') && i + 1 < execLine.size()) {
                const QChar next = execLine.at(++i);
                if (next == QLatin1Char('"') || next == QLatin1Char('\\')
                    || next == QLatin1Char('$') || next == QLatin1Char('`')) {
                    current += next;
                } else {
                    current += next;
                }
            } else if (ch == QLatin1Char('"')) {
                inDoubleQuote = false;
            } else {
                current += ch;
            }
            inToken = true;
            continue;
        }
        if (inSingleQuote) {
            if (ch == QLatin1Char('\'')) {
                inSingleQuote = false;
            } else {
                current += ch;
            }
            inToken = true;
            continue;
        }

        if (ch == QLatin1Char('"')) {
            inDoubleQuote = true;
            inToken = true;
        } else if (ch == QLatin1Char('\'')) {
            inSingleQuote = true;
            inToken = true;
        } else if (ch == QLatin1Char('\\') && i + 1 < execLine.size()) {
            current += execLine.at(++i);
            inToken = true;
        } else if (ch.isSpace()) {
            if (inToken) {
                tokens << current;
                current.clear();
                inToken = false;
            }
        } else {
            current += ch;
            inToken = true;
        }
    }
    if (inToken)
        tokens << current;
    return tokens;
}

QStringList terminalExecPrefix(const QString& terminalBin) {
    const QString base = QFileInfo(terminalBin).fileName().toLower();
    if (base.contains(QLatin1String("kitty")))
        return { QStringLiteral("--") };
    if (base.contains(QLatin1String("wezterm")))
        return { QStringLiteral("start"), QStringLiteral("--") };
    return { QStringLiteral("-e") };
}

} // namespace

QString FileManagerController::defaultAppCategoryForMime(const QMimeType& mime) {
    if (!mime.isValid())
        return {};
    const QString name = mime.name().trimmed().toLower();
    if (name == QLatin1String("text/html")
        || name == QLatin1String("application/xhtml+xml")
        || name == QLatin1String("x-scheme-handler/http")
        || name == QLatin1String("x-scheme-handler/https")) {
        return QStringLiteral("web");
    }
    if (name == QLatin1String("message/rfc822")
        || name == QLatin1String("x-scheme-handler/mailto")) {
        return QStringLiteral("mail");
    }
    if (name == QLatin1String("application/pdf")
        || name == QLatin1String("application/epub+zip")
        || name == QLatin1String("image/vnd.djvu")) {
        return QStringLiteral("document");
    }
    if (name == QLatin1String("text/csv")
        || name == QLatin1String("application/msword")
        || name == QLatin1String("application/vnd.ms-excel")
        || name == QLatin1String("application/vnd.ms-powerpoint")
        || name.startsWith(QLatin1String("application/vnd.openxmlformats-officedocument."))
        || name.startsWith(QLatin1String("application/vnd.oasis.opendocument."))) {
        return QStringLiteral("office");
    }
    if (name == QLatin1String("application/zip")
        || name == QLatin1String("application/x-tar")
        || name == QLatin1String("application/gzip")
        || name == QLatin1String("application/x-bzip2")
        || name == QLatin1String("application/x-xz")
        || name == QLatin1String("application/x-7z-compressed")
        || name == QLatin1String("application/vnd.rar")
        || name == QLatin1String("application/x-rar")
        || name == QLatin1String("application/x-rar-compressed")
        || name == QLatin1String("application/zstd")
        || name == QLatin1String("application/x-tarz")
        || name == QLatin1String("application/vnd.ms-cab-compressed")
        || name == QLatin1String("application/x-cpio")
        || name.contains(QLatin1String("compressed-tar"))) {
        return QStringLiteral("archive");
    }
    if (name.startsWith(QLatin1String("image/")))
        return QStringLiteral("image");
    if (name.startsWith(QLatin1String("video/")))
        return QStringLiteral("video");
    if (name.startsWith(QLatin1String("audio/")))
        return QStringLiteral("audio");
    if (name.startsWith(QLatin1String("text/"))
        || name == QLatin1String("application/json")
        || name == QLatin1String("application/toml")
        || name == QLatin1String("application/xml")
        || name == QLatin1String("application/javascript")
        || name == QLatin1String("application/x-yaml")
        || name == QLatin1String("application/x-shellscript")
        || name == QLatin1String("application/x-desktop")
        || name.endsWith(QLatin1String("+xml"))
        || mime.inherits(QStringLiteral("text/plain"))) {
        return QStringLiteral("editor");
    }
    return {};
}

QString FileManagerController::findDesktopFile(const QString& desktopId) {
    const QString clean = normalizeDesktopId(desktopId);
    if (clean.isEmpty())
        return {};
    for (const QString& dir : xdgApplicationDirs()) {
        const QString direct = QDir(dir).filePath(clean);
        if (QFileInfo::exists(direct))
            return direct;
        if (clean.contains(QLatin1Char('-'))) {
            QString nested = clean;
            nested.replace(QLatin1Char('-'), QLatin1Char('/'));
            const QString nestedPath = QDir(dir).filePath(nested);
            if (QFileInfo::exists(nestedPath))
                return nestedPath;
        }
    }
    return {};
}

QString FileManagerController::findDesktopFileForAppId(const QString& appId) {
    const QString clean = appId.trimmed();
    if (clean.isEmpty())
        return {};

    QStringList directCandidates;
    auto addCandidate = [&](const QString& cand) {
        if (!cand.isEmpty() && !directCandidates.contains(cand))
            directCandidates << cand;
    };
    addCandidate(clean);
    addCandidate(clean.toLower());
    if (clean.endsWith(QLatin1String(".desktop"), Qt::CaseInsensitive)) {
        const QString stripped = clean.left(clean.size() - 8);
        addCandidate(stripped);
        addCandidate(stripped.toLower());
    }
    if (clean.contains(QLatin1Char('.'))) {
        const QString tail = clean.section(QLatin1Char('.'), -1);
        addCandidate(tail);
        addCandidate(tail.toLower());
    }
    for (const QString& cand : directCandidates) {
        if (const QString found = findDesktopFile(cand); !found.isEmpty())
            return found;
    }

    const QString cleanLower = clean.toLower();
    const QString tailLower = clean.contains(QLatin1Char('.'))
        ? clean.section(QLatin1Char('.'), -1).toLower()
        : cleanLower;

    QString stemMatch;
    QString execMatch;
    for (const QString& dir : xdgApplicationDirs()) {
        QDirIterator it(dir, { QStringLiteral("*.desktop") }, QDir::Files | QDir::Readable, QDirIterator::Subdirectories);
        while (it.hasNext()) {
            const QString path = it.next();
            const QString stem = QFileInfo(path).completeBaseName().toLower();
            if (stemMatch.isEmpty() && (stem == cleanLower || stem == tailLower))
                stemMatch = path;

            QFile f(path);
            if (!f.open(QIODevice::ReadOnly | QIODevice::Text))
                continue;
            bool inEntry = false;
            while (!f.atEnd()) {
                const QString line = QString::fromUtf8(f.readLine()).trimmed();
                if (line.isEmpty() || line.startsWith(QLatin1Char('#')))
                    continue;
                if (line.startsWith(QLatin1Char('[')) && line.endsWith(QLatin1Char(']'))) {
                    if (inEntry)
                        break;
                    inEntry = (line == QLatin1String("[Desktop Entry]"));
                    continue;
                }
                if (!inEntry)
                    continue;
                const qsizetype eq = line.indexOf(QLatin1Char('='));
                if (eq <= 0)
                    continue;
                const QString key = line.left(eq).trimmed();
                const QString val = line.mid(eq + 1).trimmed();
                if (key == QLatin1String("StartupWMClass")) {
                    const QString wmLower = val.toLower();
                    if (wmLower == cleanLower || wmLower == tailLower)
                        return path;
                } else if (execMatch.isEmpty() && key == QLatin1String("Exec")) {
                    const QStringList toks = tokenizeDesktopExec(val);
                    if (!toks.isEmpty()) {
                        const QString exeBase = QFileInfo(toks.first()).fileName().toLower();
                        if (exeBase == cleanLower || exeBase == tailLower)
                            execMatch = path;
                    }
                }
            }
        }
    }

    return !stemMatch.isEmpty() ? stemMatch : execMatch;
}

QString FileManagerController::resolveDefaultAppDesktopId(
    const QString& filePath,
    const QVariantMap& configuredDefaultApps) {
    const QFileInfo fi(filePath);
    if (!fi.exists())
        return {};

    QMimeDatabase mimeDb;
    const QMimeType mime = mimeDb.mimeTypeForFile(fi);
    if (!mime.isValid())
        return {};

    const QString exactMime = mime.name().trimmed();
    QStringList ancestorMimes;
    for (const QString& anc : mime.allAncestors()) {
        const QString cleanAnc = anc.trimmed();
        if (!cleanAnc.isEmpty() && cleanAnc != exactMime && !ancestorMimes.contains(cleanAnc))
            ancestorMimes << cleanAnc;
    }

    const QStringList desktops = currentDesktopPrefixes();
    QStringList userMimePaths;
    collectMimeAppsForDirs(
        { xdgConfigHomePath(), QDir(xdgDataHomePath()).filePath(QStringLiteral("applications")) },
        desktops,
        userMimePaths);

    QStringList systemDirs = xdgConfigDirPaths();
    for (const QString& d : xdgDataDirPaths())
        systemDirs << QDir(d).filePath(QStringLiteral("applications"));
    systemDirs << QStringLiteral("/run/current-system/sw/share/applications");
    QStringList systemMimePaths;
    collectMimeAppsForDirs(systemDirs, desktops, systemMimePaths);

    QList<MimeAppsData> userFiles;
    for (const QString& p : userMimePaths) {
        if (QFileInfo::exists(p))
            userFiles.append(parseMimeAppsFile(p));
    }
    QList<MimeAppsData> systemFiles;
    for (const QString& p : systemMimePaths) {
        if (QFileInfo::exists(p))
            systemFiles.append(parseMimeAppsFile(p));
    }

    QList<MimeAppsData> allFiles = userFiles;
    allFiles.append(systemFiles);

    QHash<QString, QString> desktopPathCache;
    auto hasDesktop = [&](const QString& rawId) -> QString {
        const QString norm = normalizeDesktopId(rawId);
        if (norm.isEmpty())
            return {};
        if (!desktopPathCache.contains(norm))
            desktopPathCache.insert(norm, findDesktopFile(norm));
        return desktopPathCache.value(norm).isEmpty() ? QString() : norm;
    };

    // 1. User mimeapps.list [Default Applications] for exact MIME
    if (const QString hit = firstAvailableInMimeFiles(userFiles, exactMime, false, desktopPathCache); !hit.isEmpty())
        return hit;

    // 2. Settings shell.default_apps.<category> fallback for matching MIME category
    const QString category = defaultAppCategoryForMime(mime);
    if (!category.isEmpty()) {
        const QString configuredRaw = configuredDefaultApps.value(category).toString().trimmed();
        if (const QString hit = hasDesktop(configuredRaw); !hit.isEmpty())
            return hit;
    }

    // 3. System mimeapps.list [Default Applications] for exact MIME
    if (const QString hit = firstAvailableInMimeFiles(systemFiles, exactMime, false, desktopPathCache); !hit.isEmpty())
        return hit;

    // 4. [Added Associations] across user + system for exact MIME
    if (const QString hit = firstAvailableInMimeFiles(allFiles, exactMime, true, desktopPathCache); !hit.isEmpty())
        return hit;

    // 5. mimeinfo.cache for exact MIME (before ancestor fallbacks such as application/zip for .xlsx/.docx)
    QList<QHash<QString, QStringList>> caches;
    for (const QString& dir : xdgApplicationDirs()) {
        const QString cachePath = QDir(dir).filePath(QStringLiteral("mimeinfo.cache"));
        if (QFileInfo::exists(cachePath))
            caches.append(parseMimeInfoCacheFile(cachePath));
    }
    auto searchCaches = [&](const QString& m) -> QString {
        for (const auto& cacheMap : caches) {
            for (const QString& id : cacheMap.value(m)) {
                if (const QString hit = hasDesktop(id); !hit.isEmpty())
                    return hit;
            }
        }
        return {};
    };
    if (const QString hit = searchCaches(exactMime); !hit.isEmpty())
        return hit;

    // 6. Ancestor MIME fallbacks (User [Default] -> System [Default] -> [Added] -> mimeinfo.cache)
    for (const QString& anc : ancestorMimes) {
        if (const QString hit = firstAvailableInMimeFiles(userFiles, anc, false, desktopPathCache); !hit.isEmpty())
            return hit;
    }
    for (const QString& anc : ancestorMimes) {
        if (const QString hit = firstAvailableInMimeFiles(systemFiles, anc, false, desktopPathCache); !hit.isEmpty())
            return hit;
    }
    for (const QString& anc : ancestorMimes) {
        if (const QString hit = firstAvailableInMimeFiles(allFiles, anc, true, desktopPathCache); !hit.isEmpty())
            return hit;
    }
    for (const QString& anc : ancestorMimes) {
        if (const QString hit = searchCaches(anc); !hit.isEmpty())
            return hit;
    }
    return {};
}

bool FileManagerController::buildLaunchCommandForDesktopFile(
    const QString& desktopFilePath,
    const QString& targetFilePath,
    const QString& terminalCmd,
    QString* programOut,
    QStringList* argsOut,
    QString* workDirOut) {
    QStringList targets;
    if (!targetFilePath.isEmpty())
        targets << targetFilePath;
    return buildLaunchCommandForDesktopFileMulti(
        desktopFilePath, targets, terminalCmd, programOut, argsOut, workDirOut);
}

bool FileManagerController::buildLaunchCommandForDesktopFileMulti(
    const QString& desktopFilePath,
    const QStringList& targetFilePaths,
    const QString& terminalCmd,
    QString* programOut,
    QStringList* argsOut,
    QString* workDirOut) {
    if (!programOut || !argsOut || !workDirOut)
        return false;
    programOut->clear();
    argsOut->clear();
    workDirOut->clear();

    QFile f(desktopFilePath);
    if (!f.exists() || !f.open(QIODevice::ReadOnly | QIODevice::Text))
        return false;

    bool inDesktopEntry = false;
    QString execLine;
    QString appName;
    QString workingPath;
    bool isTerminal = false;

    while (!f.atEnd()) {
        const QString line = QString::fromUtf8(f.readLine()).trimmed();
        if (line.isEmpty() || line.startsWith(QLatin1Char('#')))
            continue;
        if (line.startsWith(QLatin1Char('[')) && line.endsWith(QLatin1Char(']'))) {
            if (inDesktopEntry)
                break; // Stop at [Desktop Action ...] or other groups
            inDesktopEntry = (line == QLatin1String("[Desktop Entry]"));
            continue;
        }
        if (!inDesktopEntry)
            continue;

        const qsizetype eq = line.indexOf(QLatin1Char('='));
        if (eq <= 0)
            continue;
        const QString key = line.left(eq).trimmed();
        const QString val = line.mid(eq + 1).trimmed();
        if (key == QLatin1String("Exec"))
            execLine = val;
        else if (key == QLatin1String("Terminal"))
            isTerminal = (val.compare(QLatin1String("true"), Qt::CaseInsensitive) == 0 || val == QLatin1String("1"));
        else if (key == QLatin1String("Path"))
            workingPath = val;
        else if (key == QLatin1String("Name"))
            appName = val;
    }

    if (execLine.isEmpty())
        return false;

    const QStringList rawTokens = tokenizeDesktopExec(execLine);
    if (rawTokens.isEmpty())
        return false;

    const QString exeToken = rawTokens.first();
    QString resolvedExe;
    if (QFileInfo(exeToken).isAbsolute()) {
        if (QFileInfo(exeToken).isExecutable())
            resolvedExe = exeToken;
    } else {
        resolvedExe = QStandardPaths::findExecutable(exeToken);
    }
    if (resolvedExe.isEmpty())
        return false;

    QStringList nonEmptyTargets;
    bool allLocalTargets = true;
    for (const QString& p : targetFilePaths) {
        if (!p.isEmpty()) {
            nonEmptyTargets << p;
            if (p.contains(QStringLiteral("://")) && !p.startsWith(QLatin1String("file://"), Qt::CaseInsensitive))
                allLocalTargets = false;
        }
    }
    const QString firstTarget = nonEmptyTargets.isEmpty() ? QString() : nonEmptyTargets.first();
    // Flatpak `@@u %U @@` passes file:// URIs to sandboxed apps, which breaks Electron/Node apps
    // that call fs.existsSync(arg); rewrite `@@u` -> `@@` for local filesystem targets so
    // flatpak forwards concrete `/run/user/<uid>/doc/...` paths instead.
    const bool rewriteFlatpakFileForwarding =
        QFileInfo(resolvedExe).fileName().compare(QLatin1String("flatpak"), Qt::CaseInsensitive) == 0
        && rawTokens.contains(QStringLiteral("--file-forwarding"))
        && rawTokens.contains(QStringLiteral("@@u"))
        && !nonEmptyTargets.isEmpty()
        && allLocalTargets;

    bool usedTarget = false;
    QStringList expandedArgs;
    for (qsizetype i = 1; i < rawTokens.size(); ++i) {
        const QString& tok = rawTokens.at(i);
        if (rewriteFlatpakFileForwarding && tok == QLatin1String("@@u")) {
            expandedArgs << QStringLiteral("@@");
            continue;
        }
        if (tok == QLatin1String("%F") || tok == QLatin1String("%U")) {
            for (const QString& p : nonEmptyTargets) {
                expandedArgs << p;
                usedTarget = true;
            }
            continue;
        }
        if (tok == QLatin1String("%f") || tok == QLatin1String("%u")) {
            if (!firstTarget.isEmpty()) {
                expandedArgs << firstTarget;
                usedTarget = true;
            }
            continue;
        }
        if (tok == QLatin1String("%i") || tok == QLatin1String("%d") || tok == QLatin1String("%D")
            || tok == QLatin1String("%n") || tok == QLatin1String("%N")
            || tok == QLatin1String("%v") || tok == QLatin1String("%m")) {
            continue;
        }
        if (tok == QLatin1String("%c")) {
            if (!appName.isEmpty())
                expandedArgs << appName;
            continue;
        }
        if (tok == QLatin1String("%k")) {
            expandedArgs << desktopFilePath;
            continue;
        }

        QString outTok;
        outTok.reserve(tok.size());
        for (qsizetype j = 0; j < tok.size(); ++j) {
            if (tok.at(j) == QLatin1Char('%') && j + 1 < tok.size()) {
                const QChar code = tok.at(++j);
                if (code == QLatin1Char('%')) {
                    outTok += QLatin1Char('%');
                } else if (code == QLatin1Char('f') || code == QLatin1Char('F')
                           || code == QLatin1Char('u') || code == QLatin1Char('U')) {
                    outTok += firstTarget;
                    usedTarget = true;
                } else if (code == QLatin1Char('c')) {
                    outTok += appName;
                } else if (code == QLatin1Char('k')) {
                    outTok += desktopFilePath;
                } else if (code == QLatin1Char('i') || code == QLatin1Char('d') || code == QLatin1Char('D')
                           || code == QLatin1Char('n') || code == QLatin1Char('N')
                           || code == QLatin1Char('v') || code == QLatin1Char('m')) {
                    // Strip ignored/deprecated field codes
                } else {
                    outTok += QLatin1Char('%');
                    outTok += code;
                }
            } else {
                outTok += tok.at(j);
            }
        }
        if (!outTok.isEmpty())
            expandedArgs << outTok;
    }

    if (!usedTarget && !nonEmptyTargets.isEmpty())
        expandedArgs.append(nonEmptyTargets);

    if (!workingPath.isEmpty() && QFileInfo(workingPath).isDir())
        *workDirOut = workingPath;
    else if (!firstTarget.isEmpty())
        *workDirOut = QFileInfo(firstTarget).absolutePath();

    if (isTerminal) {
        const QString termBin = resolveTerminalExecutable(terminalCmd);
        if (termBin.isEmpty())
            return false;
        *programOut = termBin;
        *argsOut = terminalExecPrefix(termBin);
        argsOut->append(resolvedExe);
        argsOut->append(expandedArgs);
    } else {
        *programOut = resolvedExe;
        *argsOut = expandedArgs;
    }
    return true;
}

bool FileManagerController::openItem(const QString& path) {
    setError(QString());
    const QFileInfo info(path);
    if (!info.exists())
        return false;
    if (info.isDir())
        return navigateTo(path);

    const QString absPath = info.absoluteFilePath();
    const QString desktopId = resolveDefaultAppDesktopId(absPath, m_defaultApps);
    if (!desktopId.isEmpty()) {
        const QString desktopFile = findDesktopFile(desktopId);
        QString program;
        QStringList args;
        QString workDir;
        if (!desktopFile.isEmpty()
            && buildLaunchCommandForDesktopFile(desktopFile, absPath, m_defaultTerminal, &program, &args, &workDir)
            && QProcess::startDetached(program, args, workDir)) {
            setStatus(QStringLiteral("Opened %1 with %2").arg(info.fileName(), desktopId));
            return true;
        }
    }

    if (QProcess::startDetached(QStringLiteral("xdg-open"), { absPath }))
        return true;

    if (QDesktopServices::openUrl(QUrl::fromLocalFile(absPath)))
        return true;

    setError(QStringLiteral("Failed to open: %1").arg(info.fileName()));
    return false;
}

bool FileManagerController::openFilesWithAppId(const QString& appId, const QStringList& paths) {
    setError(QString());
    const QString cleanAppId = appId.trimmed();
    if (cleanAppId.isEmpty() || cleanAppId.compare(QLatin1String("org.veyra.Files"), Qt::CaseInsensitive) == 0)
        return false;

    QStringList validPaths;
    for (const QString& raw : paths) {
        const QString clean = raw.trimmed();
        if (clean.isEmpty())
            continue;
        const QFileInfo fi(clean);
        if (fi.exists() || fi.isSymLink())
            validPaths << QDir::cleanPath(fi.absoluteFilePath());
    }
    if (validPaths.isEmpty())
        return false;

    const QString desktopFile = findDesktopFileForAppId(cleanAppId);
    if (!desktopFile.isEmpty()) {
        QString program;
        QStringList args;
        QString workDir;
        if (buildLaunchCommandForDesktopFileMulti(desktopFile, validPaths, m_defaultTerminal, &program, &args, &workDir)
            && QProcess::startDetached(program, args, workDir)) {
            setStatus(validPaths.size() == 1
                          ? QStringLiteral("Opened %1 with %2").arg(QFileInfo(validPaths.first()).fileName(), cleanAppId)
                          : QStringLiteral("Opened %1 items with %2").arg(validPaths.size()).arg(cleanAppId));
            return true;
        }
    }

    QString directExe = QStandardPaths::findExecutable(cleanAppId);
    if (directExe.isEmpty())
        directExe = QStandardPaths::findExecutable(cleanAppId.toLower());
    if (!directExe.isEmpty()) {
        const QString workDir = QFileInfo(validPaths.first()).absolutePath();
        if (QProcess::startDetached(directExe, validPaths, workDir)) {
            setStatus(validPaths.size() == 1
                          ? QStringLiteral("Opened %1 with %2").arg(QFileInfo(validPaths.first()).fileName(), cleanAppId)
                          : QStringLiteral("Opened %1 items with %2").arg(validPaths.size()).arg(cleanAppId));
            return true;
        }
    }

    setError(QStringLiteral("Unable to launch %1 for dropped file(s)").arg(cleanAppId));
    return false;
}

bool FileManagerController::startExternalFileDrag(const QStringList& paths) {
    setError(QString());
    QStringList validPaths;
    for (const QString& raw : paths) {
        const QString clean = raw.trimmed();
        if (clean.isEmpty())
            continue;
        const QFileInfo fi(clean);
        if (fi.exists() || fi.isSymLink()) {
            const QString abs = QDir::cleanPath(fi.absoluteFilePath());
            if (!validPaths.contains(abs))
                validPaths << abs;
        }
    }
    if (validPaths.isEmpty())
        return false;

    auto* mime = new QMimeData();
    QList<QUrl> urls;
    urls.reserve(validPaths.size());
    QByteArray uriList;
    for (const QString& p : validPaths) {
        const QUrl url = QUrl::fromLocalFile(p);
        urls.push_back(url);
        uriList.append(url.toEncoded());
        uriList.append("\r\n");
    }
    mime->setUrls(urls);
    mime->setData(QStringLiteral("text/uri-list"), uriList);
    mime->setText(validPaths.join(QLatin1Char('\n')));

    auto* drag = new QDrag(this);
    drag->setMimeData(mime);

    const qreal dpr = qApp ? qApp->devicePixelRatio() : 1.0;
    const QSize logicalSize(228, 46);
    QPixmap pix(qRound(logicalSize.width() * dpr), qRound(logicalSize.height() * dpr));
    pix.setDevicePixelRatio(dpr);
    pix.fill(Qt::transparent);

    {
        QPainter painter(&pix);
        painter.setRenderHint(QPainter::Antialiasing, true);
        const QRectF bgRect(1.0, 1.0, logicalSize.width() - 2.0, logicalSize.height() - 2.0);
        painter.setBrush(QColor(28, 32, 42, 232));
        painter.setPen(QPen(QColor(255, 255, 255, 42), 1.0));
        painter.drawRoundedRect(bgRect, 14.0, 14.0);

        const QString label = validPaths.size() > 1
            ? QStringLiteral("%1 items").arg(validPaths.size())
            : QFileInfo(validPaths.first()).fileName();
        const QIcon icon = QFileInfo(validPaths.first()).isDir()
            ? QIcon::fromTheme(QStringLiteral("folder"))
            : QIcon::fromTheme(QStringLiteral("text-x-generic"));
        if (!icon.isNull())
            icon.paint(&painter, QRect(12, 11, 24, 24));
        else {
            painter.setBrush(QColor(110, 168, 254, 56));
            painter.setPen(Qt::NoPen);
            painter.drawRoundedRect(QRectF(12, 11, 24, 24), 6.0, 6.0);
        }

        painter.setPen(QColor(245, 247, 252));
        QFont font = painter.font();
        font.setPointSize(10);
        font.setWeight(QFont::Medium);
        painter.setFont(font);
        const QFontMetrics fm(font);
        const QString elided = fm.elidedText(label, Qt::ElideMiddle, logicalSize.width() - 56);
        painter.drawText(QRect(44, 0, logicalSize.width() - 56, logicalSize.height()),
                         Qt::AlignVCenter | Qt::AlignLeft,
                         elided);
    }

    drag->setPixmap(pix);
    drag->setHotSpot(QPoint(18, 23));

    const Qt::DropAction action = drag->exec(Qt::CopyAction | Qt::MoveAction, Qt::CopyAction);
    if (action != Qt::IgnoreAction) {
        setStatus(validPaths.size() == 1
                      ? QStringLiteral("Dragged %1").arg(QFileInfo(validPaths.first()).fileName())
                      : QStringLiteral("Dragged %1 items").arg(validPaths.size()));
        return true;
    }

    const FilesCompositorIpc::WindowHit hit = m_compositorIpc.queryWindowAtCursor();
    if (!hit.found || hit.appId.isEmpty()
        || hit.appId.compare(QLatin1String("org.veyra.Files"), Qt::CaseInsensitive) == 0) {
        return false;
    }

    return openFilesWithAppId(hit.appId, validPaths);
}

QString FileManagerController::resolveTerminalExecutable(const QString& configured) {
    QString candidate = configured.trimmed();
    auto findExecToken = [](const QString& cmd) -> QString {
        QString tok = cmd.trimmed();
        if (tok.startsWith(QLatin1Char('"'))) {
            const qsizetype endq = tok.indexOf(QLatin1Char('"'), 1);
            if (endq > 1)
                tok = tok.mid(1, endq - 1);
        } else {
            const QStringList parts = tok.split(QLatin1Char(' '), Qt::SkipEmptyParts);
            tok = parts.isEmpty() ? QString() : parts.first();
        }
        if (tok.isEmpty())
            return {};
        if (QFileInfo(tok).isAbsolute())
            return QFileInfo(tok).isExecutable() ? tok : QString();
        return QStandardPaths::findExecutable(tok);
    };

    if (candidate.endsWith(QLatin1String(".desktop"), Qt::CaseInsensitive)) {
        QStringList searchDirs;
        const QString xdgHome = qEnvironmentVariable("XDG_DATA_HOME");
        if (!xdgHome.isEmpty())
            searchDirs.push_back(xdgHome + QStringLiteral("/applications"));
        searchDirs.push_back(QDir::homePath() + QStringLiteral("/.local/share/applications"));
        const QStringList dataDirs = QStandardPaths::standardLocations(QStandardPaths::GenericDataLocation);
        for (const QString& d : dataDirs)
            searchDirs.push_back(d + QStringLiteral("/applications"));
        searchDirs.push_back(QStringLiteral("/usr/share/applications"));

        for (const QString& dir : searchDirs) {
            const QString deskPath = QDir(dir).filePath(candidate);
            QFile f(deskPath);
            if (!f.exists() || !f.open(QIODevice::ReadOnly | QIODevice::Text))
                continue;
            while (!f.atEnd()) {
                const QString line = QString::fromUtf8(f.readLine()).trimmed();
                if (line.startsWith(QLatin1String("Exec="))) {
                    const QString execLine = line.mid(5).trimmed();
                    const QString resolved = findExecToken(execLine);
                    if (!resolved.isEmpty())
                        return resolved;
                }
            }
        }
        candidate.chop(8); // try stripping ".desktop"
    }

    if (!candidate.isEmpty()) {
        const QString direct = findExecToken(candidate);
        if (!direct.isEmpty())
            return direct;
    }

    for (const char* fallback : { "veyra-terminal", "kitty", "foot", "alacritty", "wezterm", "konsole", "ghostty", "xterm" }) {
        const QString hit = QStandardPaths::findExecutable(QString::fromLatin1(fallback));
        if (!hit.isEmpty())
            return hit;
    }
    return {};
}

bool FileManagerController::openTerminalHere(const QString& terminalCmd) {
    return openTerminalAt(currentPath(), terminalCmd);
}

bool FileManagerController::openTerminalAt(const QString& dirPath, const QString& terminalCmd) {
    setError(QString());
    const QFileInfo info(dirPath);
    const QString targetDir = (info.exists() && info.isDir()) ? info.absoluteFilePath() : currentPath();
    const QString bin = resolveTerminalExecutable(terminalCmd);
    if (bin.isEmpty()) {
        setError(QStringLiteral("No terminal emulator executable found (%1)").arg(terminalCmd));
        return false;
    }

    const QString base = QFileInfo(bin).fileName().toLower();
    QStringList args;
    if (base.contains(QLatin1String("kitty"))) {
        args << QStringLiteral("--directory") << targetDir;
    } else if (base.contains(QLatin1String("foot")) || base.contains(QLatin1String("veyra-terminal"))) {
        args << QStringLiteral("-D") << targetDir;
    } else if (base.contains(QLatin1String("alacritty")) || base.contains(QLatin1String("ghostty"))
               || base.contains(QLatin1String("konsole"))) {
        args << QStringLiteral("--working-directory") << targetDir;
    } else if (base.contains(QLatin1String("wezterm"))) {
        args << QStringLiteral("start") << QStringLiteral("--cwd") << targetDir;
    }

    if (QProcess::startDetached(bin, args, targetDir)) {
        setStatus(QStringLiteral("Opened terminal in %1").arg(targetDir));
        return true;
    }
    setError(QStringLiteral("Could not launch terminal: %1").arg(bin));
    return false;
}

void FileManagerController::copyPathToClipboard(const QString& path) {
    if (QClipboard* cb = QGuiApplication::clipboard()) {
        cb->setText(path);
        setStatus(QStringLiteral("Path copied to clipboard"));
    }
}

namespace {

const QStringList& fileCompoundArchiveExts() {
    static const QStringList exts = {
        QStringLiteral(".tar.gz"),
        QStringLiteral(".tar.bz2"),
        QStringLiteral(".tar.xz"),
        QStringLiteral(".tar.zst"),
        QStringLiteral(".tar.lz4"),
        QStringLiteral(".tar.lzma"),
    };
    return exts;
}

const QStringList& fileSingleArchiveExts() {
    static const QStringList exts = {
        QStringLiteral(".zip"),
        QStringLiteral(".7z"),
        QStringLiteral(".rar"),
        QStringLiteral(".tar"),
        QStringLiteral(".tgz"),
        QStringLiteral(".tbz2"),
        QStringLiteral(".tbz"),
        QStringLiteral(".txz"),
        QStringLiteral(".tzst"),
        QStringLiteral(".tlz4"),
        QStringLiteral(".gz"),
        QStringLiteral(".bz2"),
        QStringLiteral(".xz"),
        QStringLiteral(".zst"),
        QStringLiteral(".cab"),
        QStringLiteral(".iso"),
        QStringLiteral(".deb"),
        QStringLiteral(".rpm"),
        QStringLiteral(".cpio"),
        QStringLiteral(".wim"),
        QStringLiteral(".cbz"),
        QStringLiteral(".cbr"),
        QStringLiteral(".r00"),
        QStringLiteral(".jar"),
        QStringLiteral(".apk"),
    };
    return exts;
}

} // namespace

QString FileManagerController::resolveArchiveExecutable() {
    const QString sibling = QCoreApplication::applicationDirPath() + QStringLiteral("/veyra-archive");
    if (QFileInfo(sibling).isExecutable())
        return sibling;
    const QString inPath = QStandardPaths::findExecutable(QStringLiteral("veyra-archive"));
    if (!inPath.isEmpty())
        return inPath;
    const QString sys = QStringLiteral("/run/current-system/sw/bin/veyra-archive");
    if (QFileInfo(sys).isExecutable())
        return sys;
    return {};
}

bool FileManagerController::isArchiveFile(const QString& path) const {
    const QString lower = QFileInfo(path).fileName().toLower();
    for (const QString& ext : fileCompoundArchiveExts()) {
        if (lower.endsWith(ext) && lower.size() > ext.size())
            return true;
    }
    for (const QString& ext : fileSingleArchiveExts()) {
        if (lower.endsWith(ext) && lower.size() > ext.size())
            return true;
    }
    return false;
}

QString FileManagerController::archiveStemName(const QString& path) const {
    const QString fileName = QFileInfo(path).fileName();
    if (fileName.isEmpty())
        return QStringLiteral("archive");
    const QString lower = fileName.toLower();
    for (const QString& ext : fileCompoundArchiveExts()) {
        if (lower.endsWith(ext) && fileName.size() > ext.size())
            return fileName.left(fileName.size() - ext.size());
    }
    for (const QString& ext : fileSingleArchiveExts()) {
        if (lower.endsWith(ext) && fileName.size() > ext.size())
            return fileName.left(fileName.size() - ext.size());
    }
    const qsizetype dot = fileName.lastIndexOf(QLatin1Char('.'));
    if (dot > 0)
        return fileName.left(dot);
    return fileName;
}

bool FileManagerController::compressItems(const QStringList& paths) {
    setError(QString());
    QStringList valid;
    for (const QString& raw : paths) {
        const QString abs = QFileInfo(raw.trimmed()).absoluteFilePath();
        if (!abs.isEmpty() && QFileInfo::exists(abs))
            valid << abs;
    }
    if (valid.isEmpty()) {
        setError(QStringLiteral("No valid files or folders selected to compress."));
        return false;
    }
    const QString bin = resolveArchiveExecutable();
    if (bin.isEmpty()) {
        setError(QStringLiteral("veyra-archive executable not found."));
        return false;
    }
    QStringList args = { QStringLiteral("--compress") };
    args.append(valid);
    const QString workDir = QFileInfo(valid.first()).absolutePath();
    if (QProcess::startDetached(bin, args, workDir)) {
        setStatus(QStringLiteral("Opened Archive Manager for %1 item(s)").arg(valid.size()));
        return true;
    }
    setError(QStringLiteral("Failed to launch veyra-archive."));
    return false;
}

bool FileManagerController::extractArchiveHere(const QString& path, bool smartSubfolder) {
    setError(QString());
    const QFileInfo fi(path.trimmed());
    if (!fi.exists() || fi.isDir()) {
        setError(QStringLiteral("Archive file does not exist: %1").arg(path));
        return false;
    }
    const QString bin = resolveArchiveExecutable();
    if (bin.isEmpty()) {
        setError(QStringLiteral("veyra-archive executable not found."));
        return false;
    }
    QStringList args = { QStringLiteral("--extract-here") };
    if (smartSubfolder)
        args << QStringLiteral("--smart");
    args << fi.absoluteFilePath();
    if (QProcess::startDetached(bin, args, fi.absolutePath())) {
        setStatus(QStringLiteral("Extracting %1").arg(fi.fileName()));
        return true;
    }
    setError(QStringLiteral("Failed to launch veyra-archive."));
    return false;
}

bool FileManagerController::extractArchiveTo(const QString& path) {
    setError(QString());
    const QFileInfo fi(path.trimmed());
    if (!fi.exists() || fi.isDir()) {
        setError(QStringLiteral("Archive file does not exist: %1").arg(path));
        return false;
    }
    const QString bin = resolveArchiveExecutable();
    if (bin.isEmpty()) {
        setError(QStringLiteral("veyra-archive executable not found."));
        return false;
    }
    if (QProcess::startDetached(bin, { QStringLiteral("--extract-to"), fi.absoluteFilePath() }, fi.absolutePath())) {
        setStatus(QStringLiteral("Opened extract dialog for %1").arg(fi.fileName()));
        return true;
    }
    setError(QStringLiteral("Failed to launch veyra-archive."));
    return false;
}

bool FileManagerController::openInArchiveManager(const QString& path) {
    setError(QString());
    const QFileInfo fi(path.trimmed());
    if (!fi.exists())
        return false;
    const QString bin = resolveArchiveExecutable();
    if (bin.isEmpty()) {
        setError(QStringLiteral("veyra-archive executable not found."));
        return false;
    }
    if (QProcess::startDetached(bin, { fi.absoluteFilePath() }, fi.absolutePath())) {
        setStatus(QStringLiteral("Opened %1 in Archive Manager").arg(fi.fileName()));
        return true;
    }
    setError(QStringLiteral("Failed to launch veyra-archive."));
    return false;
}

QVariantList FileManagerController::onlineLinkPeers() const {
    QVariantList out;
    auto bus = QDBusConnection::sessionBus();
    if (!bus.isConnected())
        return out;

    QDBusInterface iface(
        QStringLiteral("org.nadios.Link1"),
        QStringLiteral("/org/nadios/Link1"),
        QStringLiteral("org.nadios.Link1"),
        bus);
    if (!iface.isValid())
        return out;

    QDBusReply<QString> reply = iface.call(QStringLiteral("GetStateJson"));
    if (!reply.isValid())
        return out;

    QJsonParseError err{};
    const QJsonDocument doc = QJsonDocument::fromJson(reply.value().toUtf8(), &err);
    if (err.error != QJsonParseError::NoError || !doc.isObject())
        return out;

    const QJsonArray peers = doc.object().value(QStringLiteral("paired_peers")).toArray();
    for (const QJsonValue& item : peers) {
        const QJsonObject obj = item.toObject();
        QVariantMap map;
        map.insert(QStringLiteral("device_id"), obj.value(QStringLiteral("device_id")).toString());
        map.insert(QStringLiteral("name"), obj.value(QStringLiteral("device_name")).toString());
        map.insert(QStringLiteral("platform"), obj.value(QStringLiteral("platform")).toString());
        map.insert(QStringLiteral("tier"), obj.value(QStringLiteral("tier")).toString());
        map.insert(QStringLiteral("online"), obj.value(QStringLiteral("connected")).toBool());
        const QString ip = obj.value(QStringLiteral("ip")).toString();
        const int port = obj.value(QStringLiteral("tls_port")).toInt(45887);
        map.insert(QStringLiteral("address"), ip.isEmpty() ? QString() : QStringLiteral("%1:%2").arg(ip).arg(port));
        out.push_back(map);
    }
    return out;
}

bool FileManagerController::sendFilesToLinkPeer(const QString& peerId, const QStringList& paths) {
    setError(QString());
    const QString cleanPeerId = peerId.trimmed();
    if (cleanPeerId.isEmpty()) {
        setError(QStringLiteral("Target device ID is empty."));
        return false;
    }

    QStringList validFiles;
    for (const QString& raw : paths) {
        const QFileInfo fi(raw.trimmed());
        if (fi.exists() && fi.isFile())
            validFiles << fi.absoluteFilePath();
    }
    if (validFiles.isEmpty()) {
        setError(QStringLiteral("Select at least one regular file to send to a device."));
        return false;
    }

    auto bus = QDBusConnection::sessionBus();
    if (!bus.isConnected()) {
        setError(QStringLiteral("Session D-Bus is unavailable."));
        return false;
    }

    QDBusInterface iface(
        QStringLiteral("org.nadios.Link1"),
        QStringLiteral("/org/nadios/Link1"),
        QStringLiteral("org.nadios.Link1"),
        bus);
    if (!iface.isValid()) {
        setError(QStringLiteral("Link to Nadi OS daemon (org.nadios.Link1) is unavailable."));
        return false;
    }

    QDBusReply<QString> reply = iface.call(QStringLiteral("SendFiles"), cleanPeerId, validFiles);
    if (!reply.isValid()) {
        setError(reply.error().message());
        return false;
    }

    const QJsonDocument doc = QJsonDocument::fromJson(reply.value().toUtf8());
    const QJsonObject obj = doc.object();
    if (!obj.value(QStringLiteral("ok")).toBool(false)) {
        const QString msg = obj.value(QStringLiteral("error")).toString();
        setError(msg.isEmpty() ? QStringLiteral("Failed to start file transfer.") : msg);
        return false;
    }

    setStatus(QStringLiteral("Sending %1 file(s) via Link to Nadi OS").arg(validFiles.size()));
    return true;
}

void FileManagerController::revealTarget(const QString& rawPath) {
    QString clean = rawPath.trimmed();
    if (clean.startsWith(QLatin1String("file://")))
        clean = QUrl(clean).toLocalFile();

    const QFileInfo info(clean);
    if (!info.exists())
        return;

    if (info.isDir()) {
        navigateTo(info.absoluteFilePath());
    } else if (navigateTo(info.absolutePath())) {
        setSelectedPath(info.absoluteFilePath());
    }
    emit activationRequested();
}

void FileManagerController::setStatus(const QString& msg) {
    if (m_statusMessage == msg)
        return;
    m_statusMessage = msg;
    emit statusChanged();
}

void FileManagerController::setError(const QString& err) {
    if (m_lastError == err)
        return;
    m_lastError = err;
    emit errorChanged();
}

FileChooserBridge::FileChooserBridge(QVariantMap request, QObject* parent)
    : QObject(parent)
    , m_request(std::move(request)) {}

bool FileChooserBridge::isSaveMode() const {
    return m_request.value(QStringLiteral("mode")).toString() == QLatin1String("SaveFile");
}

bool FileChooserBridge::isMultiple() const {
    return m_request.value(QStringLiteral("multiple")).toBool();
}

bool FileChooserBridge::isDirectoryOnly() const {
    return m_request.value(QStringLiteral("directory")).toBool();
}

QString FileChooserBridge::dialogTitle() const {
    const QString t = m_request.value(QStringLiteral("title")).toString().trimmed();
    if (!t.isEmpty())
        return t;
    if (isDirectoryOnly())
        return QStringLiteral("Select Folder");
    if (isSaveMode())
        return QStringLiteral("Save File");
    return isMultiple() ? QStringLiteral("Open Files") : QStringLiteral("Open File");
}

QString FileChooserBridge::currentName() const {
    return m_request.value(QStringLiteral("current_name")).toString();
}

QVariantList FileChooserBridge::filterGroups() const {
    QVariantList out;
    const QVariantList raw = m_request.value(QStringLiteral("filters")).toList();
    for (const QVariant& item : raw) {
        const QVariantMap map = item.toMap();
        if (!map.isEmpty())
            out.push_back(map);
    }
    return out;
}

void FileChooserBridge::accept(const QStringList& paths) {
    for (const QString& p : paths) {
        const QString clean = p.trimmed();
        if (!clean.isEmpty())
            std::fprintf(stdout, "%s\n", clean.toUtf8().constData());
    }
    std::fflush(stdout);
    QCoreApplication::exit(paths.isEmpty() ? 1 : 0);
}

void FileChooserBridge::cancel() {
    QCoreApplication::exit(1);
}

} // namespace veyra::files
