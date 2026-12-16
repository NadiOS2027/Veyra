#include "desktopappregistry.hpp"

#include <qdir.h>
#include <qfile.h>
#include <qfileinfo.h>
#include <qlocale.h>
#include <qloggingcategory.h>
#include <qprocess.h>
#include <qset.h>
#include <qstandardpaths.h>
#include <qtextstream.h>

#include <algorithm>
#include <optional>

namespace {

Q_LOGGING_CATEGORY(lcDesktopAppRegistry, "caelestia.desktopappregistry", QtInfoMsg)

using Qt::StringLiterals::operator""_s;

QStringList buildLocaleCandidates() {
    QStringList rawLocales;
    for (const char* envName : { "LC_ALL", "LC_MESSAGES", "LANGUAGE", "LANG" }) {
        const QString val = qEnvironmentVariable(envName).trimmed();
        if (val.isEmpty()) {
            continue;
        }
        if (qstrcmp(envName, "LANGUAGE") == 0) {
            for (const QString& part : val.split(u':', Qt::SkipEmptyParts)) {
                rawLocales.append(part.trimmed());
            }
        } else {
            rawLocales.append(val);
            break;
        }
    }

    const QString sysName = QLocale::system().name();
    if (!sysName.isEmpty()) {
        rawLocales.append(sysName);
    }

    QStringList out;
    QSet<QString> seen;
    auto addCandidate = [&out, &seen](const QString& c) {
        if (!c.isEmpty() && !seen.contains(c)) {
            seen.insert(c);
            out.append(c);
        }
    };

    for (QString loc : rawLocales) {
        if (loc == u"C"_s || loc == u"POSIX"_s) {
            continue;
        }
        // Format: lang[_COUNTRY][.ENCODING][@MODIFIER]
        QString modifier;
        const qsizetype atIdx = loc.indexOf(u'@');
        if (atIdx >= 0) {
            modifier = loc.mid(atIdx);
            loc = loc.left(atIdx);
        }
        const qsizetype dotIdx = loc.indexOf(u'.');
        if (dotIdx >= 0) {
            loc = loc.left(dotIdx);
        }
        const qsizetype underIdx = loc.indexOf(u'_');
        const QString lang = underIdx >= 0 ? loc.left(underIdx) : loc;
        const QString country = underIdx >= 0 ? loc.mid(underIdx) : QString();

        if (!country.isEmpty() && !modifier.isEmpty()) {
            addCandidate(lang + country + modifier);
        }
        if (!country.isEmpty()) {
            addCandidate(lang + country);
        }
        if (!modifier.isEmpty()) {
            addCandidate(lang + modifier);
        }
        addCandidate(lang);
    }

    return out;
}

QString unescapeDesktopString(const QString& value) {
    QString out;
    out.reserve(value.size());
    for (qsizetype i = 0; i < value.size(); ++i) {
        const QChar ch = value.at(i);
        if (ch == u'\\' && i + 1 < value.size()) {
            const QChar next = value.at(i + 1);
            switch (next.unicode()) {
            case 's':
                out.append(u' ');
                ++i;
                continue;
            case 'n':
                out.append(u'\n');
                ++i;
                continue;
            case 't':
                out.append(u'\t');
                ++i;
                continue;
            case 'r':
                out.append(u'\r');
                ++i;
                continue;
            case '\\':
                out.append(u'\\');
                ++i;
                continue;
            default:
                break;
            }
        }
        out.append(ch);
    }
    return out;
}

QStringList tokenizeExec(const QString& execLine, const QString& name, const QString& icon, const QString& desktopPath) {
    QStringList rawArgs;
    QString current;
    bool inToken = false;
    bool inQuotes = false;

    for (qsizetype i = 0; i < execLine.size(); ++i) {
        const QChar ch = execLine.at(i);
        if (inQuotes) {
            if (ch == u'"') {
                inQuotes = false;
            } else if (ch == u'\\' && i + 1 < execLine.size()) {
                const QChar next = execLine.at(i + 1);
                if (next == u'"' || next == u'`' || next == u'$' || next == u'\\') {
                    current.append(next);
                    ++i;
                } else {
                    current.append(ch);
                }
            } else {
                current.append(ch);
            }
        } else {
            if (ch == u'"') {
                inQuotes = true;
                inToken = true;
            } else if (ch.isSpace()) {
                if (inToken) {
                    rawArgs.append(current);
                    current.clear();
                    inToken = false;
                }
            } else {
                current.append(ch);
                inToken = true;
            }
        }
    }
    if (inToken) {
        rawArgs.append(current);
    }

    QStringList expanded;
    expanded.reserve(rawArgs.size());
    for (const QString& arg : rawArgs) {
        if (arg == u"%f"_s || arg == u"%F"_s || arg == u"%u"_s || arg == u"%U"_s
            || arg == u"%d"_s || arg == u"%D"_s || arg == u"%n"_s || arg == u"%N"_s
            || arg == u"%v"_s || arg == u"%m"_s) {
            continue;
        }
        if (arg == u"%i"_s) {
            if (!icon.isEmpty()) {
                expanded.append(u"--icon"_s);
                expanded.append(icon);
            }
            continue;
        }
        if (arg == u"%c"_s) {
            if (!name.isEmpty()) {
                expanded.append(name);
            }
            continue;
        }
        if (arg == u"%k"_s) {
            expanded.append(desktopPath);
            continue;
        }

        QString out;
        out.reserve(arg.size());
        for (qsizetype i = 0; i < arg.size(); ++i) {
            const QChar ch = arg.at(i);
            if (ch == u'%' && i + 1 < arg.size()) {
                const QChar code = arg.at(i + 1);
                if (code == u'%') {
                    out.append(u'%');
                    ++i;
                    continue;
                }
                if (code == u'c') {
                    out.append(name);
                    ++i;
                    continue;
                }
                if (code == u'k') {
                    out.append(desktopPath);
                    ++i;
                    continue;
                }
                if (code == u'f' || code == u'F' || code == u'u' || code == u'U'
                    || code == u'd' || code == u'D' || code == u'n' || code == u'N'
                    || code == u'v' || code == u'm' || code == u'i') {
                    ++i;
                    continue;
                }
            }
            out.append(ch);
        }
        if (!out.isEmpty() || arg.isEmpty()) {
            expanded.append(out);
        }
    }

    // Collapse empty Flatpak file-forwarding marker pairs (e.g. `@@u %U @@` -> empty).
    QStringList cleaned;
    cleaned.reserve(expanded.size());
    for (qsizetype i = 0; i < expanded.size(); ++i) {
        const QString& cur = expanded.at(i);
        if ((cur == u"@@u"_s || cur == u"@@"_s) && i + 1 < expanded.size() && expanded.at(i + 1) == u"@@"_s) {
            ++i;
            continue;
        }
        cleaned.append(cur);
    }
    return cleaned;
}

bool hasChromiumMarkerInDir(const QString& dirPath) {
    static const QStringList markers = {
        u"chrome_100_percent.pak"_s,
        u"chrome_200_percent.pak"_s,
        u"v8_context_snapshot.bin"_s,
        u"libvk_swiftshader.so"_s,
        u"libcef.so"_s,
    };
    const QDir dir(dirPath);
    if (!dir.exists()) {
        return false;
    }
    for (const QString& marker : markers) {
        if (QFileInfo::exists(dir.filePath(marker))) {
            return true;
        }
    }
    return false;
}

bool isFlatpakChromiumApp(const QString& appId) {
    if (appId.isEmpty()) {
        return false;
    }

    QStringList roots;
    const QString userOverride = qEnvironmentVariable("FLATPAK_USER_DIR").trimmed();
    if (!userOverride.isEmpty()) {
        roots.append(userOverride);
    } else {
        const QString home = QDir::homePath();
        if (!home.isEmpty()) {
            roots.append(home + u"/.local/share/flatpak"_s);
        }
    }
    const QString sysOverride = qEnvironmentVariable("FLATPAK_SYSTEM_DIR").trimmed();
    roots.append(sysOverride.isEmpty() ? u"/var/lib/flatpak"_s : sysOverride);

    static const QStringList subdirsToScan = {
        u"bin"_s,
        u"lib"_s,
        u"share"_s,
        u"extra"_s,
    };

    for (const QString& root : roots) {
        const QString filesDir = QDir::cleanPath(u"%1/app/%2/current/active/files"_s.arg(root, appId));
        if (!QFileInfo(filesDir).isDir()) {
            continue;
        }
        if (QFileInfo::exists(filesDir + u"/bin/zypak-wrapper"_s)
            || QFileInfo::exists(filesDir + u"/bin/zypak-helper"_s)
            || hasChromiumMarkerInDir(filesDir)) {
            return true;
        }
        for (const QString& sub : subdirsToScan) {
            const QString subPath = filesDir + u'/' + sub;
            if (!QFileInfo(subPath).isDir()) {
                continue;
            }
            if (hasChromiumMarkerInDir(subPath)) {
                return true;
            }
            const QDir subDir(subPath);
            const QFileInfoList nested = subDir.entryInfoList(QDir::Dirs | QDir::NoDotAndDotDot);
            for (const QFileInfo& child : nested) {
                if (hasChromiumMarkerInDir(child.filePath())) {
                    return true;
                }
            }
        }
    }
    return false;
}

bool isNativeChromiumCommand(const QStringList& command) {
    if (command.isEmpty()) {
        return false;
    }

    static const QSet<QString> knownBins = {
        u"chromium"_s,
        u"chromium-browser"_s,
        u"google-chrome"_s,
        u"google-chrome-stable"_s,
        u"brave"_s,
        u"brave-browser"_s,
        u"vivaldi"_s,
        u"microsoft-edge"_s,
        u"electron"_s,
        u"code"_s,
        u"cursor"_s,
        u"discord"_s,
        u"obsidian"_s,
        u"slack"_s,
        u"spotify"_s,
        u"chatgpt"_s,
    };

    const QString rawProg = command.first();
    const QString rawBase = QFileInfo(rawProg).fileName().toLower();
    if (knownBins.contains(rawBase) || rawBase.startsWith(u"chromium"_s) || rawBase.startsWith(u"electron"_s)) {
        return true;
    }

    QString resolved = rawProg.contains(u'/') ? rawProg : QStandardPaths::findExecutable(rawProg);
    if (resolved.isEmpty()) {
        return false;
    }
    const QString canonical = QFileInfo(resolved).canonicalFilePath();
    if (!canonical.isEmpty()) {
        resolved = canonical;
    }
    const QFileInfo resolvedInfo(resolved);
    const QString canonBase = resolvedInfo.fileName().toLower();
    if (knownBins.contains(canonBase) || canonBase.startsWith(u"chromium"_s) || canonBase.startsWith(u"electron"_s)) {
        return true;
    }

    const QString exeDir = resolvedInfo.path();
    if (hasChromiumMarkerInDir(exeDir)
        || hasChromiumMarkerInDir(QDir::cleanPath(exeDir + u"/../lib"_s))
        || hasChromiumMarkerInDir(QDir::cleanPath(exeDir + u"/../libexec"_s))) {
        return true;
    }
    return false;
}

qsizetype findFlatpakAppIdIndex(const QStringList& command) {
    if (command.size() < 3) {
        return -1;
    }
    if (QFileInfo(command.first()).fileName() != u"flatpak"_s || command.at(1) != u"run"_s) {
        return -1;
    }

    static const QSet<QString> valueOpts = {
        u"--branch"_s,
        u"--arch"_s,
        u"--command"_s,
        u"--cwd"_s,
        u"--runtime"_s,
        u"--runtime-version"_s,
        u"--env"_s,
        u"--filesystem"_s,
        u"--socket"_s,
        u"--nosocket"_s,
        u"--device"_s,
        u"--share"_s,
        u"--unshare"_s,
        u"--talk-name"_s,
        u"--own-name"_s,
        u"--system-talk-name"_s,
        u"--system-own-name"_s,
        u"--persist"_s,
    };

    for (qsizetype i = 2; i < command.size(); ++i) {
        const QString& arg = command.at(i);
        if (arg == u"--"_s) {
            return (i + 1 < command.size()) ? (i + 1) : -1;
        }
        if (arg.startsWith(u'-')) {
            if (!arg.contains(u'=') && valueOpts.contains(arg)) {
                ++i;
            }
            continue;
        }
        return i;
    }
    return -1;
}

QStringList augmentChromiumSupersampleArgs(QStringList command) {
    static const QString flagMemMb = u"--force-gpu-mem-available-mb=4096"_s;
    static const QString memMbPrefix = u"--force-gpu-mem-available-mb="_s;
    static const QString flagDiscardMb = u"--force-gpu-mem-discardable-limit-mb=2048"_s;
    static const QString discardMbPrefix = u"--force-gpu-mem-discardable-limit-mb="_s;

    qsizetype startIdx = -1;
    qsizetype insertPos = -1;
    const qsizetype appIdIdx = findFlatpakAppIdIndex(command);
    if (appIdIdx >= 0) {
        if (!isFlatpakChromiumApp(command.at(appIdIdx))) {
            return command;
        }
        startIdx = appIdIdx + 1;
        insertPos = appIdIdx + 1;
    } else if (isNativeChromiumCommand(command)) {
        startIdx = 1;
        insertPos = command.size();
    } else {
        return command;
    }

    bool hasMemMb = false;
    bool hasDiscardMb = false;
    for (qsizetype i = startIdx; i < command.size(); ++i) {
        const QString& arg = command.at(i);
        if (arg.startsWith(memMbPrefix)) {
            hasMemMb = true;
        } else if (arg.startsWith(discardMbPrefix)) {
            hasDiscardMb = true;
        }
    }
    if (!hasMemMb) {
        command.insert(insertPos++, flagMemMb);
    }
    if (!hasDiscardMb) {
        command.insert(insertPos, flagDiscardMb);
    }
    return command;
}

QStringList currentDesktopNames() {
    const QString raw = qEnvironmentVariable("XDG_CURRENT_DESKTOP");
    QStringList out;
    for (const QString& part : raw.split(u':', Qt::SkipEmptyParts)) {
        const QString trimmed = part.trimmed().toLower();
        if (!trimmed.isEmpty()) {
            out.append(trimmed);
        }
    }
    if (out.isEmpty()) {
        out.append(u"veyra"_s);
    }
    return out;
}

bool matchesDesktopList(const QString& semiList, const QStringList& desktops) {
    for (const QString& item : semiList.split(u';', Qt::SkipEmptyParts)) {
        if (desktops.contains(item.trimmed().toLower())) {
            return true;
        }
    }
    return false;
}

QString localizedValue(const QHash<QString, QString>& map, const QString& baseKey, const QStringList& locales) {
    for (const QString& loc : locales) {
        const QString k = u"%1[%2]"_s.arg(baseKey, loc);
        const auto it = map.constFind(k);
        if (it != map.constEnd() && !it.value().isEmpty()) {
            return unescapeDesktopString(it.value());
        }
    }
    const auto it = map.constFind(baseKey);
    if (it != map.constEnd()) {
        return unescapeDesktopString(it.value());
    }
    return {};
}

QStringList parseSemicolonList(const QString& raw) {
    QStringList out;
    QString cur;
    for (qsizetype i = 0; i < raw.size(); ++i) {
        const QChar ch = raw.at(i);
        if (ch == u'\\' && i + 1 < raw.size() && raw.at(i + 1) == u';') {
            cur.append(u';');
            ++i;
        } else if (ch == u';') {
            const QString trimmed = cur.trimmed();
            if (!trimmed.isEmpty()) {
                out.append(trimmed);
            }
            cur.clear();
        } else {
            cur.append(ch);
        }
    }
    const QString trimmed = cur.trimmed();
    if (!trimmed.isEmpty()) {
        out.append(trimmed);
    }
    return out;
}

QStringList applicationDirectories() {
    QStringList rawDirs;

    QString dataHome = qEnvironmentVariable("XDG_DATA_HOME").trimmed();
    if (dataHome.isEmpty()) {
        const QString home = QDir::homePath();
        if (!home.isEmpty()) {
            dataHome = home + u"/.local/share"_s;
        }
    }
    if (!dataHome.isEmpty()) {
        rawDirs.append(dataHome + u"/applications"_s);
    }

    const QString home = QDir::homePath();
    if (!home.isEmpty()) {
        rawDirs.append(home + u"/.local/share/flatpak/exports/share/applications"_s);
    }
    rawDirs.append(u"/var/lib/flatpak/exports/share/applications"_s);

    QString dataDirs = qEnvironmentVariable("XDG_DATA_DIRS").trimmed();
    if (dataDirs.isEmpty()) {
        dataDirs = u"/run/current-system/sw/share:/usr/local/share:/usr/share"_s;
    }
    for (const QString& d : dataDirs.split(u':', Qt::SkipEmptyParts)) {
        const QString cleaned = QDir::cleanPath(d.trimmed());
        if (!cleaned.isEmpty()) {
            rawDirs.append(cleaned + u"/applications"_s);
        }
    }

    const QString user = qEnvironmentVariable("USER").trimmed();
    if (!user.isEmpty()) {
        rawDirs.append(u"/etc/profiles/per-user/%1/share/applications"_s.arg(user));
    }
    rawDirs.append(u"/run/current-system/sw/share/applications"_s);

    QStringList deduped;
    QSet<QString> seen;
    for (const QString& dir : rawDirs) {
        const QString cleaned = QDir::cleanPath(dir);
        if (!cleaned.isEmpty() && !seen.contains(cleaned)) {
            seen.insert(cleaned);
            deduped.append(cleaned);
        }
    }
    return deduped;
}

void collectFilesAndSubdirs(
    const QString& dirPath,
    const QString& relPrefix,
    QSet<QString>& visitedCanonicalDirs,
    QStringList& subdirsOut,
    QList<QPair<QString, QString>>& desktopFilesOut) {
    const QFileInfo dirInfo(dirPath);
    if (!dirInfo.exists() || !dirInfo.isDir()) {
        return;
    }
    const QString canonical = dirInfo.canonicalFilePath();
    if (canonical.isEmpty() || visitedCanonicalDirs.contains(canonical)) {
        return;
    }
    visitedCanonicalDirs.insert(canonical);
    subdirsOut.append(dirPath);

    const QDir dir(dirPath);
    const QFileInfoList children = dir.entryInfoList(
        QDir::Files | QDir::Dirs | QDir::NoDotAndDotDot | QDir::Readable,
        QDir::Name);
    for (const QFileInfo& fi : children) {
        if (fi.isDir()) {
            const QString nextPrefix = relPrefix.isEmpty() ? fi.fileName() : u"%1/%2"_s.arg(relPrefix, fi.fileName());
            collectFilesAndSubdirs(fi.filePath(), nextPrefix, visitedCanonicalDirs, subdirsOut, desktopFilesOut);
        } else if (fi.isFile() && fi.fileName().endsWith(u".desktop"_s)) {
            const QString relPath = relPrefix.isEmpty() ? fi.fileName() : u"%1/%2"_s.arg(relPrefix, fi.fileName());
            desktopFilesOut.append({ relPath, fi.filePath() });
        }
    }
}

std::optional<caelestia::shell::models::ParsedDesktopEntry> parseDesktopFile(
    const QString& id,
    const QString& filePath,
    const QStringList& locales,
    const QStringList& desktops) {
    QFile file(filePath);
    if (!file.open(QIODevice::ReadOnly | QIODevice::Text)) {
        return std::nullopt;
    }

    QTextStream in(&file);
    QHash<QString, QString> fields;
    bool inDesktopEntry = false;
    bool foundGroup = false;

    while (!in.atEnd()) {
        const QString line = in.readLine().trimmed();
        if (line.isEmpty() || line.startsWith(u'#')) {
            continue;
        }
        if (line.startsWith(u'[') && line.endsWith(u']')) {
            if (foundGroup && inDesktopEntry) {
                break;
            }
            inDesktopEntry = (line == u"[Desktop Entry]"_s);
            foundGroup = foundGroup || inDesktopEntry;
            continue;
        }
        if (!inDesktopEntry) {
            continue;
        }
        const qsizetype eqIdx = line.indexOf(u'=');
        if (eqIdx <= 0) {
            continue;
        }
        const QString key = line.left(eqIdx).trimmed();
        const QString val = line.mid(eqIdx + 1).trimmed();
        fields.insert(key, val);
    }

    if (!foundGroup) {
        return std::nullopt;
    }

    if (fields.value(u"Type"_s) != u"Application"_s) {
        return std::nullopt;
    }
    if (fields.value(u"Hidden"_s).compare(u"true"_s, Qt::CaseInsensitive) == 0) {
        return std::nullopt;
    }
    if (fields.value(u"NoDisplay"_s).compare(u"true"_s, Qt::CaseInsensitive) == 0) {
        return std::nullopt;
    }

    const QString onlyShowIn = fields.value(u"OnlyShowIn"_s);
    if (!onlyShowIn.isEmpty() && !matchesDesktopList(onlyShowIn, desktops)) {
        return std::nullopt;
    }
    const QString notShowIn = fields.value(u"NotShowIn"_s);
    if (!notShowIn.isEmpty() && matchesDesktopList(notShowIn, desktops)) {
        return std::nullopt;
    }

    const QString tryExec = unescapeDesktopString(fields.value(u"TryExec"_s));
    if (!tryExec.isEmpty()) {
        if (tryExec.contains(u'/')) {
            const QFileInfo fi(tryExec);
            if (!fi.exists() || !fi.isExecutable()) {
                return std::nullopt;
            }
        } else if (QStandardPaths::findExecutable(tryExec).isEmpty()) {
            return std::nullopt;
        }
    }

    const QString name = localizedValue(fields, u"Name"_s, locales);
    if (name.isEmpty()) {
        return std::nullopt;
    }

    const QString execRaw = fields.value(u"Exec"_s);
    if (execRaw.isEmpty()) {
        return std::nullopt;
    }

    const QString icon = unescapeDesktopString(fields.value(u"Icon"_s));
    QStringList command = tokenizeExec(unescapeDesktopString(execRaw), name, icon, filePath);
    if (command.isEmpty()) {
        return std::nullopt;
    }
    command = augmentChromiumSupersampleArgs(std::move(command));

    caelestia::shell::models::ParsedDesktopEntry entry;
    entry.id = id;
    entry.name = name;
    entry.comment = localizedValue(fields, u"Comment"_s, locales);
    entry.genericName = localizedValue(fields, u"GenericName"_s, locales);
    entry.icon = icon;
    entry.execString = execRaw;
    entry.command = command;
    entry.workingDirectory = unescapeDesktopString(fields.value(u"Path"_s));
    entry.startupClass = unescapeDesktopString(fields.value(u"StartupWMClass"_s));
    entry.categories = parseSemicolonList(fields.value(u"Categories"_s));
    entry.keywords = parseSemicolonList(localizedValue(fields, u"Keywords"_s, locales));
    entry.runInTerminal = fields.value(u"Terminal"_s).compare(u"true"_s, Qt::CaseInsensitive) == 0;
    return entry;
}

QStringList splitFlatpakOrBinaryNames(const QStringList& command) {
    QStringList candidates;
    if (command.isEmpty()) {
        return candidates;
    }
    const QString binName = QFileInfo(command.first()).fileName().toLower();
    if (!binName.isEmpty()) {
        candidates.append(binName);
    }
    if (binName == u"flatpak"_s) {
        for (const QString& arg : command.mid(1)) {
            if (!arg.startsWith(u'-') && arg != u"run"_s && !arg.startsWith(u"@@"_s)) {
                candidates.append(arg.toLower());
                const qsizetype dot = arg.lastIndexOf(u'.');
                if (dot >= 0 && dot + 1 < arg.size()) {
                    candidates.append(arg.mid(dot + 1).toLower());
                }
                break;
            }
        }
    }
    return candidates;
}

} // namespace

namespace caelestia::shell::models {

DesktopAppEntry::DesktopAppEntry(const ParsedDesktopEntry& data, QObject* parent)
    : QObject(parent)
    , m_id(data.id)
    , m_name(data.name)
    , m_comment(data.comment)
    , m_genericName(data.genericName)
    , m_icon(data.icon)
    , m_execString(data.execString)
    , m_command(data.command)
    , m_workingDirectory(data.workingDirectory)
    , m_startupClass(data.startupClass)
    , m_categories(data.categories)
    , m_keywords(data.keywords)
    , m_runInTerminal(data.runInTerminal) {}

QString DesktopAppEntry::id() const {
    return m_id;
}
QString DesktopAppEntry::name() const {
    return m_name;
}
QString DesktopAppEntry::comment() const {
    return m_comment;
}
QString DesktopAppEntry::genericName() const {
    return m_genericName;
}
QString DesktopAppEntry::icon() const {
    return m_icon;
}
QString DesktopAppEntry::execString() const {
    return m_execString;
}
QStringList DesktopAppEntry::command() const {
    return m_command;
}
QString DesktopAppEntry::workingDirectory() const {
    return m_workingDirectory;
}
QString DesktopAppEntry::startupClass() const {
    return m_startupClass;
}
QStringList DesktopAppEntry::categories() const {
    return m_categories;
}
QStringList DesktopAppEntry::keywords() const {
    return m_keywords;
}
bool DesktopAppEntry::runInTerminal() const {
    return m_runInTerminal;
}

bool DesktopAppEntry::updateFrom(const ParsedDesktopEntry& data) {
    bool changed = false;
    auto assign = [&changed](auto& dst, const auto& src, auto notifyFn) {
        if (dst != src) {
            dst = src;
            changed = true;
            notifyFn();
        }
    };

    assign(m_name, data.name, [this] { emit nameChanged(); });
    assign(m_comment, data.comment, [this] { emit commentChanged(); });
    assign(m_genericName, data.genericName, [this] { emit genericNameChanged(); });
    assign(m_icon, data.icon, [this] { emit iconChanged(); });
    assign(m_execString, data.execString, [this] { emit execStringChanged(); });
    assign(m_command, data.command, [this] { emit commandChanged(); });
    assign(m_workingDirectory, data.workingDirectory, [this] { emit workingDirectoryChanged(); });
    assign(m_startupClass, data.startupClass, [this] { emit startupClassChanged(); });
    assign(m_categories, data.categories, [this] { emit categoriesChanged(); });
    assign(m_keywords, data.keywords, [this] { emit keywordsChanged(); });
    assign(m_runInTerminal, data.runInTerminal, [this] { emit runInTerminalChanged(); });
    return changed;
}

void DesktopAppEntry::execute() const {
    if (m_command.isEmpty()) {
        return;
    }
    const QString program = m_command.first();
    const QStringList args = m_command.mid(1);
    const QString workDir = m_workingDirectory.isEmpty() ? QDir::homePath() : m_workingDirectory;
    if (!QProcess::startDetached(program, args, workDir)) {
        qCWarning(lcDesktopAppRegistry) << "Failed launching desktop entry" << m_id << "with command" << m_command;
    }
}

DesktopAppRegistry::DesktopAppRegistry(QObject* parent)
    : QObject(parent)
    , m_watcher(new QFileSystemWatcher(this))
    , m_rescanTimer(new QTimer(this)) {
    m_rescanTimer->setSingleShot(true);
    m_rescanTimer->setInterval(200);

    QObject::connect(m_rescanTimer, &QTimer::timeout, this, [this] {
        rebuildWatchers();
        scanNow();
    });
    QObject::connect(m_watcher, &QFileSystemWatcher::directoryChanged, this, [this](const QString&) {
        scheduleRescan();
    });
    QObject::connect(m_watcher, &QFileSystemWatcher::fileChanged, this, [this](const QString&) {
        scheduleRescan();
    });

    rebuildWatchers();
    scanNow();
}

QObjectList DesktopAppRegistry::entries() const {
    return m_entries;
}

void DesktopAppRegistry::refresh() {
    if (m_rescanTimer->isActive()) {
        m_rescanTimer->stop();
    }
    rebuildWatchers();
    scanNow();
}

void DesktopAppRegistry::scheduleRescan() {
    m_rescanTimer->start();
}

void DesktopAppRegistry::rebuildWatchers() {
    const QStringList oldDirs = m_watcher->directories();
    if (!oldDirs.isEmpty()) {
        m_watcher->removePaths(oldDirs);
    }

    QStringList toWatch;
    QSet<QString> seen;
    QSet<QString> visitedCanonical;

    auto addWatch = [&toWatch, &seen](const QString& path) {
        const QString cleaned = QDir::cleanPath(path);
        if (!cleaned.isEmpty() && !seen.contains(cleaned) && QFileInfo::exists(cleaned)) {
            seen.insert(cleaned);
            toWatch.append(cleaned);
        }
    };

    const QStringList dirs = applicationDirectories();
    for (const QString& appDir : dirs) {
        const QFileInfo appDirInfo(appDir);
        if (appDirInfo.exists() && appDirInfo.isDir()) {
            QStringList subdirs;
            QList<QPair<QString, QString>> unusedFiles;
            collectFilesAndSubdirs(appDir, QString(), visitedCanonical, subdirs, unusedFiles);
            for (const QString& sub : subdirs) {
                addWatch(sub);
            }
        } else {
            // Walk upward to deepest existing ancestor so creating ~/.local/share/flatpak/... or
            // /var/lib/flatpak/... on the first install triggers rescanning automatically.
            QString probe = appDir;
            while (!probe.isEmpty() && probe != u"/"_s) {
                const QString parent = QDir::cleanPath(QFileInfo(probe).path());
                if (parent == probe) {
                    break;
                }
                const QFileInfo parentInfo(parent);
                if (parentInfo.exists() && parentInfo.isDir()) {
                    addWatch(parent);
                    break;
                }
                probe = parent;
            }
        }
    }

    if (!toWatch.isEmpty()) {
        m_watcher->addPaths(toWatch);
    }
}

void DesktopAppRegistry::scanNow() {
    const QStringList dirs = applicationDirectories();
    const QStringList locales = buildLocaleCandidates();
    const QStringList desktops = currentDesktopNames();

    QSet<QString> seenIds;
    QHash<QString, ParsedDesktopEntry> discovered;

    for (const QString& appDir : dirs) {
        QSet<QString> visitedCanonical;
        QStringList unusedSubdirs;
        QList<QPair<QString, QString>> files;
        collectFilesAndSubdirs(appDir, QString(), visitedCanonical, unusedSubdirs, files);

        for (const auto& [relPath, filePath] : files) {
            QString desktopId = relPath;
            desktopId.replace(u'/', u'-');
            if (desktopId.endsWith(u".desktop"_s)) {
                desktopId.chop(8);
            }
            if (desktopId.isEmpty() || seenIds.contains(desktopId)) {
                continue;
            }
            // Highest-priority directory owns this desktop ID even if Hidden/NoDisplay=true.
            seenIds.insert(desktopId);

            const auto parsed = parseDesktopFile(desktopId, filePath, locales, desktops);
            if (parsed.has_value()) {
                discovered.insert(desktopId, *parsed);
            }
        }
    }

    bool listChanged = false;

    for (auto it = m_byId.begin(); it != m_byId.end();) {
        if (!discovered.contains(it.key())) {
            listChanged = true;
            it.value()->deleteLater();
            it = m_byId.erase(it);
        } else {
            ++it;
        }
    }

    for (auto it = discovered.constBegin(); it != discovered.constEnd(); ++it) {
        auto existing = m_byId.find(it.key());
        if (existing != m_byId.end()) {
            existing.value()->updateFrom(it.value());
        } else {
            listChanged = true;
            m_byId.insert(it.key(), new DesktopAppEntry(it.value(), this));
        }
    }

    QList<DesktopAppEntry*> sorted = m_byId.values();
    std::ranges::sort(sorted, [](DesktopAppEntry* a, DesktopAppEntry* b) {
        return a->id() < b->id();
    });

    QObjectList nextEntries;
    nextEntries.reserve(sorted.size());
    for (DesktopAppEntry* entry : sorted) {
        nextEntries.append(entry);
    }

    if (listChanged || nextEntries != m_entries) {
        m_entries = std::move(nextEntries);
        emit entriesChanged();
    }
}

QObject* DesktopAppRegistry::heuristicLookup(const QString& name) const {
    QString query = name.trimmed();
    if (query.isEmpty()) {
        return nullptr;
    }
    if (query.endsWith(u".desktop"_s, Qt::CaseInsensitive)) {
        query.chop(8);
    }
    const QString lower = query.toLower();

    // 1. Exact ID match (case-sensitive then case-insensitive)
    if (auto* exact = m_byId.value(query, nullptr)) {
        return exact;
    }
    for (QObject* obj : m_entries) {
        auto* e = static_cast<DesktopAppEntry*>(obj);
        if (e->id().compare(lower, Qt::CaseInsensitive) == 0) {
            return e;
        }
    }

    // 2. StartupWMClass match
    for (QObject* obj : m_entries) {
        auto* e = static_cast<DesktopAppEntry*>(obj);
        if (!e->startupClass().isEmpty() && e->startupClass().compare(lower, Qt::CaseInsensitive) == 0) {
            return e;
        }
    }

    // 3. Name match
    for (QObject* obj : m_entries) {
        auto* e = static_cast<DesktopAppEntry*>(obj);
        if (e->name().compare(lower, Qt::CaseInsensitive) == 0) {
            return e;
        }
    }

    // 4. Last dot-segment of reverse-DNS ID (e.g. com.openai.ChatGPT -> chatgpt)
    for (QObject* obj : m_entries) {
        auto* e = static_cast<DesktopAppEntry*>(obj);
        const QString id = e->id();
        const qsizetype dot = id.lastIndexOf(u'.');
        if (dot >= 0 && dot + 1 < id.size() && id.mid(dot + 1).compare(lower, Qt::CaseInsensitive) == 0) {
            return e;
        }
    }

    // 5. Binary name or flatpak app-id segment from Exec command
    for (QObject* obj : m_entries) {
        auto* e = static_cast<DesktopAppEntry*>(obj);
        if (splitFlatpakOrBinaryNames(e->command()).contains(lower)) {
            return e;
        }
    }

    return nullptr;
}

} // namespace caelestia::shell::models
