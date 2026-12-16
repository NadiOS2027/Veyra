#include "portal_dialog_controller.hpp"

#include <QCoreApplication>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QIcon>
#include <QPixmap>
#include <QTextStream>
#include <QUrl>

#include <cstdio>

namespace veyra::portal_dialog {

namespace {

QStringList defaultDesktopSearchDirs() {
    QStringList dirs;
    const QString dataHome = qEnvironmentVariable("XDG_DATA_HOME");
    if (!dataHome.isEmpty()) {
        dirs << (dataHome + QStringLiteral("/applications"));
    } else {
        const QString home = QDir::homePath();
        if (!home.isEmpty())
            dirs << (home + QStringLiteral("/.local/share/applications"));
    }

    const QString dataDirs = qEnvironmentVariable("XDG_DATA_DIRS");
    for (const QString& rawDir : dataDirs.split(QLatin1Char(':'), Qt::SkipEmptyParts)) {
        const QString trimmed = rawDir.trimmed();
        if (!trimmed.isEmpty())
            dirs << (trimmed + QStringLiteral("/applications"));
    }

    const QStringList fallbacks = {
        QStringLiteral("/run/current-system/sw/share/applications"),
        QStringLiteral("/etc/profiles/per-user/") + qEnvironmentVariable("USER") + QStringLiteral("/share/applications"),
        QStringLiteral("/usr/local/share/applications"),
        QStringLiteral("/usr/share/applications"),
    };
    for (const QString& dir : fallbacks) {
        if (!dirs.contains(dir))
            dirs << dir;
    }
    return dirs;
}

QString pickLocalizedValue(
    const QVariantMap& entries,
    const QString& baseKey,
    bool preferChinese) {
    if (preferChinese) {
        const QString zhCn = entries.value(baseKey + QStringLiteral("[zh_CN]")).toString().trimmed();
        if (!zhCn.isEmpty())
            return zhCn;
        const QString zh = entries.value(baseKey + QStringLiteral("[zh]")).toString().trimmed();
        if (!zh.isEmpty())
            return zh;
    }
    return entries.value(baseKey).toString().trimmed();
}

} // namespace

ThemeIconProvider::ThemeIconProvider()
    : QQuickImageProvider(QQuickImageProvider::Pixmap) {}

QPixmap ThemeIconProvider::requestPixmap(
    const QString& id,
    QSize* size,
    const QSize& requestedSize) {
    const QString decoded = QUrl::fromPercentEncoding(id.toUtf8()).trimmed();
    if (decoded.isEmpty())
        return {};

    const int targetW = requestedSize.width() > 0 ? requestedSize.width() : 48;
    const int targetH = requestedSize.height() > 0 ? requestedSize.height() : 48;

    QIcon icon;
    if (decoded.startsWith(QLatin1Char('/')) && QFileInfo::exists(decoded)) {
        icon = QIcon(decoded);
    } else {
        icon = QIcon::fromTheme(decoded);
        if (icon.isNull() && (decoded.endsWith(QStringLiteral(".png")) || decoded.endsWith(QStringLiteral(".svg")))) {
            const int dot = decoded.lastIndexOf(QLatin1Char('.'));
            if (dot > 0)
                icon = QIcon::fromTheme(decoded.left(dot));
        }
    }

    if (icon.isNull())
        return {};

    const QPixmap pm = icon.pixmap(QSize(targetW, targetH));
    if (pm.isNull())
        return {};
    if (size)
        *size = pm.size();
    return pm;
}

DesktopAppInfo parseDesktopEntryContent(
    const QString& desktopId,
    const QString& content,
    bool preferChinese) {
    DesktopAppInfo info;
    info.id = desktopId;
    info.name = desktopId;

    bool inDesktopEntry = false;
    QVariantMap entries;

    const QStringList lines = content.split(QLatin1Char('\n'));
    for (const QString& rawLine : lines) {
        const QString line = rawLine.trimmed();
        if (line.isEmpty() || line.startsWith(QLatin1Char('#')))
            continue;
        if (line.startsWith(QLatin1Char('[')) && line.endsWith(QLatin1Char(']'))) {
            if (line == QStringLiteral("[Desktop Entry]")) {
                inDesktopEntry = true;
                continue;
            }
            if (inDesktopEntry)
                break;
            continue;
        }
        if (!inDesktopEntry)
            continue;
        const int eq = line.indexOf(QLatin1Char('='));
        if (eq <= 0)
            continue;
        const QString key = line.left(eq).trimmed();
        const QString val = line.mid(eq + 1).trimmed();
        if (!entries.contains(key))
            entries.insert(key, val);
    }

    const QString resolvedName = pickLocalizedValue(entries, QStringLiteral("Name"), preferChinese);
    if (!resolvedName.isEmpty())
        info.name = resolvedName;

    QString resolvedDesc = pickLocalizedValue(entries, QStringLiteral("Comment"), preferChinese);
    if (resolvedDesc.isEmpty())
        resolvedDesc = pickLocalizedValue(entries, QStringLiteral("GenericName"), preferChinese);
    info.description = resolvedDesc;

    info.iconName = entries.value(QStringLiteral("Icon")).toString().trimmed();
    return info;
}

DesktopAppInfo resolveDesktopAppInfo(
    const QString& desktopId,
    bool preferChinese,
    const QStringList& extraSearchDirs) {
    const QString cleanId = desktopId.trimmed();
    const QString fileName = cleanId.endsWith(QStringLiteral(".desktop"))
        ? cleanId
        : (cleanId + QStringLiteral(".desktop"));

    QStringList searchDirs = extraSearchDirs;
    for (const QString& dir : defaultDesktopSearchDirs()) {
        if (!searchDirs.contains(dir))
            searchDirs << dir;
    }

    for (const QString& dirPath : searchDirs) {
        if (dirPath.isEmpty())
            continue;
        const QString candidate = QDir(dirPath).filePath(fileName);
        QFile f(candidate);
        if (f.exists() && f.open(QIODevice::ReadOnly | QIODevice::Text)) {
            QTextStream stream(&f);
            return parseDesktopEntryContent(cleanId, stream.readAll(), preferChinese);
        }
    }

    DesktopAppInfo fallback;
    fallback.id = cleanId;
    fallback.name = cleanId.endsWith(QStringLiteral(".desktop"))
        ? cleanId.left(cleanId.size() - 8)
        : cleanId;
    fallback.description = cleanId;
    return fallback;
}

PortalDialogController::PortalDialogController(
    QString mode,
    QVariantMap request,
    bool preferChinese,
    QStringList searchDirs,
    QObject* parent)
    : QObject(parent)
    , m_mode(std::move(mode)) {
    m_contentType = request.value(QStringLiteral("content_type")).toString().trimmed();
    m_filename = request.value(QStringLiteral("filename")).toString().trimmed();

    if (m_mode == QStringLiteral("consent")) {
        const QString rawTitle = request.value(QStringLiteral("title")).toString().trimmed();
        const QString rawBody = request.value(QStringLiteral("body")).toString().trimmed();
        const QString appId = request.value(QStringLiteral("app_id")).toString().trimmed();
        const QString portal = request.value(QStringLiteral("portal")).toString().trimmed();

        m_title = !rawTitle.isEmpty()
            ? rawTitle
            : (preferChinese ? QStringLiteral("权限请求") : QStringLiteral("Permission Request"));
        m_body = !rawBody.isEmpty()
            ? rawBody
            : (preferChinese
                ? QStringLiteral("应用“%1”请求访问权限（%2）。")
                      .arg(appId.isEmpty() ? QStringLiteral("unknown") : appId,
                           portal.isEmpty() ? QStringLiteral("desktop") : portal)
                : QStringLiteral("Application '%1' requests access (%2).")
                      .arg(appId.isEmpty() ? QStringLiteral("unknown") : appId,
                           portal.isEmpty() ? QStringLiteral("desktop") : portal));
        return;
    }

    const QString rawTitle = request.value(QStringLiteral("title")).toString().trimmed();
    m_title = !rawTitle.isEmpty()
        ? rawTitle
        : (preferChinese ? QStringLiteral("打开方式") : QStringLiteral("Open With"));

    if (!m_filename.isEmpty()) {
        m_subtitle = preferChinese
            ? QStringLiteral("选择一个应用以打开 “%1”").arg(m_filename)
            : QStringLiteral("Choose an application to open \"%1\"").arg(m_filename);
    } else {
        m_subtitle = preferChinese
            ? QStringLiteral("选择一个应用程序以打开此项目")
            : QStringLiteral("Choose an application to open this item");
    }

    const QVariantList rawChoices = request.value(QStringLiteral("choices")).toList();
    QStringList choiceIds;
    for (const QVariant& item : rawChoices) {
        const QString id = item.toString().trimmed();
        if (id.isEmpty() || choiceIds.contains(id))
            continue;
        choiceIds << id;

        const DesktopAppInfo info = resolveDesktopAppInfo(id, preferChinese, searchDirs);
        QVariantMap row;
        row.insert(QStringLiteral("id"), info.id);
        row.insert(QStringLiteral("name"), info.name);
        row.insert(QStringLiteral("description"),
                   info.description.isEmpty() ? info.id : info.description);
        row.insert(QStringLiteral("iconName"), info.iconName);
        row.insert(QStringLiteral("hasIcon"), !info.iconName.isEmpty());
        m_choices.push_back(row);
    }

    const QString lastChoice = request.value(QStringLiteral("last_choice")).toString().trimmed();
    if (!lastChoice.isEmpty() && choiceIds.contains(lastChoice)) {
        m_selectedId = lastChoice;
    } else if (!choiceIds.isEmpty()) {
        m_selectedId = choiceIds.first();
    }
}

void PortalDialogController::setSelectedId(const QString& id) {
    if (m_selectedId == id)
        return;
    m_selectedId = id;
    emit selectedIdChanged();
}

void PortalDialogController::acceptChoice(const QString& id) {
    if (m_decided)
        return;
    const QString chosen = id.trimmed();
    if (chosen.isEmpty())
        return;
    m_decided = true;
    const QByteArray bytes = (chosen + QStringLiteral("\n")).toUtf8();
    std::fwrite(bytes.constData(), 1, static_cast<size_t>(bytes.size()), stdout);
    std::fflush(stdout);
    QCoreApplication::exit(0);
}

void PortalDialogController::acceptConsent() {
    if (m_decided)
        return;
    m_decided = true;
    QCoreApplication::exit(0);
}

void PortalDialogController::cancel() {
    if (m_decided)
        return;
    m_decided = true;
    QCoreApplication::exit(1);
}

} // namespace veyra::portal_dialog
