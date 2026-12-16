#include "archive_model.hpp"

#include <QCollator>
#include <QFileInfo>
#include <QHash>
#include <QLocale>
#include <QSet>

#include <algorithm>

namespace veyra::archive {

ArchiveModel::ArchiveModel(QObject* parent)
    : QAbstractListModel(parent) {}

int ArchiveModel::rowCount(const QModelIndex& parent) const {
    return parent.isValid() ? 0 : m_visibleEntries.size();
}

QVariant ArchiveModel::data(const QModelIndex& index, int role) const {
    if (!index.isValid() || index.row() < 0 || index.row() >= m_visibleEntries.size())
        return {};
    const ArchiveEntry& e = m_visibleEntries.at(index.row());
    const auto iconSpec = iconSpecForEntry(e.name, e.isDir);
    switch (role) {
    case Qt::DisplayRole:
    case NameRole:
        return e.name;
    case PathRole:
        return e.path;
    case ParentDirRole:
        return e.parentDir;
    case IsDirRole:
        return e.isDir;
    case SizeRole:
        return e.size;
    case SizeTextRole:
        return e.isDir ? QStringLiteral("--") : formatBytes(e.size);
    case PackedSizeRole:
        return e.packedSize;
    case PackedSizeTextRole:
        return e.isDir ? QStringLiteral("--") : formatBytes(e.packedSize);
    case ModifiedTextRole:
        return e.modifiedText.isEmpty() ? QStringLiteral("--") : e.modifiedText;
    case EncryptedRole:
        return e.encrypted;
    case MethodRole:
        return e.method;
    case CrcRole:
        return e.crc;
    case IconNameRole:
        return iconSpec.first;
    case IconCategoryRole:
        return iconSpec.second;
    default:
        return {};
    }
}

QHash<int, QByteArray> ArchiveModel::roleNames() const {
    return {
        { NameRole, "name" },
        { PathRole, "path" },
        { ParentDirRole, "parentDir" },
        { IsDirRole, "isDir" },
        { SizeRole, "size" },
        { SizeTextRole, "sizeText" },
        { PackedSizeRole, "packedSize" },
        { PackedSizeTextRole, "packedSizeText" },
        { ModifiedTextRole, "modifiedText" },
        { EncryptedRole, "encrypted" },
        { MethodRole, "method" },
        { CrcRole, "crc" },
        { IconNameRole, "iconName" },
        { IconCategoryRole, "iconCategory" },
    };
}

QString ArchiveModel::sanitizeRelativePath(const QString& raw) {
    QString s = raw;
    s.replace(QLatin1Char('\\'), QLatin1Char('/'));
    const QStringList rawParts = s.split(QLatin1Char('/'), Qt::SkipEmptyParts);
    QStringList safeParts;
    safeParts.reserve(rawParts.size());
    for (const QString& part : rawParts) {
        if (part == QLatin1String("."))
            continue;
        if (part == QLatin1String("..")) {
            if (!safeParts.isEmpty())
                safeParts.removeLast();
            continue;
        }
        safeParts.append(part);
    }
    return safeParts.join(QLatin1Char('/'));
}

QString ArchiveModel::formatBytes(qint64 bytes) {
    if (bytes < 0)
        return QStringLiteral("--");
    if (bytes < 1024)
        return QStringLiteral("%1 B").arg(bytes);
    const double kb = static_cast<double>(bytes) / 1024.0;
    if (kb < 1024.0)
        return QStringLiteral("%1 KB").arg(QString::number(kb, 'f', kb < 10.0 ? 1 : 0));
    const double mb = kb / 1024.0;
    if (mb < 1024.0)
        return QStringLiteral("%1 MB").arg(QString::number(mb, 'f', mb < 100.0 ? 1 : 0));
    const double gb = mb / 1024.0;
    return QStringLiteral("%1 GB").arg(QString::number(gb, 'f', 2));
}

QPair<QString, QString> ArchiveModel::iconSpecForEntry(const QString& name, bool isDir) {
    auto spec = [](const char* icon, const char* category) {
        return qMakePair(QString::fromLatin1(icon), QString::fromLatin1(category));
    };
    if (isDir)
        return spec("folder", "folder");

    const QFileInfo fi(name);
    const QString ext = fi.suffix().toLower();
    static const QSet<QString> codeExts = {
        QStringLiteral("rs"), QStringLiteral("cpp"), QStringLiteral("hpp"), QStringLiteral("c"),
        QStringLiteral("h"), QStringLiteral("py"), QStringLiteral("js"), QStringLiteral("ts"),
        QStringLiteral("qml"), QStringLiteral("nix"), QStringLiteral("sh"), QStringLiteral("json"),
        QStringLiteral("toml"), QStringLiteral("yaml"), QStringLiteral("yml"), QStringLiteral("xml"),
        QStringLiteral("html"), QStringLiteral("css"),
    };
    if (codeExts.contains(ext))
        return spec("code", "code");

    static const QSet<QString> archiveExts = {
        QStringLiteral("zip"), QStringLiteral("7z"), QStringLiteral("rar"), QStringLiteral("tar"),
        QStringLiteral("gz"), QStringLiteral("bz2"), QStringLiteral("xz"), QStringLiteral("zst"),
        QStringLiteral("tgz"), QStringLiteral("tbz2"), QStringLiteral("txz"), QStringLiteral("tzst"),
        QStringLiteral("iso"), QStringLiteral("cab"), QStringLiteral("deb"), QStringLiteral("rpm"),
    };
    if (archiveExts.contains(ext))
        return spec("folder_zip", "archive");

    static const QSet<QString> imageExts = {
        QStringLiteral("png"), QStringLiteral("jpg"), QStringLiteral("jpeg"), QStringLiteral("webp"),
        QStringLiteral("gif"), QStringLiteral("bmp"), QStringLiteral("svg"), QStringLiteral("avif"),
    };
    if (imageExts.contains(ext))
        return spec("image", "image");

    static const QSet<QString> videoExts = {
        QStringLiteral("mp4"), QStringLiteral("mkv"), QStringLiteral("webm"), QStringLiteral("mov"),
        QStringLiteral("avi"),
    };
    if (videoExts.contains(ext))
        return spec("movie", "video");

    static const QSet<QString> audioExts = {
        QStringLiteral("mp3"), QStringLiteral("flac"), QStringLiteral("ogg"), QStringLiteral("opus"),
        QStringLiteral("wav"), QStringLiteral("m4a"),
    };
    if (audioExts.contains(ext))
        return spec("audio_file", "audio");

    static const QSet<QString> docExts = {
        QStringLiteral("txt"), QStringLiteral("md"), QStringLiteral("pdf"), QStringLiteral("doc"),
        QStringLiteral("docx"), QStringLiteral("csv"), QStringLiteral("log"),
    };
    if (docExts.contains(ext))
        return spec("description", "document");

    return spec("file_present", "other");
}

QVariantList ArchiveModel::breadcrumbs() const {
    QVariantList out;
    QVariantMap rootItem;
    rootItem.insert(QStringLiteral("label"), QStringLiteral("/"));
    rootItem.insert(QStringLiteral("subPath"), QString());
    out.push_back(rootItem);

    if (m_currentSubPath.isEmpty())
        return out;

    const QStringList parts = m_currentSubPath.split(QLatin1Char('/'), Qt::SkipEmptyParts);
    QString accum;
    for (const QString& part : parts) {
        if (!accum.isEmpty())
            accum += QLatin1Char('/');
        accum += part;
        QVariantMap item;
        item.insert(QStringLiteral("label"), part);
        item.insert(QStringLiteral("subPath"), accum);
        out.push_back(item);
    }
    return out;
}

void ArchiveModel::clear() {
    m_allEntries.clear();
    m_currentSubPath.clear();
    m_totalFileCount = 0;
    m_totalFolderCount = 0;
    m_totalUncompressedSize = 0;
    m_totalPackedSize = 0;
    emit navigationChanged();
    rebuildVisible();
}

void ArchiveModel::setEntries(QVector<ArchiveEntry> entries) {
    QHash<QString, ArchiveEntry> byPath;
    byPath.reserve(entries.size() * 2);

    auto splitParentAndName = [](const QString& cleanPath, QString* parentOut, QString* nameOut) {
        const qsizetype slash = cleanPath.lastIndexOf(QLatin1Char('/'));
        if (slash < 0) {
            parentOut->clear();
            *nameOut = cleanPath;
        } else {
            *parentOut = cleanPath.left(slash);
            *nameOut = cleanPath.mid(slash + 1);
        }
    };

    for (const ArchiveEntry& raw : entries) {
        const QString clean = sanitizeRelativePath(raw.path);
        if (clean.isEmpty())
            continue;

        ArchiveEntry norm = raw;
        norm.path = clean;
        splitParentAndName(clean, &norm.parentDir, &norm.name);

        // Synthesize missing implicit parent directories so tree navigation always works
        QString cursor = norm.parentDir;
        while (!cursor.isEmpty()) {
            if (!byPath.contains(cursor)) {
                ArchiveEntry dirEntry;
                dirEntry.path = cursor;
                dirEntry.isDir = true;
                dirEntry.modifiedText = norm.modifiedText;
                dirEntry.encrypted = norm.encrypted;
                splitParentAndName(cursor, &dirEntry.parentDir, &dirEntry.name);
                byPath.insert(cursor, dirEntry);
            }
            const qsizetype prevSlash = cursor.lastIndexOf(QLatin1Char('/'));
            cursor = prevSlash < 0 ? QString() : cursor.left(prevSlash);
        }

        if (byPath.contains(clean)) {
            const ArchiveEntry& existing = byPath.value(clean);
            if (existing.isDir && !norm.isDir) {
                // Keep directory classification if children exist, or prefer actual entry metadata
                byPath.insert(clean, norm);
            } else if (norm.isDir && !existing.isDir) {
                continue;
            } else {
                byPath.insert(clean, norm);
            }
        } else {
            byPath.insert(clean, norm);
        }
    }

    m_allEntries.clear();
    m_allEntries.reserve(byPath.size());
    m_totalFileCount = 0;
    m_totalFolderCount = 0;
    m_totalUncompressedSize = 0;
    m_totalPackedSize = 0;

    for (auto it = byPath.cbegin(); it != byPath.cend(); ++it) {
        const ArchiveEntry& e = it.value();
        m_allEntries.push_back(e);
        if (e.isDir) {
            ++m_totalFolderCount;
        } else {
            ++m_totalFileCount;
            if (e.size > 0)
                m_totalUncompressedSize += e.size;
            if (e.packedSize > 0)
                m_totalPackedSize += e.packedSize;
        }
    }

    m_currentSubPath.clear();
    emit navigationChanged();
    rebuildVisible();
}

void ArchiveModel::setFilterText(const QString& text) {
    if (m_filterText == text)
        return;
    m_filterText = text;
    emit filterChanged();
    rebuildVisible();
}

void ArchiveModel::setSortField(const QString& field) {
    const QString clean = field.trimmed().toLower();
    if (clean == m_sortField)
        return;
    if (clean == QLatin1String("name") || clean == QLatin1String("size")
        || clean == QLatin1String("modified")) {
        m_sortField = clean;
        emit sortChanged();
        rebuildVisible();
    }
}

void ArchiveModel::setSortAscending(bool ascending) {
    if (m_sortAscending == ascending)
        return;
    m_sortAscending = ascending;
    emit sortChanged();
    rebuildVisible();
}

void ArchiveModel::enterFolder(const QString& subPath) {
    const QString clean = sanitizeRelativePath(subPath);
    if (clean == m_currentSubPath)
        return;
    m_currentSubPath = clean;
    emit navigationChanged();
    rebuildVisible();
}

void ArchiveModel::goUp() {
    if (m_currentSubPath.isEmpty())
        return;
    const qsizetype slash = m_currentSubPath.lastIndexOf(QLatin1Char('/'));
    m_currentSubPath = slash < 0 ? QString() : m_currentSubPath.left(slash);
    emit navigationChanged();
    rebuildVisible();
}

void ArchiveModel::navigateBreadcrumb(const QString& subPath) {
    enterFolder(subPath);
}

void ArchiveModel::cycleSortField() {
    if (m_sortField == QLatin1String("name"))
        setSortField(QStringLiteral("size"));
    else if (m_sortField == QLatin1String("size"))
        setSortField(QStringLiteral("modified"));
    else
        setSortField(QStringLiteral("name"));
}

QVariantMap ArchiveModel::entryAt(int row) const {
    if (row < 0 || row >= m_visibleEntries.size())
        return {};
    const ArchiveEntry& e = m_visibleEntries.at(row);
    const auto iconSpec = iconSpecForEntry(e.name, e.isDir);
    return {
        { QStringLiteral("name"), e.name },
        { QStringLiteral("path"), e.path },
        { QStringLiteral("parentDir"), e.parentDir },
        { QStringLiteral("isDir"), e.isDir },
        { QStringLiteral("size"), e.size },
        { QStringLiteral("sizeText"), e.isDir ? QStringLiteral("--") : formatBytes(e.size) },
        { QStringLiteral("packedSize"), e.packedSize },
        { QStringLiteral("packedSizeText"), e.isDir ? QStringLiteral("--") : formatBytes(e.packedSize) },
        { QStringLiteral("modifiedText"), e.modifiedText.isEmpty() ? QStringLiteral("--") : e.modifiedText },
        { QStringLiteral("encrypted"), e.encrypted },
        { QStringLiteral("method"), e.method },
        { QStringLiteral("crc"), e.crc },
        { QStringLiteral("iconName"), iconSpec.first },
        { QStringLiteral("iconCategory"), iconSpec.second },
    };
}

int ArchiveModel::indexOfPath(const QString& path) const {
    const QString clean = sanitizeRelativePath(path);
    for (int i = 0; i < m_visibleEntries.size(); ++i) {
        if (m_visibleEntries.at(i).path == clean)
            return i;
    }
    return -1;
}

void ArchiveModel::rebuildVisible() {
    beginResetModel();
    m_visibleEntries.clear();

    const QString needle = m_filterText.trimmed().toLower();
    for (const ArchiveEntry& entry : m_allEntries) {
        if (needle.isEmpty()) {
            if (entry.parentDir != m_currentSubPath)
                continue;
        } else {
            if (!m_currentSubPath.isEmpty()
                && entry.path != m_currentSubPath
                && !entry.path.startsWith(m_currentSubPath + QLatin1Char('/'))) {
                continue;
            }
            if (!entry.name.toLower().contains(needle) && !entry.path.toLower().contains(needle))
                continue;
        }
        m_visibleEntries.push_back(entry);
    }

    QCollator collator(QLocale::system());
    collator.setNumericMode(true);
    collator.setCaseSensitivity(Qt::CaseInsensitive);

    std::sort(m_visibleEntries.begin(), m_visibleEntries.end(), [&](const ArchiveEntry& a, const ArchiveEntry& b) {
        if (a.isDir != b.isDir)
            return a.isDir;
        int cmp = 0;
        if (m_sortField == QLatin1String("size")) {
            cmp = (a.size < b.size) ? -1 : ((a.size > b.size) ? 1 : 0);
        } else if (m_sortField == QLatin1String("modified")) {
            cmp = QString::compare(a.modifiedText, b.modifiedText);
        }
        if (cmp == 0)
            cmp = collator.compare(a.name, b.name);
        return m_sortAscending ? (cmp < 0) : (cmp > 0);
    });

    endResetModel();
    emit modelChanged();
}

} // namespace veyra::archive
