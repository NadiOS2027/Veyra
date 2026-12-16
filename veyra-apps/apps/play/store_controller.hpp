#pragma once

#include "app_list_model.hpp"
#include "catalog_parsers.hpp"
#include "store_types.hpp"

#include <QNetworkAccessManager>
#include <QObject>
#include <QProcess>
#include <QString>
#include <QVariantList>
#include <QVariantMap>
#include <QVector>

namespace nadi::play {

struct CatalogSnapshot {
    QVector<FlatpakAppStreamEntry> flatpakCatalog;
    QVector<FlatpakInstalledEntry> flatpakInstalled;
    QVector<FlatpakUpdateEntry> flatpakUpdates;
    QVector<StoreRepo> flatpakRemotes;
    QVector<LinyapsCatalogEntry> linyapsCatalog;
    QVector<LinyapsCatalogEntry> linyapsInstalled;
    QVector<LinyapsUpdateEntry> linyapsUpdates;
    QVector<LinyapsCatalogEntry> linyapsApiRecords;
    QVector<StoreRepo> linyapsRepos;
    bool flatpakAvailable = false;
    bool linyapsAvailable = false;
};

class StoreController : public QObject {
    Q_OBJECT

    Q_PROPERTY(AppListModel* catalogModel READ catalogModel CONSTANT)
    Q_PROPERTY(bool loadingCatalog READ loadingCatalog NOTIFY loadingStateChanged)
    Q_PROPERTY(bool checkingUpdates READ checkingUpdates NOTIFY loadingStateChanged)
    Q_PROPERTY(bool syncingRemoteMetadata READ syncingRemoteMetadata NOTIFY loadingStateChanged)
    Q_PROPERTY(bool flatpakAvailable READ flatpakAvailable NOTIFY catalogStatsChanged)
    Q_PROPERTY(bool linyapsAvailable READ linyapsAvailable NOTIFY catalogStatsChanged)

    Q_PROPERTY(int totalAppCount READ totalAppCount NOTIFY catalogStatsChanged)
    Q_PROPERTY(int flatpakAppCount READ flatpakAppCount NOTIFY catalogStatsChanged)
    Q_PROPERTY(int linyapsAppCount READ linyapsAppCount NOTIFY catalogStatsChanged)
    Q_PROPERTY(int dualSourceAppCount READ dualSourceAppCount NOTIFY catalogStatsChanged)
    Q_PROPERTY(int nadiAppCount READ nadiAppCount NOTIFY catalogStatsChanged)
    Q_PROPERTY(int installedCount READ installedCount NOTIFY catalogStatsChanged)
    Q_PROPERTY(int updateCount READ updateCount NOTIFY catalogStatsChanged)
    Q_PROPERTY(bool hasNadiRemote READ hasNadiRemote NOTIFY reposChanged)

    Q_PROPERTY(QVariantList tasks READ tasksVariant NOTIFY tasksChanged)
    Q_PROPERTY(int activeTaskCount READ activeTaskCount NOTIFY tasksChanged)
    Q_PROPERTY(QVariantMap currentTask READ currentTaskVariant NOTIFY tasksChanged)

    Q_PROPERTY(QVariantList flatpakRemotes READ flatpakRemotesVariant NOTIFY reposChanged)
    Q_PROPERTY(QVariantList linyapsRepos READ linyapsReposVariant NOTIFY reposChanged)
    Q_PROPERTY(QString lastBannerMessage READ lastBannerMessage NOTIFY bannerChanged)

public:
    explicit StoreController(QObject* parent = nullptr);
    ~StoreController() override;

    [[nodiscard]] AppListModel* catalogModel() { return &m_model; }
    [[nodiscard]] bool loadingCatalog() const { return m_loadingCatalog; }
    [[nodiscard]] bool checkingUpdates() const { return m_checkingUpdates; }
    [[nodiscard]] bool syncingRemoteMetadata() const { return m_syncingRemoteMetadata || m_syncingLinyapsCli; }
    [[nodiscard]] bool flatpakAvailable() const { return m_snapshot.flatpakAvailable; }
    [[nodiscard]] bool linyapsAvailable() const { return m_snapshot.linyapsAvailable; }

    [[nodiscard]] int totalAppCount() const { return m_model.allApps().size(); }
    [[nodiscard]] int flatpakAppCount() const { return m_flatpakAppCount; }
    [[nodiscard]] int linyapsAppCount() const { return m_linyapsAppCount; }
    [[nodiscard]] int dualSourceAppCount() const { return m_dualSourceAppCount; }
    [[nodiscard]] int nadiAppCount() const { return m_nadiAppCount; }
    [[nodiscard]] int installedCount() const { return m_installedCount; }
    [[nodiscard]] int updateCount() const { return m_updateCount; }
    [[nodiscard]] bool hasNadiRemote() const;

    [[nodiscard]] QVariantList tasksVariant() const;
    [[nodiscard]] int activeTaskCount() const;
    [[nodiscard]] QVariantMap currentTaskVariant() const;

    [[nodiscard]] QVariantList flatpakRemotesVariant() const;
    [[nodiscard]] QVariantList linyapsReposVariant() const;
    [[nodiscard]] QString lastBannerMessage() const { return m_lastBannerMessage; }

    void setChineseUi(bool zh);

    Q_INVOKABLE void initialize();
    Q_INVOKABLE void refreshCatalog(bool forceRemote = false);
    Q_INVOKABLE void checkUpdates();

    Q_INVOKABLE [[nodiscard]] QVariantMap appDetails(const QString& canonicalKey) const;
    Q_INVOKABLE [[nodiscard]] QVariantList categoryList() const;
    Q_INVOKABLE [[nodiscard]] QVariantList installedOfferRows(const QString& sourceFilter = QStringLiteral("all"), const QString& query = QString()) const;
    Q_INVOKABLE [[nodiscard]] QVariantList updateOfferRows() const;
    Q_INVOKABLE [[nodiscard]] QVariantMap taskForSourceKey(const QString& sourceKey) const;

    Q_INVOKABLE QString installOffer(const QString& backend, const QString& origin, const QString& appId, const QString& appName, const QString& installation = {});
    Q_INVOKABLE QString uninstallOffer(const QString& backend, const QString& origin, const QString& appId, const QString& appName, const QString& installation = {});
    Q_INVOKABLE QString updateOffer(const QString& backend, const QString& origin, const QString& appId, const QString& appName, const QString& installation = {});
    Q_INVOKABLE void updateAll();
    Q_INVOKABLE bool launchOffer(const QString& backend, const QString& appId, const QString& installation = {});
    Q_INVOKABLE bool installLocalPackage(const QString& filePath);

    Q_INVOKABLE void cancelTask(const QString& taskId);
    Q_INVOKABLE void clearFinishedTasks();

    Q_INVOKABLE void pruneUnused();
    Q_INVOKABLE void refreshMetadata();

    Q_INVOKABLE void addFlatpakRemote(const QString& name, const QString& url, bool userScope);
    Q_INVOKABLE void removeFlatpakRemote(const QString& name, bool userScope);
    Q_INVOKABLE void addLinyapsRepo(const QString& name, const QString& url);
    Q_INVOKABLE void removeLinyapsRepo(const QString& name);

    Q_INVOKABLE void inspectPermissions(const QString& backend, const QString& appId);
    Q_INVOKABLE void openExternalUrl(const QString& url);
    Q_INVOKABLE [[nodiscard]] QVariantMap dumpDiagnostics() const;

signals:
    void loadingStateChanged();
    void catalogStatsChanged();
    void catalogUpdated();
    void tasksChanged();
    void reposChanged();
    void bannerChanged();
    void taskFinished(const QString& taskId, bool success, const QString& message);
    void permissionsLoaded(const QString& backend, const QString& appId, const QString& permissionsText);

private:
    static CatalogSnapshot collectLocalCatalog(const QString& cacheFilePath);
    void applySnapshot(CatalogSnapshot snapshot);
    void rebuildAggregatedCatalog();

    void fetchLinyapsCliSearch();
    void fetchLinyapsStoreMetadata(bool forceRemote);
    void fetchLinyapsSearchPage(int pageNo, QVector<LinyapsCatalogEntry> accumulated, const QVector<LinyapsCatalogEntry>& welcomeRecords);
    void saveLinyapsStoreCache(const QVector<LinyapsCatalogEntry>& records) const;

    QString enqueueTask(StoreTask task, const QString& program, const QStringList& args);
    void startNextTask();
    void finishActiveTask(int exitCode, QProcess::ExitStatus status);
    void refreshStateAfterMutation(const QString& completedAction);
    void setBanner(const QString& text);

    struct QueuedCommand {
        StoreTask task;
        QString program;
        QStringList args;
    };

    AppListModel m_model;
    QNetworkAccessManager m_nam;
    CatalogSnapshot m_snapshot;

    QVector<QueuedCommand> m_tasks;
    int m_runningTaskIndex = -1;
    QProcess* m_activeProcess = nullptr;
    QString m_activeLineBuffer;
    int m_nextTaskSeq = 1;

    bool m_loadingCatalog = false;
    bool m_checkingUpdates = false;
    bool m_syncingRemoteMetadata = false;
    bool m_syncingLinyapsCli = false;
    bool m_chineseUi = true;
    bool m_initialized = false;

    int m_flatpakAppCount = 0;
    int m_linyapsAppCount = 0;
    int m_dualSourceAppCount = 0;
    int m_nadiAppCount = 0;
    int m_installedCount = 0;
    int m_updateCount = 0;
    QString m_lastBannerMessage;
};

} // namespace nadi::play
