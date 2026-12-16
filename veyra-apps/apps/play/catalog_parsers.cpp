#include "catalog_parsers.hpp"

#include <QDir>
#include <QFileInfo>
#include <QHash>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QRegularExpression>
#include <QSet>
#include <QUrl>
#include <QXmlStreamReader>

namespace nadi::play {

namespace {

const QHash<QString, QString>& appAliasMap() {
    static const QHash<QString, QString> kAliases = {
        { QStringLiteral("com.tencent.weixin"), QStringLiteral("com.tencent.wechat") },
        { QStringLiteral("com.qq.wemeet"), QStringLiteral("com.tencent.wemeet") },
        { QStringLiteral("cn.wps.wps-office"), QStringLiteral("com.wps.office") },
        { QStringLiteral("cn.wps.wps-office-365"), QStringLiteral("com.wps.office") },
        { QStringLiteral("com.kingsoft.wps-office"), QStringLiteral("com.wps.office") },
        { QStringLiteral("com.visualstudio.code.oss"), QStringLiteral("com.visualstudio.code") },
        { QStringLiteral("com.163.music"), QStringLiteral("com.netease.cloudmusic") },
        { QStringLiteral("com.bytedance.feishu"), QStringLiteral("com.feishu.feishu") },
        { QStringLiteral("com.dingtalk.dingtalk"), QStringLiteral("com.alibaba.dingtalk") },
    };
    return kAliases;
}

bool isChineseLang(QStringView lang) {
    if (lang.isEmpty())
        return false;
    const QString lower = lang.toString().toLower();
    return lower == QStringLiteral("zh")
        || lower == QStringLiteral("zh_cn")
        || lower == QStringLiteral("zh-cn")
        || lower == QStringLiteral("zh_hans")
        || lower == QStringLiteral("zh-hans");
}

QString normalizeAppStreamRichText(QString raw) {
    raw.replace(QRegularExpression(QStringLiteral("\\s+")), QStringLiteral(" "));
    return raw.trimmed();
}

QString readAppStreamDescription(QXmlStreamReader& xml) {
    QStringList blocks;
    const int baseDepth = 1;
    int depth = baseDepth;
    QString currentBlock;
    bool inListItem = false;

    while (!xml.atEnd() && depth > 0) {
        const auto token = xml.readNext();
        if (token == QXmlStreamReader::StartElement) {
            ++depth;
            const auto name = xml.name();
            if (name == QLatin1String("p")) {
                currentBlock.clear();
            } else if (name == QLatin1String("li")) {
                inListItem = true;
                currentBlock = QStringLiteral("• ");
            }
        } else if (token == QXmlStreamReader::Characters) {
            currentBlock += xml.text().toString();
        } else if (token == QXmlStreamReader::EndElement) {
            const auto name = xml.name();
            if (name == QLatin1String("p")) {
                const QString cleaned = normalizeAppStreamRichText(currentBlock);
                if (!cleaned.isEmpty())
                    blocks.push_back(cleaned);
                currentBlock.clear();
            } else if (name == QLatin1String("li")) {
                const QString cleaned = normalizeAppStreamRichText(currentBlock);
                if (cleaned.size() > 2)
                    blocks.push_back(cleaned);
                currentBlock.clear();
                inListItem = false;
            }
            --depth;
        }
    }
    if (blocks.isEmpty()) {
        const QString cleaned = normalizeAppStreamRichText(currentBlock);
        if (!cleaned.isEmpty() && !inListItem)
            blocks.push_back(cleaned);
    }
    return blocks.join(QStringLiteral("\n\n"));
}

QString resolveCachedFlatpakIcon(const QString& appStreamDir, const QString& filename) {
    if (appStreamDir.isEmpty() || filename.isEmpty())
        return {};
    static const QStringList kSizes = {
        QStringLiteral("128x128"),
        QStringLiteral("64x64"),
        QStringLiteral("128x128@2"),
        QStringLiteral("64x64@2"),
    };
    for (const QString& sz : kSizes) {
        const QString candidate = appStreamDir + QStringLiteral("/icons/") + sz + QLatin1Char('/') + filename;
        if (QFileInfo::exists(candidate))
            return QUrl::fromLocalFile(candidate).toString();
    }
    return {};
}

void mergeOffer(QVector<SourceOffer>& offers, const SourceOffer& incoming) {
    for (auto& existing : offers) {
        if (existing.backend == incoming.backend
            && existing.origin.compare(incoming.origin, Qt::CaseInsensitive) == 0
            && existing.appId.compare(incoming.appId, Qt::CaseInsensitive) == 0) {
            if (!incoming.version.isEmpty() && (existing.version.isEmpty() || compareVersions(incoming.version, existing.version) > 0))
                existing.version = incoming.version;
            if (!incoming.availableVersion.isEmpty() && (existing.availableVersion.isEmpty() || compareVersions(incoming.availableVersion, existing.availableVersion) > 0))
                existing.availableVersion = incoming.availableVersion;
            if (incoming.installed) {
                existing.installed = true;
                if (!incoming.installedVersion.isEmpty())
                    existing.installedVersion = incoming.installedVersion;
                if (!incoming.installation.isEmpty())
                    existing.installation = incoming.installation;
            }
            if (incoming.hasUpdate)
                existing.hasUpdate = true;
            if (!incoming.branch.isEmpty() && existing.branch.isEmpty())
                existing.branch = incoming.branch;
            if (!incoming.moduleName.isEmpty() && existing.moduleName.isEmpty())
                existing.moduleName = incoming.moduleName;
            if (!incoming.runtimeInfo.isEmpty() && existing.runtimeInfo.isEmpty())
                existing.runtimeInfo = incoming.runtimeInfo;
            if (!incoming.sizeText.isEmpty())
                existing.sizeText = incoming.sizeText;
            if (incoming.sizeBytes > 0 && existing.sizeBytes <= 0)
                existing.sizeBytes = incoming.sizeBytes;
            if (incoming.nadiOptimized)
                existing.nadiOptimized = true;
            for (const auto& tag : incoming.nadiTags) {
                if (!tag.isEmpty() && !existing.nadiTags.contains(tag))
                    existing.nadiTags.push_back(tag);
            }
            if (!incoming.nadiNote.isEmpty() && existing.nadiNote.isEmpty())
                existing.nadiNote = incoming.nadiNote;
            return;
        }
    }
    offers.push_back(incoming);
}

void addUniqueString(QStringList& target, const QString& value) {
    const QString trimmed = value.trimmed();
    if (!trimmed.isEmpty() && !target.contains(trimmed))
        target.push_back(trimmed);
}

} // namespace

QString normalizeAppKey(const QString& rawId) {
    QString key = rawId.trimmed().toLower();
    if (key.endsWith(QStringLiteral(".desktop")))
        key.chop(8);
    if (key.endsWith(QStringLiteral(".linyaps")))
        key.chop(8);
    const auto& aliases = appAliasMap();
    if (aliases.contains(key))
        return aliases.value(key);
    return key;
}

QString canonicalCategoryForRaw(const QString& rawCategory) {
    const QString raw = rawCategory.trimmed();
    if (raw.isEmpty())
        return {};
    const QString lower = raw.toLower();

    if (lower == QStringLiteral("network") || lower == QStringLiteral("webbrowser")
        || lower == QStringLiteral("chat") || lower == QStringLiteral("instantmessaging")
        || lower == QStringLiteral("email") || lower == QStringLiteral("filetransfer")
        || raw.contains(QStringLiteral("网络")) || raw.contains(QStringLiteral("社交"))
        || raw.contains(QStringLiteral("通讯")) || raw.contains(QStringLiteral("浏览"))) {
        return QStringLiteral("internet");
    }
    if (lower == QStringLiteral("office") || lower == QStringLiteral("wordprocessor")
        || lower == QStringLiteral("spreadsheet") || lower == QStringLiteral("presentation")
        || lower == QStringLiteral("projectmanagement") || lower == QStringLiteral("calendar")
        || raw.contains(QStringLiteral("办公")) || raw.contains(QStringLiteral("效率"))
        || raw.contains(QStringLiteral("阅读")) || raw.contains(QStringLiteral("翻译"))) {
        return QStringLiteral("productivity");
    }
    if (lower == QStringLiteral("development") || lower == QStringLiteral("ide")
        || lower == QStringLiteral("debugger") || lower == QStringLiteral("revisioncontrol")
        || lower == QStringLiteral("webdevelopment") || lower == QStringLiteral("building")
        || raw.contains(QStringLiteral("开发")) || raw.contains(QStringLiteral("编程"))) {
        return QStringLiteral("development");
    }
    if (lower == QStringLiteral("audiovideo") || lower == QStringLiteral("audio")
        || lower == QStringLiteral("video") || lower == QStringLiteral("music")
        || lower == QStringLiteral("player") || lower == QStringLiteral("recorder")
        || raw.contains(QStringLiteral("影音")) || raw.contains(QStringLiteral("音乐"))
        || raw.contains(QStringLiteral("视频")) || raw.contains(QStringLiteral("多媒体"))) {
        return QStringLiteral("multimedia");
    }
    if (lower == QStringLiteral("graphics") || lower == QStringLiteral("2dgraphics")
        || lower == QStringLiteral("3dgraphics") || lower == QStringLiteral("photography")
        || lower == QStringLiteral("rastergraphics") || lower == QStringLiteral("vectorgraphics")
        || raw.contains(QStringLiteral("图形")) || raw.contains(QStringLiteral("图像"))
        || raw.contains(QStringLiteral("设计")) || raw.contains(QStringLiteral("摄影"))) {
        return QStringLiteral("graphics");
    }
    if (lower == QStringLiteral("game") || lower == QStringLiteral("games")
        || lower == QStringLiteral("arcade") || lower == QStringLiteral("actiongame")
        || lower == QStringLiteral("strategygame") || lower == QStringLiteral("simulation")
        || raw.contains(QStringLiteral("游戏")) || raw.contains(QStringLiteral("娱乐"))) {
        return QStringLiteral("games");
    }
    if (lower == QStringLiteral("education") || lower == QStringLiteral("science")
        || lower == QStringLiteral("math") || lower == QStringLiteral("dictionary")
        || lower == QStringLiteral("literature") || lower == QStringLiteral("astronomy")
        || raw.contains(QStringLiteral("教育")) || raw.contains(QStringLiteral("学习"))
        || raw.contains(QStringLiteral("科学"))) {
        return QStringLiteral("education");
    }
    if (lower == QStringLiteral("system") || lower == QStringLiteral("settings")
        || lower == QStringLiteral("monitor") || lower == QStringLiteral("terminalemulator")
        || lower == QStringLiteral("security") || lower == QStringLiteral("filesystem")
        || raw.contains(QStringLiteral("系统")) || raw.contains(QStringLiteral("安全"))) {
        return QStringLiteral("system");
    }
    if (lower == QStringLiteral("utility") || lower == QStringLiteral("accessories")
        || lower == QStringLiteral("archiving") || lower == QStringLiteral("texteditor")
        || lower == QStringLiteral("calculator") || lower == QStringLiteral("clock")
        || raw.contains(QStringLiteral("工具")) || raw.contains(QStringLiteral("实用"))) {
        return QStringLiteral("utilities");
    }
    return {};
}

QVector<FlatpakAppStreamEntry> parseFlatpakAppStreamXml(
    QIODevice* device,
    const QString& origin,
    const QString& appStreamDir,
    const QString& installation) {
    QVector<FlatpakAppStreamEntry> result;
    if (!device || !device->isOpen())
        return result;

    QXmlStreamReader xml(device);
    while (!xml.atEnd()) {
        if (!xml.readNextStartElement())
            continue;
        if (xml.name() != QLatin1String("component"))
            continue;

        const QString type = xml.attributes().value(QStringLiteral("type")).toString();
        if (type != QStringLiteral("desktop-application") && type != QStringLiteral("desktop")) {
            xml.skipCurrentElement();
            continue;
        }

        FlatpakAppStreamEntry entry;
        entry.origin = origin;
        entry.installation = installation;

        QString remoteIconUrl;
        QString cachedIconFile;

        while (xml.readNextStartElement()) {
            const auto tag = xml.name();
            const QStringView lang = xml.attributes().value(QStringLiteral("xml:lang"));

            if (tag == QLatin1String("id")) {
                QString id = xml.readElementText().trimmed();
                if (id.endsWith(QStringLiteral(".desktop")))
                    id.chop(8);
                entry.appId = id;
            } else if (tag == QLatin1String("name")) {
                const QString text = xml.readElementText().trimmed();
                if (lang.isEmpty()) {
                    if (entry.name.isEmpty())
                        entry.name = text;
                } else if (isChineseLang(lang)) {
                    entry.nameZh = text;
                }
            } else if (tag == QLatin1String("summary")) {
                const QString text = xml.readElementText().trimmed();
                if (lang.isEmpty()) {
                    if (entry.summary.isEmpty())
                        entry.summary = text;
                } else if (isChineseLang(lang)) {
                    entry.summaryZh = text;
                }
            } else if (tag == QLatin1String("description")) {
                const QString text = readAppStreamDescription(xml);
                if (lang.isEmpty()) {
                    if (entry.description.isEmpty())
                        entry.description = text;
                } else if (isChineseLang(lang)) {
                    entry.descriptionZh = text;
                }
            } else if (tag == QLatin1String("developer")) {
                QString devName;
                while (xml.readNextStartElement()) {
                    if (xml.name() == QLatin1String("name") && devName.isEmpty())
                        devName = xml.readElementText().trimmed();
                    else
                        xml.skipCurrentElement();
                }
                if (!devName.isEmpty() && entry.developer.isEmpty())
                    entry.developer = devName;
            } else if (tag == QLatin1String("developer_name")) {
                const QString text = xml.readElementText().trimmed();
                if (!text.isEmpty() && entry.developer.isEmpty())
                    entry.developer = text;
            } else if (tag == QLatin1String("project_license")) {
                entry.license = xml.readElementText().trimmed();
            } else if (tag == QLatin1String("url")) {
                const QString urlType = xml.attributes().value(QStringLiteral("type")).toString();
                const QString urlText = xml.readElementText().trimmed();
                if (urlType == QStringLiteral("homepage") && entry.homepage.isEmpty())
                    entry.homepage = urlText;
                else if (urlType == QStringLiteral("bugtracker") && entry.bugtracker.isEmpty())
                    entry.bugtracker = urlText;
            } else if (tag == QLatin1String("icon")) {
                const QString iconType = xml.attributes().value(QStringLiteral("type")).toString();
                const int width = xml.attributes().value(QStringLiteral("width")).toInt();
                const QString iconVal = xml.readElementText().trimmed();
                if (iconType == QStringLiteral("cached")) {
                    if (cachedIconFile.isEmpty() || width >= 64)
                        cachedIconFile = iconVal;
                } else if (iconType == QStringLiteral("remote")) {
                    if (remoteIconUrl.isEmpty() || width >= 128)
                        remoteIconUrl = iconVal;
                } else if (iconType == QStringLiteral("stock")) {
                    if (entry.stockIconName.isEmpty())
                        entry.stockIconName = iconVal;
                } else if (iconType == QStringLiteral("local") && !iconVal.isEmpty()) {
                    if (QFileInfo::exists(iconVal))
                        entry.iconSource = QUrl::fromLocalFile(iconVal).toString();
                }
            } else if (tag == QLatin1String("categories")) {
                while (xml.readNextStartElement()) {
                    if (xml.name() == QLatin1String("category")) {
                        const QString mapped = canonicalCategoryForRaw(xml.readElementText());
                        addUniqueString(entry.categories, mapped);
                    } else {
                        xml.skipCurrentElement();
                    }
                }
            } else if (tag == QLatin1String("keywords")) {
                while (xml.readNextStartElement()) {
                    if (xml.name() == QLatin1String("keyword"))
                        addUniqueString(entry.keywords, xml.readElementText());
                    else
                        xml.skipCurrentElement();
                }
            } else if (tag == QLatin1String("screenshots")) {
                while (xml.readNextStartElement()) {
                    if (xml.name() == QLatin1String("screenshot")) {
                        QString thumbUrl;
                        QString sourceUrl;
                        while (xml.readNextStartElement()) {
                            if (xml.name() == QLatin1String("image")) {
                                const QString imgType = xml.attributes().value(QStringLiteral("type")).toString();
                                const int w = xml.attributes().value(QStringLiteral("width")).toInt();
                                const QString url = xml.readElementText().trimmed();
                                if (imgType == QStringLiteral("source")) {
                                    sourceUrl = url;
                                } else if (imgType == QStringLiteral("thumbnail")) {
                                    if (thumbUrl.isEmpty() || w >= 600)
                                        thumbUrl = url;
                                } else if (sourceUrl.isEmpty()) {
                                    sourceUrl = url;
                                }
                            } else {
                                xml.skipCurrentElement();
                            }
                        }
                        const QString chosen = !thumbUrl.isEmpty() ? thumbUrl : sourceUrl;
                        if (!chosen.isEmpty() && entry.screenshots.size() < 8)
                            addUniqueString(entry.screenshots, chosen);
                    } else {
                        xml.skipCurrentElement();
                    }
                }
            } else if (tag == QLatin1String("releases")) {
                while (xml.readNextStartElement()) {
                    if (xml.name() == QLatin1String("release")) {
                        if (entry.latestVersion.isEmpty())
                            entry.latestVersion = xml.attributes().value(QStringLiteral("version")).toString().trimmed();
                        xml.skipCurrentElement();
                    } else {
                        xml.skipCurrentElement();
                    }
                }
            } else if (tag == QLatin1String("custom")) {
                while (xml.readNextStartElement()) {
                    if (xml.name() == QLatin1String("value")) {
                        const QString key = xml.attributes().value(QStringLiteral("key")).toString().trimmed();
                        const QString val = xml.readElementText().trimmed();
                        if (key == QStringLiteral("X-Nadi-Optimized")) {
                            const QString lowerVal = val.toLower();
                            if (lowerVal == QStringLiteral("true")
                                || lowerVal == QStringLiteral("1")
                                || lowerVal == QStringLiteral("yes")) {
                                entry.nadiOptimized = true;
                            }
                        } else if (key == QStringLiteral("X-Nadi-Tags")) {
                            const QStringList parts = val.split(QRegularExpression(QStringLiteral("[;,]")), Qt::SkipEmptyParts);
                            for (const auto& part : parts)
                                addUniqueString(entry.nadiTags, part);
                        } else if (key == QStringLiteral("X-Nadi-Note")) {
                            if (!val.isEmpty())
                                entry.nadiNote = val;
                        }
                    } else {
                        xml.skipCurrentElement();
                    }
                }
            } else {
                xml.skipCurrentElement();
            }
        }

        const QString lowerOrigin = origin.toLower();
        if (lowerOrigin == QStringLiteral("nadi") || lowerOrigin.startsWith(QStringLiteral("nadi-")))
            entry.nadiOptimized = true;

        if (entry.iconSource.isEmpty())
            entry.iconSource = resolveCachedFlatpakIcon(appStreamDir, cachedIconFile);
        if (entry.iconSource.isEmpty() && !remoteIconUrl.isEmpty())
            entry.iconSource = remoteIconUrl;
        if (entry.stockIconName.isEmpty() && !entry.appId.isEmpty())
            entry.stockIconName = entry.appId;

        if (!entry.appId.isEmpty() && (!entry.name.isEmpty() || !entry.nameZh.isEmpty()))
            result.push_back(std::move(entry));
    }

    return result;
}

QVector<FlatpakInstalledEntry> parseFlatpakInstalledOutput(const QString& output) {
    QVector<FlatpakInstalledEntry> items;
    const QStringList lines = output.split(QLatin1Char('\n'), Qt::SkipEmptyParts);
    for (const QString& line : lines) {
        const QStringList cols = line.split(QLatin1Char('\t'));
        if (cols.isEmpty() || cols.first().trimmed().isEmpty())
            continue;
        FlatpakInstalledEntry entry;
        entry.appId = cols.value(0).trimmed();
        entry.name = cols.value(1).trimmed();
        entry.version = cols.value(2).trimmed();
        entry.origin = cols.value(3).trimmed();
        entry.sizeText = cols.value(4).trimmed();
        entry.branch = cols.value(5).trimmed();
        entry.installation = cols.value(6).trimmed();
        items.push_back(std::move(entry));
    }
    return items;
}

QVector<FlatpakUpdateEntry> parseFlatpakUpdatesOutput(const QString& output) {
    QVector<FlatpakUpdateEntry> items;
    const QStringList lines = output.split(QLatin1Char('\n'), Qt::SkipEmptyParts);
    for (const QString& line : lines) {
        const QStringList cols = line.split(QLatin1Char('\t'));
        if (cols.isEmpty() || cols.first().trimmed().isEmpty())
            continue;
        FlatpakUpdateEntry entry;
        entry.appId = cols.value(0).trimmed();
        entry.name = cols.value(1).trimmed();
        entry.newVersion = cols.value(2).trimmed();
        entry.origin = cols.value(3).trimmed();
        entry.branch = cols.value(4).trimmed();
        items.push_back(std::move(entry));
    }
    return items;
}

QVector<StoreRepo> parseFlatpakRemotesOutput(const QString& output) {
    QVector<StoreRepo> repos;
    const QStringList lines = output.split(QLatin1Char('\n'), Qt::SkipEmptyParts);
    for (const QString& line : lines) {
        const QStringList cols = line.split(QLatin1Char('\t'));
        if (cols.isEmpty() || cols.first().trimmed().isEmpty())
            continue;
        StoreRepo repo;
        repo.backend = QStringLiteral("flatpak");
        repo.name = cols.value(0).trimmed();
        repo.title = cols.value(1).trimmed();
        if (repo.title.isEmpty() || repo.title == QStringLiteral("-"))
            repo.title = repo.name;
        repo.url = cols.value(2).trimmed();
        const QString opts = cols.value(3).trimmed();
        repo.scope = opts.contains(QStringLiteral("user")) ? QStringLiteral("user") : QStringLiteral("system");
        repos.push_back(std::move(repo));
    }
    return repos;
}

QVector<LinyapsCatalogEntry> parseLinyapsInstalledJson(const QByteArray& json) {
    QVector<LinyapsCatalogEntry> items;
    const QJsonDocument doc = QJsonDocument::fromJson(json);
    if (!doc.isArray())
        return items;
    for (const auto& val : doc.array()) {
        if (!val.isObject())
            continue;
        const QJsonObject obj = val.toObject();
        const QString kind = obj.value(QStringLiteral("kind")).toString();
        if (!kind.isEmpty() && kind != QStringLiteral("app"))
            continue;
        const QString module = obj.value(QStringLiteral("module")).toString();
        if (module == QStringLiteral("devel") || module == QStringLiteral("runtime"))
            continue;
        LinyapsCatalogEntry entry;
        entry.appId = obj.value(QStringLiteral("id")).toString().trimmed();
        if (entry.appId.isEmpty())
            continue;
        entry.name = obj.value(QStringLiteral("name")).toString().trimmed();
        entry.description = obj.value(QStringLiteral("description")).toString().trimmed();
        entry.version = obj.value(QStringLiteral("version")).toString().trimmed();
        entry.channel = obj.value(QStringLiteral("channel")).toString().trimmed();
        entry.kind = kind;
        entry.moduleName = module;
        entry.base = obj.value(QStringLiteral("base")).toString().trimmed();
        entry.runtime = obj.value(QStringLiteral("runtime")).toString().trimmed();
        entry.sizeBytes = obj.value(QStringLiteral("size")).toVariant().toLongLong();
        entry.repo = QStringLiteral("stable");
        items.push_back(std::move(entry));
    }
    return items;
}

QVector<LinyapsUpdateEntry> parseLinyapsUpgradableJson(const QByteArray& json) {
    QVector<LinyapsUpdateEntry> items;
    const QByteArray trimmed = json.trimmed();
    if (trimmed.isEmpty())
        return items;

    QJsonDocument doc = QJsonDocument::fromJson(trimmed);
    if (doc.isNull()) {
        const int idx = trimmed.lastIndexOf('[');
        if (idx >= 0)
            doc = QJsonDocument::fromJson(trimmed.mid(idx));
    }
    if (!doc.isArray())
        return items;
    for (const auto& val : doc.array()) {
        if (!val.isObject())
            continue;
        const QJsonObject obj = val.toObject();
        LinyapsUpdateEntry u;
        u.appId = obj.value(QStringLiteral("id")).toString().trimmed();
        if (u.appId.isEmpty())
            u.appId = obj.value(QStringLiteral("appId")).toString().trimmed();
        u.version = obj.value(QStringLiteral("version")).toString().trimmed();
        if (!u.appId.isEmpty())
            items.push_back(std::move(u));
    }
    return items;
}

QVector<LinyapsCatalogEntry> parseLinyapsSearchNdjson(const QByteArray& output) {
    QHash<QString, LinyapsCatalogEntry> bestByRepoAndId;
    const QList<QByteArray> lines = output.split('\n');
    QJsonObject repoMapObj;

    for (int i = lines.size() - 1; i >= 0; --i) {
        const QByteArray line = lines.at(i).trimmed();
        if (line.isEmpty() || !line.startsWith('{'))
            continue;
        const QJsonDocument doc = QJsonDocument::fromJson(line);
        if (!doc.isObject())
            continue;
        const QJsonObject obj = doc.object();
        if (obj.contains(QStringLiteral("percentage")) && obj.contains(QStringLiteral("message")))
            continue;
        repoMapObj = obj;
        break;
    }

    for (auto it = repoMapObj.constBegin(); it != repoMapObj.constEnd(); ++it) {
        if (!it.value().isArray())
            continue;
        const QString repoName = it.key();
        const QJsonArray arr = it.value().toArray();
        for (const auto& val : arr) {
            if (!val.isObject())
                continue;
            const QJsonObject obj = val.toObject();
            const QString kind = obj.value(QStringLiteral("kind")).toString();
            if (!kind.isEmpty() && kind != QStringLiteral("app"))
                continue;
            const QString id = obj.value(QStringLiteral("id")).toString().trimmed();
            if (id.isEmpty())
                continue;

            LinyapsCatalogEntry entry;
            entry.appId = id;
            entry.repo = repoName;
            entry.name = obj.value(QStringLiteral("name")).toString().trimmed();
            entry.description = obj.value(QStringLiteral("description")).toString().trimmed();
            entry.version = obj.value(QStringLiteral("version")).toString().trimmed();
            entry.channel = obj.value(QStringLiteral("channel")).toString().trimmed();
            entry.kind = kind;
            entry.moduleName = obj.value(QStringLiteral("module")).toString().trimmed();
            entry.base = obj.value(QStringLiteral("base")).toString().trimmed();
            entry.runtime = obj.value(QStringLiteral("runtime")).toString().trimmed();
            entry.sizeBytes = obj.value(QStringLiteral("size")).toVariant().toLongLong();

            const QString key = repoName + QLatin1Char(':') + id.toLower();
            if (!bestByRepoAndId.contains(key)) {
                bestByRepoAndId.insert(key, entry);
            } else {
                const LinyapsCatalogEntry& prev = bestByRepoAndId.value(key);
                const bool prevIsBinary = prev.moduleName == QStringLiteral("binary");
                const bool curIsBinary = entry.moduleName == QStringLiteral("binary");
                if (curIsBinary && !prevIsBinary) {
                    bestByRepoAndId.insert(key, entry);
                } else if (curIsBinary == prevIsBinary && compareVersions(entry.version, prev.version) > 0) {
                    bestByRepoAndId.insert(key, entry);
                }
            }
        }
    }

    QVector<LinyapsCatalogEntry> result;
    result.reserve(bestByRepoAndId.size());
    for (auto it = bestByRepoAndId.constBegin(); it != bestByRepoAndId.constEnd(); ++it)
        result.push_back(it.value());
    return result;
}

QVector<LinyapsCatalogEntry> parseLinyapsStoreApiJson(const QByteArray& json, bool welcomeList, qint64* totalOut) {
    QVector<LinyapsCatalogEntry> items;
    const QJsonDocument doc = QJsonDocument::fromJson(json);
    if (!doc.isObject())
        return items;
    const QJsonObject root = doc.object();
    const QJsonObject data = root.value(QStringLiteral("data")).toObject();
    if (totalOut)
        *totalOut = data.value(QStringLiteral("total")).toVariant().toLongLong();
    const QJsonArray records = data.value(QStringLiteral("records")).toArray();
    for (const auto& val : records) {
        if (!val.isObject())
            continue;
        const QJsonObject obj = val.toObject();
        const QString appId = obj.value(QStringLiteral("appId")).toString().trimmed();
        if (appId.isEmpty())
            continue;
        LinyapsCatalogEntry entry;
        entry.appId = appId;
        entry.name = obj.value(QStringLiteral("name")).toString().trimmed();
        entry.zhName = obj.value(QStringLiteral("zhName")).toString().trimmed();
        entry.iconUrl = obj.value(QStringLiteral("icon")).toString().trimmed();
        entry.categoryName = obj.value(QStringLiteral("categoryName")).toString().trimmed();
        entry.description = obj.value(QStringLiteral("description")).toString().trimmed();
        entry.version = obj.value(QStringLiteral("version")).toString().trimmed();
        entry.channel = obj.value(QStringLiteral("channel")).toString().trimmed();
        entry.kind = obj.value(QStringLiteral("kind")).toString().trimmed();
        entry.moduleName = obj.value(QStringLiteral("module")).toString().trimmed();
        entry.repo = obj.value(QStringLiteral("repoName")).toString().trimmed();
        if (entry.repo.isEmpty())
            entry.repo = QStringLiteral("stable");
        entry.runtime = obj.value(QStringLiteral("runtime")).toString().trimmed();
        entry.devName = obj.value(QStringLiteral("devName")).toString().trimmed();
        entry.sizeBytes = obj.value(QStringLiteral("size")).toVariant().toLongLong();
        entry.installCount = obj.value(QStringLiteral("installCount")).toVariant().toLongLong();
        entry.isWelcome = welcomeList;
        items.push_back(std::move(entry));
    }
    return items;
}

QVector<StoreRepo> parseLinyapsReposOutput(const QString& output) {
    QVector<StoreRepo> repos;
    QString defaultRepo;
    const QStringList lines = output.split(QLatin1Char('\n'), Qt::SkipEmptyParts);
    bool seenHeader = false;
    for (const QString& rawLine : lines) {
        const QString line = rawLine.trimmed();
        if (line.isEmpty())
            continue;
        if (line.startsWith(QStringLiteral("Default:"))) {
            defaultRepo = line.mid(8).trimmed();
            continue;
        }
        if (line.startsWith(QStringLiteral("Name")) && line.contains(QStringLiteral("Url"))) {
            seenHeader = true;
            continue;
        }
        if (!seenHeader && !line.contains(QStringLiteral("http")))
            continue;
        const QStringList parts = line.split(QRegularExpression(QStringLiteral("\\s+")), Qt::SkipEmptyParts);
        if (parts.size() < 2)
            continue;
        StoreRepo repo;
        repo.backend = QStringLiteral("linyaps");
        repo.name = parts.at(0);
        repo.url = parts.at(1);
        repo.title = parts.size() >= 3 ? parts.at(2) : repo.name;
        repo.scope = parts.size() >= 4 ? (QStringLiteral("priority ") + parts.at(3)) : QString();
        repo.isDefault = (!defaultRepo.isEmpty() && repo.name == defaultRepo);
        repos.push_back(std::move(repo));
    }
    return repos;
}

QVector<StoreApp> aggregateCatalog(
    const QVector<FlatpakAppStreamEntry>& flatpakCatalog,
    const QVector<FlatpakInstalledEntry>& flatpakInstalled,
    const QVector<FlatpakUpdateEntry>& flatpakUpdates,
    const QVector<LinyapsCatalogEntry>& linyapsCatalog,
    const QVector<LinyapsCatalogEntry>& linyapsInstalled,
    const QVector<LinyapsUpdateEntry>& linyapsUpdates,
    const QVector<LinyapsCatalogEntry>& linyapsApiRecords) {

    QHash<QString, StoreApp> appsByKey;

    auto ensureApp = [&appsByKey](const QString& canonicalKey) -> StoreApp& {
        auto it = appsByKey.find(canonicalKey);
        if (it == appsByKey.end()) {
            StoreApp app;
            app.canonicalKey = canonicalKey;
            it = appsByKey.insert(canonicalKey, std::move(app));
        }
        return it.value();
    };

    // Index Flatpak updates by (origin + id) or id
    QHash<QString, FlatpakUpdateEntry> fpUpdateById;
    for (const auto& u : flatpakUpdates)
        fpUpdateById.insert(u.appId.toLower(), u);

    // 1. Flatpak AppStream catalog
    for (const auto& fp : flatpakCatalog) {
        const QString key = normalizeAppKey(fp.appId);
        StoreApp& app = ensureApp(key);
        if (app.name.isEmpty())
            app.name = fp.name;
        if (app.nameZh.isEmpty() && !fp.nameZh.isEmpty())
            app.nameZh = fp.nameZh;
        if (app.summary.isEmpty())
            app.summary = fp.summary;
        if (app.summaryZh.isEmpty() && !fp.summaryZh.isEmpty())
            app.summaryZh = fp.summaryZh;
        if (app.description.isEmpty())
            app.description = fp.description;
        if (app.descriptionZh.isEmpty() && !fp.descriptionZh.isEmpty())
            app.descriptionZh = fp.descriptionZh;
        if (app.developer.isEmpty())
            app.developer = fp.developer;
        if (app.license.isEmpty())
            app.license = fp.license;
        if (app.homepage.isEmpty())
            app.homepage = fp.homepage;
        if (app.bugtracker.isEmpty())
            app.bugtracker = fp.bugtracker;
        if (app.iconSource.isEmpty() || (!fp.iconSource.isEmpty() && fp.iconSource.startsWith(QStringLiteral("file://"))))
            app.iconSource = fp.iconSource;
        if (app.fallbackIconName.isEmpty())
            app.fallbackIconName = fp.stockIconName;
        for (const auto& cat : fp.categories)
            addUniqueString(app.categories, cat);
        for (const auto& kw : fp.keywords)
            addUniqueString(app.keywords, kw);
        for (const auto& ss : fp.screenshots) {
            if (app.screenshots.size() < 8)
                addUniqueString(app.screenshots, ss);
        }

        SourceOffer offer;
        offer.backend = QStringLiteral("flatpak");
        offer.origin = fp.origin;
        offer.installation = fp.installation;
        offer.appId = fp.appId;
        offer.version = fp.latestVersion;
        offer.availableVersion = fp.latestVersion;
        offer.nadiOptimized = fp.nadiOptimized;
        offer.nadiTags = fp.nadiTags;
        offer.nadiNote = fp.nadiNote;
        mergeOffer(app.offers, offer);
    }

    // 2. Flatpak installed state
    for (const auto& inst : flatpakInstalled) {
        const QString key = normalizeAppKey(inst.appId);
        StoreApp& app = ensureApp(key);
        if (app.name.isEmpty())
            app.name = inst.name;
        if (app.fallbackIconName.isEmpty())
            app.fallbackIconName = inst.appId;

        SourceOffer offer;
        offer.backend = QStringLiteral("flatpak");
        offer.origin = inst.origin.isEmpty() ? QStringLiteral("flathub") : inst.origin;
        offer.installation = inst.installation;
        offer.appId = inst.appId;
        offer.version = inst.version;
        offer.installedVersion = inst.version;
        offer.sizeText = inst.sizeText;
        offer.branch = inst.branch;
        offer.runtimeInfo = inst.branch;
        offer.installed = true;
        const QString lowerOrig = offer.origin.toLower();
        if (lowerOrig == QStringLiteral("nadi") || lowerOrig.startsWith(QStringLiteral("nadi-")))
            offer.nadiOptimized = true;
        if (fpUpdateById.contains(inst.appId.toLower())) {
            const auto& upd = fpUpdateById.value(inst.appId.toLower());
            if (upd.origin.isEmpty() || upd.origin == offer.origin) {
                offer.hasUpdate = true;
                offer.availableVersion = upd.newVersion;
            }
        }
        mergeOffer(app.offers, offer);
    }

    // 3. Flatpak updates not yet merged (edge case)
    for (const auto& upd : flatpakUpdates) {
        const QString key = normalizeAppKey(upd.appId);
        StoreApp& app = ensureApp(key);
        if (app.name.isEmpty())
            app.name = upd.name;
        SourceOffer offer;
        offer.backend = QStringLiteral("flatpak");
        offer.origin = upd.origin.isEmpty() ? QStringLiteral("flathub") : upd.origin;
        offer.appId = upd.appId;
        offer.availableVersion = upd.newVersion;
        offer.version = upd.newVersion;
        offer.branch = upd.branch;
        offer.installed = true;
        offer.hasUpdate = true;
        mergeOffer(app.offers, offer);
    }

    // Index Linyaps Store API metadata by lower appId
    QHash<QString, LinyapsCatalogEntry> llApiById;
    for (const auto& rec : linyapsApiRecords) {
        const QString k = rec.appId.toLower();
        if (!llApiById.contains(k)) {
            llApiById.insert(k, rec);
        } else {
            LinyapsCatalogEntry merged = llApiById.value(k);
            if (rec.isWelcome)
                merged.isWelcome = true;
            if (rec.installCount > merged.installCount)
                merged.installCount = rec.installCount;
            if (merged.iconUrl.isEmpty())
                merged.iconUrl = rec.iconUrl;
            if (merged.zhName.isEmpty())
                merged.zhName = rec.zhName;
            if (merged.categoryName.isEmpty())
                merged.categoryName = rec.categoryName;
            if (merged.description.isEmpty())
                merged.description = rec.description;
            llApiById.insert(k, merged);
        }
    }

    // Index Linyaps updates by lower appId
    QHash<QString, LinyapsUpdateEntry> llUpdById;
    for (const auto& u : linyapsUpdates)
        llUpdById.insert(u.appId.toLower(), u);

    auto applyLinyapsEntry = [&](const LinyapsCatalogEntry& ll, bool installed, const LinyapsCatalogEntry* api) {
        const QString key = normalizeAppKey(ll.appId);
        StoreApp& app = ensureApp(key);
        const QString zh = api && !api->zhName.isEmpty() ? api->zhName : ll.zhName;
        const QString en = !ll.name.isEmpty() ? ll.name : (api ? api->name : QString());
        if (!zh.isEmpty() && app.nameZh.isEmpty())
            app.nameZh = zh;
        if (!en.isEmpty() && app.name.isEmpty())
            app.name = en;
        const QString desc = !ll.description.isEmpty() ? ll.description : (api ? api->description : QString());
        if (!desc.isEmpty()) {
            const bool looksZh = desc.contains(QRegularExpression(QStringLiteral("[\\x{4e00}-\\x{9fff}]")));
            if (looksZh) {
                if (app.descriptionZh.isEmpty())
                    app.descriptionZh = desc;
                if (app.summaryZh.isEmpty())
                    app.summaryZh = desc.split(QLatin1Char('\n')).first().trimmed();
            } else {
                if (app.description.isEmpty())
                    app.description = desc;
                if (app.summary.isEmpty())
                    app.summary = desc.split(QLatin1Char('\n')).first().trimmed();
            }
        }
        if (api) {
            if (!api->iconUrl.isEmpty() && app.iconSource.isEmpty())
                app.iconSource = api->iconUrl;
            if (!api->devName.isEmpty() && app.developer.isEmpty())
                app.developer = api->devName;
            if (!api->categoryName.isEmpty())
                addUniqueString(app.categories, canonicalCategoryForRaw(api->categoryName));
            if (api->installCount > app.popularityScore)
                app.popularityScore = api->installCount;
            if (api->isWelcome)
                app.featuredWelcome = true;
        }
        if (app.fallbackIconName.isEmpty())
            app.fallbackIconName = ll.appId;

        SourceOffer offer;
        offer.backend = QStringLiteral("linyaps");
        offer.origin = ll.repo.isEmpty() ? QStringLiteral("stable") : ll.repo;
        offer.appId = ll.appId;
        offer.version = ll.version;
        offer.availableVersion = ll.version;
        offer.branch = ll.channel;
        offer.moduleName = ll.moduleName;
        QStringList rtParts;
        if (!ll.base.isEmpty())
            rtParts.push_back(ll.base);
        if (!ll.runtime.isEmpty())
            rtParts.push_back(ll.runtime);
        offer.runtimeInfo = rtParts.join(QStringLiteral(" / "));
        offer.sizeBytes = ll.sizeBytes > 0 ? ll.sizeBytes : (api ? api->sizeBytes : 0);
        if (installed) {
            offer.installed = true;
            offer.installedVersion = ll.version;
            if (llUpdById.contains(ll.appId.toLower())) {
                offer.hasUpdate = true;
                const QString updVer = llUpdById.value(ll.appId.toLower()).version;
                if (!updVer.isEmpty())
                    offer.availableVersion = updVer;
            }
        }
        mergeOffer(app.offers, offer);
    };

    // 4. Linyaps CLI catalog
    for (const auto& ll : linyapsCatalog) {
        const auto apiIt = llApiById.constFind(ll.appId.toLower());
        applyLinyapsEntry(ll, false, apiIt == llApiById.constEnd() ? nullptr : &apiIt.value());
    }

    // 5. Linyaps API records not already seen in CLI search
    QSet<QString> seenLlOffers;
    for (const auto& ll : linyapsCatalog)
        seenLlOffers.insert(ll.appId.toLower());
    for (const auto& rec : linyapsApiRecords) {
        if (!seenLlOffers.contains(rec.appId.toLower()))
            applyLinyapsEntry(rec, false, &rec);
    }

    // 6. Linyaps installed apps
    for (const auto& inst : linyapsInstalled) {
        const auto apiIt = llApiById.constFind(inst.appId.toLower());
        applyLinyapsEntry(inst, true, apiIt == llApiById.constEnd() ? nullptr : &apiIt.value());
    }

    QVector<StoreApp> apps;
    apps.reserve(appsByKey.size());
    for (auto it = appsByKey.begin(); it != appsByKey.end(); ++it) {
        if (it->offers.isEmpty())
            continue;
        if (it->categories.isEmpty())
            it->categories.push_back(QStringLiteral("utilities"));
        apps.push_back(std::move(it.value()));
    }
    return apps;
}

bool parseTaskProgressLine(
    const QString& backend,
    const QString& line,
    int& progressOut,
    QString& statusOut) {
    const QString trimmed = line.trimmed();
    if (trimmed.isEmpty())
        return false;

    if (backend == QStringLiteral("linyaps") && trimmed.startsWith('{')) {
        const QJsonDocument doc = QJsonDocument::fromJson(trimmed.toUtf8());
        if (doc.isObject()) {
            const QJsonObject obj = doc.object();
            bool updated = false;
            if (obj.contains(QStringLiteral("percentage"))) {
                progressOut = qBound(0, qRound(obj.value(QStringLiteral("percentage")).toDouble()), 100);
                updated = true;
            }
            if (obj.contains(QStringLiteral("message"))) {
                const QString msg = obj.value(QStringLiteral("message")).toString().trimmed();
                if (!msg.isEmpty()) {
                    statusOut = msg;
                    updated = true;
                }
            }
            return updated;
        }
    }

    static const QRegularExpression pctRe(QStringLiteral("(\\d{1,3})%"));
    const QRegularExpressionMatch m = pctRe.match(trimmed);
    if (m.hasMatch()) {
        progressOut = qBound(0, m.captured(1).toInt(), 100);
        statusOut = trimmed;
        return true;
    }

    if (trimmed.size() <= 140) {
        statusOut = trimmed;
        return true;
    }
    return false;
}

} // namespace nadi::play
