#include "store_controller.hpp"

#include <QCoreApplication>
#include <QDateTime>
#include <QDesktopServices>
#include <QDir>
#include <QDirIterator>
#include <QFile>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QMetaObject>
#include <QNetworkReply>
#include <QNetworkRequest>
#include <QPointer>
#include <QProcessEnvironment>
#include <QRegularExpression>
#include <QSet>
#include <QStandardPaths>
#include <QSysInfo>
#include <QThread>
#include <QUrl>

#include <algorithm>

namespace nadi::play {

namespace {

constexpr qint64 kLinyapsCacheTtlSecs = 6 * 3600;
constexpr int kLinyapsPageSize = 500;
constexpr int kLinyapsMaxPages = 16;

QString archNameForFlatpak() {
    const QString arch = QSysInfo::currentCpuArchitecture().toLower();
    if (arch.contains(QStringLiteral("arm64")) || arch.contains(QStringLiteral("aarch64")))
        return QStringLiteral("aarch64");
    return QStringLiteral("x86_64");
}

QString cacheFilePath() {
    QString base = QStandardPaths::writableLocation(QStandardPaths::CacheLocation);
    if (base.isEmpty())
        base = QDir::homePath() + QStringLiteral("/.cache/nadi-play");
    QDir().mkpath(base);
    return base + QStringLiteral("/linyaps-store-cache.json");
}

void configureProcessEnvironment(QProcess& proc, const QString& program) {
    if (program != QStringLiteral("ll-cli"))
        return;
    QProcessEnvironment env = QProcessEnvironment::systemEnvironment();
    if (!env.contains(QStringLiteral("LINGLONG_CONNECT_TIMEOUT"))
        || env.value(QStringLiteral("LINGLONG_CONNECT_TIMEOUT")).isEmpty()) {
        env.insert(QStringLiteral("LINGLONG_CONNECT_TIMEOUT"), QStringLiteral("30"));
    }
    proc.setProcessEnvironment(env);
}

QPair<bool, QByteArray> runCommandSync(const QString& program, const QStringList& args, int timeoutMs = 25000) {
    QProcess proc;
    configureProcessEnvironment(proc, program);
    proc.start(program, args);
    if (!proc.waitForStarted(3000))
        return { false, {} };
    if (!proc.waitForFinished(timeoutMs)) {
        proc.kill();
        proc.waitForFinished(1000);
        return { false, proc.readAllStandardOutput() };
    }
    return { proc.exitStatus() == QProcess::NormalExit && proc.exitCode() == 0, proc.readAllStandardOutput() };
}

QVector<LinyapsCatalogEntry> loadLinyapsCache(const QString& path, bool* staleOut) {
    QFile file(path);
    if (!file.open(QIODevice::ReadOnly)) {
        if (staleOut)
            *staleOut = true;
        return {};
    }
    const QJsonDocument doc = QJsonDocument::fromJson(file.readAll());
    if (!doc.isObject()) {
        if (staleOut)
            *staleOut = true;
        return {};
    }
    const QJsonObject root = doc.object();
    const qint64 savedAt = root.value(QStringLiteral("savedAt")).toVariant().toLongLong();
    const qint64 age = QDateTime::currentSecsSinceEpoch() - savedAt;
    if (staleOut)
        *staleOut = (age < 0 || age > kLinyapsCacheTtlSecs);

    QVector<LinyapsCatalogEntry> items;
    const QJsonArray arr = root.value(QStringLiteral("records")).toArray();
    items.reserve(arr.size());
    for (const auto& val : arr) {
        if (!val.isObject())
            continue;
        const QJsonObject obj = val.toObject();
        LinyapsCatalogEntry e;
        e.appId = obj.value(QStringLiteral("appId")).toString();
        e.name = obj.value(QStringLiteral("name")).toString();
        e.zhName = obj.value(QStringLiteral("zhName")).toString();
        e.iconUrl = obj.value(QStringLiteral("iconUrl")).toString();
        e.categoryName = obj.value(QStringLiteral("categoryName")).toString();
        e.description = obj.value(QStringLiteral("description")).toString();
        e.version = obj.value(QStringLiteral("version")).toString();
        e.channel = obj.value(QStringLiteral("channel")).toString();
        e.kind = obj.value(QStringLiteral("kind")).toString();
        e.moduleName = obj.value(QStringLiteral("moduleName")).toString();
        e.repo = obj.value(QStringLiteral("repo")).toString();
        e.runtime = obj.value(QStringLiteral("runtime")).toString();
        e.devName = obj.value(QStringLiteral("devName")).toString();
        e.sizeBytes = obj.value(QStringLiteral("sizeBytes")).toVariant().toLongLong();
        e.installCount = obj.value(QStringLiteral("installCount")).toVariant().toLongLong();
        e.isWelcome = obj.value(QStringLiteral("isWelcome")).toBool();
        if (!e.appId.isEmpty())
            items.push_back(std::move(e));
    }
    return items;
}

void scanFlatpakAppStreamRoots(QVector<FlatpakAppStreamEntry>& out) {
    const QString arch = archNameForFlatpak();
    struct RootSpec {
        QString path;
        QString installation;
    };
    const QList<RootSpec> roots = {
        { QStringLiteral("/var/lib/flatpak/appstream"), QStringLiteral("system") },
        { QDir::homePath() + QStringLiteral("/.local/share/flatpak/appstream"), QStringLiteral("user") },
    };

    for (const auto& root : roots) {
        QDir baseDir(root.path);
        if (!baseDir.exists())
            continue;
        const QStringList remotes = baseDir.entryList(QDir::Dirs | QDir::NoDotAndDotDot);
        for (const QString& remote : remotes) {
            const QString activeDir = root.path + QLatin1Char('/') + remote + QLatin1Char('/') + arch + QStringLiteral("/active");
            const QString xmlPath = activeDir + QStringLiteral("/appstream.xml");
            QFile xmlFile(xmlPath);
            if (!xmlFile.open(QIODevice::ReadOnly))
                continue;
            const auto parsed = parseFlatpakAppStreamXml(&xmlFile, remote, activeDir, root.installation);
            out.append(parsed);
        }
    }
}

} // namespace

StoreController::StoreController(QObject* parent)
    : QObject(parent) {}

StoreController::~StoreController() {
    if (m_activeProcess) {
        m_activeProcess->disconnect();
        if (m_activeProcess->state() != QProcess::NotRunning) {
            m_activeProcess->kill();
            m_activeProcess->waitForFinished(1000);
        }
        delete m_activeProcess;
        m_activeProcess = nullptr;
    }
}

void StoreController::setChineseUi(bool zh) {
    if (m_chineseUi == zh)
        return;
    m_chineseUi = zh;
    m_model.setChineseUi(zh);
    emit catalogUpdated();
}

void StoreController::initialize() {
    if (m_initialized)
        return;
    m_initialized = true;
    refreshCatalog(false);
}

CatalogSnapshot StoreController::collectLocalCatalog(const QString& cachePath) {
    CatalogSnapshot snap;
    snap.flatpakAvailable = !QStandardPaths::findExecutable(QStringLiteral("flatpak")).isEmpty();
    snap.linyapsAvailable = !QStandardPaths::findExecutable(QStringLiteral("ll-cli")).isEmpty();

    if (snap.flatpakAvailable) {
        scanFlatpakAppStreamRoots(snap.flatpakCatalog);
        const auto instRes = runCommandSync(
            QStringLiteral("flatpak"),
            { QStringLiteral("list"), QStringLiteral("--app"), QStringLiteral("--columns=application,name,version,origin,size,branch,installation") },
            15000);
        if (instRes.first)
            snap.flatpakInstalled = parseFlatpakInstalledOutput(QString::fromUtf8(instRes.second));

        const auto remRes = runCommandSync(
            QStringLiteral("flatpak"),
            { QStringLiteral("remotes"), QStringLiteral("--columns=name,title,url,options") },
            10000);
        if (remRes.first)
            snap.flatpakRemotes = parseFlatpakRemotesOutput(QString::fromUtf8(remRes.second));
    }

    if (snap.linyapsAvailable) {
        const auto llInst = runCommandSync(
            QStringLiteral("ll-cli"),
            { QStringLiteral("list"), QStringLiteral("--type=app"), QStringLiteral("--json"), QStringLiteral("--no-progress") },
            15000);
        if (!llInst.second.isEmpty())
            snap.linyapsInstalled = parseLinyapsInstalledJson(llInst.second);

        const auto llRepo = runCommandSync(
            QStringLiteral("ll-cli"),
            { QStringLiteral("repo"), QStringLiteral("show") },
            10000);
        if (!llRepo.second.isEmpty())
            snap.linyapsRepos = parseLinyapsReposOutput(QString::fromUtf8(llRepo.second));
    }

    snap.linyapsApiRecords = loadLinyapsCache(cachePath, nullptr);
    return snap;
}

void StoreController::refreshCatalog(bool forceRemote) {
    if (m_loadingCatalog)
        return;
    m_loadingCatalog = true;
    emit loadingStateChanged();

    const QString path = cacheFilePath();
    QPointer<StoreController> self(this);
    QThread* worker = QThread::create([self, path, forceRemote]() {
        CatalogSnapshot snap = StoreController::collectLocalCatalog(path);
        if (!self)
            return;
        QMetaObject::invokeMethod(self, [self, snap = std::move(snap), forceRemote, path]() mutable {
            if (!self)
                return;
            self->applySnapshot(std::move(snap));
            self->m_loadingCatalog = false;

            self->checkUpdates();
            self->fetchLinyapsCliSearch();

            bool stale = true;
            loadLinyapsCache(path, &stale);
            if (self->m_snapshot.linyapsAvailable && (forceRemote || stale || self->m_snapshot.linyapsApiRecords.isEmpty()))
                self->fetchLinyapsStoreMetadata(forceRemote);

            emit self->loadingStateChanged();
        }, Qt::QueuedConnection);
    });
    connect(worker, &QThread::finished, worker, &QObject::deleteLater);
    worker->start();
}

void StoreController::fetchLinyapsCliSearch() {
    if (m_syncingLinyapsCli || !m_snapshot.linyapsAvailable)
        return;
    m_syncingLinyapsCli = true;
    emit loadingStateChanged();

    QPointer<StoreController> self(this);
    QThread* worker = QThread::create([self]() {
        const auto llSearch = runCommandSync(
            QStringLiteral("ll-cli"),
            { QStringLiteral("search"), QStringLiteral("--json"), QStringLiteral("--no-progress"), QStringLiteral("--type=app"), QStringLiteral(".") },
            25000);
        QVector<LinyapsCatalogEntry> entries;
        if (!llSearch.second.isEmpty())
            entries = parseLinyapsSearchNdjson(llSearch.second);
        if (!self)
            return;
        QMetaObject::invokeMethod(self, [self, entries = std::move(entries)]() mutable {
            if (!self)
                return;
            if (!entries.isEmpty()) {
                self->m_snapshot.linyapsCatalog = std::move(entries);
                self->rebuildAggregatedCatalog();
            }
            self->m_syncingLinyapsCli = false;
            emit self->loadingStateChanged();
        }, Qt::QueuedConnection);
    });
    connect(worker, &QThread::finished, worker, &QObject::deleteLater);
    worker->start();
}

void StoreController::applySnapshot(CatalogSnapshot snapshot) {
    // Preserve fresh API records or updates if the new snapshot didn't re-fetch them yet
    if (snapshot.linyapsApiRecords.isEmpty() && !m_snapshot.linyapsApiRecords.isEmpty())
        snapshot.linyapsApiRecords = m_snapshot.linyapsApiRecords;
    if (snapshot.flatpakUpdates.isEmpty() && !m_snapshot.flatpakUpdates.isEmpty())
        snapshot.flatpakUpdates = m_snapshot.flatpakUpdates;
    if (snapshot.linyapsUpdates.isEmpty() && !m_snapshot.linyapsUpdates.isEmpty())
        snapshot.linyapsUpdates = m_snapshot.linyapsUpdates;

    m_snapshot = std::move(snapshot);
    emit reposChanged();
    rebuildAggregatedCatalog();
}

void StoreController::rebuildAggregatedCatalog() {
    auto apps = aggregateCatalog(
        m_snapshot.flatpakCatalog,
        m_snapshot.flatpakInstalled,
        m_snapshot.flatpakUpdates,
        m_snapshot.linyapsCatalog,
        m_snapshot.linyapsInstalled,
        m_snapshot.linyapsUpdates,
        m_snapshot.linyapsApiRecords);

    int fpCount = 0;
    int llCount = 0;
    int dualCount = 0;
    int nadiCount = 0;
    int instCount = 0;
    int updCount = 0;
    for (const auto& app : apps) {
        const bool fp = app.hasFlatpak();
        const bool ll = app.hasLinyaps();
        if (fp)
            ++fpCount;
        if (ll)
            ++llCount;
        if (fp && ll)
            ++dualCount;
        if (app.isNadiOptimized())
            ++nadiCount;
        if (app.isInstalled())
            ++instCount;
        if (app.hasUpdate())
            ++updCount;
    }

    m_flatpakAppCount = fpCount;
    m_linyapsAppCount = llCount;
    m_dualSourceAppCount = dualCount;
    m_nadiAppCount = nadiCount;
    m_installedCount = instCount;
    m_updateCount = updCount;

    m_model.setApps(std::move(apps));
    emit catalogStatsChanged();
    emit catalogUpdated();
}

void StoreController::checkUpdates() {
    if (m_checkingUpdates)
        return;
    m_checkingUpdates = true;
    emit loadingStateChanged();

    const bool hasFlatpak = !QStandardPaths::findExecutable(QStringLiteral("flatpak")).isEmpty();
    const bool hasLinyaps = !QStandardPaths::findExecutable(QStringLiteral("ll-cli")).isEmpty();

    QPointer<StoreController> self(this);
    QThread* worker = QThread::create([self, hasFlatpak, hasLinyaps]() {
        QVector<FlatpakUpdateEntry> fpUpdates;
        QVector<LinyapsUpdateEntry> llUpdates;

        if (hasFlatpak) {
            const auto res = runCommandSync(
                QStringLiteral("flatpak"),
                { QStringLiteral("remote-ls"), QStringLiteral("--updates"), QStringLiteral("--app"), QStringLiteral("--columns=application,name,version,origin,branch") },
                25000);
            if (!res.second.isEmpty())
                fpUpdates = parseFlatpakUpdatesOutput(QString::fromUtf8(res.second));
        }

        if (hasLinyaps) {
            const auto res = runCommandSync(
                QStringLiteral("ll-cli"),
                { QStringLiteral("list"), QStringLiteral("--upgradable"), QStringLiteral("--json"), QStringLiteral("--no-progress") },
                25000);
            if (!res.second.isEmpty())
                llUpdates = parseLinyapsUpgradableJson(res.second);
        }

        if (!self)
            return;
        QMetaObject::invokeMethod(self, [self, fpUpdates = std::move(fpUpdates), llUpdates = std::move(llUpdates)]() mutable {
            if (!self)
                return;
            self->m_snapshot.flatpakUpdates = std::move(fpUpdates);
            self->m_snapshot.linyapsUpdates = std::move(llUpdates);
            self->rebuildAggregatedCatalog();
            self->m_checkingUpdates = false;
            emit self->loadingStateChanged();
        }, Qt::QueuedConnection);
    });
    connect(worker, &QThread::finished, worker, &QObject::deleteLater);
    worker->start();
}

void StoreController::fetchLinyapsStoreMetadata(bool forceRemote) {
    Q_UNUSED(forceRemote)
    if (m_syncingRemoteMetadata)
        return;
    m_syncingRemoteMetadata = true;
    emit loadingStateChanged();

    const QString arch = archNameForFlatpak();
    const QJsonObject payload {
        { QStringLiteral("pageNo"), 1 },
        { QStringLiteral("pageSize"), 40 },
        { QStringLiteral("arch"), arch },
        { QStringLiteral("repoName"), QStringLiteral("stable") },
    };

    QNetworkRequest req(QUrl(QStringLiteral("https://storeapi.linyaps.org.cn/visit/getWelcomeAppList")));
    req.setHeader(QNetworkRequest::ContentTypeHeader, QStringLiteral("application/json"));
    req.setTransferTimeout(12000);

    QNetworkReply* reply = m_nam.post(req, QJsonDocument(payload).toJson(QJsonDocument::Compact));
    connect(reply, &QNetworkReply::finished, this, [this, reply]() {
        const QByteArray body = reply->readAll();
        const auto err = reply->error();
        reply->deleteLater();

        QVector<LinyapsCatalogEntry> welcome;
        if (err == QNetworkReply::NoError && !body.isEmpty())
            welcome = parseLinyapsStoreApiJson(body, true, nullptr);

        fetchLinyapsSearchPage(1, {}, welcome);
    });
}

void StoreController::fetchLinyapsSearchPage(
    int pageNo,
    QVector<LinyapsCatalogEntry> accumulated,
    const QVector<LinyapsCatalogEntry>& welcomeRecords) {
    const QString arch = archNameForFlatpak();
    const QJsonObject payload {
        { QStringLiteral("pageNo"), pageNo },
        { QStringLiteral("pageSize"), kLinyapsPageSize },
        { QStringLiteral("arch"), arch },
        { QStringLiteral("repoName"), QStringLiteral("stable") },
        { QStringLiteral("name"), QString() },
    };

    QNetworkRequest req(QUrl(QStringLiteral("https://storeapi.linyaps.org.cn/visit/getSearchAppList")));
    req.setHeader(QNetworkRequest::ContentTypeHeader, QStringLiteral("application/json"));
    req.setTransferTimeout(15000);

    QNetworkReply* reply = m_nam.post(req, QJsonDocument(payload).toJson(QJsonDocument::Compact));
    connect(reply, &QNetworkReply::finished, this, [this, reply, pageNo, accumulated = std::move(accumulated), welcomeRecords]() mutable {
        const QByteArray body = reply->readAll();
        const auto err = reply->error();
        reply->deleteLater();

        qint64 total = 0;
        QVector<LinyapsCatalogEntry> pageItems;
        if (err == QNetworkReply::NoError && !body.isEmpty())
            pageItems = parseLinyapsStoreApiJson(body, false, &total);

        if (!pageItems.isEmpty()) {
            accumulated.append(pageItems);
            if (pageItems.size() >= kLinyapsPageSize
                && pageNo < kLinyapsMaxPages
                && (total <= 0 || accumulated.size() < total)) {
                fetchLinyapsSearchPage(pageNo + 1, std::move(accumulated), welcomeRecords);
                return;
            }
        }

        // Merge welcome flags & records
        QHash<QString, LinyapsCatalogEntry> byId;
        for (const auto& rec : accumulated)
            byId.insert(rec.appId.toLower(), rec);
        for (const auto& w : welcomeRecords) {
            const QString k = w.appId.toLower();
            if (byId.contains(k)) {
                auto merged = byId.value(k);
                merged.isWelcome = true;
                if (w.installCount > merged.installCount)
                    merged.installCount = w.installCount;
                byId.insert(k, merged);
            } else {
                byId.insert(k, w);
            }
        }

        QVector<LinyapsCatalogEntry> finalRecords;
        finalRecords.reserve(byId.size());
        for (auto it = byId.constBegin(); it != byId.constEnd(); ++it)
            finalRecords.push_back(it.value());

        if (!finalRecords.isEmpty()) {
            saveLinyapsStoreCache(finalRecords);
            m_snapshot.linyapsApiRecords = std::move(finalRecords);
            rebuildAggregatedCatalog();
        }

        m_syncingRemoteMetadata = false;
        emit loadingStateChanged();
    });
}

void StoreController::saveLinyapsStoreCache(const QVector<LinyapsCatalogEntry>& records) const {
    QJsonArray arr;
    for (const auto& r : records) {
        arr.push_back(QJsonObject {
            { QStringLiteral("appId"), r.appId },
            { QStringLiteral("name"), r.name },
            { QStringLiteral("zhName"), r.zhName },
            { QStringLiteral("iconUrl"), r.iconUrl },
            { QStringLiteral("categoryName"), r.categoryName },
            { QStringLiteral("description"), r.description },
            { QStringLiteral("version"), r.version },
            { QStringLiteral("channel"), r.channel },
            { QStringLiteral("kind"), r.kind },
            { QStringLiteral("moduleName"), r.moduleName },
            { QStringLiteral("repo"), r.repo },
            { QStringLiteral("runtime"), r.runtime },
            { QStringLiteral("devName"), r.devName },
            { QStringLiteral("sizeBytes"), r.sizeBytes },
            { QStringLiteral("installCount"), r.installCount },
            { QStringLiteral("isWelcome"), r.isWelcome },
        });
    }
    const QJsonObject root {
        { QStringLiteral("savedAt"), QDateTime::currentSecsSinceEpoch() },
        { QStringLiteral("records"), arr },
    };
    QFile file(cacheFilePath());
    if (file.open(QIODevice::WriteOnly | QIODevice::Truncate))
        file.write(QJsonDocument(root).toJson(QJsonDocument::Compact));
}

QVariantMap StoreController::appDetails(const QString& canonicalKey) const {
    const StoreApp* app = m_model.findByKey(canonicalKey);
    if (!app)
        return {};
    return app->toDetailMap(m_chineseUi);
}

QVariantList StoreController::categoryList() const {
    struct CatSpec {
        const char* id;
        const char* en;
        const char* zh;
        const char* icon;
    };
    static constexpr CatSpec kCats[] = {
        { "all", "All Apps", "全部应用", "apps" },
        { "internet", "Internet", "网络社交", "public" },
        { "productivity", "Office", "效率办公", "description" },
        { "development", "Developer", "编程开发", "code" },
        { "multimedia", "Media", "影音娱乐", "play_circle" },
        { "graphics", "Graphics", "图形设计", "palette" },
        { "games", "Games", "游戏娱乐", "sports_esports" },
        { "education", "Education", "学习科学", "school" },
        { "system", "System", "系统安全", "tune" },
        { "utilities", "Utilities", "实用工具", "build" },
    };
    QVariantList out;
    for (const auto& c : kCats) {
        out.push_back(QVariantMap {
            { QStringLiteral("id"), QString::fromLatin1(c.id) },
            { QStringLiteral("en"), QString::fromLatin1(c.en) },
            { QStringLiteral("zh"), QString::fromUtf8(c.zh) },
            { QStringLiteral("icon"), QString::fromLatin1(c.icon) },
        });
    }
    return out;
}

QVariantList StoreController::installedOfferRows(const QString& sourceFilter, const QString& query) const {
    QVariantList out;
    const QString q = query.trimmed().toLower();
    for (const auto& app : m_model.allApps()) {
        for (const auto& o : app.offers) {
            if (!o.installed)
                continue;
            if (sourceFilter == QStringLiteral("flatpak") && o.backend != QStringLiteral("flatpak"))
                continue;
            if (sourceFilter == QStringLiteral("linyaps") && o.backend != QStringLiteral("linyaps"))
                continue;
            const QString name = app.displayName(m_chineseUi);
            if (!q.isEmpty()) {
                const bool match = name.toLower().contains(q)
                    || o.appId.toLower().contains(q)
                    || o.origin.toLower().contains(q);
                if (!match)
                    continue;
            }
            QVariantMap row = o.toVariantMap();
            row.insert(QStringLiteral("canonicalKey"), app.canonicalKey);
            row.insert(QStringLiteral("appName"), name);
            row.insert(QStringLiteral("appSummary"), app.displaySummary(m_chineseUi));
            row.insert(QStringLiteral("iconSource"), app.iconSource);
            row.insert(QStringLiteral("fallbackIconName"), app.fallbackIconName);
            row.insert(QStringLiteral("isMultiSource"), app.isMultiSource());
            out.push_back(std::move(row));
        }
    }
    std::sort(out.begin(), out.end(), [](const QVariant& a, const QVariant& b) {
        const auto ma = a.toMap();
        const auto mb = b.toMap();
        if (ma.value(QStringLiteral("hasUpdate")).toBool() != mb.value(QStringLiteral("hasUpdate")).toBool())
            return ma.value(QStringLiteral("hasUpdate")).toBool();
        return QString::compare(ma.value(QStringLiteral("appName")).toString(), mb.value(QStringLiteral("appName")).toString(), Qt::CaseInsensitive) < 0;
    });
    return out;
}

QVariantList StoreController::updateOfferRows() const {
    QVariantList out;
    for (const auto& app : m_model.allApps()) {
        for (const auto& o : app.offers) {
            if (!o.installed || !o.hasUpdate)
                continue;
            QVariantMap row = o.toVariantMap();
            row.insert(QStringLiteral("canonicalKey"), app.canonicalKey);
            row.insert(QStringLiteral("appName"), app.displayName(m_chineseUi));
            row.insert(QStringLiteral("appSummary"), app.displaySummary(m_chineseUi));
            row.insert(QStringLiteral("iconSource"), app.iconSource);
            row.insert(QStringLiteral("fallbackIconName"), app.fallbackIconName);
            out.push_back(std::move(row));
        }
    }
    return out;
}

QVariantMap StoreController::taskForSourceKey(const QString& sourceKey) const {
    for (int i = m_tasks.size() - 1; i >= 0; --i) {
        const auto& t = m_tasks.at(i).task;
        if (t.sourceKey == sourceKey && (t.state == QStringLiteral("queued") || t.state == QStringLiteral("running")))
            return t.toVariantMap();
    }
    return {};
}

QVariantList StoreController::tasksVariant() const {
    QVariantList list;
    list.reserve(m_tasks.size());
    for (int i = m_tasks.size() - 1; i >= 0; --i)
        list.push_back(m_tasks.at(i).task.toVariantMap());
    return list;
}

int StoreController::activeTaskCount() const {
    int count = 0;
    for (const auto& item : m_tasks) {
        if (item.task.state == QStringLiteral("queued") || item.task.state == QStringLiteral("running"))
            ++count;
    }
    return count;
}

QVariantMap StoreController::currentTaskVariant() const {
    if (m_runningTaskIndex >= 0 && m_runningTaskIndex < m_tasks.size())
        return m_tasks.at(m_runningTaskIndex).task.toVariantMap();
    return {};
}

QVariantList StoreController::flatpakRemotesVariant() const {
    QVariantList out;
    for (const auto& r : m_snapshot.flatpakRemotes)
        out.push_back(r.toVariantMap());
    return out;
}

QVariantList StoreController::linyapsReposVariant() const {
    QVariantList out;
    for (const auto& r : m_snapshot.linyapsRepos)
        out.push_back(r.toVariantMap());
    return out;
}

QString StoreController::installOffer(
    const QString& backend,
    const QString& origin,
    const QString& appId,
    const QString& appName,
    const QString& installation) {
    StoreTask t;
    t.action = QStringLiteral("install");
    t.backend = backend;
    t.origin = origin;
    t.appId = appId;
    t.appName = appName.isEmpty() ? appId : appName;
    t.sourceKey = backend + QLatin1Char(':') + origin + QLatin1Char(':') + appId;
    t.statusText = QStringLiteral("Queued installation");

    if (backend == QStringLiteral("linyaps")) {
        QStringList args = { QStringLiteral("install"), QStringLiteral("-y"), QStringLiteral("--json") };
        if (!origin.isEmpty()) {
            args << QStringLiteral("--repo") << origin;
        }
        args << appId;
        return enqueueTask(std::move(t), QStringLiteral("ll-cli"), args);
    }

    QStringList args = { QStringLiteral("install"), QStringLiteral("-y"), QStringLiteral("--noninteractive") };
    if (installation == QStringLiteral("user"))
        args << QStringLiteral("--user");
    if (!origin.isEmpty())
        args << origin;
    args << appId;
    return enqueueTask(std::move(t), QStringLiteral("flatpak"), args);
}

QString StoreController::uninstallOffer(
    const QString& backend,
    const QString& origin,
    const QString& appId,
    const QString& appName,
    const QString& installation) {
    StoreTask t;
    t.action = QStringLiteral("uninstall");
    t.backend = backend;
    t.origin = origin;
    t.appId = appId;
    t.appName = appName.isEmpty() ? appId : appName;
    t.sourceKey = backend + QLatin1Char(':') + origin + QLatin1Char(':') + appId;
    t.statusText = QStringLiteral("Queued uninstall");

    if (backend == QStringLiteral("linyaps")) {
        // ll-cli uninstall does not accept -y
        return enqueueTask(std::move(t), QStringLiteral("ll-cli"), { QStringLiteral("uninstall"), QStringLiteral("--json"), appId });
    }

    QStringList args = { QStringLiteral("uninstall"), QStringLiteral("-y"), QStringLiteral("--noninteractive") };
    if (installation == QStringLiteral("user"))
        args << QStringLiteral("--user");
    args << appId;
    return enqueueTask(std::move(t), QStringLiteral("flatpak"), args);
}

QString StoreController::updateOffer(
    const QString& backend,
    const QString& origin,
    const QString& appId,
    const QString& appName,
    const QString& installation) {
    StoreTask t;
    t.action = QStringLiteral("update");
    t.backend = backend;
    t.origin = origin;
    t.appId = appId;
    t.appName = appName.isEmpty() ? appId : appName;
    t.sourceKey = backend + QLatin1Char(':') + origin + QLatin1Char(':') + appId;
    t.statusText = QStringLiteral("Queued update");

    if (backend == QStringLiteral("linyaps")) {
        return enqueueTask(std::move(t), QStringLiteral("ll-cli"), { QStringLiteral("upgrade"), QStringLiteral("--json"), appId });
    }

    QStringList args = { QStringLiteral("update"), QStringLiteral("-y"), QStringLiteral("--noninteractive") };
    if (installation == QStringLiteral("user"))
        args << QStringLiteral("--user");
    args << appId;
    return enqueueTask(std::move(t), QStringLiteral("flatpak"), args);
}

void StoreController::updateAll() {
    bool queuedAny = false;
    if (!m_snapshot.flatpakUpdates.isEmpty() || (m_snapshot.flatpakAvailable && !m_snapshot.flatpakInstalled.isEmpty())) {
        StoreTask t;
        t.action = QStringLiteral("update_all");
        t.backend = QStringLiteral("flatpak");
        t.appId = QStringLiteral("flatpak-all");
        t.appName = QStringLiteral("Flatpak 系统更新");
        t.sourceKey = QStringLiteral("flatpak:all");
        enqueueTask(std::move(t), QStringLiteral("flatpak"), { QStringLiteral("update"), QStringLiteral("-y"), QStringLiteral("--noninteractive") });
        queuedAny = true;
    }
    if (!m_snapshot.linyapsUpdates.isEmpty() || (m_snapshot.linyapsAvailable && !m_snapshot.linyapsInstalled.isEmpty())) {
        StoreTask t;
        t.action = QStringLiteral("update_all");
        t.backend = QStringLiteral("linyaps");
        t.appId = QStringLiteral("linyaps-all");
        t.appName = QStringLiteral("如意玲珑全部更新");
        t.sourceKey = QStringLiteral("linyaps:all");
        enqueueTask(std::move(t), QStringLiteral("ll-cli"), { QStringLiteral("upgrade"), QStringLiteral("--json") });
        queuedAny = true;
    }
    if (!queuedAny)
        setBanner(m_chineseUi ? QStringLiteral("当前没有待执行的更新任务") : QStringLiteral("No pending updates to run"));
}

bool StoreController::launchOffer(const QString& backend, const QString& appId, const QString& installation) {
    if (appId.isEmpty())
        return false;
    if (backend == QStringLiteral("linyaps"))
        return QProcess::startDetached(QStringLiteral("ll-cli"), { QStringLiteral("run"), appId });
    QStringList args = { QStringLiteral("run") };
    if (installation == QStringLiteral("user"))
        args << QStringLiteral("--user");
    else if (installation == QStringLiteral("system"))
        args << QStringLiteral("--system");
    args << appId;
    return QProcess::startDetached(QStringLiteral("flatpak"), args);
}

bool StoreController::installLocalPackage(const QString& filePath) {
    QString cleanPath = filePath;
    if (cleanPath.startsWith(QStringLiteral("file://")))
        cleanPath = QUrl(cleanPath).toLocalFile();
    const QFileInfo fi(cleanPath);
    if (!fi.exists())
        return false;

    const QString lower = fi.fileName().toLower();
    StoreTask t;
    t.action = QStringLiteral("install");
    t.appId = fi.fileName();
    t.appName = fi.completeBaseName();
    t.sourceKey = QStringLiteral("local:") + fi.absoluteFilePath();

    if (lower.endsWith(QStringLiteral(".uab")) || lower.endsWith(QStringLiteral(".layer"))) {
        t.backend = QStringLiteral("linyaps");
        enqueueTask(std::move(t), QStringLiteral("ll-cli"), { QStringLiteral("install"), QStringLiteral("-y"), QStringLiteral("--json"), fi.absoluteFilePath() });
        return true;
    }
    if (lower.endsWith(QStringLiteral(".flatpak")) || lower.endsWith(QStringLiteral(".flatpakref"))) {
        t.backend = QStringLiteral("flatpak");
        enqueueTask(std::move(t), QStringLiteral("flatpak"), { QStringLiteral("install"), QStringLiteral("-y"), QStringLiteral("--noninteractive"), fi.absoluteFilePath() });
        return true;
    }
    return false;
}

void StoreController::pruneUnused() {
    if (m_snapshot.flatpakAvailable) {
        StoreTask t;
        t.action = QStringLiteral("prune");
        t.backend = QStringLiteral("flatpak");
        t.appId = QStringLiteral("flatpak-prune");
        t.appName = QStringLiteral("清理 Flatpak 未使用运行时");
        t.sourceKey = QStringLiteral("flatpak:prune");
        enqueueTask(std::move(t), QStringLiteral("flatpak"), { QStringLiteral("uninstall"), QStringLiteral("--unused"), QStringLiteral("-y"), QStringLiteral("--noninteractive") });
    }
    if (m_snapshot.linyapsAvailable) {
        StoreTask t;
        t.action = QStringLiteral("prune");
        t.backend = QStringLiteral("linyaps");
        t.appId = QStringLiteral("linyaps-prune");
        t.appName = QStringLiteral("清理玲珑未使用依赖 (prune)");
        t.sourceKey = QStringLiteral("linyaps:prune");
        enqueueTask(std::move(t), QStringLiteral("ll-cli"), { QStringLiteral("prune") });
    }
}

void StoreController::refreshMetadata() {
    if (m_snapshot.flatpakAvailable) {
        StoreTask t;
        t.action = QStringLiteral("refresh");
        t.backend = QStringLiteral("flatpak");
        t.appId = QStringLiteral("flatpak-appstream");
        t.appName = QStringLiteral("刷新 Flatpak AppStream 元数据");
        t.sourceKey = QStringLiteral("flatpak:refresh");
        enqueueTask(std::move(t), QStringLiteral("flatpak"), { QStringLiteral("update"), QStringLiteral("--appstream"), QStringLiteral("-y"), QStringLiteral("--noninteractive") });
    }
    fetchLinyapsStoreMetadata(true);
}

void StoreController::addFlatpakRemote(const QString& name, const QString& url, bool userScope) {
    if (name.trimmed().isEmpty() || url.trimmed().isEmpty())
        return;
    StoreTask t;
    t.action = QStringLiteral("repo");
    t.backend = QStringLiteral("flatpak");
    t.appId = name.trimmed();
    t.appName = QStringLiteral("添加 Flatpak 源: ") + name.trimmed();
    t.sourceKey = QStringLiteral("repo:flatpak:") + name.trimmed();
    QStringList args = { QStringLiteral("remote-add"), QStringLiteral("--if-not-exists") };
    args << (userScope ? QStringLiteral("--user") : QStringLiteral("--system"));
    args << name.trimmed() << url.trimmed();
    enqueueTask(std::move(t), QStringLiteral("flatpak"), args);
}

void StoreController::removeFlatpakRemote(const QString& name, bool userScope) {
    if (name.trimmed().isEmpty())
        return;
    StoreTask t;
    t.action = QStringLiteral("repo");
    t.backend = QStringLiteral("flatpak");
    t.appId = name.trimmed();
    t.appName = QStringLiteral("移除 Flatpak 源: ") + name.trimmed();
    t.sourceKey = QStringLiteral("repo:flatpak:") + name.trimmed();
    QStringList args = { QStringLiteral("remote-delete"), QStringLiteral("--force") };
    args << (userScope ? QStringLiteral("--user") : QStringLiteral("--system"));
    args << name.trimmed();
    enqueueTask(std::move(t), QStringLiteral("flatpak"), args);
}

void StoreController::addLinyapsRepo(const QString& name, const QString& url) {
    if (name.trimmed().isEmpty() || url.trimmed().isEmpty())
        return;
    StoreTask t;
    t.action = QStringLiteral("repo");
    t.backend = QStringLiteral("linyaps");
    t.appId = name.trimmed();
    t.appName = QStringLiteral("添加玲珑源: ") + name.trimmed();
    t.sourceKey = QStringLiteral("repo:linyaps:") + name.trimmed();
    enqueueTask(std::move(t), QStringLiteral("ll-cli"), { QStringLiteral("repo"), QStringLiteral("add"), name.trimmed(), url.trimmed() });
}

void StoreController::removeLinyapsRepo(const QString& name) {
    if (name.trimmed().isEmpty())
        return;
    StoreTask t;
    t.action = QStringLiteral("repo");
    t.backend = QStringLiteral("linyaps");
    t.appId = name.trimmed();
    t.appName = QStringLiteral("移除玲珑源: ") + name.trimmed();
    t.sourceKey = QStringLiteral("repo:linyaps:") + name.trimmed();
    enqueueTask(std::move(t), QStringLiteral("ll-cli"), { QStringLiteral("repo"), QStringLiteral("remove"), name.trimmed() });
}

void StoreController::inspectPermissions(const QString& backend, const QString& appId) {
    if (appId.isEmpty())
        return;
    QPointer<StoreController> self(this);
    QThread* worker = QThread::create([self, backend, appId]() {
        QString text;
        if (backend == QStringLiteral("flatpak")) {
            auto res = runCommandSync(QStringLiteral("flatpak"), { QStringLiteral("info"), QStringLiteral("--show-permissions"), appId }, 8000);
            if (!res.first || res.second.trimmed().isEmpty())
                res = runCommandSync(QStringLiteral("flatpak"), { QStringLiteral("remote-info"), QStringLiteral("--show-permissions"), appId }, 10000);
            text = QString::fromUtf8(res.second).trimmed();
        } else if (backend == QStringLiteral("linyaps")) {
            const auto res = runCommandSync(QStringLiteral("ll-cli"), { QStringLiteral("info"), appId }, 8000);
            text = QString::fromUtf8(res.second).trimmed();
        }
        if (!self)
            return;
        QMetaObject::invokeMethod(self, [self, backend, appId, text]() {
            if (self)
                emit self->permissionsLoaded(backend, appId, text);
        }, Qt::QueuedConnection);
    });
    connect(worker, &QThread::finished, worker, &QObject::deleteLater);
    worker->start();
}

void StoreController::openExternalUrl(const QString& url) {
    const QUrl u(url);
    if (u.isValid() && (u.scheme() == QStringLiteral("https") || u.scheme() == QStringLiteral("http")))
        QDesktopServices::openUrl(u);
}

bool StoreController::hasNadiRemote() const {
    for (const auto& r : m_snapshot.flatpakRemotes) {
        const QString lower = r.name.toLower();
        if (lower == QStringLiteral("nadi") || lower.startsWith(QStringLiteral("nadi-")))
            return true;
    }
    return false;
}

QVariantMap StoreController::dumpDiagnostics() const {
    return {
        { QStringLiteral("flatpakAvailable"), m_snapshot.flatpakAvailable },
        { QStringLiteral("linyapsAvailable"), m_snapshot.linyapsAvailable },
        { QStringLiteral("totalApps"), totalAppCount() },
        { QStringLiteral("flatpakApps"), m_flatpakAppCount },
        { QStringLiteral("linyapsApps"), m_linyapsAppCount },
        { QStringLiteral("dualSourceApps"), m_dualSourceAppCount },
        { QStringLiteral("nadiApps"), m_nadiAppCount },
        { QStringLiteral("hasNadiRemote"), hasNadiRemote() },
        { QStringLiteral("installedApps"), m_installedCount },
        { QStringLiteral("updates"), m_updateCount },
        { QStringLiteral("flatpakRemotes"), m_snapshot.flatpakRemotes.size() },
        { QStringLiteral("linyapsRepos"), m_snapshot.linyapsRepos.size() },
    };
}

QString StoreController::enqueueTask(StoreTask task, const QString& program, const QStringList& args) {
    task.taskId = QStringLiteral("task-") + QString::number(m_nextTaskSeq++);
    task.state = QStringLiteral("queued");
    task.createdAt = QDateTime::currentDateTime();
    if (task.statusText.isEmpty())
        task.statusText = QStringLiteral("Queued");
    const QString id = task.taskId;
    m_tasks.push_back(QueuedCommand { std::move(task), program, args });
    emit tasksChanged();
    startNextTask();
    return id;
}

void StoreController::startNextTask() {
    if (m_activeProcess || m_runningTaskIndex >= 0)
        return;

    int nextIdx = -1;
    for (int i = 0; i < m_tasks.size(); ++i) {
        if (m_tasks.at(i).task.state == QStringLiteral("queued")) {
            nextIdx = i;
            break;
        }
    }
    if (nextIdx < 0)
        return;

    m_runningTaskIndex = nextIdx;
    auto& entry = m_tasks[m_runningTaskIndex];
    entry.task.state = QStringLiteral("running");
    entry.task.progress = -1;
    entry.task.statusText = entry.program + QLatin1Char(' ') + entry.args.join(QLatin1Char(' '));
    emit tasksChanged();

    m_activeLineBuffer.clear();
    m_activeProcess = new QProcess(this);
    configureProcessEnvironment(*m_activeProcess, entry.program);
    m_activeProcess->setProcessChannelMode(QProcess::MergedChannels);

    connect(m_activeProcess, &QProcess::readyReadStandardOutput, this, [this]() {
        if (!m_activeProcess || m_runningTaskIndex < 0 || m_runningTaskIndex >= m_tasks.size())
            return;
        auto& task = m_tasks[m_runningTaskIndex].task;
        const QString chunk = QString::fromUtf8(m_activeProcess->readAllStandardOutput());
        if (chunk.isEmpty())
            return;
        task.logOutput.append(chunk);
        if (task.logOutput.size() > 32768)
            task.logOutput = task.logOutput.right(24576);

        m_activeLineBuffer.append(chunk);
        const QStringList lines = m_activeLineBuffer.split(QRegularExpression(QStringLiteral("[\\r\\n]")));
        m_activeLineBuffer = lines.last();
        for (int i = 0; i + 1 < lines.size(); ++i) {
            parseTaskProgressLine(task.backend, lines.at(i), task.progress, task.statusText);
        }
        if (!m_activeLineBuffer.isEmpty())
            parseTaskProgressLine(task.backend, m_activeLineBuffer, task.progress, task.statusText);
        emit tasksChanged();
    });

    connect(m_activeProcess, &QProcess::finished, this, &StoreController::finishActiveTask);
    connect(m_activeProcess, &QProcess::errorOccurred, this, [this](QProcess::ProcessError) {
        if (!m_activeProcess || m_runningTaskIndex < 0)
            return;
        if (m_activeProcess->state() == QProcess::NotRunning) {
            auto& task = m_tasks[m_runningTaskIndex].task;
            task.errorText = m_activeProcess->errorString();
            finishActiveTask(1, QProcess::CrashExit);
        }
    });

    m_activeProcess->start(entry.program, entry.args);
}

void StoreController::finishActiveTask(int exitCode, QProcess::ExitStatus status) {
    if (m_runningTaskIndex < 0 || m_runningTaskIndex >= m_tasks.size())
        return;

    auto& task = m_tasks[m_runningTaskIndex].task;
    if (!m_activeLineBuffer.isEmpty()) {
        parseTaskProgressLine(task.backend, m_activeLineBuffer, task.progress, task.statusText);
        m_activeLineBuffer.clear();
    }

    const bool wasCancelled = (task.state == QStringLiteral("cancelled"));
    const bool ok = !wasCancelled && status == QProcess::NormalExit && exitCode == 0;
    if (!wasCancelled) {
        task.state = ok ? QStringLiteral("succeeded") : QStringLiteral("failed");
        if (ok) {
            task.progress = 100;
            task.statusText = m_chineseUi ? QStringLiteral("已完成") : QStringLiteral("Completed");
        } else if (task.errorText.isEmpty()) {
            const QStringList tail = task.logOutput.trimmed().split(QLatin1Char('\n'), Qt::SkipEmptyParts);
            task.errorText = tail.isEmpty() ? QStringLiteral("Exit code %1").arg(exitCode) : tail.last();
            task.statusText = task.errorText;
        }
    }

    const QString finishedId = task.taskId;
    const QString finishedAction = task.action;
    const QString msg = ok
        ? (task.appName + (m_chineseUi ? QStringLiteral(" 操作完成") : QStringLiteral(" completed")))
        : (task.appName + QStringLiteral(": ") + task.errorText);

    if (m_activeProcess) {
        m_activeProcess->deleteLater();
        m_activeProcess = nullptr;
    }
    m_runningTaskIndex = -1;
    emit tasksChanged();
    emit taskFinished(finishedId, ok, msg);
    setBanner(msg);

    if (ok)
        refreshStateAfterMutation(finishedAction);

    startNextTask();
}

void StoreController::cancelTask(const QString& taskId) {
    for (int i = 0; i < m_tasks.size(); ++i) {
        auto& task = m_tasks[i].task;
        if (task.taskId != taskId)
            continue;
        if (task.state == QStringLiteral("queued")) {
            task.state = QStringLiteral("cancelled");
            task.statusText = m_chineseUi ? QStringLiteral("已取消") : QStringLiteral("Cancelled");
            emit tasksChanged();
            return;
        }
        if (i == m_runningTaskIndex && m_activeProcess) {
            task.state = QStringLiteral("cancelled");
            task.statusText = m_chineseUi ? QStringLiteral("正在取消…") : QStringLiteral("Cancelling...");
            emit tasksChanged();
            m_activeProcess->terminate();
            return;
        }
    }
}

void StoreController::clearFinishedTasks() {
    QVector<QueuedCommand> kept;
    for (int i = 0; i < m_tasks.size(); ++i) {
        const auto& s = m_tasks.at(i).task.state;
        if (s == QStringLiteral("queued") || s == QStringLiteral("running"))
            kept.push_back(m_tasks.at(i));
    }
    m_tasks = std::move(kept);
    m_runningTaskIndex = -1;
    for (int i = 0; i < m_tasks.size(); ++i) {
        if (m_tasks.at(i).task.state == QStringLiteral("running")) {
            m_runningTaskIndex = i;
            break;
        }
    }
    emit tasksChanged();
}

void StoreController::refreshStateAfterMutation(const QString& completedAction) {
    if (completedAction == QStringLiteral("refresh") || completedAction == QStringLiteral("repo")) {
        refreshCatalog(true);
        return;
    }

    const bool hasFlatpak = !QStandardPaths::findExecutable(QStringLiteral("flatpak")).isEmpty();
    const bool hasLinyaps = !QStandardPaths::findExecutable(QStringLiteral("ll-cli")).isEmpty();

    QPointer<StoreController> self(this);
    QThread* worker = QThread::create([self, hasFlatpak, hasLinyaps]() {
        QVector<FlatpakInstalledEntry> fpInst;
        QVector<FlatpakUpdateEntry> fpUpd;
        QVector<LinyapsCatalogEntry> llInst;
        QVector<LinyapsUpdateEntry> llUpd;

        if (hasFlatpak) {
            const auto r1 = runCommandSync(QStringLiteral("flatpak"), { QStringLiteral("list"), QStringLiteral("--app"), QStringLiteral("--columns=application,name,version,origin,size,branch,installation") }, 15000);
            if (r1.first)
                fpInst = parseFlatpakInstalledOutput(QString::fromUtf8(r1.second));
            const auto r2 = runCommandSync(QStringLiteral("flatpak"), { QStringLiteral("remote-ls"), QStringLiteral("--updates"), QStringLiteral("--app"), QStringLiteral("--columns=application,name,version,origin,branch") }, 20000);
            if (!r2.second.isEmpty())
                fpUpd = parseFlatpakUpdatesOutput(QString::fromUtf8(r2.second));
        }
        if (hasLinyaps) {
            const auto r3 = runCommandSync(QStringLiteral("ll-cli"), { QStringLiteral("list"), QStringLiteral("--type=app"), QStringLiteral("--json"), QStringLiteral("--no-progress") }, 15000);
            if (!r3.second.isEmpty())
                llInst = parseLinyapsInstalledJson(r3.second);
            const auto r4 = runCommandSync(QStringLiteral("ll-cli"), { QStringLiteral("list"), QStringLiteral("--upgradable"), QStringLiteral("--json"), QStringLiteral("--no-progress") }, 35000);
            if (!r4.second.isEmpty())
                llUpd = parseLinyapsUpgradableJson(r4.second);
        }

        if (!self)
            return;
        QMetaObject::invokeMethod(self, [self, fpInst = std::move(fpInst), fpUpd = std::move(fpUpd), llInst = std::move(llInst), llUpd = std::move(llUpd)]() mutable {
            if (!self)
                return;
            self->m_snapshot.flatpakInstalled = std::move(fpInst);
            self->m_snapshot.flatpakUpdates = std::move(fpUpd);
            self->m_snapshot.linyapsInstalled = std::move(llInst);
            self->m_snapshot.linyapsUpdates = std::move(llUpd);
            self->rebuildAggregatedCatalog();
        }, Qt::QueuedConnection);
    });
    connect(worker, &QThread::finished, worker, &QObject::deleteLater);
    worker->start();
}

void StoreController::setBanner(const QString& text) {
    if (m_lastBannerMessage == text)
        return;
    m_lastBannerMessage = text;
    emit bannerChanged();
}

} // namespace nadi::play
