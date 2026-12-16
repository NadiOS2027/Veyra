#include "app_list_model.hpp"

#include <algorithm>

namespace nadi::play {

AppListModel::AppListModel(QObject* parent)
    : QAbstractListModel(parent) {}

int AppListModel::rowCount(const QModelIndex& parent) const {
    if (parent.isValid())
        return 0;
    return m_visibleIndices.size();
}

QVariant AppListModel::data(const QModelIndex& index, int role) const {
    if (!index.isValid() || index.row() < 0 || index.row() >= m_visibleIndices.size())
        return {};
    const StoreApp& app = m_apps.at(m_visibleIndices.at(index.row()));
    const int prefIdx = app.preferredOfferIndex(m_chineseUi);
    const SourceOffer* pref = prefIdx >= 0 ? &app.offers.at(prefIdx) : nullptr;

    switch (role) {
    case CanonicalKeyRole:
        return app.canonicalKey;
    case NameRole:
        return app.displayName(m_chineseUi);
    case SummaryRole:
        return app.displaySummary(m_chineseUi);
    case DeveloperRole:
        return app.developer;
    case IconSourceRole:
        return app.iconSource;
    case FallbackIconNameRole:
        return app.fallbackIconName;
    case CategoriesRole:
        return app.categories;
    case IsInstalledRole:
        return app.isInstalled();
    case HasUpdateRole:
        return app.hasUpdate();
    case HasFlatpakRole:
        return app.hasFlatpak();
    case HasLinyapsRole:
        return app.hasLinyaps();
    case IsMultiSourceRole:
        return app.isMultiSource();
    case OfferCountRole:
        return app.offers.size();
    case PrimaryOriginLabelRole:
        return pref ? pref->displayOriginLabel() : QString();
    case PrimaryVersionRole:
        return pref ? pref->effectiveVersion() : QString();
    case PrimarySizeTextRole:
        return pref ? pref->effectiveSizeText() : QString();
    case PrimaryBackendRole:
        return pref ? pref->backend : QString();
    case PrimaryOriginRole:
        return pref ? pref->origin : QString();
    case PrimaryAppIdRole:
        return pref ? pref->appId : QString();
    case PopularityScoreRole:
        return app.popularityScore;
    case NadiOptimizedRole:
        return app.isNadiOptimized();
    case NadiTagsRole:
        return app.nadiTags();
    case NadiNoteRole:
        return app.nadiNote();
    default:
        return {};
    }
}

QHash<int, QByteArray> AppListModel::roleNames() const {
    return {
        { CanonicalKeyRole, "canonicalKey" },
        { NameRole, "appName" },
        { SummaryRole, "appSummary" },
        { DeveloperRole, "developer" },
        { IconSourceRole, "iconSource" },
        { FallbackIconNameRole, "fallbackIconName" },
        { CategoriesRole, "categories" },
        { IsInstalledRole, "isInstalled" },
        { HasUpdateRole, "hasUpdate" },
        { HasFlatpakRole, "hasFlatpak" },
        { HasLinyapsRole, "hasLinyaps" },
        { IsMultiSourceRole, "isMultiSource" },
        { OfferCountRole, "offerCount" },
        { PrimaryOriginLabelRole, "primaryOriginLabel" },
        { PrimaryVersionRole, "primaryVersion" },
        { PrimarySizeTextRole, "primarySizeText" },
        { PrimaryBackendRole, "primaryBackend" },
        { PrimaryOriginRole, "primaryOrigin" },
        { PrimaryAppIdRole, "primaryAppId" },
        { PopularityScoreRole, "popularityScore" },
        { NadiOptimizedRole, "nadiOptimized" },
        { NadiTagsRole, "nadiTags" },
        { NadiNoteRole, "nadiNote" },
    };
}

void AppListModel::setApps(QVector<StoreApp> apps) {
    m_apps = std::move(apps);
    m_indexByKey.clear();
    m_indexByKey.reserve(m_apps.size());
    for (int i = 0; i < m_apps.size(); ++i)
        m_indexByKey.insert(m_apps.at(i).canonicalKey, i);
    rebuildVisibleIndices();
}

const StoreApp* AppListModel::findByKey(const QString& canonicalKey) const {
    const auto it = m_indexByKey.constFind(canonicalKey);
    if (it == m_indexByKey.constEnd())
        return nullptr;
    return &m_apps.at(it.value());
}

void AppListModel::setViewMode(const QString& mode) {
    if (m_viewMode == mode)
        return;
    m_viewMode = mode;
    emit filterChanged();
    rebuildVisibleIndices();
}

void AppListModel::setSearchQuery(const QString& query) {
    if (m_searchQuery == query)
        return;
    m_searchQuery = query;
    emit filterChanged();
    rebuildVisibleIndices();
}

void AppListModel::setCategoryFilter(const QString& category) {
    if (m_categoryFilter == category)
        return;
    m_categoryFilter = category;
    emit filterChanged();
    rebuildVisibleIndices();
}

void AppListModel::setSourceFilter(const QString& source) {
    if (m_sourceFilter == source)
        return;
    m_sourceFilter = source;
    emit filterChanged();
    rebuildVisibleIndices();
}

void AppListModel::setSortMode(const QString& mode) {
    if (m_sortMode == mode)
        return;
    m_sortMode = mode;
    emit filterChanged();
    rebuildVisibleIndices();
}

void AppListModel::setChineseUi(bool zh) {
    if (m_chineseUi == zh)
        return;
    m_chineseUi = zh;
    emit filterChanged();
    rebuildVisibleIndices();
}

QVariantMap AppListModel::appSummaryMap(const StoreApp& app) const {
    const int prefIdx = app.preferredOfferIndex(m_chineseUi);
    const SourceOffer* pref = prefIdx >= 0 ? &app.offers.at(prefIdx) : nullptr;
    return {
        { QStringLiteral("canonicalKey"), app.canonicalKey },
        { QStringLiteral("appName"), app.displayName(m_chineseUi) },
        { QStringLiteral("appSummary"), app.displaySummary(m_chineseUi) },
        { QStringLiteral("developer"), app.developer },
        { QStringLiteral("iconSource"), app.iconSource },
        { QStringLiteral("fallbackIconName"), app.fallbackIconName },
        { QStringLiteral("categories"), app.categories },
        { QStringLiteral("isInstalled"), app.isInstalled() },
        { QStringLiteral("hasUpdate"), app.hasUpdate() },
        { QStringLiteral("hasFlatpak"), app.hasFlatpak() },
        { QStringLiteral("hasLinyaps"), app.hasLinyaps() },
        { QStringLiteral("isMultiSource"), app.isMultiSource() },
        { QStringLiteral("offerCount"), app.offers.size() },
        { QStringLiteral("primaryOriginLabel"), pref ? pref->displayOriginLabel() : QString() },
        { QStringLiteral("primaryVersion"), pref ? pref->effectiveVersion() : QString() },
        { QStringLiteral("primarySizeText"), pref ? pref->effectiveSizeText() : QString() },
        { QStringLiteral("primaryBackend"), pref ? pref->backend : QString() },
        { QStringLiteral("primaryOrigin"), pref ? pref->origin : QString() },
        { QStringLiteral("primaryAppId"), pref ? pref->appId : QString() },
        { QStringLiteral("popularityScore"), app.popularityScore },
        { QStringLiteral("nadiOptimized"), app.isNadiOptimized() },
        { QStringLiteral("nadiTags"), app.nadiTags() },
        { QStringLiteral("nadiNote"), app.nadiNote() },
    };
}

QVariantMap AppListModel::itemAt(int row) const {
    if (row < 0 || row >= m_visibleIndices.size())
        return {};
    return appSummaryMap(m_apps.at(m_visibleIndices.at(row)));
}

QVariantList AppListModel::querySubset(
    const QString& sourceFilter,
    const QString& categoryFilter,
    bool onlyInstalled,
    bool onlyUpdates,
    int limit) const {
    QVector<int> matches;
    matches.reserve(m_apps.size());
    for (int i = 0; i < m_apps.size(); ++i) {
        const StoreApp& app = m_apps.at(i);
        if (onlyInstalled && !app.isInstalled())
            continue;
        if (onlyUpdates && !app.hasUpdate())
            continue;
        if (sourceFilter == QStringLiteral("flatpak") && !app.hasFlatpak())
            continue;
        if (sourceFilter == QStringLiteral("linyaps") && !app.hasLinyaps())
            continue;
        if (sourceFilter == QStringLiteral("dual") && !(app.hasFlatpak() && app.hasLinyaps()))
            continue;
        if (sourceFilter == QStringLiteral("nadi") && !app.isNadiOptimized())
            continue;
        if (sourceFilter == QStringLiteral("multi") && !app.isMultiSource())
            continue;
        if (!categoryFilter.isEmpty() && categoryFilter != QStringLiteral("all")
            && !app.categories.contains(categoryFilter)) {
            continue;
        }
        matches.push_back(i);
    }

    std::stable_sort(matches.begin(), matches.end(), [this](int ia, int ib) {
        const StoreApp& a = m_apps.at(ia);
        const StoreApp& b = m_apps.at(ib);
        if (a.featuredWelcome != b.featuredWelcome)
            return a.featuredWelcome > b.featuredWelcome;
        if (a.popularityScore != b.popularityScore)
            return a.popularityScore > b.popularityScore;
        const bool aIcon = !a.iconSource.isEmpty();
        const bool bIcon = !b.iconSource.isEmpty();
        if (aIcon != bIcon)
            return aIcon > bIcon;
        return QString::compare(a.displayName(m_chineseUi), b.displayName(m_chineseUi), Qt::CaseInsensitive) < 0;
    });

    QVariantList out;
    const int n = limit > 0 ? qMin(limit, static_cast<int>(matches.size())) : matches.size();
    out.reserve(n);
    for (int k = 0; k < n; ++k)
        out.push_back(appSummaryMap(m_apps.at(matches.at(k))));
    return out;
}

void AppListModel::rebuildVisibleIndices() {
    beginResetModel();
    m_visibleIndices.clear();
    m_visibleIndices.reserve(m_apps.size());

    const QString q = m_searchQuery.trimmed().toLower();

    for (int i = 0; i < m_apps.size(); ++i) {
        const StoreApp& app = m_apps.at(i);

        if (m_viewMode == QStringLiteral("installed") && !app.isInstalled())
            continue;
        if (m_viewMode == QStringLiteral("updates") && !app.hasUpdate())
            continue;

        if (m_sourceFilter == QStringLiteral("flatpak") && !app.hasFlatpak())
            continue;
        if (m_sourceFilter == QStringLiteral("linyaps") && !app.hasLinyaps())
            continue;
        if (m_sourceFilter == QStringLiteral("dual") && !(app.hasFlatpak() && app.hasLinyaps()))
            continue;
        if (m_sourceFilter == QStringLiteral("nadi") && !app.isNadiOptimized())
            continue;
        if (m_sourceFilter == QStringLiteral("multi") && !app.isMultiSource())
            continue;

        if (!m_categoryFilter.isEmpty() && m_categoryFilter != QStringLiteral("all")
            && !app.categories.contains(m_categoryFilter)) {
            continue;
        }

        if (!q.isEmpty()) {
            bool matched = app.canonicalKey.contains(q)
                || app.name.toLower().contains(q)
                || app.nameZh.toLower().contains(q)
                || app.summary.toLower().contains(q)
                || app.summaryZh.toLower().contains(q)
                || app.developer.toLower().contains(q);
            if (!matched) {
                for (const auto& kw : app.keywords) {
                    if (kw.toLower().contains(q)) {
                        matched = true;
                        break;
                    }
                }
            }
            if (!matched) {
                for (const auto& o : app.offers) {
                    if (o.appId.toLower().contains(q) || o.origin.toLower().contains(q)) {
                        matched = true;
                        break;
                    }
                }
            }
            if (!matched)
                continue;
        }

        m_visibleIndices.push_back(i);
    }

    std::stable_sort(m_visibleIndices.begin(), m_visibleIndices.end(), [this, &q](int ia, int ib) {
        const StoreApp& a = m_apps.at(ia);
        const StoreApp& b = m_apps.at(ib);

        if (!q.isEmpty()) {
            const QString na = a.displayName(m_chineseUi).toLower();
            const QString nb = b.displayName(m_chineseUi).toLower();
            const bool aExact = (na == q || a.canonicalKey == q);
            const bool bExact = (nb == q || b.canonicalKey == q);
            if (aExact != bExact)
                return aExact > bExact;
            const bool aStarts = na.startsWith(q);
            const bool bStarts = nb.startsWith(q);
            if (aStarts != bStarts)
                return aStarts > bStarts;
        }

        if (m_sortMode == QStringLiteral("name")) {
            return QString::compare(a.displayName(m_chineseUi), b.displayName(m_chineseUi), Qt::CaseInsensitive) < 0;
        }
        if (m_sortMode == QStringLiteral("updates")) {
            if (a.hasUpdate() != b.hasUpdate())
                return a.hasUpdate() > b.hasUpdate();
        }
        // "popular" default: nadiOptimized/featured/popularity/cross-source/icons first
        if (m_viewMode == QStringLiteral("catalog")) {
            if (a.isNadiOptimized() != b.isNadiOptimized())
                return a.isNadiOptimized() > b.isNadiOptimized();
            if (a.featuredWelcome != b.featuredWelcome)
                return a.featuredWelcome > b.featuredWelcome;
            if (a.popularityScore != b.popularityScore)
                return a.popularityScore > b.popularityScore;
            if (a.isMultiSource() != b.isMultiSource())
                return a.isMultiSource() > b.isMultiSource();
        }
        const bool aIcon = !a.iconSource.isEmpty();
        const bool bIcon = !b.iconSource.isEmpty();
        if (aIcon != bIcon)
            return aIcon > bIcon;
        return QString::compare(a.displayName(m_chineseUi), b.displayName(m_chineseUi), Qt::CaseInsensitive) < 0;
    });

    endResetModel();
    emit countChanged();
}

} // namespace nadi::play
