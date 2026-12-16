#include "file_list_model.hpp"

#include <QCollator>
#include <QDateTime>
#include <QDir>
#include <QFileInfo>
#include <QLocale>
#include <QRegularExpression>
#include <QSet>

#include <algorithm>

namespace veyra::files {

FileListModel::FileListModel(QObject* parent)
    : QAbstractListModel(parent) {
    connect(&m_watcher, &QFileSystemWatcher::directoryChanged, this, [this](const QString& path) {
        if (path == m_directory)
            reload();
    });
}

int FileListModel::rowCount(const QModelIndex& parent) const {
    return parent.isValid() ? 0 : m_visibleEntries.size();
}

QVariant FileListModel::data(const QModelIndex& index, int role) const {
    if (!index.isValid() || index.row() < 0 || index.row() >= m_visibleEntries.size())
        return {};
    const FileEntry& e = m_visibleEntries.at(index.row());
    switch (role) {
    case Qt::DisplayRole:
    case NameRole:
        return e.name;
    case PathRole:
        return e.path;
    case IsDirRole:
        return e.isDir;
    case IsSymlinkRole:
        return e.isSymlink;
    case SizeRole:
        return e.size;
    case SizeTextRole:
        return e.sizeText;
    case ModifiedMsRole:
        return e.modifiedMs;
    case ModifiedTextRole:
        return e.modifiedText;
    case MimeTypeRole:
        return e.mimeType;
    case IconNameRole:
        return e.iconName;
    case IconCategoryRole:
        return e.iconCategory;
    case PermissionsTextRole:
        return e.permissionsText;
    default:
        return {};
    }
}

QHash<int, QByteArray> FileListModel::roleNames() const {
    return {
        { NameRole, "name" },
        { PathRole, "path" },
        { IsDirRole, "isDir" },
        { IsSymlinkRole, "isSymlink" },
        { SizeRole, "size" },
        { SizeTextRole, "sizeText" },
        { ModifiedMsRole, "modifiedMs" },
        { ModifiedTextRole, "modifiedText" },
        { MimeTypeRole, "mimeType" },
        { IconNameRole, "iconName" },
        { IconCategoryRole, "iconCategory" },
        { PermissionsTextRole, "permissionsText" },
    };
}

void FileListModel::setDirectory(const QString& dir) {
    const QString clean = QDir(dir).absolutePath();
    if (clean == m_directory && !m_allEntries.isEmpty())
        return;

    if (!m_watcher.directories().isEmpty())
        m_watcher.removePaths(m_watcher.directories());

    m_directory = clean;
    if (QDir(m_directory).exists())
        m_watcher.addPath(m_directory);

    emit directoryChanged();
    reload();
}

void FileListModel::setShowHidden(bool show) {
    if (m_showHidden == show)
        return;
    m_showHidden = show;
    emit filterChanged();
    rebuildVisible();
}

void FileListModel::setFilterText(const QString& text) {
    if (m_filterText == text)
        return;
    m_filterText = text;
    emit filterChanged();
    rebuildVisible();
}

void FileListModel::setSortField(const QString& field) {
    const QString clean = field.trimmed().toLower();
    if (clean == m_sortField)
        return;
    if (clean == QLatin1String("name") || clean == QLatin1String("size")
        || clean == QLatin1String("modified") || clean == QLatin1String("type")) {
        m_sortField = clean;
        emit sortChanged();
        rebuildVisible();
    }
}

void FileListModel::setSortAscending(bool ascending) {
    if (m_sortAscending == ascending)
        return;
    m_sortAscending = ascending;
    emit sortChanged();
    rebuildVisible();
}

void FileListModel::setNameFilters(const QStringList& filters) {
    QStringList cleaned;
    for (const QString& raw : filters) {
        const QString t = raw.trimmed();
        if (!t.isEmpty())
            cleaned.push_back(t);
    }
    if (m_nameFilters == cleaned)
        return;
    m_nameFilters = cleaned;
    emit filterChanged();
    rebuildVisible();
}

void FileListModel::setDirectoriesOnly(bool dirsOnly) {
    if (m_directoriesOnly == dirsOnly)
        return;
    m_directoriesOnly = dirsOnly;
    emit filterChanged();
    rebuildVisible();
}

void FileListModel::reload() {
    m_allEntries.clear();
    if (m_directory.isEmpty()) {
        rebuildVisible();
        return;
    }

    QDir dir(m_directory);
    const QDir::Filters filters = QDir::AllEntries | QDir::NoDotAndDotDot | QDir::Hidden | QDir::System;
    const QFileInfoList infos = dir.entryInfoList(filters, QDir::NoSort);
    m_allEntries.reserve(infos.size());

    for (const QFileInfo& info : infos) {
        FileEntry entry;
        entry.name = info.fileName();
        entry.path = info.absoluteFilePath();
        entry.isDir = info.isDir();
        entry.isSymlink = info.isSymLink();
        entry.size = entry.isDir ? 0 : info.size();
        entry.sizeText = formatSize(entry.size, entry.isDir);
        const QDateTime dt = info.lastModified();
        entry.modifiedMs = dt.isValid() ? dt.toMSecsSinceEpoch() : 0;
        entry.modifiedText = dt.isValid() ? dt.toString(QStringLiteral("yyyy-MM-dd HH:mm")) : QStringLiteral("--");
        entry.mimeType = entry.isDir
            ? QStringLiteral("inode/directory")
            : m_mimeDb.mimeTypeForFile(info).name();
        const auto iconSpec = iconSpecForEntry(info, entry.mimeType);
        entry.iconName = iconSpec.first;
        entry.iconCategory = iconSpec.second;
        entry.permissionsText = permissionsString(info);
        m_allEntries.push_back(std::move(entry));
    }

    rebuildVisible();
}

void FileListModel::rebuildVisible() {
    beginResetModel();
    m_visibleEntries.clear();

    const QString needle = m_filterText.trimmed().toLower();
    QVector<QRegularExpression> filterRegexes;
    bool matchAllFiles = m_nameFilters.isEmpty();
    if (!m_nameFilters.isEmpty()) {
        for (const QString& pat : m_nameFilters) {
            if (pat == QLatin1String("*") || pat == QLatin1String("*.*")) {
                matchAllFiles = true;
                break;
            }
            filterRegexes.push_back(QRegularExpression(
                QRegularExpression::wildcardToRegularExpression(pat, QRegularExpression::UnanchoredWildcardConversion),
                QRegularExpression::CaseInsensitiveOption));
        }
    }

    for (const FileEntry& entry : m_allEntries) {
        if (!m_showHidden && entry.name.startsWith(QLatin1Char('.')))
            continue;
        if (m_directoriesOnly && !entry.isDir)
            continue;
        if (!needle.isEmpty() && !entry.name.toLower().contains(needle))
            continue;
        if (!entry.isDir && !matchAllFiles && !filterRegexes.isEmpty()) {
            bool matched = false;
            for (const QRegularExpression& rx : filterRegexes) {
                if (rx.match(entry.name).hasMatch()) {
                    matched = true;
                    break;
                }
            }
            if (!matched)
                continue;
        }
        m_visibleEntries.push_back(entry);
    }

    QCollator collator;
    collator.setNumericMode(true);
    collator.setCaseSensitivity(Qt::CaseInsensitive);

    std::sort(m_visibleEntries.begin(), m_visibleEntries.end(), [&](const FileEntry& a, const FileEntry& b) {
        if (a.isDir != b.isDir)
            return a.isDir;

        int cmp = 0;
        if (m_sortField == QLatin1String("size")) {
            cmp = (a.size < b.size) ? -1 : (a.size > b.size ? 1 : 0);
        } else if (m_sortField == QLatin1String("modified")) {
            cmp = (a.modifiedMs < b.modifiedMs) ? -1 : (a.modifiedMs > b.modifiedMs ? 1 : 0);
        } else if (m_sortField == QLatin1String("type")) {
            cmp = collator.compare(a.mimeType, b.mimeType);
        } else {
            cmp = collator.compare(a.name, b.name);
        }

        if (cmp == 0)
            cmp = collator.compare(a.name, b.name);

        return m_sortAscending ? (cmp < 0) : (cmp > 0);
    });

    endResetModel();
    emit modelChanged();
}

int FileListModel::indexOfPath(const QString& path) const {
    for (int i = 0; i < m_visibleEntries.size(); ++i) {
        if (m_visibleEntries.at(i).path == path)
            return i;
    }
    return -1;
}

QVariantMap FileListModel::entryAt(int row) const {
    if (row < 0 || row >= m_visibleEntries.size())
        return {};
    const FileEntry& e = m_visibleEntries.at(row);
    return {
        { QStringLiteral("name"), e.name },
        { QStringLiteral("path"), e.path },
        { QStringLiteral("isDir"), e.isDir },
        { QStringLiteral("isSymlink"), e.isSymlink },
        { QStringLiteral("size"), e.size },
        { QStringLiteral("sizeText"), e.sizeText },
        { QStringLiteral("modifiedText"), e.modifiedText },
        { QStringLiteral("mimeType"), e.mimeType },
        { QStringLiteral("iconName"), e.iconName },
        { QStringLiteral("iconCategory"), e.iconCategory },
        { QStringLiteral("permissionsText"), e.permissionsText },
    };
}

QString FileListModel::formatSize(qint64 bytes, bool isDir) {
    if (isDir)
        return QStringLiteral("--");
    if (bytes < 1024)
        return QStringLiteral("%1 B").arg(bytes);
    if (bytes < 1024 * 1024)
        return QStringLiteral("%1 KiB").arg(static_cast<double>(bytes) / 1024.0, 0, 'f', 1);
    if (bytes < 1024LL * 1024LL * 1024LL)
        return QStringLiteral("%1 MiB").arg(static_cast<double>(bytes) / (1024.0 * 1024.0), 0, 'f', 1);
    return QStringLiteral("%1 GiB").arg(static_cast<double>(bytes) / (1024.0 * 1024.0 * 1024.0), 0, 'f', 2);
}

QPair<QString, QString> FileListModel::iconSpecForEntry(const QFileInfo& info, const QString& mimeName) {
    if (info.isDir())
        return { QStringLiteral("folder"), QStringLiteral("folder") };

    const QString base = info.fileName().toLower();
    const QString ext = info.suffix().toLower();
    const QString completeExt = info.completeSuffix().toLower();
    auto spec = [](const char* icon, const char* category) -> QPair<QString, QString> {
        return { QString::fromLatin1(icon), QString::fromLatin1(category) };
    };

    // Multi-part compound suffixes first
    if (completeExt.endsWith(QLatin1String(".tar.gz")) || completeExt.endsWith(QLatin1String(".tar.bz2"))
        || completeExt.endsWith(QLatin1String(".tar.xz")) || completeExt.endsWith(QLatin1String(".tar.zst"))
        || completeExt.endsWith(QLatin1String(".tar.lz4"))) {
        return spec("folder_zip", "archive");
    }

    // Apps & Packages (check before config dotfiles/etc.)
    if (ext == QLatin1String("desktop"))
        return spec("apps", "package");
    static const QSet<QString> packageExts = {
        QStringLiteral("deb"), QStringLiteral("rpm"), QStringLiteral("pkg"),
        QStringLiteral("apk"), QStringLiteral("flatpak"), QStringLiteral("snap"),
        QStringLiteral("whl"), QStringLiteral("gem"), QStringLiteral("crate"),
    };
    if (packageExts.contains(ext))
        return spec("package_2", "package");

    // Configuration & build manifests (before generic text/* MIME fallback)
    static const QSet<QString> configNames = {
        QStringLiteral(".bashrc"), QStringLiteral(".zshrc"), QStringLiteral(".profile"),
        QStringLiteral(".xprofile"), QStringLiteral(".gitconfig"), QStringLiteral(".gitignore"),
        QStringLiteral(".gitattributes"), QStringLiteral(".editorconfig"), QStringLiteral(".vimrc"),
        QStringLiteral(".tmux.conf"), QStringLiteral("config"),
    };
    static const QSet<QString> configExts = {
        QStringLiteral("conf"), QStringLiteral("cfg"), QStringLiteral("ini"),
        QStringLiteral("toml"), QStringLiteral("yaml"), QStringLiteral("yml"),
        QStringLiteral("env"), QStringLiteral("properties"), QStringLiteral("service"),
        QStringLiteral("timer"), QStringLiteral("socket"), QStringLiteral("target"),
        QStringLiteral("mount"), QStringLiteral("rules"), QStringLiteral("policy"),
    };
    if (configNames.contains(base) || configExts.contains(ext))
        return spec("tune", "config");

    static const QSet<QString> buildNames = {
        QStringLiteral("flake.lock"), QStringLiteral("makefile"), QStringLiteral("cmakelists.txt"),
        QStringLiteral("meson.build"), QStringLiteral("dockerfile"), QStringLiteral("justfile"),
        QStringLiteral("cargo.lock"), QStringLiteral("cargo.toml"), QStringLiteral("package-lock.json"),
    };
    if (ext == QLatin1String("nix") || ext == QLatin1String("cmake") || buildNames.contains(base))
        return spec("deployed_code", "config");

    // Structured Data & Databases
    if (ext == QLatin1String("json") || ext == QLatin1String("jsonc")
        || ext == QLatin1String("jsonl") || ext == QLatin1String("json5")) {
        return spec("data_object", "data");
    }
    static const QSet<QString> dbExts = {
        QStringLiteral("sql"), QStringLiteral("db"), QStringLiteral("sqlite"),
        QStringLiteral("sqlite3"), QStringLiteral("mdb"), QStringLiteral("parquet"),
    };
    if (dbExts.contains(ext))
        return spec("database", "data");
    static const QSet<QString> sheetExts = {
        QStringLiteral("csv"), QStringLiteral("tsv"), QStringLiteral("xls"),
        QStringLiteral("xlsx"), QStringLiteral("ods"),
    };
    if (sheetExts.contains(ext))
        return spec("table_chart", "data");

    // PDF & Presentations
    if (ext == QLatin1String("pdf") || mimeName == QLatin1String("application/pdf"))
        return spec("picture_as_pdf", "pdf");
    if (ext == QLatin1String("ppt") || ext == QLatin1String("pptx") || ext == QLatin1String("odp"))
        return spec("slideshow", "pdf");

    // Web & Source Code (check .ts MPEG-TS special case before treating .ts as TypeScript)
    if (ext == QLatin1String("ts") && mimeName == QLatin1String("video/mp2t"))
        return spec("movie", "video");

    if (ext == QLatin1String("html") || ext == QLatin1String("htm") || ext == QLatin1String("xhtml"))
        return spec("html", "code");
    if (ext == QLatin1String("css") || ext == QLatin1String("scss")
        || ext == QLatin1String("sass") || ext == QLatin1String("less")) {
        return spec("css", "code");
    }
    if (ext == QLatin1String("js") || ext == QLatin1String("mjs")
        || ext == QLatin1String("cjs") || ext == QLatin1String("jsx")) {
        return spec("javascript", "code");
    }
    static const QSet<QString> codeExts = {
        QStringLiteral("rs"), QStringLiteral("c"), QStringLiteral("h"),
        QStringLiteral("cc"), QStringLiteral("cpp"), QStringLiteral("cxx"),
        QStringLiteral("hpp"), QStringLiteral("hh"), QStringLiteral("qml"),
        QStringLiteral("ts"), QStringLiteral("tsx"), QStringLiteral("py"),
        QStringLiteral("pyw"), QStringLiteral("go"), QStringLiteral("java"),
        QStringLiteral("kt"), QStringLiteral("kts"), QStringLiteral("swift"),
        QStringLiteral("rb"), QStringLiteral("php"), QStringLiteral("lua"),
        QStringLiteral("zig"), QStringLiteral("nim"), QStringLiteral("hs"),
        QStringLiteral("ml"), QStringLiteral("ex"), QStringLiteral("exs"),
        QStringLiteral("scala"), QStringLiteral("dart"), QStringLiteral("vue"),
        QStringLiteral("svelte"), QStringLiteral("xml"), QStringLiteral("xsd"),
        QStringLiteral("xsl"), QStringLiteral("plist"), QStringLiteral("proto"),
        QStringLiteral("glsl"), QStringLiteral("wgsl"), QStringLiteral("vert"),
        QStringLiteral("frag"), QStringLiteral("asm"),
    };
    if (codeExts.contains(ext))
        return spec("code", "code");

    // Shell scripts & binaries
    static const QSet<QString> shellExts = {
        QStringLiteral("sh"), QStringLiteral("bash"), QStringLiteral("zsh"),
        QStringLiteral("fish"), QStringLiteral("ksh"), QStringLiteral("csh"),
        QStringLiteral("awk"), QStringLiteral("sed"), QStringLiteral("bat"),
        QStringLiteral("cmd"), QStringLiteral("ps1"),
    };
    if (shellExts.contains(ext) || ext == QLatin1String("appimage") || ext == QLatin1String("exe"))
        return spec("terminal", "executable");

    static const QSet<QString> libExts = {
        QStringLiteral("so"), QStringLiteral("a"), QStringLiteral("o"),
        QStringLiteral("dll"), QStringLiteral("dylib"),
    };
    if (libExts.contains(ext) || mimeName == QLatin1String("application/x-sharedlib"))
        return spec("memory", "executable");

    if (mimeName == QLatin1String("application/x-executable")
        || mimeName == QLatin1String("application/x-pie-executable")) {
        return spec("terminal", "executable");
    }

    // Documents, Markdown, Logs & Plain Text
    static const QSet<QString> mdExts = {
        QStringLiteral("md"), QStringLiteral("markdown"), QStringLiteral("rst"),
        QStringLiteral("adoc"), QStringLiteral("org"), QStringLiteral("tex"),
    };
    if (mdExts.contains(ext))
        return spec("article", "document");

    if (ext == QLatin1String("log") || ext == QLatin1String("out") || ext == QLatin1String("trace"))
        return spec("receipt_long", "document");

    static const QSet<QString> wordDocExts = {
        QStringLiteral("doc"), QStringLiteral("docx"), QStringLiteral("odt"), QStringLiteral("rtf"),
    };
    if (wordDocExts.contains(ext))
        return spec("docs", "document");

    static const QSet<QString> ebookExts = {
        QStringLiteral("epub"), QStringLiteral("mobi"), QStringLiteral("azw3"), QStringLiteral("djvu"),
    };
    if (ebookExts.contains(ext))
        return spec("menu_book", "document");

    static const QSet<QString> textNames = {
        QStringLiteral("readme"), QStringLiteral("license"), QStringLiteral("copying"), QStringLiteral("authors"),
    };
    if (ext == QLatin1String("txt") || ext == QLatin1String("text") || textNames.contains(base))
        return spec("description", "document");

    // Fonts & 3D Models
    static const QSet<QString> fontExts = {
        QStringLiteral("ttf"), QStringLiteral("otf"), QStringLiteral("woff"),
        QStringLiteral("woff2"), QStringLiteral("pcf"), QStringLiteral("bdf"),
    };
    if (fontExts.contains(ext))
        return spec("font_download", "image");

    static const QSet<QString> model3dExts = {
        QStringLiteral("obj"), QStringLiteral("stl"), QStringLiteral("fbx"),
        QStringLiteral("gltf"), QStringLiteral("glb"), QStringLiteral("blend"),
        QStringLiteral("3mf"), QStringLiteral("step"), QStringLiteral("stp"),
    };
    if (model3dExts.contains(ext))
        return spec("view_in_ar", "image");

    // Certificates & Keys
    static const QSet<QString> keyExts = {
        QStringLiteral("pem"), QStringLiteral("crt"), QStringLiteral("cer"),
        QStringLiteral("der"), QStringLiteral("key"), QStringLiteral("pub"),
        QStringLiteral("gpg"), QStringLiteral("asc"), QStringLiteral("pgp"),
        QStringLiteral("p12"), QStringLiteral("pfx"), QStringLiteral("kdbx"),
    };
    if (keyExts.contains(ext))
        return spec("key", "security");

    // Disk Images & Archives
    static const QSet<QString> diskImgExts = {
        QStringLiteral("iso"), QStringLiteral("img"), QStringLiteral("qcow2"),
        QStringLiteral("vmdk"), QStringLiteral("vdi"), QStringLiteral("dmg"), QStringLiteral("vhd"),
    };
    if (diskImgExts.contains(ext))
        return spec("album", "archive");

    static const QSet<QString> archiveExts = {
        QStringLiteral("zip"), QStringLiteral("tar"), QStringLiteral("gz"),
        QStringLiteral("tgz"), QStringLiteral("bz2"), QStringLiteral("tbz2"),
        QStringLiteral("xz"), QStringLiteral("txz"), QStringLiteral("zst"),
        QStringLiteral("tzst"), QStringLiteral("7z"), QStringLiteral("rar"),
        QStringLiteral("lz4"), QStringLiteral("cab"), QStringLiteral("cpio"), QStringLiteral("ar"),
    };
    if (archiveExts.contains(ext) || mimeName.contains(QLatin1String("zip"))
        || mimeName.contains(QLatin1String("tar")) || mimeName.contains(QLatin1String("compressed"))
        || mimeName.contains(QLatin1String("archive"))) {
        return spec("folder_zip", "archive");
    }

    // Images, Video & Audio
    static const QSet<QString> imageExts = {
        QStringLiteral("png"), QStringLiteral("jpg"), QStringLiteral("jpeg"),
        QStringLiteral("webp"), QStringLiteral("gif"), QStringLiteral("bmp"),
        QStringLiteral("ico"), QStringLiteral("avif"), QStringLiteral("heic"),
        QStringLiteral("jxl"), QStringLiteral("tif"), QStringLiteral("tiff"),
        QStringLiteral("svg"), QStringLiteral("psd"), QStringLiteral("xcf"),
        QStringLiteral("raw"), QStringLiteral("cr2"), QStringLiteral("nef"), QStringLiteral("dng"),
    };
    if (imageExts.contains(ext) || mimeName.startsWith(QLatin1String("image/")))
        return spec("image", "image");

    static const QSet<QString> videoExts = {
        QStringLiteral("mp4"), QStringLiteral("mkv"), QStringLiteral("webm"),
        QStringLiteral("mov"), QStringLiteral("avi"), QStringLiteral("flv"),
        QStringLiteral("wmv"), QStringLiteral("m4v"), QStringLiteral("mpeg"),
        QStringLiteral("mpg"), QStringLiteral("3gp"),
    };
    if (videoExts.contains(ext) || mimeName.startsWith(QLatin1String("video/")))
        return spec("movie", "video");

    static const QSet<QString> audioExts = {
        QStringLiteral("mp3"), QStringLiteral("flac"), QStringLiteral("ogg"),
        QStringLiteral("opus"), QStringLiteral("wav"), QStringLiteral("m4a"),
        QStringLiteral("aac"), QStringLiteral("wma"), QStringLiteral("aiff"),
        QStringLiteral("mid"), QStringLiteral("midi"),
    };
    if (audioExts.contains(ext) || mimeName.startsWith(QLatin1String("audio/")))
        return spec("audio_file", "audio");

    // Fallbacks
    if (info.isExecutable() && !mimeName.startsWith(QLatin1String("text/")))
        return spec("terminal", "executable");
    if (mimeName.startsWith(QLatin1String("text/")))
        return spec("description", "document");

    return spec("file_present", "other");
}

QString FileListModel::permissionsString(const QFileInfo& info) {
    const QFile::Permissions p = info.permissions();
    QString s;
    s.reserve(10);
    s += info.isDir() ? QLatin1Char('d') : (info.isSymLink() ? QLatin1Char('l') : QLatin1Char('-'));
    s += (p & QFile::ReadOwner) ? QLatin1Char('r') : QLatin1Char('-');
    s += (p & QFile::WriteOwner) ? QLatin1Char('w') : QLatin1Char('-');
    s += (p & QFile::ExeOwner) ? QLatin1Char('x') : QLatin1Char('-');
    s += (p & QFile::ReadGroup) ? QLatin1Char('r') : QLatin1Char('-');
    s += (p & QFile::WriteGroup) ? QLatin1Char('w') : QLatin1Char('-');
    s += (p & QFile::ExeGroup) ? QLatin1Char('x') : QLatin1Char('-');
    s += (p & QFile::ReadOther) ? QLatin1Char('r') : QLatin1Char('-');
    s += (p & QFile::WriteOther) ? QLatin1Char('w') : QLatin1Char('-');
    s += (p & QFile::ExeOther) ? QLatin1Char('x') : QLatin1Char('-');
    return s;
}

} // namespace veyra::files
