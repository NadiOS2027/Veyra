#pragma once

#include "store_types.hpp"

#include <QAbstractListModel>
#include <QHash>
#include <QString>
#include <QVariantList>
#include <QVariantMap>
#include <QVector>

namespace nadi::play {

class AppListModel : public QAbstractListModel {
    Q_OBJECT

    Q_PROPERTY(int count READ rowCount NOTIFY countChanged)
    Q_PROPERTY(QString viewMode READ viewMode WRITE setViewMode NOTIFY filterChanged)
    Q_PROPERTY(QString searchQuery READ searchQuery WRITE setSearchQuery NOTIFY filterChanged)
    Q_PROPERTY(QString categoryFilter READ categoryFilter WRITE setCategoryFilter NOTIFY filterChanged)
    Q_PROPERTY(QString sourceFilter READ sourceFilter WRITE setSourceFilter NOTIFY filterChanged)
    Q_PROPERTY(QString sortMode READ sortMode WRITE setSortMode NOTIFY filterChanged)
    Q_PROPERTY(bool chineseUi READ chineseUi WRITE setChineseUi NOTIFY filterChanged)

public:
    enum Roles {
        CanonicalKeyRole = Qt::UserRole + 1,
        NameRole,
        SummaryRole,
        DeveloperRole,
        IconSourceRole,
        FallbackIconNameRole,
        CategoriesRole,
        IsInstalledRole,
        HasUpdateRole,
        HasFlatpakRole,
        HasLinyapsRole,
        IsMultiSourceRole,
        OfferCountRole,
        PrimaryOriginLabelRole,
        PrimaryVersionRole,
        PrimarySizeTextRole,
        PrimaryBackendRole,
        PrimaryOriginRole,
        PrimaryAppIdRole,
        PopularityScoreRole,
        NadiOptimizedRole,
        NadiTagsRole,
        NadiNoteRole,
    };

    explicit AppListModel(QObject* parent = nullptr);

    [[nodiscard]] int rowCount(const QModelIndex& parent = QModelIndex()) const override;
    [[nodiscard]] QVariant data(const QModelIndex& index, int role = Qt::DisplayRole) const override;
    [[nodiscard]] QHash<int, QByteArray> roleNames() const override;

    void setApps(QVector<StoreApp> apps);
    [[nodiscard]] const QVector<StoreApp>& allApps() const { return m_apps; }
    [[nodiscard]] const StoreApp* findByKey(const QString& canonicalKey) const;

    [[nodiscard]] QString viewMode() const { return m_viewMode; }
    void setViewMode(const QString& mode);

    [[nodiscard]] QString searchQuery() const { return m_searchQuery; }
    void setSearchQuery(const QString& query);

    [[nodiscard]] QString categoryFilter() const { return m_categoryFilter; }
    void setCategoryFilter(const QString& category);

    [[nodiscard]] QString sourceFilter() const { return m_sourceFilter; }
    void setSourceFilter(const QString& source);

    [[nodiscard]] QString sortMode() const { return m_sortMode; }
    void setSortMode(const QString& mode);

    [[nodiscard]] bool chineseUi() const { return m_chineseUi; }
    void setChineseUi(bool zh);

    Q_INVOKABLE [[nodiscard]] QVariantMap itemAt(int row) const;
    Q_INVOKABLE [[nodiscard]] QVariantList querySubset(
        const QString& sourceFilter,
        const QString& categoryFilter,
        bool onlyInstalled,
        bool onlyUpdates,
        int limit) const;

signals:
    void countChanged();
    void filterChanged();

private:
    void rebuildVisibleIndices();
    [[nodiscard]] QVariantMap appSummaryMap(const StoreApp& app) const;

    QVector<StoreApp> m_apps;
    QHash<QString, int> m_indexByKey;
    QVector<int> m_visibleIndices;

    QString m_viewMode = QStringLiteral("catalog"); // catalog | installed | updates
    QString m_searchQuery;
    QString m_categoryFilter = QStringLiteral("all");
    QString m_sourceFilter = QStringLiteral("all");   // all | flatpak | linyaps | dual
    QString m_sortMode = QStringLiteral("popular");   // popular | name | updates
    bool m_chineseUi = true;
};

} // namespace nadi::play
