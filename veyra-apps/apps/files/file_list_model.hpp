#pragma once

#include <QAbstractListModel>
#include <QFileSystemWatcher>
#include <QMimeDatabase>
#include <QPair>
#include <QString>
#include <QVector>

class QFileInfo;

namespace veyra::files {

struct FileEntry {
    QString name;
    QString path;
    bool isDir = false;
    bool isSymlink = false;
    qint64 size = 0;
    QString sizeText;
    qint64 modifiedMs = 0;
    QString modifiedText;
    QString mimeType;
    QString iconName;
    QString iconCategory;
    QString permissionsText;
};

class FileListModel : public QAbstractListModel {
    Q_OBJECT

    Q_PROPERTY(QString directory READ directory NOTIFY directoryChanged)
    Q_PROPERTY(bool showHidden READ showHidden WRITE setShowHidden NOTIFY filterChanged)
    Q_PROPERTY(QString filterText READ filterText WRITE setFilterText NOTIFY filterChanged)
    Q_PROPERTY(QString sortField READ sortField WRITE setSortField NOTIFY sortChanged)
    Q_PROPERTY(bool sortAscending READ sortAscending WRITE setSortAscending NOTIFY sortChanged)
    Q_PROPERTY(QStringList nameFilters READ nameFilters WRITE setNameFilters NOTIFY filterChanged)
    Q_PROPERTY(bool directoriesOnly READ directoriesOnly WRITE setDirectoriesOnly NOTIFY filterChanged)
    Q_PROPERTY(int totalCount READ totalCount NOTIFY modelChanged)
    Q_PROPERTY(int visibleCount READ visibleCount NOTIFY modelChanged)

public:
    enum Roles {
        NameRole = Qt::UserRole + 1,
        PathRole,
        IsDirRole,
        IsSymlinkRole,
        SizeRole,
        SizeTextRole,
        ModifiedMsRole,
        ModifiedTextRole,
        MimeTypeRole,
        IconNameRole,
        IconCategoryRole,
        PermissionsTextRole,
    };

    explicit FileListModel(QObject* parent = nullptr);

    [[nodiscard]] int rowCount(const QModelIndex& parent = QModelIndex()) const override;
    [[nodiscard]] QVariant data(const QModelIndex& index, int role = Qt::DisplayRole) const override;
    [[nodiscard]] QHash<int, QByteArray> roleNames() const override;

    [[nodiscard]] QString directory() const { return m_directory; }
    [[nodiscard]] bool showHidden() const { return m_showHidden; }
    [[nodiscard]] QString filterText() const { return m_filterText; }
    [[nodiscard]] QString sortField() const { return m_sortField; }
    [[nodiscard]] bool sortAscending() const { return m_sortAscending; }
    [[nodiscard]] QStringList nameFilters() const { return m_nameFilters; }
    [[nodiscard]] bool directoriesOnly() const { return m_directoriesOnly; }
    [[nodiscard]] int totalCount() const { return m_allEntries.size(); }
    [[nodiscard]] int visibleCount() const { return m_visibleEntries.size(); }

    void setDirectory(const QString& dir);
    void setShowHidden(bool show);
    void setFilterText(const QString& text);
    void setSortField(const QString& field);
    void setSortAscending(bool ascending);
    void setNameFilters(const QStringList& filters);
    void setDirectoriesOnly(bool dirsOnly);
    Q_INVOKABLE void reload();
    [[nodiscard]] Q_INVOKABLE int indexOfPath(const QString& path) const;
    [[nodiscard]] Q_INVOKABLE QVariantMap entryAt(int row) const;
    [[nodiscard]] static QString formatSize(qint64 bytes, bool isDir);
    [[nodiscard]] static QPair<QString, QString> iconSpecForEntry(const QFileInfo& info, const QString& mimeName);

signals:
    void directoryChanged();
    void filterChanged();
    void sortChanged();
    void modelChanged();

private:
    static QString permissionsString(const QFileInfo& info);
    void rebuildVisible();

    QString m_directory;
    bool m_showHidden = false;
    QString m_filterText;
    QString m_sortField = QStringLiteral("name");
    bool m_sortAscending = true;
    QStringList m_nameFilters;
    bool m_directoriesOnly = false;
    QMimeDatabase m_mimeDb;
    QFileSystemWatcher m_watcher;
    QVector<FileEntry> m_allEntries;
    QVector<FileEntry> m_visibleEntries;
};

} // namespace veyra::files
