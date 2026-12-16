#pragma once

#include <QDateTime>
#include <QMetaType>
#include <QRegularExpression>
#include <QString>
#include <QStringList>
#include <QVariantList>
#include <QVariantMap>
#include <QVector>

namespace nadi::play {

inline QString formatByteSize(qint64 bytes) {
    if (bytes <= 0)
        return {};
    static constexpr double kKb = 1024.0;
    static constexpr double kMb = kKb * 1024.0;
    static constexpr double kGb = kMb * 1024.0;
    const double val = static_cast<double>(bytes);
    if (val >= kGb)
        return QStringLiteral("%1 GB").arg(val / kGb, 0, 'f', 2);
    if (val >= kMb)
        return QStringLiteral("%1 MB").arg(val / kMb, 0, 'f', 1);
    if (val >= kKb)
        return QStringLiteral("%1 KB").arg(val / kKb, 0, 'f', 0);
    return QStringLiteral("%1 B").arg(bytes);
}

inline int compareVersions(const QString& a, const QString& b) {
    if (a == b)
        return 0;
    const QStringList pa = a.split(QRegularExpression(QStringLiteral("[.\\-_~+]")), Qt::SkipEmptyParts);
    const QStringList pb = b.split(QRegularExpression(QStringLiteral("[.\\-_~+]")), Qt::SkipEmptyParts);
    const int n = qMax(pa.size(), pb.size());
    for (int i = 0; i < n; ++i) {
        const QString sa = i < pa.size() ? pa.at(i) : QStringLiteral("0");
        const QString sb = i < pb.size() ? pb.at(i) : QStringLiteral("0");
        bool okA = false;
        bool okB = false;
        const qlonglong na = sa.toLongLong(&okA);
        const qlonglong nb = sb.toLongLong(&okB);
        if (okA && okB) {
            if (na != nb)
                return na < nb ? -1 : 1;
        } else {
            const int cmp = QString::compare(sa, sb, Qt::CaseInsensitive);
            if (cmp != 0)
                return cmp < 0 ? -1 : 1;
        }
    }
    return 0;
}

struct SourceOffer {
    QString backend;         // "flatpak" | "linyaps"
    QString origin;          // e.g. "flathub", "flatpark", "aiextra", "stable"
    QString installation;    // "system" | "user" | ""
    QString appId;           // exact ID in that backend
    QString version;         // available or installed version
    QString installedVersion;
    QString availableVersion;
    QString branch;          // Flatpak branch or Linyaps channel
    QString moduleName;      // Linyaps module ("binary" | "runtime")
    QString runtimeInfo;     // Flatpak branch / Linyaps base+runtime
    QString sizeText;        // preformatted string if from CLI
    qint64 sizeBytes = 0;
    bool installed = false;
    bool hasUpdate = false;
    bool nadiOptimized = false;
    QStringList nadiTags;
    QString nadiNote;

    [[nodiscard]] QString sourceKey() const {
        return backend + QStringLiteral(":") + origin + QStringLiteral(":") + appId;
    }

    [[nodiscard]] QString displayOriginLabel() const {
        if (nadiOptimized) {
            if (origin.compare(QStringLiteral("nadi"), Qt::CaseInsensitive) == 0)
                return QStringLiteral("Nadi 优化");
            return QStringLiteral("Nadi 优化 · ") + origin;
        }
        if (backend == QStringLiteral("linyaps"))
            return QStringLiteral("玲珑 · ") + (origin.isEmpty() ? QStringLiteral("stable") : origin);
        return QStringLiteral("Flatpak · ") + (origin.isEmpty() ? QStringLiteral("flathub") : origin);
    }

    [[nodiscard]] QString effectiveVersion() const {
        if (!installedVersion.isEmpty() && !availableVersion.isEmpty() && hasUpdate)
            return installedVersion + QStringLiteral(" → ") + availableVersion;
        if (!installedVersion.isEmpty())
            return installedVersion;
        if (!availableVersion.isEmpty())
            return availableVersion;
        return version;
    }

    [[nodiscard]] QString effectiveSizeText() const {
        if (!sizeText.isEmpty())
            return sizeText;
        return formatByteSize(sizeBytes);
    }

    [[nodiscard]] QVariantMap toVariantMap() const {
        return {
            { QStringLiteral("sourceKey"), sourceKey() },
            { QStringLiteral("backend"), backend },
            { QStringLiteral("origin"), origin },
            { QStringLiteral("originLabel"), displayOriginLabel() },
            { QStringLiteral("installation"), installation },
            { QStringLiteral("appId"), appId },
            { QStringLiteral("version"), version },
            { QStringLiteral("installedVersion"), installedVersion },
            { QStringLiteral("availableVersion"), availableVersion },
            { QStringLiteral("effectiveVersion"), effectiveVersion() },
            { QStringLiteral("branch"), branch },
            { QStringLiteral("moduleName"), moduleName },
            { QStringLiteral("runtimeInfo"), runtimeInfo },
            { QStringLiteral("sizeBytes"), sizeBytes },
            { QStringLiteral("sizeText"), effectiveSizeText() },
            { QStringLiteral("installed"), installed },
            { QStringLiteral("hasUpdate"), hasUpdate },
            { QStringLiteral("nadiOptimized"), nadiOptimized },
            { QStringLiteral("nadiTags"), nadiTags },
            { QStringLiteral("nadiNote"), nadiNote },
        };
    }
};

struct StoreApp {
    QString canonicalKey;
    QString name;
    QString nameZh;
    QString summary;
    QString summaryZh;
    QString description;
    QString descriptionZh;
    QString developer;
    QString license;
    QString homepage;
    QString bugtracker;
    QString iconSource;
    QString fallbackIconName;
    QStringList categories;   // canonical category ids
    QStringList keywords;
    QStringList screenshots;
    qint64 popularityScore = 0;
    bool featuredWelcome = false;
    QVector<SourceOffer> offers;

    [[nodiscard]] QString displayName(bool preferZh) const {
        if (preferZh && !nameZh.isEmpty())
            return nameZh;
        if (!name.isEmpty())
            return name;
        if (!nameZh.isEmpty())
            return nameZh;
        return offers.isEmpty() ? canonicalKey : offers.first().appId;
    }

    [[nodiscard]] QString displaySummary(bool preferZh) const {
        if (preferZh && !summaryZh.isEmpty())
            return summaryZh;
        if (!summary.isEmpty())
            return summary;
        if (!summaryZh.isEmpty())
            return summaryZh;
        const QString desc = displayDescription(preferZh);
        if (!desc.isEmpty()) {
            const int nl = desc.indexOf(QLatin1Char('\n'));
            const QString firstLine = nl > 0 ? desc.left(nl) : desc;
            return firstLine.size() > 140 ? firstLine.left(137) + QStringLiteral("...") : firstLine;
        }
        return {};
    }

    [[nodiscard]] QString displayDescription(bool preferZh) const {
        if (preferZh && !descriptionZh.isEmpty())
            return descriptionZh;
        if (!description.isEmpty())
            return description;
        return descriptionZh;
    }

    [[nodiscard]] bool hasFlatpak() const {
        for (const auto& o : offers) {
            if (o.backend == QStringLiteral("flatpak"))
                return true;
        }
        return false;
    }

    [[nodiscard]] bool hasLinyaps() const {
        for (const auto& o : offers) {
            if (o.backend == QStringLiteral("linyaps"))
                return true;
        }
        return false;
    }

    [[nodiscard]] bool isInstalled() const {
        for (const auto& o : offers) {
            if (o.installed)
                return true;
        }
        return false;
    }

    [[nodiscard]] bool hasUpdate() const {
        for (const auto& o : offers) {
            if (o.installed && o.hasUpdate)
                return true;
        }
        return false;
    }

    [[nodiscard]] bool isMultiSource() const {
        return offers.size() > 1;
    }

    [[nodiscard]] bool isNadiOptimized() const {
        for (const auto& o : offers) {
            if (o.nadiOptimized)
                return true;
        }
        return false;
    }

    [[nodiscard]] QStringList nadiTags() const {
        for (const auto& o : offers) {
            if (o.nadiOptimized && !o.nadiTags.isEmpty())
                return o.nadiTags;
        }
        return {};
    }

    [[nodiscard]] QString nadiNote() const {
        for (const auto& o : offers) {
            if (o.nadiOptimized && !o.nadiNote.isEmpty())
                return o.nadiNote;
        }
        return {};
    }

    [[nodiscard]] int preferredOfferIndex(bool preferZh) const {
        if (offers.isEmpty())
            return -1;
        for (int i = 0; i < offers.size(); ++i) {
            if (offers.at(i).installed && offers.at(i).hasUpdate)
                return i;
        }
        for (int i = 0; i < offers.size(); ++i) {
            if (offers.at(i).installed)
                return i;
        }
        for (int i = 0; i < offers.size(); ++i) {
            if (offers.at(i).nadiOptimized)
                return i;
        }
        if (preferZh) {
            for (int i = 0; i < offers.size(); ++i) {
                if (offers.at(i).backend == QStringLiteral("linyaps"))
                    return i;
            }
        }
        for (int i = 0; i < offers.size(); ++i) {
            if (offers.at(i).origin == QStringLiteral("flathub"))
                return i;
        }
        return 0;
    }

    [[nodiscard]] QVariantMap toDetailMap(bool preferZh) const {
        QVariantList offerList;
        offerList.reserve(offers.size());
        for (const auto& o : offers)
            offerList.push_back(o.toVariantMap());
        const int defIdx = preferredOfferIndex(preferZh);
        return {
            { QStringLiteral("canonicalKey"), canonicalKey },
            { QStringLiteral("name"), displayName(preferZh) },
            { QStringLiteral("nameEn"), name },
            { QStringLiteral("nameZh"), nameZh },
            { QStringLiteral("summary"), displaySummary(preferZh) },
            { QStringLiteral("description"), displayDescription(preferZh) },
            { QStringLiteral("developer"), developer },
            { QStringLiteral("license"), license },
            { QStringLiteral("homepage"), homepage },
            { QStringLiteral("bugtracker"), bugtracker },
            { QStringLiteral("iconSource"), iconSource },
            { QStringLiteral("fallbackIconName"), fallbackIconName },
            { QStringLiteral("categories"), categories },
            { QStringLiteral("keywords"), keywords },
            { QStringLiteral("screenshots"), screenshots },
            { QStringLiteral("popularityScore"), popularityScore },
            { QStringLiteral("featuredWelcome"), featuredWelcome },
            { QStringLiteral("hasFlatpak"), hasFlatpak() },
            { QStringLiteral("hasLinyaps"), hasLinyaps() },
            { QStringLiteral("isMultiSource"), isMultiSource() },
            { QStringLiteral("isNadiOptimized"), isNadiOptimized() },
            { QStringLiteral("nadiTags"), nadiTags() },
            { QStringLiteral("nadiNote"), nadiNote() },
            { QStringLiteral("isInstalled"), isInstalled() },
            { QStringLiteral("hasUpdate"), hasUpdate() },
            { QStringLiteral("preferredOfferIndex"), defIdx },
            { QStringLiteral("offers"), offerList },
        };
    }
};

struct StoreTask {
    QString taskId;
    QString action;     // install | uninstall | update | update_all | prune | refresh | repo
    QString backend;    // flatpak | linyaps | system
    QString origin;
    QString appId;
    QString appName;
    QString sourceKey;
    QString state;      // queued | running | succeeded | failed | cancelled
    QString statusText;
    QString errorText;
    QString logOutput;
    int progress = -1;  // -1 = indeterminate, 0..100
    QDateTime createdAt;

    [[nodiscard]] QVariantMap toVariantMap() const {
        return {
            { QStringLiteral("taskId"), taskId },
            { QStringLiteral("action"), action },
            { QStringLiteral("backend"), backend },
            { QStringLiteral("origin"), origin },
            { QStringLiteral("appId"), appId },
            { QStringLiteral("appName"), appName },
            { QStringLiteral("sourceKey"), sourceKey },
            { QStringLiteral("state"), state },
            { QStringLiteral("statusText"), statusText },
            { QStringLiteral("errorText"), errorText },
            { QStringLiteral("logOutput"), logOutput },
            { QStringLiteral("progress"), progress },
            { QStringLiteral("createdTime"), createdAt.toString(QStringLiteral("HH:mm:ss")) },
        };
    }
};

struct StoreRepo {
    QString backend;      // flatpak | linyaps
    QString name;
    QString title;
    QString url;
    QString scope;        // system | user | priority
    bool isDefault = false;

    [[nodiscard]] QVariantMap toVariantMap() const {
        return {
            { QStringLiteral("backend"), backend },
            { QStringLiteral("name"), name },
            { QStringLiteral("title"), title },
            { QStringLiteral("url"), url },
            { QStringLiteral("scope"), scope },
            { QStringLiteral("isDefault"), isDefault },
        };
    }
};

} // namespace nadi::play
