#pragma once

#include "archive_model.hpp"

#include <QProcess>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QTimer>

#include <memory>

namespace veyra::archive {

enum class ArchiveKind {
    SevenZip,
    Tar,
    Rar,
    SingleZstd,
    Unknown,
};

class ArchiveController : public QObject {
    Q_OBJECT

    Q_PROPERTY(veyra::archive::ArchiveModel* model READ model CONSTANT)
    Q_PROPERTY(QString startupMode READ startupMode NOTIFY startupModeChanged)
    Q_PROPERTY(QString currentArchivePath READ currentArchivePath NOTIFY archiveChanged)
    Q_PROPERTY(QString currentArchiveName READ currentArchiveName NOTIFY archiveChanged)
    Q_PROPERTY(QString currentArchiveDir READ currentArchiveDir NOTIFY archiveChanged)
    Q_PROPERTY(QString archiveFormatLabel READ archiveFormatLabel NOTIFY archiveChanged)
    Q_PROPERTY(bool isWritable READ isWritable NOTIFY archiveChanged)
    Q_PROPERTY(bool isEncrypted READ isEncrypted NOTIFY archiveChanged)
    Q_PROPERTY(QString compressionRatioText READ compressionRatioText NOTIFY archiveChanged)
    Q_PROPERTY(QString totalUncompressedText READ totalUncompressedText NOTIFY archiveChanged)
    Q_PROPERTY(QString totalPackedText READ totalPackedText NOTIFY archiveChanged)

    Q_PROPERTY(bool busy READ busy NOTIFY busyChanged)
    Q_PROPERTY(int progress READ progress NOTIFY progressChanged)
    Q_PROPERTY(QString operationTitle READ operationTitle NOTIFY statusChanged)
    Q_PROPERTY(QString operationDetail READ operationDetail NOTIFY statusChanged)
    Q_PROPERTY(QString statusMessage READ statusMessage NOTIFY statusChanged)
    Q_PROPERTY(QString lastError READ lastError NOTIFY errorChanged)
    Q_PROPERTY(bool passwordRequired READ passwordRequired NOTIFY passwordStateChanged)
    Q_PROPERTY(QString passwordPromptReason READ passwordPromptReason NOTIFY passwordStateChanged)

    Q_PROPERTY(QStringList compressSources READ compressSources NOTIFY compressSourcesChanged)
    Q_PROPERTY(QString lastOutputPath READ lastOutputPath NOTIFY archiveChanged)
    Q_PROPERTY(bool autoCloseOnDone READ autoCloseOnDone WRITE setAutoCloseOnDone NOTIFY startupModeChanged)

public:
    explicit ArchiveController(QObject* parent = nullptr);
    ~ArchiveController() override;

    [[nodiscard]] ArchiveModel* model() { return &m_model; }
    [[nodiscard]] QString startupMode() const { return m_startupMode; }
    [[nodiscard]] QString currentArchivePath() const { return m_currentArchivePath; }
    [[nodiscard]] QString currentArchiveName() const;
    [[nodiscard]] QString currentArchiveDir() const;
    [[nodiscard]] QString archiveFormatLabel() const { return formatLabelForPath(m_currentArchivePath); }
    [[nodiscard]] bool isWritable() const { return isWritableArchivePath(m_currentArchivePath); }
    [[nodiscard]] bool isEncrypted() const { return m_isEncrypted; }
    [[nodiscard]] QString compressionRatioText() const;
    [[nodiscard]] QString totalUncompressedText() const;
    [[nodiscard]] QString totalPackedText() const;

    [[nodiscard]] bool busy() const { return m_busy; }
    [[nodiscard]] int progress() const { return m_progress; }
    [[nodiscard]] QString operationTitle() const { return m_operationTitle; }
    [[nodiscard]] QString operationDetail() const { return m_operationDetail; }
    [[nodiscard]] QString statusMessage() const { return m_statusMessage; }
    [[nodiscard]] QString lastError() const { return m_lastError; }
    [[nodiscard]] bool passwordRequired() const { return m_passwordRequired; }
    [[nodiscard]] QString passwordPromptReason() const { return m_passwordPromptReason; }

    [[nodiscard]] QStringList compressSources() const { return m_compressSources; }
    [[nodiscard]] QString lastOutputPath() const { return m_lastOutputPath; }
    [[nodiscard]] bool autoCloseOnDone() const { return m_autoCloseOnDone; }

    void setStartupMode(const QString& mode);
    void setAutoCloseOnDone(bool autoClose);

    Q_INVOKABLE void openArchive(const QString& path, const QString& password = {});
    Q_INVOKABLE void submitPassword(const QString& password);
    Q_INVOKABLE void dismissPasswordPrompt();
    Q_INVOKABLE void extractArchive(
        const QString& archivePath,
        const QString& destDir,
        bool smartSubfolder,
        const QString& overwriteMode,
        bool openAfter,
        const QString& password = {},
        const QStringList& selectedEntries = {});
    Q_INVOKABLE void createArchive(
        const QStringList& sourcePaths,
        const QString& destDir,
        const QString& archiveName,
        const QString& format,
        int levelIndex,
        const QString& password = {},
        bool encryptHeaders = false);
    Q_INVOKABLE void addFilesToOpenArchive(const QStringList& paths);
    Q_INVOKABLE void deleteEntriesFromOpenArchive(const QStringList& entryPaths);
    Q_INVOKABLE void testArchiveIntegrity(const QString& password = {});
    Q_INVOKABLE void previewEntry(const QString& entryPath);
    Q_INVOKABLE void revealPathInFiles(const QString& path);

    Q_INVOKABLE void setCompressSources(const QStringList& paths);
    Q_INVOKABLE void addCompressSources(const QStringList& paths);
    Q_INVOKABLE void removeCompressSourceAt(int index);
    [[nodiscard]] Q_INVOKABLE QString suggestedArchiveNameForSources() const;
    [[nodiscard]] Q_INVOKABLE QString suggestedOutputDirForSources() const;
    [[nodiscard]] Q_INVOKABLE QString ensureArchiveExtension(const QString& name, const QString& format) const;
    [[nodiscard]] Q_INVOKABLE QString stemNameForPath(const QString& path) const { return archiveStemName(path); }
    [[nodiscard]] Q_INVOKABLE bool checkArchiveFile(const QString& path) const { return isArchiveFile(path); }
    [[nodiscard]] Q_INVOKABLE QVariantMap sourceItemInfo(const QString& path) const;
    Q_INVOKABLE void cancelOperation();
    Q_INVOKABLE void clearError();
    Q_INVOKABLE void switchToBrowseMode();
    Q_INVOKABLE void switchToCompressMode();
    [[nodiscard]] Q_INVOKABLE int currentModifiers() const;

    // Pure helpers (unit-tested)
    [[nodiscard]] static bool isArchiveFile(const QString& path);
    [[nodiscard]] static QString archiveStemName(const QString& path);
    [[nodiscard]] static ArchiveKind detectArchiveKind(const QString& path);
    [[nodiscard]] static QString formatLabelForPath(const QString& path);
    [[nodiscard]] static bool isWritableArchivePath(const QString& path);
    [[nodiscard]] static QVector<ArchiveEntry> parse7zSltOutput(const QString& output, bool* anyEncryptedOut = nullptr);
    [[nodiscard]] static QVector<ArchiveEntry> parseBsdtarListOutput(const QString& output);
    [[nodiscard]] static QVector<ArchiveEntry> parseLsarJsonOutput(const QByteArray& jsonBytes, bool* anyEncryptedOut = nullptr);
    [[nodiscard]] static int parse7zProgressChunk(const QString& chunk);
    [[nodiscard]] static QString findBackendExecutable(const QString& name);

signals:
    void startupModeChanged();
    void archiveChanged();
    void busyChanged();
    void progressChanged();
    void statusChanged();
    void errorChanged();
    void passwordStateChanged();
    void passwordRequested(const QString& reason);
    void operationSucceeded(const QString& kind, const QString& outputPath);
    void operationFailed(const QString& message);
    void compressSourcesChanged();
    void requestCloseWindow();

private:
    enum class PendingOp {
        None,
        List,
        Extract,
        Create,
        Add,
        Delete,
        Test,
        Preview,
    };

    void startProcess(
        PendingOp op,
        const QString& program,
        const QStringList& args,
        const QString& title,
        const QString& detail,
        bool expectPercentage = false,
        const QProcessEnvironment& envOverride = QProcessEnvironment());

    void handleProcessFinished(int exitCode, QProcess::ExitStatus exitStatus);
    void handleProcessError(QProcess::ProcessError error);
    void finalizeSmartExtract(const QString& archivePath, const QString& destDir, const QString& overwriteMode, bool openAfter);
    void setBusyState(bool busy, int progress, const QString& title = {}, const QString& detail = {});
    void setStatus(const QString& msg);
    void setError(const QString& err);
    void clearPasswordPrompt();
    void triggerPasswordPrompt(const QString& reason);

    static QString uniqueDestinationPath(const QString& destDir, const QString& baseName, bool isDir);
    static bool movePathWithPolicy(const QString& srcPath, const QString& dstPath, const QString& overwriteMode, QString* errOut);
    static bool looksLikePasswordError(const QString& text);
    static bool applyFormatExtension(const QString& rawName, const QString& format, QString* outName);

    ArchiveModel m_model;
    QString m_startupMode = QStringLiteral("browse");
    QString m_currentArchivePath;
    QString m_sessionPassword;
    bool m_isEncrypted = false;

    bool m_busy = false;
    int m_progress = -1;
    QString m_operationTitle;
    QString m_operationDetail;
    QString m_statusMessage;
    QString m_lastError;
    bool m_passwordRequired = false;
    QString m_passwordPromptReason;

    QStringList m_compressSources;
    QString m_lastOutputPath;
    bool m_autoCloseOnDone = false;

    QProcess* m_proc = nullptr;
    PendingOp m_activeOp = PendingOp::None;
    bool m_canceled = false;
    bool m_expectPercentage = false;
    bool m_triedLsarFallback = false;
    QByteArray m_stdoutBuf;
    QByteArray m_stderrBuf;

    // Context for retry / post-processing
    PendingOp m_retryOp = PendingOp::None;
    QString m_pendingArchivePath;
    QString m_pendingDestDir;
    bool m_pendingSmartSubfolder = true;
    QString m_pendingOverwriteMode = QStringLiteral("overwrite");
    bool m_pendingOpenAfter = false;
    QStringList m_pendingSelectedEntries;
    QString m_pendingPreviewEntry;
    std::unique_ptr<QTemporaryDir> m_extractStagingDir;
    std::unique_ptr<QTemporaryDir> m_previewDir;
};

} // namespace veyra::archive
