#pragma once

#include <QAbstractListModel>
#include <QPair>
#include <QString>
#include <QVariantList>
#include <QVariantMap>
#include <QVector>

namespace veyra::archive {

struct ArchiveEntry {
    QString path;
    QString name;
    QString parentDir;
    bool isDir = false;
    qint64 size = 0;
    qint64 packedSize = 0;
    QString modifiedText;
    bool encrypted = false;
    QString method;
    QString crc;
};

class ArchiveModel : public QAbstractListModel {
    Q_OBJECT

    Q_PROPERTY(QString currentSubPath READ currentSubPath NOTIFY navigationChanged)
    Q_PROPERTY(QString filterText READ filterText WRITE setFilterText NOTIFY filterChanged)
    Q_PROPERTY(QString sortField READ sortField WRITE setSortField NOTIFY sortChanged)
    Q_PROPERTY(bool sortAscending READ sortAscending WRITE setSortAscending NOTIFY sortChanged)
    Q_PROPERTY(int visibleCount READ visibleCount NOTIFY modelChanged)
    Q_PROPERTY(int totalFileCount READ totalFileCount NOTIFY modelChanged)
    Q_PROPERTY(int totalFolderCount READ totalFolderCount NOTIFY modelChanged)
    Q_PROPERTY(qint64 totalUncompressedSize READ totalUncompressedSize NOTIFY modelChanged)
    Q_PROPERTY(qint64 totalPackedSize READ totalPackedSize NOTIFY modelChanged)
    Q_PROPERTY(QVariantList breadcrumbs READ breadcrumbs NOTIFY navigationChanged)
    Q_PROPERTY(bool canGoUp READ canGoUp NOTIFY navigationChanged)

public:
    enum Roles {
        NameRole = Qt::UserRole + 1,
        PathRole,
        ParentDirRole,
        IsDirRole,
        SizeRole,
        SizeTextRole,
        PackedSizeRole,
        PackedSizeTextRole,
        ModifiedTextRole,
        EncryptedRole,
        MethodRole,
        CrcRole,
        IconNameRole,
        IconCategoryRole,
    };

    explicit ArchiveModel(QObject* parent = nullptr);

    [[nodiscard]] int rowCount(const QModelIndex& parent = QModelIndex()) const override;
    [[nodiscard]] QVariant data(const QModelIndex& index, int role = Qt::DisplayRole) const override;
    [[nodiscard]] QHash<int, QByteArray> roleNames() const override;

    [[nodiscard]] QString currentSubPath() const { return m_currentSubPath; }
    [[nodiscard]] QString filterText() const { return m_filterText; }
    [[nodiscard]] QString sortField() const { return m_sortField; }
    [[nodiscard]] bool sortAscending() const { return m_sortAscending; }
    [[nodiscard]] int visibleCount() const { return m_visibleEntries.size(); }
    [[nodiscard]] int totalFileCount() const { return m_totalFileCount; }
    [[nodiscard]] int totalFolderCount() const { return m_totalFolderCount; }
    [[nodiscard]] qint64 totalUncompressedSize() const { return m_totalUncompressedSize; }
    [[nodiscard]] qint64 totalPackedSize() const { return m_totalPackedSize; }
    [[nodiscard]] QVariantList breadcrumbs() const;
    [[nodiscard]] bool canGoUp() const { return !m_currentSubPath.isEmpty(); }

    void setEntries(QVector<ArchiveEntry> entries);
    void clear();

    void setFilterText(const QString& text);
    void setSortField(const QString& field);
    void setSortAscending(bool ascending);

    Q_INVOKABLE void enterFolder(const QString& subPath);
    Q_INVOKABLE void goUp();
    Q_INVOKABLE void navigateBreadcrumb(const QString& subPath);
    Q_INVOKABLE void cycleSortField();
    [[nodiscard]] Q_INVOKABLE QVariantMap entryAt(int row) const;
    [[nodiscard]] Q_INVOKABLE int indexOfPath(const QString& path) const;

    [[nodiscard]] static QString sanitizeRelativePath(const QString& raw);
    [[nodiscard]] static QString formatBytes(qint64 bytes);
    [[nodiscard]] static QPair<QString, QString> iconSpecForEntry(const QString& name, bool isDir);

signals:
    void navigationChanged();
    void filterChanged();
    void sortChanged();
    void modelChanged();

private:
    void rebuildVisible();

    QVector<ArchiveEntry> m_allEntries;
    QVector<ArchiveEntry> m_visibleEntries;
    QString m_currentSubPath;
    QString m_filterText;
    QString m_sortField = QStringLiteral("name");
    bool m_sortAscending = true;
    int m_totalFileCount = 0;
    int m_totalFolderCount = 0;
    qint64 m_totalUncompressedSize = 0;
    qint64 m_totalPackedSize = 0;
};

} // namespace veyra::archive
