#include "cutils.hpp"

#include <qdir.h>
#include <qfileinfo.h>
#include <qhash.h>
#include <qloggingcategory.h>
#include <qmetaobject.h>
#include <qmutex.h>
#include <qqmlengine.h>
#include <qquickitemgrabresult.h>
#include <qquickwindow.h>
#include <qregularexpression.h>
#include <qset.h>
#include <qstandardpaths.h>
#include <qtconcurrentrun.h>
#include <qurl.h>

#include "util/metaenum.hpp"

namespace {

Q_LOGGING_CATEGORY(lcCUtils, "caelestia.cutils", QtInfoMsg)

} // namespace

namespace caelestia::shell {

void CUtils::dependency(const QVariant& value) {
    Q_UNUSED(value);
}

void CUtils::saveItem(QQuickItem* target, const QUrl& path, const QJSValue& onSaved, const QJSValue& onFailed) {
    this->saveItem(target, path, QRect(), onSaved, onFailed);
}

void CUtils::saveItem(
    QQuickItem* target, const QUrl& path, const QRect& rect, const QJSValue& onSaved, const QJSValue& onFailed) {
    if (!target) {
        qCWarning(lcCUtils) << "saveItem: a target is required";
        return;
    }

    if (!path.isLocalFile()) {
        qCWarning(lcCUtils) << "saveItem:" << path << "is not a local file";
        return;
    }

    if (!target->window()) {
        qCWarning(lcCUtils) << "saveItem: unable to save target" << target << "without a window";
        return;
    }

    auto scaledRect = rect;
    const auto scale = target->window()->devicePixelRatio();
    if (rect.isValid() && !qFuzzyCompare(scale + 1.0, 2.0)) {
        scaledRect =
            QRectF(rect.left() * scale, rect.top() * scale, rect.width() * scale, rect.height() * scale).toRect();
    }

    const auto grabResult = target->grabToImage();
    if (!grabResult) {
        qCWarning(lcCUtils) << "saveItem: failed to grab" << target;
        return;
    }

    QObject::connect(
        grabResult.data(), &QQuickItemGrabResult::ready, this,
        [grabResult, scaledRect, path, onSaved, onFailed, this] {
            QtConcurrent::run([image = grabResult->image(), scaledRect, file = path.toLocalFile()] {
                const auto img = scaledRect.isValid() ? image.copy(scaledRect) : image;
                const auto parent = QFileInfo(file).absolutePath();
                return QDir().mkpath(parent) && img.save(file);
            }).then(this, [path, onSaved, onFailed](bool ok) {
                const auto* cb = ok ? &onSaved : &onFailed;
                if (!ok)
                    qCWarning(lcCUtils) << "saveItem: failed to save" << path;

                if (cb->isCallable())
                    cb->call({ path.toLocalFile() });
            });
        },
        Qt::SingleShotConnection);
}

bool CUtils::copyFile(const QUrl& source, const QUrl& target, bool overwrite) {
    if (!source.isLocalFile()) {
        qCWarning(lcCUtils) << "copyFile: source" << source << "is not a local file";
        return false;
    }
    if (!target.isLocalFile()) {
        qCWarning(lcCUtils) << "copyFile: target" << target << "is not a local file";
        return false;
    }

    if (overwrite && QFile::exists(target.toLocalFile()) && !QFile::remove(target.toLocalFile())) {
        qCWarning(lcCUtils) << "copyFile: overwrite was specified but failed to remove" << target.toLocalFile();
        return false;
    }

    return QFile::copy(source.toLocalFile(), target.toLocalFile());
}

bool CUtils::deleteFile(const QUrl& path) {
    if (!path.isLocalFile()) {
        qCWarning(lcCUtils) << "deleteFile: path" << path << "is not a local file";
        return false;
    }

    return QFile::remove(path.toLocalFile());
}

QString CUtils::toLocalFile(const QUrl& url) {
    if (!url.isLocalFile()) {
        qCWarning(lcCUtils) << "toLocalFile: given url is not a local file" << url;
        return {};
    }

    return url.toLocalFile();
}

qreal CUtils::clamp(qreal value, qreal min, qreal max) {
    return qBound(min, value, max);
}

QString CUtils::enumToString(QObject* target, const QString& property, const QVariant& value) {
    if (!target) {
        qCWarning(lcCUtils) << "enumToString: a target is required";
        return {};
    }

    const auto* meta = target->metaObject();
    const auto index = meta->indexOfProperty(property.toUtf8().constData());
    if (index < 0) {
        qCWarning(lcCUtils) << "enumToString:" << target << "has no property" << property;
        return {};
    }

    const auto prop = meta->property(index);
    const auto metaEnum = prop.isEnumType() ? prop.enumerator() : util::metaEnumFor(prop.metaType());
    if (!metaEnum.isValid() || metaEnum.is64Bit()) {
        qCWarning(lcCUtils) << "enumToString: property" << property << "of" << target << "is not a supported enum";
        return {};
    }

    const auto val = value.isValid() ? value : prop.read(target);
    const auto* key = util::enumKeyFor(metaEnum, val);
    if (!key) {
        qCWarning(lcCUtils, "enumToString: no enumerator of %s::%s has the value %lld", metaEnum.scope(),
            metaEnum.name(), val.toLongLong());
        return {};
    }

    return QString::fromUtf8(key);
}

namespace {

// DFS over the visual item tree (childItems), returning the first descendant matching the predicate. Unlike
// QObject::findChild, this walks parentItem/childItems relationships so it traverses the QML visual hierarchy.
template <typename Predicate> QQuickItem* findChildDfs(QQuickItem* root, Predicate&& match) {
    const auto children = root->childItems();
    for (QQuickItem* const child : children) {
        if (match(child)) {
            return child;
        }
        if (QQuickItem* const found = findChildDfs(child, match)) {
            return found;
        }
    }
    return nullptr;
}

// DFS over the visual item tree, appending every descendant matching the predicate to out.
template <typename Predicate> void findChildrenDfs(QQuickItem* root, Predicate&& match, QList<QQuickItem*>& out) {
    const auto children = root->childItems();
    for (QQuickItem* const child : children) {
        if (match(child)) {
            out.append(child);
        }
        findChildrenDfs(child, match, out);
    }
}

} // namespace

QQuickItem* CUtils::findChild(QQuickItem* root, const QString& name) {
    if (!root) {
        return nullptr;
    }

    return findChildDfs(root, [&name](const QQuickItem* item) {
        return item->objectName() == name;
    });
}

QList<QQuickItem*> CUtils::findChildren(QQuickItem* root, const QString& name) {
    QList<QQuickItem*> children;
    if (root) {
        findChildrenDfs(
            root,
            [&name](const QQuickItem* item) {
                return item->objectName() == name;
            },
            children);
    }
    return children;
}

QList<QQuickItem*> CUtils::findChildrenMatching(QQuickItem* root, const QString& pattern) {
    QList<QQuickItem*> children;
    if (root) {
        const QRegularExpression re(pattern);
        findChildrenDfs(
            root,
            [&re](const QQuickItem* item) {
                return re.match(item->objectName()).hasMatch();
            },
            children);
    }
    return children;
}

#ifndef CAELESTIA_VERSION
#define CAELESTIA_VERSION ""
#endif

QString CUtils::version() {
    return QStringLiteral(CAELESTIA_VERSION);
}

QString CUtils::qtVersion() {
    return QStringLiteral(QT_VERSION_STR);
}

namespace {

QStringList collectPapirusBaseDirs() {
    QStringList dirs;
    QSet<QString> seen;
    auto addDir = [&dirs, &seen](const QString& path) {
        const QString cleaned = QDir::cleanPath(path.trimmed());
        if (!cleaned.isEmpty() && !seen.contains(cleaned) && QFileInfo::exists(cleaned)) {
            seen.insert(cleaned);
            dirs.append(cleaned);
        }
    };

    const QString xdgDataHome = qEnvironmentVariable("XDG_DATA_HOME");
    if (!xdgDataHome.isEmpty()) {
        addDir(xdgDataHome + QStringLiteral("/icons"));
    } else {
        const QString home = QDir::homePath();
        if (!home.isEmpty()) {
            addDir(home + QStringLiteral("/.local/share/icons"));
        }
    }

    const QString envPapirus = qEnvironmentVariable("VEYRA_PAPIRUS_ICON_DIR");
    if (!envPapirus.isEmpty()) {
        for (const QString& part : envPapirus.split(u':', Qt::SkipEmptyParts)) {
            addDir(part);
        }
    }

    const QString xdgDataDirs = qEnvironmentVariable("XDG_DATA_DIRS");
    for (const QString& part : xdgDataDirs.split(u':', Qt::SkipEmptyParts)) {
        addDir(part + QStringLiteral("/icons"));
    }

    addDir(QStringLiteral("/run/current-system/sw/share/icons"));
    addDir(QStringLiteral("/usr/share/icons"));
    return dirs;
}

QStringList buildPapirusCandidates(const QString& iconName, const QString& appId, const QString& startupClass) {
    static const QHash<QString, QString> firstPartyAliases = {
        { QStringLiteral("org.veyra.files"), QStringLiteral("system-file-manager") },
        { QStringLiteral("veyra-files"), QStringLiteral("system-file-manager") },
        { QStringLiteral("org.veyra.terminal"), QStringLiteral("utilities-terminal") },
        { QStringLiteral("veyra-terminal"), QStringLiteral("utilities-terminal") },
        { QStringLiteral("org.veyra.settings"), QStringLiteral("preferences-system") },
        { QStringLiteral("org.veyra.nexus"), QStringLiteral("preferences-system") },
        { QStringLiteral("veyra-settings"), QStringLiteral("preferences-system") },
        { QStringLiteral("org.veyra.music"), QStringLiteral("multimedia-audio-player") },
        { QStringLiteral("veyra-music"), QStringLiteral("multimedia-audio-player") },
        { QStringLiteral("org.veyra.video"), QStringLiteral("multimedia-video-player") },
        { QStringLiteral("veyra-video"), QStringLiteral("multimedia-video-player") },
        { QStringLiteral("org.veyra.capture"), QStringLiteral("applets-screenshooter") },
        { QStringLiteral("veyra-capture"), QStringLiteral("applets-screenshooter") },
        { QStringLiteral("org.veyra.viewer"), QStringLiteral("multimedia-photo-viewer") },
        { QStringLiteral("veyra-viewer"), QStringLiteral("multimedia-photo-viewer") },
        { QStringLiteral("org.veyra.archive"), QStringLiteral("archive-manager") },
        { QStringLiteral("veyra-archive"), QStringLiteral("archive-manager") },
        { QStringLiteral("org.nadios.play"), QStringLiteral("software-store") },
        { QStringLiteral("nadi-play"), QStringLiteral("software-store") },
        { QStringLiteral("nadi play"), QStringLiteral("software-store") },
        { QStringLiteral("org.nadios.installer"), QStringLiteral("system-os-installer") },
        { QStringLiteral("nadi-installer"), QStringLiteral("system-os-installer") },
        { QStringLiteral("install nadi os"), QStringLiteral("system-os-installer") },
        { QStringLiteral("kbd-layout-viewer5"), QStringLiteral("input-keyboard") },
        { QStringLiteral("tecla"), QStringLiteral("input-keyboard") },
        { QStringLiteral("org.gnome.tecla"), QStringLiteral("input-keyboard") },
        { QStringLiteral("截图"), QStringLiteral("applets-screenshooter") },
        { QStringLiteral("文件"), QStringLiteral("system-file-manager") },
        { QStringLiteral("终端"), QStringLiteral("utilities-terminal") },
        { QStringLiteral("设置"), QStringLiteral("preferences-system") },
        { QStringLiteral("音乐"), QStringLiteral("multimedia-audio-player") },
        { QStringLiteral("视频"), QStringLiteral("multimedia-video-player") },
        { QStringLiteral("图片查看器"), QStringLiteral("multimedia-photo-viewer") },
        { QStringLiteral("归档管理器"), QStringLiteral("archive-manager") },
    };

    static const QSet<QString> genericSegments = {
        QStringLiteral("app"),
        QStringLiteral("desktop"),
        QStringLiteral("gui"),
        QStringLiteral("client"),
        QStringLiteral("launcher"),
        QStringLiteral("main"),
    };

    static const QStringList imageSuffixes = {
        QStringLiteral(".svg"),
        QStringLiteral(".svgz"),
        QStringLiteral(".png"),
        QStringLiteral(".xpm"),
        QStringLiteral(".ico"),
        QStringLiteral(".webp"),
        QStringLiteral(".jpg"),
        QStringLiteral(".jpeg"),
    };

    QStringList candidates;
    QSet<QString> seen;
    auto pushUnique = [&candidates, &seen](const QString& name) {
        if (!name.isEmpty() && !seen.contains(name)) {
            seen.insert(name);
            candidates.append(name);
        }
    };

    auto normalizeToken = [](QString raw) -> QString {
        raw = raw.trimmed();
        if (raw.isEmpty() || raw.startsWith(QStringLiteral("image://qsimage/"), Qt::CaseInsensitive)) {
            return {};
        }
        if (raw.startsWith(QStringLiteral("image://icon/"), Qt::CaseInsensitive)) {
            raw = raw.mid(13);
            const qsizetype qPos = raw.indexOf(u'?');
            if (qPos >= 0) {
                raw = raw.left(qPos);
            }
        } else if (raw.startsWith(QStringLiteral("file://"), Qt::CaseInsensitive)) {
            raw = QUrl(raw).toLocalFile();
        }
        if (raw.endsWith(QStringLiteral(".desktop"), Qt::CaseInsensitive)) {
            raw.chop(8);
        }
        if (raw.contains(u'/')) {
            const qsizetype slash = raw.lastIndexOf(u'/');
            raw = raw.mid(slash + 1);
        }
        for (const QString& suffix : imageSuffixes) {
            if (raw.endsWith(suffix, Qt::CaseInsensitive)) {
                raw.chop(suffix.size());
                break;
            }
        }
        return raw.trimmed();
    };

    const QStringList rawInputs = { iconName, appId, startupClass };

    for (const QString& raw : rawInputs) {
        const QString token = normalizeToken(raw);
        if (token.isEmpty()) {
            continue;
        }
        const QString alias = firstPartyAliases.value(token.toLower());
        if (!alias.isEmpty()) {
            pushUnique(alias);
        }
    }

    for (const QString& raw : rawInputs) {
        const QString token = normalizeToken(raw);
        if (token.isEmpty()) {
            continue;
        }

        pushUnique(token);
        const QString lower = token.toLower();
        pushUnique(lower);

        if (lower.endsWith(QStringLiteral("-browser")) && lower.size() > 8) {
            pushUnique(lower.chopped(8));
        }

        const qsizetype lastDot = token.lastIndexOf(u'.');
        if (lastDot > 0 && lastDot + 1 < token.size()) {
            const QString seg = token.mid(lastDot + 1);
            const QString segLower = seg.toLower();
            if (seg.size() >= 2 && !genericSegments.contains(segLower)) {
                pushUnique(seg);
                pushUnique(segLower);
            }
        }
    }

    return candidates;
}

QStringList buildPapirusTrayCandidates(const QString& iconSource, const QString& itemId, const QString& title) {
    static const QHash<QString, QStringList> trayAliases = {
        { QStringLiteral("qq"), { QStringLiteral("qq-tray"), QStringLiteral("im-qq") } },
        { QStringLiteral("linuxqq"), { QStringLiteral("qq-tray"), QStringLiteral("im-qq") } },
        { QStringLiteral("tencent-qq"), { QStringLiteral("qq-tray"), QStringLiteral("im-qq") } },
        { QStringLiteral("com.qq.qq"), { QStringLiteral("qq-tray"), QStringLiteral("im-qq") } },
        { QStringLiteral("微信"), { QStringLiteral("wechat"), QStringLiteral("wechat-tray") } },
        { QStringLiteral("wechat"), { QStringLiteral("wechat"), QStringLiteral("wechat-tray") } },
        { QStringLiteral("com.tencent.wechat"), { QStringLiteral("wechat"), QStringLiteral("wechat-tray") } },
    };

    QStringList candidates;
    QSet<QString> seen;
    auto pushUnique = [&candidates, &seen](const QString& name) {
        if (!name.isEmpty() && !seen.contains(name)) {
            seen.insert(name);
            candidates.append(name);
        }
    };

    auto pushAliasVariants = [&pushUnique](const QString& key) {
        const auto it = trayAliases.constFind(key);
        if (it == trayAliases.constEnd()) {
            return;
        }
        for (const QString& alias : it.value()) {
            pushUnique(alias);
        }
    };

    auto addTrayVariants = [&pushUnique, &pushAliasVariants](const QString& rawToken) {
        if (rawToken.isEmpty()) {
            return;
        }
        const QString lower = rawToken.toLower();
        pushAliasVariants(lower);
        for (const QString& base : QStringList { rawToken, lower }) {
            pushUnique(base);
            pushUnique(base + QStringLiteral("-panel"));
            pushUnique(base + QStringLiteral("-tray"));
            pushUnique(base + QStringLiteral("_tray"));
            pushUnique(base + QStringLiteral("-symbolic"));
            pushUnique(QStringLiteral("indicator-") + base);
            pushUnique(base + QStringLiteral("-indicator"));
        }

        for (const QString& suffix :
            QStringList { QStringLiteral("-symbolic"), QStringLiteral("-panel"), QStringLiteral("-tray") }) {
            if (lower.endsWith(suffix) && lower.size() > suffix.size()) {
                const QString stem = rawToken.left(rawToken.size() - suffix.size());
                const QString stemLower = stem.toLower();
                for (const QString& s : QStringList { stem, stemLower }) {
                    pushUnique(s + QStringLiteral("-panel"));
                    pushUnique(s + QStringLiteral("-tray"));
                    pushUnique(s);
                }
            }
        }
    };

    auto parseIconToken = [](QString raw, bool isIconSource) -> QString {
        raw = raw.trimmed();
        if (raw.isEmpty()) {
            return {};
        }
        if (isIconSource) {
            if (raw.startsWith(QStringLiteral("image://qsimage/"), Qt::CaseInsensitive)) {
                return {};
            }
            if (raw.startsWith(QStringLiteral("image://icon/"), Qt::CaseInsensitive)) {
                raw = raw.mid(13);
            }
            const qsizetype qPos = raw.indexOf(u'?');
            if (qPos >= 0) {
                raw = raw.left(qPos);
            }
        }
        if (raw.endsWith(QStringLiteral(".desktop"), Qt::CaseInsensitive)) {
            raw.chop(8);
        }
        if (raw.contains(u'/')) {
            raw = QFileInfo(raw).completeBaseName();
        }
        return raw.trimmed();
    };

    const QString iconToken = parseIconToken(iconSource, true);
    const QString idToken = parseIconToken(itemId, false);
    addTrayVariants(iconToken);
    addTrayVariants(idToken);

    for (const QString& src : QStringList { iconToken, idToken }) {
        const qsizetype lastDot = src.lastIndexOf(u'.');
        if (lastDot > 0 && lastDot + 1 < src.size()) {
            const QString seg = src.mid(lastDot + 1);
            if (seg.size() >= 2) {
                addTrayVariants(seg);
            }
        }
    }

    const QString cleanTitle = title.trimmed();
    if (!cleanTitle.isEmpty() && cleanTitle.size() <= 32) {
        pushAliasVariants(cleanTitle.toLower());
        bool asciiSimple = true;
        for (const QChar ch : cleanTitle) {
            if (ch.unicode() > 0x7F || (!ch.isLetterOrNumber() && ch != u' ' && ch != u'-' && ch != u'_')) {
                asciiSimple = false;
                break;
            }
        }
        if (asciiSimple) {
            const QString normalized = cleanTitle.toLower().replace(u' ', u'-');
            addTrayVariants(normalized);
        }
    }

    return candidates;
}

QString lookupPapirusCached(
    const QString& cacheKey, const QStringList& candidates, const QStringList& themes, const QStringList& subDirs) {
    static QMutex cacheMutex;
    static QHash<QString, QString> cache;
    {
        QMutexLocker lock(&cacheMutex);
        const auto it = cache.constFind(cacheKey);
        if (it != cache.constEnd()) {
            return it.value();
        }
    }

    QString resolved;
    if (!candidates.isEmpty()) {
        const QStringList baseDirs = collectPapirusBaseDirs();
        static const QStringList exts = { QStringLiteral(".svg"), QStringLiteral(".png") };

        for (const QString& baseDir : baseDirs) {
            for (const QString& theme : themes) {
                const QString themeRoot = baseDir + u'/' + theme;
                if (!QFileInfo::exists(themeRoot)) {
                    continue;
                }
                for (const QString& candidate : candidates) {
                    for (const QString& subDir : subDirs) {
                        const QString dirPath = themeRoot + u'/' + subDir;
                        if (!QFileInfo::exists(dirPath)) {
                            continue;
                        }
                        for (const QString& ext : exts) {
                            const QString filePath = dirPath + u'/' + candidate + ext;
                            if (QFileInfo::exists(filePath)) {
                                resolved = QUrl::fromLocalFile(filePath).toString();
                                break;
                            }
                        }
                        if (!resolved.isEmpty()) {
                            break;
                        }
                    }
                    if (!resolved.isEmpty()) {
                        break;
                    }
                }
                if (!resolved.isEmpty()) {
                    break;
                }
            }
            if (!resolved.isEmpty()) {
                break;
            }
        }
    }

    {
        QMutexLocker lock(&cacheMutex);
        if (cache.size() >= 4096) {
            cache.clear();
        }
        cache.insert(cacheKey, resolved);
    }
    return resolved;
}

} // namespace

QString CUtils::resolvePapirusIcon(
    const QString& iconName, const QString& appId, const QString& startupClass, bool dark) {
    const QString cacheKey = QStringLiteral("app|%1|%2|%3|%4")
                                 .arg(dark ? QLatin1Char('1') : QLatin1Char('0'), iconName, appId, startupClass);
    const QStringList candidates = buildPapirusCandidates(iconName, appId, startupClass);
    const QStringList themes = dark
        ? QStringList { QStringLiteral("Papirus-Dark"), QStringLiteral("Papirus") }
        : QStringList { QStringLiteral("Papirus-Light"), QStringLiteral("Papirus") };
    static const QStringList subDirs = {
        QStringLiteral("64x64/apps"),
        QStringLiteral("48x48/apps"),
        QStringLiteral("128x128/apps"),
        QStringLiteral("96x96/apps"),
        QStringLiteral("32x32/apps"),
        QStringLiteral("64x64/places"),
        QStringLiteral("64x64/devices"),
        QStringLiteral("64x64/mimetypes"),
        QStringLiteral("48x48/places"),
        QStringLiteral("48x48/devices"),
        QStringLiteral("48x48/mimetypes"),
    };
    return lookupPapirusCached(cacheKey, candidates, themes, subDirs);
}

QString CUtils::resolvePapirusTrayIcon(
    const QString& iconSource, const QString& itemId, const QString& title, bool dark) {
    const QString cacheKey = QStringLiteral("tray|%1|%2|%3|%4")
                                 .arg(dark ? QLatin1Char('1') : QLatin1Char('0'), iconSource, itemId, title);
    const QStringList candidates = buildPapirusTrayCandidates(iconSource, itemId, title);
    const QStringList themes = dark
        ? QStringList { QStringLiteral("Papirus-Dark"), QStringLiteral("Papirus") }
        : QStringList { QStringLiteral("Papirus-Light"), QStringLiteral("Papirus") };
    static const QStringList subDirs = {
        QStringLiteral("24x24/panel"),
        QStringLiteral("22x22/panel"),
        QStringLiteral("16x16/panel"),
        QStringLiteral("24x24/actions"),
        QStringLiteral("22x22/actions"),
        QStringLiteral("16x16/actions"),
        QStringLiteral("symbolic/status"),
        QStringLiteral("symbolic/apps"),
    };
    return lookupPapirusCached(cacheKey, candidates, themes, subDirs);
}

} // namespace caelestia::shell
