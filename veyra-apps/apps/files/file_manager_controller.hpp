#pragma once

#include "file_list_model.hpp"
#include "files_compositor_ipc.hpp"

#include <QFileSystemWatcher>
#include <QMimeType>
#include <QObject>
#include <QStorageInfo>
#include <QString>
#include <QStringList>
#include <QTimer>
#include <QVariantList>
#include <QVariantMap>

namespace veyra::files {

class FileManagerController : public QObject {
    Q_OBJECT

    Q_PROPERTY(veyra::files::FileListModel* model READ model CONSTANT)
    Q_PROPERTY(QString currentPath READ currentPath NOTIFY currentPathChanged)
    Q_PROPERTY(bool canGoBack READ canGoBack NOTIFY historyChanged)
    Q_PROPERTY(bool canGoForward READ canGoForward NOTIFY historyChanged)
    Q_PROPERTY(bool canGoUp READ canGoUp NOTIFY currentPathChanged)
    Q_PROPERTY(QVariantList breadcrumbs READ breadcrumbs NOTIFY currentPathChanged)
    Q_PROPERTY(QVariantList places READ places CONSTANT)
    Q_PROPERTY(QVariantList pinnedPlaces READ pinnedPlaces NOTIFY pinnedPlacesChanged)
    Q_PROPERTY(QVariantList recommendedPlaces READ recommendedPlaces NOTIFY pinnedPlacesChanged)
    Q_PROPERTY(QVariantList removableDevices READ removableDevices NOTIFY removableDevicesChanged)
    Q_PROPERTY(QString trashPath READ trashPath CONSTANT)
    Q_PROPERTY(bool isInTrash READ isInTrash NOTIFY currentPathChanged)
    Q_PROPERTY(bool isTrashRoot READ isTrashRoot NOTIFY currentPathChanged)
    Q_PROPERTY(int trashItemCount READ trashItemCount NOTIFY trashChanged)
    Q_PROPERTY(QVariantMap storageInfo READ storageInfo NOTIFY currentPathChanged)
    Q_PROPERTY(QString selectedPath READ selectedPath WRITE setSelectedPath NOTIFY selectionChanged)
    Q_PROPERTY(QVariantMap selectedInfo READ selectedInfo NOTIFY selectionChanged)
    Q_PROPERTY(bool hasClipboardItem READ hasClipboardItem NOTIFY clipboardChanged)
    Q_PROPERTY(bool clipboardIsCut READ clipboardIsCut NOTIFY clipboardChanged)
    Q_PROPERTY(QString clipboardPath READ clipboardPath NOTIFY clipboardChanged)
    Q_PROPERTY(QStringList clipboardPaths READ clipboardPaths NOTIFY clipboardChanged)
    Q_PROPERTY(QString statusMessage READ statusMessage NOTIFY statusChanged)
    Q_PROPERTY(QString lastError READ lastError NOTIFY errorChanged)
    Q_PROPERTY(bool gridView READ gridView WRITE setGridView NOTIFY gridViewChanged)
    Q_PROPERTY(QString viewMode READ viewMode WRITE setViewMode NOTIFY viewModeChanged)
    Q_PROPERTY(bool floatingMode READ floatingMode NOTIFY floatingModeChanged)

public:
    explicit FileManagerController(QObject* parent = nullptr);

    [[nodiscard]] FileListModel* model() { return &m_model; }
    [[nodiscard]] QString currentPath() const { return m_model.directory(); }
    [[nodiscard]] bool canGoBack() const { return m_historyIndex > 0; }
    [[nodiscard]] bool canGoForward() const { return m_historyIndex >= 0 && m_historyIndex + 1 < m_history.size(); }
    [[nodiscard]] bool canGoUp() const;
    [[nodiscard]] QVariantList breadcrumbs() const;
    [[nodiscard]] QVariantList places() const;
    [[nodiscard]] QVariantList pinnedPlaces() const;
    [[nodiscard]] QVariantList recommendedPlaces() const;
    [[nodiscard]] QVariantList removableDevices() const;
    [[nodiscard]] QString trashPath() const { return trashFilesDir(); }
    [[nodiscard]] bool isInTrash() const;
    [[nodiscard]] bool isTrashRoot() const;
    [[nodiscard]] int trashItemCount() const { return m_trashItemCount; }
    [[nodiscard]] QVariantMap storageInfo() const;
    [[nodiscard]] QString selectedPath() const { return m_selectedPath; }
    [[nodiscard]] QVariantMap selectedInfo() const;
    [[nodiscard]] bool hasClipboardItem() const { return !m_clipboardPaths.isEmpty(); }
    [[nodiscard]] bool clipboardIsCut() const { return m_clipboardCut; }
    [[nodiscard]] QString clipboardPath() const { return m_clipboardPaths.isEmpty() ? QString() : m_clipboardPaths.first(); }
    [[nodiscard]] QStringList clipboardPaths() const { return m_clipboardPaths; }
    [[nodiscard]] QString statusMessage() const { return m_statusMessage; }
    [[nodiscard]] QString lastError() const { return m_lastError; }
    [[nodiscard]] bool gridView() const { return m_viewMode == QLatin1String("grid"); }
    [[nodiscard]] QString viewMode() const { return m_viewMode; }
    [[nodiscard]] bool floatingMode() const { return m_floatingMode; }

    void enableCompositorSync();

    void setSelectedPath(const QString& path);
    void setGridView(bool grid);
    void setViewMode(const QString& mode);
    void setDefaultApps(const QVariantMap& defaultApps);
    void setDefaultTerminal(const QString& terminalCmd);

    Q_INVOKABLE bool navigateTo(const QString& rawPath);
    Q_INVOKABLE bool goBack();
    Q_INVOKABLE bool goForward();
    Q_INVOKABLE bool goUp();
    Q_INVOKABLE void refresh();
    Q_INVOKABLE void cycleSortField();

    Q_INVOKABLE bool createFolder(const QString& name);
    Q_INVOKABLE bool renameItem(const QString& oldPath, const QString& newName);
    Q_INVOKABLE void copyItem(const QString& path);
    Q_INVOKABLE void cutItem(const QString& path);
    Q_INVOKABLE void copyItems(const QStringList& paths);
    Q_INVOKABLE void cutItems(const QStringList& paths);
    Q_INVOKABLE void clearClipboard();
    Q_INVOKABLE bool pasteHere();
    Q_INVOKABLE bool moveItemsToDirectory(const QStringList& sourcePaths, const QString& destDir);
    Q_INVOKABLE bool copyItemsToDirectory(const QStringList& sourcePaths, const QString& destDir);
    Q_INVOKABLE bool trashItem(const QString& path);
    Q_INVOKABLE bool trashItems(const QStringList& paths);
    Q_INVOKABLE bool deletePermanently(const QString& path);
    Q_INVOKABLE bool deleteItemsPermanently(const QStringList& paths);
    [[nodiscard]] Q_INVOKABLE bool isCtrlModifierActive() const;
    [[nodiscard]] Q_INVOKABLE int currentModifiers() const;
    Q_INVOKABLE bool openItem(const QString& path);
    Q_INVOKABLE bool openTerminalHere(const QString& terminalCmd);
    Q_INVOKABLE bool openTerminalAt(const QString& dirPath, const QString& terminalCmd);
    Q_INVOKABLE bool pinDirectory(const QString& path);
    Q_INVOKABLE bool unpinDirectory(const QString& path);
    Q_INVOKABLE bool movePinned(int fromIndex, int toIndex);
    Q_INVOKABLE bool isPinned(const QString& path) const;
    Q_INVOKABLE void copyPathToClipboard(const QString& path);
    Q_INVOKABLE void revealTarget(const QString& path);
    [[nodiscard]] Q_INVOKABLE QString thumbnailUrl(
        const QString& path,
        qint64 modifiedMs,
        const QString& iconCategory,
        int maxPx = 256) const;
    [[nodiscard]] Q_INVOKABLE QString readTextPreview(const QString& path, int maxBytes = 8192) const;
    Q_INVOKABLE bool openOrMountDevice(const QString& objectPath, const QString& mountPath);
    Q_INVOKABLE bool ejectDevice(const QString& objectPath, const QString& mountPath);
    Q_INVOKABLE void refreshRemovableDevices();

    Q_INVOKABLE bool openTrash();
    Q_INVOKABLE bool restoreTrashItems(const QStringList& paths);
    Q_INVOKABLE bool emptyTrash();
    [[nodiscard]] Q_INVOKABLE QVariantMap trashItemMeta(const QString& path) const;

    [[nodiscard]] Q_INVOKABLE bool isArchiveFile(const QString& path) const;
    [[nodiscard]] Q_INVOKABLE QString archiveStemName(const QString& path) const;
    Q_INVOKABLE bool compressItems(const QStringList& paths);
    Q_INVOKABLE bool extractArchiveHere(const QString& path, bool smartSubfolder);
    Q_INVOKABLE bool extractArchiveTo(const QString& path);
    Q_INVOKABLE bool openInArchiveManager(const QString& path);

    [[nodiscard]] Q_INVOKABLE QVariantList onlineLinkPeers() const;
    Q_INVOKABLE bool sendFilesToLinkPeer(const QString& peerId, const QStringList& paths);
    Q_INVOKABLE bool startExternalFileDrag(const QStringList& paths);
    Q_INVOKABLE bool openFilesWithAppId(const QString& appId, const QStringList& paths);

    [[nodiscard]] static QString decodeUdisksByteArray(const QByteArray& raw);
    [[nodiscard]] static QString resolveArchiveExecutable();
    [[nodiscard]] static QString trashBaseDir();
    [[nodiscard]] static QString trashFilesDir();
    [[nodiscard]] static QString trashInfoDir();
    [[nodiscard]] static QVariantMap parseTrashInfoFile(const QString& trashInfoPath, const QString& trashBase = {});

    [[nodiscard]] static QString resolveTerminalExecutable(const QString& configured);
    [[nodiscard]] static QString defaultAppCategoryForMime(const QMimeType& mime);
    [[nodiscard]] static QString findDesktopFile(const QString& desktopId);
    [[nodiscard]] static QString findDesktopFileForAppId(const QString& appId);
    [[nodiscard]] static QString resolveDefaultAppDesktopId(
        const QString& filePath,
        const QVariantMap& configuredDefaultApps);
    [[nodiscard]] static bool buildLaunchCommandForDesktopFile(
        const QString& desktopFilePath,
        const QString& targetFilePath,
        const QString& terminalCmd,
        QString* programOut,
        QStringList* argsOut,
        QString* workDirOut);
    [[nodiscard]] static bool buildLaunchCommandForDesktopFileMulti(
        const QString& desktopFilePath,
        const QStringList& targetFilePaths,
        const QString& terminalCmd,
        QString* programOut,
        QStringList* argsOut,
        QString* workDirOut);

signals:
    void currentPathChanged();
    void historyChanged();
    void selectionChanged();
    void clipboardChanged();
    void pinnedPlacesChanged();
    void removableDevicesChanged();
    void trashChanged();
    void statusChanged();
    void errorChanged();
    void gridViewChanged();
    void viewModeChanged();
    void floatingModeChanged();
    void activationRequested();
    void propertiesRequested(const QString& path);

private:
    static QString resolvePinsFilePath();
    static QStringList defaultStandardDirectories();
    static QVariantMap localizedPlaceEntry(const QString& absPath);
    static QString resolveDiskDisplayName(const QStorageInfo& vol);
    static QString formatStorageBytes(qint64 bytes);
    static QString uniqueDestinationPath(const QString& destDir, const QString& baseName, bool isDir);
    static bool copyRecursively(const QString& srcPath, const QString& dstPath, QString* errOut);
    bool transferItemsToDirectory(const QStringList& sourcePaths, const QString& destDir, bool move, QString* lastDstOut = nullptr);
    void storeClipboardItems(const QStringList& paths, bool isCut);
    void writeSystemFileClipboard(const QStringList& paths, bool isCut);
    bool parseSystemFileClipboard(QStringList* pathsOut, bool* isCutOut) const;
    void syncFromSystemClipboard();
    void loadPinnedDirectories();
    void savePinnedDirectories() const;
    void setupPlaceWatchers();
    void setupRemovableWatchers();
    void scheduleRemovableRefresh();
    void setupTrashWatcher();
    void refreshTrashCount();
    void syncStandardDirectories(bool emitIfChanged = true);
    [[nodiscard]] QStringList visiblePinnedPathList() const;
    void setStatus(const QString& msg);
    void setError(const QString& err);

    FileListModel m_model;
    QStringList m_history;
    int m_historyIndex = -1;
    QString m_selectedPath;
    QStringList m_clipboardPaths;
    bool m_clipboardCut = false;
    bool m_updatingClipboard = false;
    QStringList m_pinnedPaths;
    QStringList m_dismissedDefaults;
    QStringList m_lastVisiblePinnedPaths;
    QVariantList m_removableDevices;
    QString m_viewMode = QStringLiteral("list");
    QFileSystemWatcher m_placesWatcher;
    QFileSystemWatcher m_mediaWatcher;
    QFileSystemWatcher m_trashWatcher;
    QTimer m_removableRefreshTimer;
    int m_trashItemCount = 0;
    QVariantMap m_defaultApps;
    QString m_defaultTerminal = QStringLiteral("kitty");
    FilesCompositorIpc m_compositorIpc;
    bool m_floatingMode = false;
    QString m_statusMessage;
    QString m_lastError;
};

class FileChooserBridge : public QObject {
    Q_OBJECT

    Q_PROPERTY(QVariantMap request READ request CONSTANT)
    Q_PROPERTY(bool isSaveMode READ isSaveMode CONSTANT)
    Q_PROPERTY(bool isMultiple READ isMultiple CONSTANT)
    Q_PROPERTY(bool isDirectoryOnly READ isDirectoryOnly CONSTANT)
    Q_PROPERTY(QString dialogTitle READ dialogTitle CONSTANT)
    Q_PROPERTY(QString currentName READ currentName CONSTANT)
    Q_PROPERTY(QVariantList filterGroups READ filterGroups CONSTANT)

public:
    explicit FileChooserBridge(QVariantMap request, QObject* parent = nullptr);

    [[nodiscard]] QVariantMap request() const { return m_request; }
    [[nodiscard]] bool isSaveMode() const;
    [[nodiscard]] bool isMultiple() const;
    [[nodiscard]] bool isDirectoryOnly() const;
    [[nodiscard]] QString dialogTitle() const;
    [[nodiscard]] QString currentName() const;
    [[nodiscard]] QVariantList filterGroups() const;

    Q_INVOKABLE void accept(const QStringList& paths);
    Q_INVOKABLE void cancel();

private:
    QVariantMap m_request;
};

} // namespace veyra::files
