#include "archive_controller.hpp"

#include <QCoreApplication>
#include <QDesktopServices>
#include <QGuiApplication>
#include <QDir>
#include <QDirIterator>
#include <QFile>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QRegularExpression>
#include <QStandardPaths>
#include <QUrl>

namespace veyra::archive {

namespace {

const QStringList& compoundTarExtensions() {
    static const QStringList exts = {
        QStringLiteral(".tar.gz"),
        QStringLiteral(".tar.bz2"),
        QStringLiteral(".tar.xz"),
        QStringLiteral(".tar.zst"),
        QStringLiteral(".tar.lz4"),
        QStringLiteral(".tar.lzma"),
    };
    return exts;
}

const QStringList& singleArchiveExtensions() {
    static const QStringList exts = {
        QStringLiteral(".zip"),
        QStringLiteral(".7z"),
        QStringLiteral(".rar"),
        QStringLiteral(".tar"),
        QStringLiteral(".tgz"),
        QStringLiteral(".tbz2"),
        QStringLiteral(".tbz"),
        QStringLiteral(".txz"),
        QStringLiteral(".tzst"),
        QStringLiteral(".tlz4"),
        QStringLiteral(".gz"),
        QStringLiteral(".bz2"),
        QStringLiteral(".xz"),
        QStringLiteral(".zst"),
        QStringLiteral(".cab"),
        QStringLiteral(".iso"),
        QStringLiteral(".deb"),
        QStringLiteral(".rpm"),
        QStringLiteral(".cpio"),
        QStringLiteral(".wim"),
        QStringLiteral(".cbz"),
        QStringLiteral(".cbr"),
        QStringLiteral(".r00"),
        QStringLiteral(".jar"),
        QStringLiteral(".apk"),
    };
    return exts;
}

QString resolveFilesExecutable() {
    const QString sibling = QCoreApplication::applicationDirPath() + QStringLiteral("/veyra-files");
    if (QFileInfo(sibling).isExecutable())
        return sibling;
    const QString inPath = QStandardPaths::findExecutable(QStringLiteral("veyra-files"));
    if (!inPath.isEmpty())
        return inPath;
    const QString sys = QStringLiteral("/run/current-system/sw/bin/veyra-files");
    if (QFileInfo(sys).isExecutable())
        return sys;
    return {};
}

bool removeRecursivelyForce(const QString& path) {
    const QFileInfo fi(path);
    if (!fi.exists() && !fi.isSymLink())
        return true;
    if (fi.isSymLink() || !fi.isDir())
        return QFile::remove(path);
    return QDir(path).removeRecursively();
}

} // namespace

ArchiveController::ArchiveController(QObject* parent)
    : QObject(parent) {
    connect(&m_model, &ArchiveModel::modelChanged, this, &ArchiveController::archiveChanged);
}

ArchiveController::~ArchiveController() {
    if (m_proc && m_proc->state() != QProcess::NotRunning) {
        m_proc->kill();
        m_proc->waitForFinished(1500);
    }
}

QString ArchiveController::currentArchiveName() const {
    if (m_currentArchivePath.isEmpty())
        return {};
    return QFileInfo(m_currentArchivePath).fileName();
}

QString ArchiveController::currentArchiveDir() const {
    if (m_currentArchivePath.isEmpty())
        return QDir::homePath();
    return QFileInfo(m_currentArchivePath).absolutePath();
}

QString ArchiveController::compressionRatioText() const {
    const qint64 raw = m_model.totalUncompressedSize();
    const qint64 packed = m_model.totalPackedSize();
    if (raw <= 0 || packed <= 0)
        return QStringLiteral("--");
    const int pct = qBound(0, static_cast<int>((packed * 100.0) / static_cast<double>(raw) + 0.5), 999);
    return QStringLiteral("%1%").arg(pct);
}

QString ArchiveController::totalUncompressedText() const {
    return ArchiveModel::formatBytes(m_model.totalUncompressedSize());
}

QString ArchiveController::totalPackedText() const {
    return ArchiveModel::formatBytes(m_model.totalPackedSize());
}

void ArchiveController::setStartupMode(const QString& mode) {
    if (m_startupMode == mode)
        return;
    m_startupMode = mode;
    emit startupModeChanged();
}

void ArchiveController::setAutoCloseOnDone(bool autoClose) {
    if (m_autoCloseOnDone == autoClose)
        return;
    m_autoCloseOnDone = autoClose;
    emit startupModeChanged();
}

bool ArchiveController::isArchiveFile(const QString& path) {
    const QString lower = QFileInfo(path).fileName().toLower();
    for (const QString& ext : compoundTarExtensions()) {
        if (lower.endsWith(ext) && lower.size() > ext.size())
            return true;
    }
    for (const QString& ext : singleArchiveExtensions()) {
        if (lower.endsWith(ext) && lower.size() > ext.size())
            return true;
    }
    return false;
}

QString ArchiveController::archiveStemName(const QString& path) {
    const QString fileName = QFileInfo(path).fileName();
    if (fileName.isEmpty())
        return QStringLiteral("archive");

    const QString lower = fileName.toLower();
    for (const QString& ext : compoundTarExtensions()) {
        if (lower.endsWith(ext) && fileName.size() > ext.size())
            return fileName.left(fileName.size() - ext.size());
    }
    for (const QString& ext : singleArchiveExtensions()) {
        if (lower.endsWith(ext) && fileName.size() > ext.size())
            return fileName.left(fileName.size() - ext.size());
    }
    const qsizetype dot = fileName.lastIndexOf(QLatin1Char('.'));
    if (dot > 0)
        return fileName.left(dot);
    return fileName;
}

ArchiveKind ArchiveController::detectArchiveKind(const QString& path) {
    const QString lower = QFileInfo(path).fileName().toLower();
    for (const QString& ext : compoundTarExtensions()) {
        if (lower.endsWith(ext))
            return ArchiveKind::Tar;
    }
    if (lower.endsWith(QLatin1String(".tar"))
        || lower.endsWith(QLatin1String(".tgz"))
        || lower.endsWith(QLatin1String(".tbz2"))
        || lower.endsWith(QLatin1String(".tbz"))
        || lower.endsWith(QLatin1String(".txz"))
        || lower.endsWith(QLatin1String(".tzst"))
        || lower.endsWith(QLatin1String(".tlz4"))) {
        return ArchiveKind::Tar;
    }
    if (lower.endsWith(QLatin1String(".rar"))
        || lower.endsWith(QLatin1String(".cbr"))
        || lower.endsWith(QLatin1String(".r00"))) {
        return ArchiveKind::Rar;
    }
    if (lower.endsWith(QLatin1String(".zst"))) {
        return ArchiveKind::SingleZstd;
    }
    if (isArchiveFile(path))
        return ArchiveKind::SevenZip;
    return ArchiveKind::Unknown;
}

QString ArchiveController::formatLabelForPath(const QString& path) {
    if (path.isEmpty())
        return QStringLiteral("--");
    const QString lower = QFileInfo(path).fileName().toLower();
    for (const QString& ext : compoundTarExtensions()) {
        if (lower.endsWith(ext))
            return ext.mid(1).toUpper();
    }
    const QString suffix = QFileInfo(path).suffix().toUpper();
    return suffix.isEmpty() ? QStringLiteral("ARCHIVE") : suffix;
}

bool ArchiveController::isWritableArchivePath(const QString& path) {
    const QString lower = QFileInfo(path).fileName().toLower();
    return lower.endsWith(QLatin1String(".zip")) || lower.endsWith(QLatin1String(".7z"));
}

QString ArchiveController::findBackendExecutable(const QString& name) {
    const QString found = QStandardPaths::findExecutable(name);
    if (!found.isEmpty())
        return found;
    const QString sys = QStringLiteral("/run/current-system/sw/bin/") + name;
    if (QFileInfo(sys).isExecutable())
        return sys;
    return {};
}

QVector<ArchiveEntry> ArchiveController::parse7zSltOutput(const QString& output, bool* anyEncryptedOut) {
    QVector<ArchiveEntry> entries;
    bool anyEncrypted = false;
    ArchiveEntry cur;
    bool hasCurrent = false;
    bool isFolder = false;

    auto flush = [&]() {
        if (!hasCurrent || cur.path.isEmpty()) {
            cur = ArchiveEntry{};
            hasCurrent = false;
            isFolder = false;
            return;
        }
        cur.isDir = isFolder;
        if (cur.encrypted)
            anyEncrypted = true;
        entries.push_back(cur);
        cur = ArchiveEntry{};
        hasCurrent = false;
        isFolder = false;
    };

    const QStringList lines = output.split(QLatin1Char('\n'));
    for (QString line : lines) {
        if (line.endsWith(QLatin1Char('\r')))
            line.chop(1);
        if (line.trimmed().isEmpty()) {
            flush();
            continue;
        }
        const qsizetype eq = line.indexOf(QLatin1String(" = "));
        if (eq <= 0)
            continue;
        const QString key = line.left(eq).trimmed();
        const QString val = line.mid(eq + 3);
        if (key == QLatin1String("Path")) {
            hasCurrent = true;
            cur.path = val;
        } else if (!hasCurrent) {
            continue;
        } else if (key == QLatin1String("Folder")) {
            isFolder = (val.trimmed() == QLatin1String("+"));
        } else if (key == QLatin1String("Attributes")) {
            if (val.startsWith(QLatin1Char('D')))
                isFolder = true;
        } else if (key == QLatin1String("Size")) {
            bool ok = false;
            const qint64 n = val.trimmed().toLongLong(&ok);
            if (ok)
                cur.size = n;
        } else if (key == QLatin1String("Packed Size")) {
            bool ok = false;
            const qint64 n = val.trimmed().toLongLong(&ok);
            if (ok)
                cur.packedSize = n;
        } else if (key == QLatin1String("Modified")) {
            QString cleanTime = val.trimmed();
            const qsizetype dot = cleanTime.indexOf(QLatin1Char('.'));
            if (dot > 0)
                cleanTime = cleanTime.left(dot);
            if (cleanTime.size() > 16)
                cleanTime = cleanTime.left(16);
            cur.modifiedText = cleanTime;
        } else if (key == QLatin1String("Encrypted")) {
            cur.encrypted = (val.trimmed() == QLatin1String("+"));
        } else if (key == QLatin1String("Method")) {
            cur.method = val.trimmed();
        } else if (key == QLatin1String("CRC")) {
            cur.crc = val.trimmed();
        }
    }
    flush();

    if (anyEncryptedOut)
        *anyEncryptedOut = anyEncrypted;
    return entries;
}

QVector<ArchiveEntry> ArchiveController::parseBsdtarListOutput(const QString& output) {
    QVector<ArchiveEntry> entries;
    // Standard LC_ALL=C bsdtar -tvf format:
    // drwxr-xr-x  0 user group       0 Dec 10 20:15 path/to/file
    // Or ISO date variant:
    // -rw-r--r--  0 user group    1234 2026-12-10 20:15 path/to/file
    static const QRegularExpression reMonthDate(
        QStringLiteral(R"(^([dlcbps\-][rwxsStT\-]{9}[.+@]?)\s+\d+\s+\S+\s+\S+\s+(\d+)\s+([A-Z][a-z]{2}\s+\d{1,2}\s+(?:\d{2}:\d{2}|\d{4}))\s+(.+)$)"));
    static const QRegularExpression reIsoDate(
        QStringLiteral(R"(^([dlcbps\-][rwxsStT\-]{9}[.+@]?)\s+\d+\s+\S+\s+\S+\s+(\d+)\s+(\d{4}-\d{2}-\d{2}\s+\d{2}:\d{2}(?::\d{2})?)\s+(.+)$)"));

    const QStringList lines = output.split(QLatin1Char('\n'), Qt::SkipEmptyParts);
    for (QString line : lines) {
        if (line.endsWith(QLatin1Char('\r')))
            line.chop(1);
        if (line.trimmed().isEmpty())
            continue;

        QRegularExpressionMatch m = reMonthDate.match(line);
        if (!m.hasMatch())
            m = reIsoDate.match(line);
        if (!m.hasMatch())
            continue;

        const QString perms = m.captured(1);
        const qint64 size = m.captured(2).toLongLong();
        const QString dateStr = m.captured(3).simplified();
        QString rawPath = m.captured(4);

        if (perms.startsWith(QLatin1Char('l'))) {
            const qsizetype arrow = rawPath.indexOf(QLatin1String(" -> "));
            if (arrow > 0)
                rawPath = rawPath.left(arrow);
        } else {
            const qsizetype hardlink = rawPath.indexOf(QLatin1String(" link to "));
            if (hardlink > 0)
                rawPath = rawPath.left(hardlink);
        }

        const bool isDir = perms.startsWith(QLatin1Char('d')) || rawPath.endsWith(QLatin1Char('/'));
        ArchiveEntry entry;
        entry.path = rawPath;
        entry.isDir = isDir;
        entry.size = isDir ? 0 : size;
        entry.packedSize = entry.size;
        entry.modifiedText = dateStr;
        entries.push_back(std::move(entry));
    }
    return entries;
}

QVector<ArchiveEntry> ArchiveController::parseLsarJsonOutput(const QByteArray& jsonBytes, bool* anyEncryptedOut) {
    QVector<ArchiveEntry> entries;
    bool anyEncrypted = false;
    QJsonParseError err{};
    const QJsonDocument doc = QJsonDocument::fromJson(jsonBytes, &err);
    if (err.error != QJsonParseError::NoError || !doc.isObject()) {
        if (anyEncryptedOut)
            *anyEncryptedOut = false;
        return entries;
    }

    const QJsonArray arr = doc.object().value(QStringLiteral("lsarContents")).toArray();
    entries.reserve(arr.size());
    for (const QJsonValue& val : arr) {
        if (!val.isObject())
            continue;
        const QJsonObject obj = val.toObject();
        const QString rawPath = obj.value(QStringLiteral("XADFileName")).toString();
        if (rawPath.isEmpty())
            continue;

        ArchiveEntry entry;
        entry.path = rawPath;
        entry.isDir = obj.value(QStringLiteral("XADIsDirectory")).toBool(false);
        entry.size = static_cast<qint64>(obj.value(QStringLiteral("XADFileSize")).toDouble(0));
        entry.packedSize = static_cast<qint64>(obj.value(QStringLiteral("XADCompressedSize")).toDouble(entry.size));
        entry.encrypted = obj.value(QStringLiteral("XADIsEncrypted")).toBool(false);
        entry.method = obj.value(QStringLiteral("XADCompressionName")).toString();
        QString mod = obj.value(QStringLiteral("XADLastModificationDate")).toString();
        if (mod.size() > 16)
            mod = mod.left(16);
        entry.modifiedText = mod;
        if (entry.encrypted)
            anyEncrypted = true;
        entries.push_back(std::move(entry));
    }

    if (anyEncryptedOut)
        *anyEncryptedOut = anyEncrypted;
    return entries;
}

int ArchiveController::parse7zProgressChunk(const QString& chunk) {
    static const QRegularExpression re(QStringLiteral(R"((\d{1,3})%)"));
    int lastPct = -1;
    auto it = re.globalMatch(chunk);
    while (it.hasNext()) {
        const QRegularExpressionMatch m = it.next();
        bool ok = false;
        const int v = m.captured(1).toInt(&ok);
        if (ok)
            lastPct = qBound(0, v, 100);
    }
    return lastPct;
}

bool ArchiveController::looksLikePasswordError(const QString& text) {
    const QString lower = text.toLower();
    return lower.contains(QLatin1String("wrong password"))
        || lower.contains(QLatin1String("enter password"))
        || lower.contains(QLatin1String("cannot open encrypted"))
        || lower.contains(QLatin1String("can not open encrypted"))
        || lower.contains(QLatin1String("headers error"))
        || lower.contains(QLatin1String("requires a password"))
        || lower.contains(QLatin1String("incorrect password"))
        || lower.contains(QLatin1String("password is required"));
}

bool ArchiveController::applyFormatExtension(const QString& rawName, const QString& format, QString* outName) {
    QString clean = rawName.trimmed();
    if (clean.isEmpty())
        return false;
    const QString fmt = format.trimmed().toLower();
    const QString ext = QLatin1Char('.') + fmt;
    if (!clean.toLower().endsWith(ext))
        clean += ext;
    *outName = clean;
    return true;
}

QString ArchiveController::ensureArchiveExtension(const QString& name, const QString& format) const {
    QString out;
    if (!applyFormatExtension(name, format, &out))
        return {};
    return out;
}

void ArchiveController::openArchive(const QString& path, const QString& password) {
    const QString clean = QFileInfo(path.trimmed()).absoluteFilePath();
    if (clean.isEmpty() || !QFileInfo::exists(clean)) {
        setError(QStringLiteral("Archive does not exist: %1").arg(path));
        return;
    }

    if (!password.isEmpty())
        m_sessionPassword = password;
    else if (m_currentArchivePath != clean)
        m_sessionPassword.clear();

    m_currentArchivePath = clean;
    m_pendingArchivePath = clean;
    m_triedLsarFallback = false;
    clearError();
    clearPasswordPrompt();
    emit archiveChanged();

    const ArchiveKind kind = detectArchiveKind(clean);
    if (kind == ArchiveKind::Tar) {
        const QString bsdtar = findBackendExecutable(QStringLiteral("bsdtar"));
        if (bsdtar.isEmpty()) {
            setError(QStringLiteral("Backend missing: bsdtar (libarchive) not found in PATH."));
            return;
        }
        QProcessEnvironment env = QProcessEnvironment::systemEnvironment();
        env.insert(QStringLiteral("LC_ALL"), QStringLiteral("C"));
        startProcess(
            PendingOp::List,
            bsdtar,
            { QStringLiteral("-tvf"), clean },
            QStringLiteral("Reading archive"),
            QFileInfo(clean).fileName(),
            false,
            env);
        return;
    }

    if (kind == ArchiveKind::Rar) {
        const QString lsar = findBackendExecutable(QStringLiteral("lsar"));
        if (!lsar.isEmpty()) {
            QStringList args = { QStringLiteral("-j") };
            if (!m_sessionPassword.isEmpty())
                args << QStringLiteral("-p") << m_sessionPassword;
            args << clean;
            startProcess(
                PendingOp::List,
                lsar,
                args,
                QStringLiteral("Reading RAR archive"),
                QFileInfo(clean).fileName(),
                false);
            return;
        }
    }

    if (kind == ArchiveKind::SingleZstd) {
        const QString zstd = findBackendExecutable(QStringLiteral("zstd"));
        if (zstd.isEmpty()) {
            setError(QStringLiteral("Backend missing: zstd not found in PATH."));
            return;
        }
        startProcess(
            PendingOp::List,
            zstd,
            { QStringLiteral("-lv"), clean },
            QStringLiteral("Reading Zstandard stream"),
            QFileInfo(clean).fileName(),
            false);
        return;
    }

    const QString sevenZip = findBackendExecutable(QStringLiteral("7zz"));
    if (!sevenZip.isEmpty()) {
        QStringList args = {
            QStringLiteral("l"),
            QStringLiteral("-slt"),
            QStringLiteral("-ba"),
            QStringLiteral("-sccUTF-8"),
            QStringLiteral("-y"),
        };
        args << (QStringLiteral("-p") + m_sessionPassword);
        args << clean;
        startProcess(
            PendingOp::List,
            sevenZip,
            args,
            QStringLiteral("Reading archive"),
            QFileInfo(clean).fileName(),
            false);
        return;
    }

    const QString lsar = findBackendExecutable(QStringLiteral("lsar"));
    if (!lsar.isEmpty()) {
        startProcess(
            PendingOp::List,
            lsar,
            { QStringLiteral("-j"), clean },
            QStringLiteral("Reading archive"),
            QFileInfo(clean).fileName(),
            false);
        return;
    }

    setError(QStringLiteral("No archive backend (7zz / bsdtar / lsar) available."));
}

void ArchiveController::submitPassword(const QString& password) {
    m_sessionPassword = password;
    clearPasswordPrompt();

    switch (m_retryOp) {
    case PendingOp::List:
        openArchive(m_pendingArchivePath, password);
        break;
    case PendingOp::Extract:
        extractArchive(
            m_pendingArchivePath,
            m_pendingDestDir,
            m_pendingSmartSubfolder,
            m_pendingOverwriteMode,
            m_pendingOpenAfter,
            password,
            m_pendingSelectedEntries);
        break;
    case PendingOp::Test:
        testArchiveIntegrity(password);
        break;
    case PendingOp::Preview:
        previewEntry(m_pendingPreviewEntry);
        break;
    default:
        break;
    }
}

void ArchiveController::dismissPasswordPrompt() {
    clearPasswordPrompt();
    m_retryOp = PendingOp::None;
    if (m_autoCloseOnDone)
        m_autoCloseOnDone = false;
}

void ArchiveController::extractArchive(
    const QString& archivePath,
    const QString& destDir,
    bool smartSubfolder,
    const QString& overwriteMode,
    bool openAfter,
    const QString& password,
    const QStringList& selectedEntries) {
    const QString cleanArchive = QFileInfo(archivePath.trimmed()).absoluteFilePath();
    const QString cleanDest = QFileInfo(destDir.trimmed()).absoluteFilePath();
    if (cleanArchive.isEmpty() || !QFileInfo::exists(cleanArchive)) {
        setError(QStringLiteral("Archive does not exist: %1").arg(archivePath));
        return;
    }
    if (cleanDest.isEmpty()) {
        setError(QStringLiteral("Destination folder cannot be empty."));
        return;
    }
    if (!QDir().mkpath(cleanDest)) {
        setError(QStringLiteral("Failed to create destination folder: %1").arg(cleanDest));
        return;
    }

    if (!password.isEmpty())
        m_sessionPassword = password;
    else if (m_currentArchivePath != cleanArchive)
        m_sessionPassword.clear();

    const ArchiveKind kind = detectArchiveKind(cleanArchive);
    m_pendingArchivePath = cleanArchive;
    m_pendingDestDir = cleanDest;
    m_pendingSmartSubfolder = smartSubfolder && selectedEntries.isEmpty() && kind != ArchiveKind::SingleZstd;
    m_pendingOverwriteMode = overwriteMode.isEmpty() ? QStringLiteral("overwrite") : overwriteMode;
    m_pendingOpenAfter = openAfter;
    m_pendingSelectedEntries = selectedEntries;
    m_lastOutputPath.clear();
    clearError();
    clearPasswordPrompt();

    QString targetDir = cleanDest;
    m_extractStagingDir.reset();
    if (m_pendingSmartSubfolder) {
        m_extractStagingDir = std::make_unique<QTemporaryDir>(
            QDir(cleanDest).filePath(QStringLiteral(".veyra-extract-XXXXXX")));
        if (!m_extractStagingDir->isValid()) {
            m_extractStagingDir.reset();
            setError(QStringLiteral("Failed to create temporary staging folder inside: %1").arg(cleanDest));
            return;
        }
        m_extractStagingDir->setAutoRemove(false);
        targetDir = m_extractStagingDir->path();
    }

    const QString title = QStringLiteral("Extracting %1").arg(QFileInfo(cleanArchive).fileName());
    const QString detail = smartSubfolder ? QStringLiteral("Smart subfolder -> %1").arg(cleanDest) : cleanDest;

    if (kind == ArchiveKind::SingleZstd) {
        const QString zstd = findBackendExecutable(QStringLiteral("zstd"));
        if (zstd.isEmpty()) {
            m_extractStagingDir.reset();
            setError(QStringLiteral("Backend missing: zstd not found in PATH."));
            return;
        }
        const QString outName = archiveStemName(cleanArchive);
        QString outFile = QDir(targetDir).filePath(outName);
        if (!m_pendingSmartSubfolder && m_pendingOverwriteMode == QLatin1String("rename") && QFileInfo::exists(outFile))
            outFile = uniqueDestinationPath(targetDir, outName, false);
        if (!m_pendingSmartSubfolder && m_pendingOverwriteMode == QLatin1String("skip") && QFileInfo::exists(outFile)) {
            setStatus(QStringLiteral("Skipped existing file: %1").arg(outName));
            emit operationSucceeded(QStringLiteral("extract"), cleanDest);
            if (m_autoCloseOnDone)
                QTimer::singleShot(500, this, &ArchiveController::requestCloseWindow);
            return;
        }
        startProcess(
            PendingOp::Extract,
            zstd,
            { QStringLiteral("-d"), QStringLiteral("-f"), cleanArchive, QStringLiteral("-o"), outFile },
            title,
            detail,
            false);
        return;
    }

    if (kind == ArchiveKind::Tar) {
        const QString bsdtar = findBackendExecutable(QStringLiteral("bsdtar"));
        if (bsdtar.isEmpty()) {
            m_extractStagingDir.reset();
            setError(QStringLiteral("Backend missing: bsdtar (libarchive) not found in PATH."));
            return;
        }
        QStringList args = { QStringLiteral("-xf"), cleanArchive, QStringLiteral("-C"), targetDir };
        if (!m_pendingSmartSubfolder && m_pendingOverwriteMode == QLatin1String("skip"))
            args.prepend(QStringLiteral("-k"));
        for (const QString& sel : selectedEntries) {
            const QString cleanSel = ArchiveModel::sanitizeRelativePath(sel);
            if (!cleanSel.isEmpty())
                args << cleanSel;
        }
        startProcess(PendingOp::Extract, bsdtar, args, title, detail, false);
        return;
    }

    if (kind == ArchiveKind::Rar) {
        const QString unar = findBackendExecutable(QStringLiteral("unar"));
        if (!unar.isEmpty() && selectedEntries.isEmpty()) {
            QStringList args = { QStringLiteral("-D"), QStringLiteral("-q"), QStringLiteral("-o"), targetDir };
            if (m_pendingSmartSubfolder || m_pendingOverwriteMode == QLatin1String("overwrite"))
                args << QStringLiteral("-f");
            else if (m_pendingOverwriteMode == QLatin1String("skip"))
                args << QStringLiteral("-s");
            else
                args << QStringLiteral("-r");
            if (!m_sessionPassword.isEmpty())
                args << QStringLiteral("-p") << m_sessionPassword;
            args << cleanArchive;
            startProcess(PendingOp::Extract, unar, args, title, detail, false);
            return;
        }
    }

    const QString sevenZip = findBackendExecutable(QStringLiteral("7zz"));
    if (sevenZip.isEmpty()) {
        if (m_extractStagingDir) {
            removeRecursivelyForce(m_extractStagingDir->path());
            m_extractStagingDir.reset();
        }
        setError(QStringLiteral("Backend missing: 7zz not found in PATH."));
        return;
    }

    QStringList args = {
        QStringLiteral("x"),
        QStringLiteral("-y"),
        QStringLiteral("-bsp1"),
        QStringLiteral("-bb0"),
        QStringLiteral("-sccUTF-8"),
        QStringLiteral("-o") + targetDir,
        QStringLiteral("-p") + m_sessionPassword,
    };
    if (m_pendingSmartSubfolder || m_pendingOverwriteMode == QLatin1String("overwrite"))
        args << QStringLiteral("-aoa");
    else if (m_pendingOverwriteMode == QLatin1String("skip"))
        args << QStringLiteral("-aos");
    else
        args << QStringLiteral("-aou");

    args << cleanArchive;
    for (const QString& sel : selectedEntries) {
        const QString cleanSel = ArchiveModel::sanitizeRelativePath(sel);
        if (!cleanSel.isEmpty())
            args << cleanSel;
    }
    startProcess(PendingOp::Extract, sevenZip, args, title, detail, true);
}

void ArchiveController::createArchive(
    const QStringList& sourcePaths,
    const QString& destDir,
    const QString& archiveName,
    const QString& format,
    int levelIndex,
    const QString& password,
    bool encryptHeaders) {
    QStringList cleanSources;
    for (const QString& raw : sourcePaths) {
        const QString abs = QFileInfo(raw.trimmed()).absoluteFilePath();
        if (!abs.isEmpty() && QFileInfo::exists(abs))
            cleanSources << abs;
    }
    if (cleanSources.isEmpty()) {
        setError(QStringLiteral("No valid files or folders selected to compress."));
        return;
    }

    const QString cleanDest = QFileInfo(destDir.trimmed()).absoluteFilePath();
    if (cleanDest.isEmpty() || !QDir().mkpath(cleanDest)) {
        setError(QStringLiteral("Invalid output directory: %1").arg(destDir));
        return;
    }

    QString finalName;
    if (!applyFormatExtension(archiveName, format, &finalName)) {
        setError(QStringLiteral("Archive name cannot be empty."));
        return;
    }
    if (finalName.contains(QLatin1Char('/')) || finalName.contains(QLatin1Char('\\'))) {
        setError(QStringLiteral("Archive name cannot contain path separators."));
        return;
    }

    const QString outPath = QDir(cleanDest).filePath(finalName);
    if (QFileInfo::exists(outPath)) {
        if (!QFile::remove(outPath)) {
            setError(QStringLiteral("Cannot replace existing file: %1").arg(outPath));
            return;
        }
    }

    clearError();
    clearPasswordPrompt();
    m_pendingArchivePath = outPath;
    m_pendingDestDir = cleanDest;
    m_lastOutputPath.clear();

    const QString fmt = format.trimmed().toLower();
    const int lvl = qBound(0, levelIndex, 3);

    if (fmt == QLatin1String("zip") || fmt == QLatin1String("7z")) {
        const QString sevenZip = findBackendExecutable(QStringLiteral("7zz"));
        if (sevenZip.isEmpty()) {
            setError(QStringLiteral("Backend missing: 7zz not found in PATH."));
            return;
        }

        static constexpr int kLevels[4] = { 0, 1, 5, 9 };
        QStringList args = {
            QStringLiteral("a"),
            QStringLiteral("-y"),
            QStringLiteral("-bsp1"),
            QStringLiteral("-bb0"),
            QStringLiteral("-sccUTF-8"),
            QStringLiteral("-t") + fmt,
            QStringLiteral("-mx=%1").arg(kLevels[lvl]),
        };
        if (!password.isEmpty()) {
            args << (QStringLiteral("-p") + password);
            if (fmt == QLatin1String("zip"))
                args << QStringLiteral("-mem=AES256");
            else if (fmt == QLatin1String("7z") && encryptHeaders)
                args << QStringLiteral("-mhe=on");
        }
        args << outPath;
        for (const QString& src : cleanSources)
            args << src;

        startProcess(
            PendingOp::Create,
            sevenZip,
            args,
            QStringLiteral("Creating %1").arg(finalName),
            QStringLiteral("%1 item(s) -> %2").arg(cleanSources.size()).arg(cleanDest),
            true);
        return;
    }

    const QString bsdtar = findBackendExecutable(QStringLiteral("bsdtar"));
    if (bsdtar.isEmpty()) {
        setError(QStringLiteral("Backend missing: bsdtar (libarchive) not found in PATH."));
        return;
    }

    QStringList args = { QStringLiteral("-cf"), outPath };
    if (fmt == QLatin1String("tar.zst")) {
        args << QStringLiteral("--zstd");
        if (lvl == 1)
            args << QStringLiteral("--options") << QStringLiteral("zstd:compression-level=1");
        else if (lvl == 2)
            args << QStringLiteral("--options") << QStringLiteral("zstd:compression-level=5");
        else if (lvl == 3)
            args << QStringLiteral("--options") << QStringLiteral("zstd:compression-level=15");
    } else if (fmt == QLatin1String("tar.gz")) {
        args << QStringLiteral("--gzip");
    } else if (fmt == QLatin1String("tar.xz")) {
        args << QStringLiteral("--xz");
    } else if (fmt == QLatin1String("tar.bz2")) {
        args << QStringLiteral("--bzip2");
    }

    for (const QString& src : cleanSources) {
        const QFileInfo fi(src);
        args << QStringLiteral("-C") << fi.absolutePath() << fi.fileName();
    }

    startProcess(
        PendingOp::Create,
        bsdtar,
        args,
        QStringLiteral("Creating %1").arg(finalName),
        QStringLiteral("%1 item(s) -> %2").arg(cleanSources.size()).arg(cleanDest),
        false);
}

void ArchiveController::addFilesToOpenArchive(const QStringList& paths) {
    if (m_currentArchivePath.isEmpty() || !isWritable()) {
        setError(QStringLiteral("Adding files is only supported on .zip and .7z archives."));
        return;
    }
    QStringList cleanPaths;
    for (const QString& raw : paths) {
        const QString abs = QFileInfo(raw.trimmed()).absoluteFilePath();
        if (!abs.isEmpty() && QFileInfo::exists(abs))
            cleanPaths << abs;
    }
    if (cleanPaths.isEmpty())
        return;

    const QString sevenZip = findBackendExecutable(QStringLiteral("7zz"));
    if (sevenZip.isEmpty()) {
        setError(QStringLiteral("Backend missing: 7zz not found in PATH."));
        return;
    }

    QStringList args = {
        QStringLiteral("a"),
        QStringLiteral("-y"),
        QStringLiteral("-bsp1"),
        QStringLiteral("-bb0"),
        QStringLiteral("-sccUTF-8"),
    };
    if (!m_sessionPassword.isEmpty())
        args << (QStringLiteral("-p") + m_sessionPassword);
    args << m_currentArchivePath;
    args.append(cleanPaths);

    m_pendingArchivePath = m_currentArchivePath;
    startProcess(
        PendingOp::Add,
        sevenZip,
        args,
        QStringLiteral("Updating archive"),
        QFileInfo(m_currentArchivePath).fileName(),
        true);
}

void ArchiveController::deleteEntriesFromOpenArchive(const QStringList& entryPaths) {
    if (m_currentArchivePath.isEmpty() || !isWritable()) {
        setError(QStringLiteral("Deleting entries is only supported on .zip and .7z archives."));
        return;
    }
    QStringList cleanEntries;
    for (const QString& raw : entryPaths) {
        const QString clean = ArchiveModel::sanitizeRelativePath(raw);
        if (!clean.isEmpty())
            cleanEntries << clean;
    }
    if (cleanEntries.isEmpty())
        return;

    const QString sevenZip = findBackendExecutable(QStringLiteral("7zz"));
    if (sevenZip.isEmpty()) {
        setError(QStringLiteral("Backend missing: 7zz not found in PATH."));
        return;
    }

    QStringList args = {
        QStringLiteral("d"),
        QStringLiteral("-y"),
        QStringLiteral("-bsp1"),
        QStringLiteral("-bb0"),
        QStringLiteral("-sccUTF-8"),
    };
    if (!m_sessionPassword.isEmpty())
        args << (QStringLiteral("-p") + m_sessionPassword);
    args << m_currentArchivePath;
    args.append(cleanEntries);

    m_pendingArchivePath = m_currentArchivePath;
    startProcess(
        PendingOp::Delete,
        sevenZip,
        args,
        QStringLiteral("Removing entries"),
        QFileInfo(m_currentArchivePath).fileName(),
        true);
}

void ArchiveController::testArchiveIntegrity(const QString& password) {
    if (m_currentArchivePath.isEmpty()) {
        setError(QStringLiteral("No archive is currently open."));
        return;
    }
    if (!password.isEmpty())
        m_sessionPassword = password;

    m_pendingArchivePath = m_currentArchivePath;
    clearError();
    clearPasswordPrompt();

    const ArchiveKind kind = detectArchiveKind(m_currentArchivePath);
    if (kind == ArchiveKind::SingleZstd) {
        const QString zstd = findBackendExecutable(QStringLiteral("zstd"));
        if (!zstd.isEmpty()) {
            const QString outFile = QDir(m_previewDir->path()).filePath(archiveStemName(m_currentArchivePath));
            m_pendingPreviewEntry = QFileInfo(outFile).fileName();
            startProcess(
                PendingOp::Preview,
                zstd,
                { QStringLiteral("-d"), QStringLiteral("-f"), m_currentArchivePath, QStringLiteral("-o"), outFile },
                QStringLiteral("Preparing preview"),
                m_pendingPreviewEntry,
                false);
            return;
        }
    }

    if (kind == ArchiveKind::Tar) {
        const QString bsdtar = findBackendExecutable(QStringLiteral("bsdtar"));
        if (!bsdtar.isEmpty()) {
            startProcess(
                PendingOp::Test,
                bsdtar,
                { QStringLiteral("-tf"), m_currentArchivePath },
                QStringLiteral("Testing archive integrity"),
                QFileInfo(m_currentArchivePath).fileName(),
                false);
            return;
        }
    }

    if (kind == ArchiveKind::SingleZstd) {
        const QString zstd = findBackendExecutable(QStringLiteral("zstd"));
        if (!zstd.isEmpty()) {
            startProcess(
                PendingOp::Test,
                zstd,
                { QStringLiteral("-t"), m_currentArchivePath },
                QStringLiteral("Testing Zstandard stream"),
                QFileInfo(m_currentArchivePath).fileName(),
                false);
            return;
        }
    }

    if (kind == ArchiveKind::Rar) {
        const QString unar = findBackendExecutable(QStringLiteral("unar"));
        if (!unar.isEmpty()) {
            QStringList args = { QStringLiteral("-t") };
            if (!m_sessionPassword.isEmpty())
                args << QStringLiteral("-p") << m_sessionPassword;
            args << m_currentArchivePath;
            startProcess(
                PendingOp::Test,
                unar,
                args,
                QStringLiteral("Testing RAR integrity"),
                QFileInfo(m_currentArchivePath).fileName(),
                false);
            return;
        }
    }

    const QString sevenZip = findBackendExecutable(QStringLiteral("7zz"));
    if (sevenZip.isEmpty()) {
        setError(QStringLiteral("No verification backend found."));
        return;
    }

    startProcess(
        PendingOp::Test,
        sevenZip,
        {
            QStringLiteral("t"),
            QStringLiteral("-y"),
            QStringLiteral("-bsp1"),
            QStringLiteral("-bb0"),
            QStringLiteral("-sccUTF-8"),
            QStringLiteral("-p") + m_sessionPassword,
            m_currentArchivePath,
        },
        QStringLiteral("Testing archive integrity"),
        QFileInfo(m_currentArchivePath).fileName(),
        true);
}

void ArchiveController::previewEntry(const QString& entryPath) {
    if (m_currentArchivePath.isEmpty())
        return;
    const QString cleanEntry = ArchiveModel::sanitizeRelativePath(entryPath);
    if (cleanEntry.isEmpty())
        return;

    m_previewDir = std::make_unique<QTemporaryDir>();
    if (!m_previewDir->isValid()) {
        setError(QStringLiteral("Failed to create temporary preview folder."));
        return;
    }

    m_pendingArchivePath = m_currentArchivePath;
    m_pendingPreviewEntry = cleanEntry;
    clearError();

    const ArchiveKind kind = detectArchiveKind(m_currentArchivePath);
    if (kind == ArchiveKind::SingleZstd) {
        const QString zstd = findBackendExecutable(QStringLiteral("zstd"));
        if (!zstd.isEmpty()) {
            const QString outFile = QDir(m_previewDir->path()).filePath(archiveStemName(m_currentArchivePath));
            m_pendingPreviewEntry = QFileInfo(outFile).fileName();
            startProcess(
                PendingOp::Preview,
                zstd,
                { QStringLiteral("-d"), QStringLiteral("-f"), m_currentArchivePath, QStringLiteral("-o"), outFile },
                QStringLiteral("Preparing preview"),
                m_pendingPreviewEntry,
                false);
            return;
        }
    }

    if (kind == ArchiveKind::Tar) {
        const QString bsdtar = findBackendExecutable(QStringLiteral("bsdtar"));
        if (!bsdtar.isEmpty()) {
            startProcess(
                PendingOp::Preview,
                bsdtar,
                { QStringLiteral("-xf"), m_currentArchivePath, QStringLiteral("-C"), m_previewDir->path(), cleanEntry },
                QStringLiteral("Preparing preview"),
                cleanEntry,
                false);
            return;
        }
    }

    if (kind == ArchiveKind::Rar) {
        const QString unar = findBackendExecutable(QStringLiteral("unar"));
        if (!unar.isEmpty()) {
            QStringList args = {
                QStringLiteral("-f"),
                QStringLiteral("-q"),
                QStringLiteral("-o"),
                m_previewDir->path(),
            };
            if (!m_sessionPassword.isEmpty())
                args << QStringLiteral("-p") << m_sessionPassword;
            args << m_currentArchivePath << cleanEntry;
            startProcess(
                PendingOp::Preview,
                unar,
                args,
                QStringLiteral("Preparing preview"),
                cleanEntry,
                false);
            return;
        }
    }

    const QString sevenZip = findBackendExecutable(QStringLiteral("7zz"));
    if (sevenZip.isEmpty()) {
        setError(QStringLiteral("No backend available to preview archive entry."));
        return;
    }

    startProcess(
        PendingOp::Preview,
        sevenZip,
        {
            QStringLiteral("x"),
            QStringLiteral("-y"),
            QStringLiteral("-aoa"),
            QStringLiteral("-sccUTF-8"),
            QStringLiteral("-o") + m_previewDir->path(),
            QStringLiteral("-p") + m_sessionPassword,
            m_currentArchivePath,
            cleanEntry,
        },
        QStringLiteral("Preparing preview"),
        cleanEntry,
        false);
}

void ArchiveController::revealPathInFiles(const QString& path) {
    const QString abs = QFileInfo(path.trimmed()).absoluteFilePath();
    if (abs.isEmpty() || !QFileInfo::exists(abs))
        return;

    const QString filesBin = resolveFilesExecutable();
    if (!filesBin.isEmpty() && QProcess::startDetached(filesBin, { abs }))
        return;

    const QString dirPath = QFileInfo(abs).isDir() ? abs : QFileInfo(abs).absolutePath();
    QProcess::startDetached(QStringLiteral("xdg-open"), { dirPath });
}

void ArchiveController::setCompressSources(const QStringList& paths) {
    QStringList unique;
    for (const QString& raw : paths) {
        const QString abs = QFileInfo(raw.trimmed()).absoluteFilePath();
        if (!abs.isEmpty() && QFileInfo::exists(abs) && !unique.contains(abs))
            unique << abs;
    }
    if (m_compressSources == unique)
        return;
    m_compressSources = unique;
    emit compressSourcesChanged();
}

void ArchiveController::addCompressSources(const QStringList& paths) {
    QStringList next = m_compressSources;
    for (const QString& raw : paths) {
        const QString abs = QFileInfo(raw.trimmed()).absoluteFilePath();
        if (!abs.isEmpty() && QFileInfo::exists(abs) && !next.contains(abs))
            next << abs;
    }
    if (next == m_compressSources)
        return;
    m_compressSources = next;
    emit compressSourcesChanged();
}

void ArchiveController::removeCompressSourceAt(int index) {
    if (index < 0 || index >= m_compressSources.size())
        return;
    m_compressSources.removeAt(index);
    emit compressSourcesChanged();
}

QString ArchiveController::suggestedArchiveNameForSources() const {
    if (m_compressSources.isEmpty())
        return QStringLiteral("archive");
    if (m_compressSources.size() == 1) {
        const QFileInfo fi(m_compressSources.first());
        if (fi.isDir())
            return fi.fileName().isEmpty() ? QStringLiteral("archive") : fi.fileName();
        const QString base = fi.completeBaseName();
        return base.isEmpty() ? fi.fileName() : base;
    }
    const QFileInfo parentInfo(QFileInfo(m_compressSources.first()).absolutePath());
    const QString parentName = parentInfo.fileName();
    return parentName.isEmpty() ? QStringLiteral("archive") : parentName;
}

QString ArchiveController::suggestedOutputDirForSources() const {
    if (m_compressSources.isEmpty())
        return QDir::homePath();
    return QFileInfo(m_compressSources.first()).absolutePath();
}

QVariantMap ArchiveController::sourceItemInfo(const QString& path) const {
    const QFileInfo fi(path);
    const bool isDir = fi.isDir();
    const auto spec = ArchiveModel::iconSpecForEntry(fi.fileName(), isDir);
    return {
        { QStringLiteral("name"), fi.fileName() },
        { QStringLiteral("path"), fi.absoluteFilePath() },
        { QStringLiteral("isDir"), isDir },
        { QStringLiteral("sizeText"), isDir ? QStringLiteral("--") : ArchiveModel::formatBytes(fi.size()) },
        { QStringLiteral("iconName"), spec.first },
        { QStringLiteral("iconCategory"), spec.second },
    };
}

void ArchiveController::cancelOperation() {
    if (!m_proc || m_proc->state() == QProcess::NotRunning)
        return;
    m_canceled = true;
    m_proc->terminate();
    if (!m_proc->waitForFinished(800))
        m_proc->kill();
}

void ArchiveController::clearError() {
    setError(QString());
}

void ArchiveController::switchToBrowseMode() {
    setAutoCloseOnDone(false);
    setStartupMode(QStringLiteral("browse"));
}

void ArchiveController::switchToCompressMode() {
    setAutoCloseOnDone(false);
    setStartupMode(QStringLiteral("compress"));
}

int ArchiveController::currentModifiers() const {
    return static_cast<int>(QGuiApplication::keyboardModifiers());
}

void ArchiveController::startProcess(
    PendingOp op,
    const QString& program,
    const QStringList& args,
    const QString& title,
    const QString& detail,
    bool expectPercentage,
    const QProcessEnvironment& envOverride) {
    if (m_proc && m_proc->state() != QProcess::NotRunning) {
        setError(QStringLiteral("Another operation is already running."));
        return;
    }

    if (m_proc) {
        m_proc->deleteLater();
        m_proc = nullptr;
    }

    m_stdoutBuf.clear();
    m_stderrBuf.clear();
    m_canceled = false;
    m_activeOp = op;
    m_expectPercentage = expectPercentage;
    setBusyState(true, expectPercentage ? 0 : -1, title, detail);

    m_proc = new QProcess(this);
    if (!envOverride.isEmpty())
        m_proc->setProcessEnvironment(envOverride);

    connect(m_proc, &QProcess::readyReadStandardOutput, this, [this]() {
        if (!m_proc)
            return;
        const QByteArray chunk = m_proc->readAllStandardOutput();
        m_stdoutBuf.append(chunk);
        if (m_expectPercentage) {
            const int pct = parse7zProgressChunk(QString::fromUtf8(chunk));
            if (pct >= 0 && pct != m_progress) {
                m_progress = pct;
                emit progressChanged();
            }
        }
    });
    connect(m_proc, &QProcess::readyReadStandardError, this, [this]() {
        if (!m_proc)
            return;
        const QByteArray chunk = m_proc->readAllStandardError();
        m_stderrBuf.append(chunk);
        if (m_expectPercentage) {
            const int pct = parse7zProgressChunk(QString::fromUtf8(chunk));
            if (pct >= 0 && pct != m_progress) {
                m_progress = pct;
                emit progressChanged();
            }
        }
    });
    connect(m_proc, &QProcess::finished, this, &ArchiveController::handleProcessFinished);
    connect(m_proc, &QProcess::errorOccurred, this, &ArchiveController::handleProcessError);

    m_proc->start(program, args);
    m_proc->closeWriteChannel();
}

void ArchiveController::handleProcessError(QProcess::ProcessError error) {
    Q_UNUSED(error);
    if (m_canceled || !m_busy)
        return;
    const QString msg = m_proc ? m_proc->errorString() : QStringLiteral("Process execution error.");
    const PendingOp op = m_activeOp;
    m_activeOp = PendingOp::None;
    if (m_extractStagingDir) {
        removeRecursivelyForce(m_extractStagingDir->path());
        m_extractStagingDir.reset();
    }
    setBusyState(false, -1);
    setError(msg);
    emit operationFailed(msg);
    Q_UNUSED(op);
}

void ArchiveController::handleProcessFinished(int exitCode, QProcess::ExitStatus exitStatus) {
    const PendingOp op = m_activeOp;
    const QByteArray outBytes = m_stdoutBuf;
    const QByteArray errBytes = m_stderrBuf;
    const QString programUsed = m_proc ? QFileInfo(m_proc->program()).fileName() : QString();
    m_activeOp = PendingOp::None;

    if (m_proc) {
        m_proc->deleteLater();
        m_proc = nullptr;
    }

    if (m_canceled) {
        if (m_extractStagingDir) {
            removeRecursivelyForce(m_extractStagingDir->path());
            m_extractStagingDir.reset();
        }
        setBusyState(false, -1);
        setStatus(QStringLiteral("Operation canceled."));
        return;
    }

    const QString outStr = QString::fromUtf8(outBytes);
    const QString errStr = QString::fromUtf8(errBytes);
    const QString combined = (outStr + QLatin1Char('\n') + errStr).trimmed();
    const bool ok = (exitStatus == QProcess::NormalExit && exitCode == 0);

    if (!ok) {
        if (m_extractStagingDir) {
            removeRecursivelyForce(m_extractStagingDir->path());
            m_extractStagingDir.reset();
        }

        if (looksLikePasswordError(combined)) {
            setBusyState(false, -1);
            m_retryOp = op;
            const QString reason = m_sessionPassword.isEmpty()
                ? QStringLiteral("This archive is password-protected.")
                : QStringLiteral("Incorrect password. Please try again.");
            m_autoCloseOnDone = false;
            emit startupModeChanged();
            triggerPasswordPrompt(reason);
            return;
        }

        if (op == PendingOp::List && programUsed == QLatin1String("7zz") && !m_triedLsarFallback) {
            const QString lsar = findBackendExecutable(QStringLiteral("lsar"));
            if (!lsar.isEmpty()) {
                m_triedLsarFallback = true;
                setBusyState(false, -1);
                QStringList args = { QStringLiteral("-j") };
                if (!m_sessionPassword.isEmpty())
                    args << QStringLiteral("-p") << m_sessionPassword;
                args << m_pendingArchivePath;
                startProcess(
                    PendingOp::List,
                    lsar,
                    args,
                    QStringLiteral("Reading archive"),
                    QFileInfo(m_pendingArchivePath).fileName(),
                    false);
                return;
            }
        }

        setBusyState(false, -1);
        const QString errMsg = !errStr.trimmed().isEmpty()
            ? errStr.trimmed()
            : (!outStr.trimmed().isEmpty() ? outStr.trimmed() : QStringLiteral("Operation failed (exit code %1).").arg(exitCode));
        setError(errMsg);
        emit operationFailed(errMsg);
        return;
    }

    if (op == PendingOp::List) {
        bool anyEncrypted = !m_sessionPassword.isEmpty();
        QVector<ArchiveEntry> entries;
        if (programUsed == QLatin1String("bsdtar")) {
            entries = parseBsdtarListOutput(outStr);
        } else if (programUsed == QLatin1String("lsar")) {
            entries = parseLsarJsonOutput(outBytes, &anyEncrypted);
        } else if (programUsed == QLatin1String("zstd")) {
            ArchiveEntry single;
            single.path = archiveStemName(m_pendingArchivePath);
            single.isDir = false;
            single.packedSize = QFileInfo(m_pendingArchivePath).size();
            single.size = single.packedSize;
            single.method = QStringLiteral("ZSTD");
            static const QRegularExpression reRatio(QStringLiteral(R"(Decompressed Size:\s*[^\)]*\((\d+)\s*B\))"));
            const auto m = reRatio.match(outStr + QLatin1Char('\n') + errStr);
            if (m.hasMatch())
                single.size = m.captured(1).toLongLong();
            entries.push_back(single);
        } else {
            entries = parse7zSltOutput(outStr, &anyEncrypted);
        }

        m_isEncrypted = anyEncrypted;
        m_model.setEntries(std::move(entries));
        setBusyState(false, 100);
        setStatus(QStringLiteral("Loaded %1 file(s), %2 folder(s)")
            .arg(m_model.totalFileCount())
            .arg(m_model.totalFolderCount()));
        emit archiveChanged();
        emit operationSucceeded(QStringLiteral("list"), m_currentArchivePath);
        return;
    }

    if (op == PendingOp::Extract) {
        if (m_extractStagingDir) {
            finalizeSmartExtract(m_pendingArchivePath, m_pendingDestDir, m_pendingOverwriteMode, m_pendingOpenAfter);
            return;
        }
        m_lastOutputPath = m_pendingDestDir;
        setBusyState(false, 100);
        setStatus(QStringLiteral("Extracted to %1").arg(m_pendingDestDir));
        emit archiveChanged();
        emit operationSucceeded(QStringLiteral("extract"), m_pendingDestDir);
        if (m_pendingOpenAfter)
            revealPathInFiles(m_pendingDestDir);
        if (m_autoCloseOnDone)
            QTimer::singleShot(550, this, &ArchiveController::requestCloseWindow);
        return;
    }

    if (op == PendingOp::Create) {
        m_lastOutputPath = m_pendingArchivePath;
        setBusyState(false, 100);
        setStatus(QStringLiteral("Created %1").arg(QFileInfo(m_pendingArchivePath).fileName()));
        emit archiveChanged();
        emit operationSucceeded(QStringLiteral("create"), m_pendingArchivePath);
        return;
    }

    if (op == PendingOp::Add || op == PendingOp::Delete) {
        setBusyState(false, 100);
        setStatus(op == PendingOp::Add ? QStringLiteral("Added files to archive.") : QStringLiteral("Removed selected entries."));
        emit operationSucceeded(op == PendingOp::Add ? QStringLiteral("add") : QStringLiteral("delete"), m_currentArchivePath);
        openArchive(m_currentArchivePath, m_sessionPassword);
        return;
    }

    if (op == PendingOp::Test) {
        setBusyState(false, 100);
        setStatus(QStringLiteral("Archive integrity verified: OK"));
        emit operationSucceeded(QStringLiteral("test"), m_currentArchivePath);
        return;
    }

    if (op == PendingOp::Preview) {
        setBusyState(false, 100);
        if (m_previewDir) {
            const QString extractedPath = QDir(m_previewDir->path()).filePath(m_pendingPreviewEntry);
            if (QFileInfo::exists(extractedPath)) {
                setStatus(QStringLiteral("Opened preview: %1").arg(QFileInfo(extractedPath).fileName()));
                if (!QProcess::startDetached(QStringLiteral("xdg-open"), { extractedPath }))
                    QDesktopServices::openUrl(QUrl::fromLocalFile(extractedPath));
                emit operationSucceeded(QStringLiteral("preview"), extractedPath);
                return;
            }
        }
        setError(QStringLiteral("Extracted preview item could not be located."));
        emit operationFailed(m_lastError);
    }
}

void ArchiveController::finalizeSmartExtract(
    const QString& archivePath,
    const QString& destDir,
    const QString& overwriteMode,
    bool openAfter) {
    if (!m_extractStagingDir || !m_extractStagingDir->isValid()) {
        setBusyState(false, -1);
        setError(QStringLiteral("Smart extraction staging folder is invalid."));
        emit operationFailed(m_lastError);
        return;
    }

    const QString stagePath = m_extractStagingDir->path();
    const QDir stageDir(stagePath);
    const QFileInfoList topItems = stageDir.entryInfoList(
        QDir::AllEntries | QDir::NoDotAndDotDot | QDir::Hidden | QDir::System,
        QDir::NoSort);

    QString finalPath = destDir;
    if (topItems.size() == 1 && topItems.first().isDir() && !topItems.first().isSymLink()) {
        const QFileInfo onlyDir = topItems.first();
        QString target = QDir(destDir).filePath(onlyDir.fileName());
        if (QFileInfo::exists(target) && overwriteMode == QLatin1String("rename"))
            target = uniqueDestinationPath(destDir, onlyDir.fileName(), true);

        QString moveErr;
        if (!movePathWithPolicy(onlyDir.absoluteFilePath(), target, overwriteMode, &moveErr)) {
            removeRecursivelyForce(stagePath);
            m_extractStagingDir.reset();
            setBusyState(false, -1);
            setError(moveErr);
            emit operationFailed(moveErr);
            return;
        }
        finalPath = target;
        removeRecursivelyForce(stagePath);
    } else if (!topItems.isEmpty()) {
        const QString stem = archiveStemName(archivePath);
        QString target = QDir(destDir).filePath(stem);
        if (QFileInfo::exists(target)) {
            if (overwriteMode == QLatin1String("rename")) {
                target = uniqueDestinationPath(destDir, stem, true);
                if (!QDir().rename(stagePath, target)) {
                    QString moveErr;
                    if (!movePathWithPolicy(stagePath, target, overwriteMode, &moveErr)) {
                        removeRecursivelyForce(stagePath);
                        m_extractStagingDir.reset();
                        setBusyState(false, -1);
                        setError(moveErr);
                        emit operationFailed(moveErr);
                        return;
                    }
                }
            } else {
                QString moveErr;
                if (!movePathWithPolicy(stagePath, target, overwriteMode, &moveErr)) {
                    removeRecursivelyForce(stagePath);
                    m_extractStagingDir.reset();
                    setBusyState(false, -1);
                    setError(moveErr);
                    emit operationFailed(moveErr);
                    return;
                }
                removeRecursivelyForce(stagePath);
            }
        } else {
            if (!QDir().rename(stagePath, target)) {
                QString moveErr;
                if (!movePathWithPolicy(stagePath, target, overwriteMode, &moveErr)) {
                    removeRecursivelyForce(stagePath);
                    m_extractStagingDir.reset();
                    setBusyState(false, -1);
                    setError(moveErr);
                    emit operationFailed(moveErr);
                    return;
                }
            }
        }
        finalPath = target;
    } else {
        removeRecursivelyForce(stagePath);
    }

    m_extractStagingDir.reset();
    m_lastOutputPath = finalPath;
    setBusyState(false, 100);
    setStatus(QStringLiteral("Extracted to %1").arg(finalPath));
    emit archiveChanged();
    emit operationSucceeded(QStringLiteral("extract"), finalPath);
    if (openAfter)
        revealPathInFiles(finalPath);
    if (m_autoCloseOnDone)
        QTimer::singleShot(550, this, &ArchiveController::requestCloseWindow);
}

QString ArchiveController::uniqueDestinationPath(const QString& destDir, const QString& baseName, bool isDir) {
    QString stem = baseName;
    QString ext;
    if (!isDir) {
        const qsizetype dot = baseName.lastIndexOf(QLatin1Char('.'));
        if (dot > 0) {
            stem = baseName.left(dot);
            ext = baseName.mid(dot);
        }
    }
    const QDir dir(destDir);
    QString candidate = dir.filePath(baseName);
    int n = 2;
    while (QFileInfo::exists(candidate) || QFileInfo(candidate).isSymLink()) {
        candidate = dir.filePath(QStringLiteral("%1 (%2)%3").arg(stem).arg(n++).arg(ext));
    }
    return candidate;
}

bool ArchiveController::movePathWithPolicy(
    const QString& srcPath,
    const QString& dstPath,
    const QString& overwriteMode,
    QString* errOut) {
    const QFileInfo srcInfo(srcPath);
    const QFileInfo dstInfo(dstPath);

    if (!dstInfo.exists() && !dstInfo.isSymLink()) {
        if (QDir().rename(srcPath, dstPath))
            return true;
    }

    if (srcInfo.isDir() && !srcInfo.isSymLink()) {
        if (!dstInfo.exists() && !QDir().mkpath(dstPath)) {
            if (errOut)
                *errOut = QStringLiteral("Failed to create folder: %1").arg(dstPath);
            return false;
        }
        if (!dstInfo.isDir()) {
            if (overwriteMode == QLatin1String("skip"))
                return true;
            if (!QFile::remove(dstPath) || !QDir().mkpath(dstPath)) {
                if (errOut)
                    *errOut = QStringLiteral("Destination conflict at: %1").arg(dstPath);
                return false;
            }
        }
        const QDir sDir(srcPath);
        const QFileInfoList children = sDir.entryInfoList(
            QDir::AllEntries | QDir::NoDotAndDotDot | QDir::Hidden | QDir::System,
            QDir::NoSort);
        for (const QFileInfo& child : children) {
            const QString nextDst = QDir(dstPath).filePath(child.fileName());
            if (!movePathWithPolicy(child.absoluteFilePath(), nextDst, overwriteMode, errOut))
                return false;
        }
        removeRecursivelyForce(srcPath);
        return true;
    }

    if (dstInfo.exists() || dstInfo.isSymLink()) {
        if (overwriteMode == QLatin1String("skip"))
            return true;
        if (overwriteMode == QLatin1String("rename")) {
            const QString unique = uniqueDestinationPath(
                QFileInfo(dstPath).absolutePath(),
                QFileInfo(dstPath).fileName(),
                false);
            if (!QFile::rename(srcPath, unique)) {
                if (errOut)
                    *errOut = QStringLiteral("Failed to move file to: %1").arg(unique);
                return false;
            }
            return true;
        }
        removeRecursivelyForce(dstPath);
    }

    if (QFile::rename(srcPath, dstPath))
        return true;
    if (QFile::copy(srcPath, dstPath)) {
        QFile::remove(srcPath);
        return true;
    }
    if (errOut)
        *errOut = QStringLiteral("Failed to write destination file: %1").arg(dstPath);
    return false;
}

void ArchiveController::setBusyState(bool busy, int progress, const QString& title, const QString& detail) {
    const bool busyDelta = (m_busy != busy);
    const bool progDelta = (m_progress != progress);
    const bool statusDelta = (m_operationTitle != title || m_operationDetail != detail);
    m_busy = busy;
    m_progress = progress;
    m_operationTitle = title;
    m_operationDetail = detail;
    if (busyDelta)
        emit busyChanged();
    if (progDelta)
        emit progressChanged();
    if (statusDelta)
        emit statusChanged();
}

void ArchiveController::setStatus(const QString& msg) {
    if (m_statusMessage == msg)
        return;
    m_statusMessage = msg;
    emit statusChanged();
}

void ArchiveController::setError(const QString& err) {
    if (m_lastError == err)
        return;
    m_lastError = err;
    emit errorChanged();
}

void ArchiveController::clearPasswordPrompt() {
    if (!m_passwordRequired && m_passwordPromptReason.isEmpty())
        return;
    m_passwordRequired = false;
    m_passwordPromptReason.clear();
    emit passwordStateChanged();
}

void ArchiveController::triggerPasswordPrompt(const QString& reason) {
    m_passwordRequired = true;
    m_passwordPromptReason = reason;
    emit passwordStateChanged();
    emit passwordRequested(reason);
}

} // namespace veyra::archive
