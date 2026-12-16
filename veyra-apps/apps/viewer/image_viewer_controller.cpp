#include "image_viewer_controller.hpp"

#include <QClipboard>
#include <QCollator>
#include <QDateTime>
#include <QDBusInterface>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QGuiApplication>
#include <QImage>
#include <QImageReader>
#include <QUrl>

#include <algorithm>
#include <cstring>

namespace veyra::viewer {

namespace {

quint16 readU16(const uchar* p, bool bigEndian) {
    return bigEndian
        ? static_cast<quint16>((static_cast<quint16>(p[0]) << 8) | p[1])
        : static_cast<quint16>((static_cast<quint16>(p[1]) << 8) | p[0]);
}

quint32 readU32(const uchar* p, bool bigEndian) {
    return bigEndian
        ? ((static_cast<quint32>(p[0]) << 24) | (static_cast<quint32>(p[1]) << 16)
            | (static_cast<quint32>(p[2]) << 8) | p[3])
        : ((static_cast<quint32>(p[3]) << 24) | (static_cast<quint32>(p[2]) << 16)
            | (static_cast<quint32>(p[1]) << 8) | p[0]);
}

QString readAsciiTag(const QByteArray& tiff, quint32 offset, quint32 count) {
    if (count == 0 || offset >= static_cast<quint32>(tiff.size()))
        return {};
    const qint64 maxAvail = tiff.size() - static_cast<qint64>(offset);
    const qint64 len = std::min<qint64>(count, maxAvail);
    QByteArray slice = tiff.mid(static_cast<int>(offset), static_cast<int>(len));
    const qsizetype nul = slice.indexOf('\0');
    if (nul >= 0)
        slice.truncate(nul);
    return QString::fromUtf8(slice).trimmed();
}

} // namespace

ImageViewerController::ImageViewerController(QObject* parent)
    : QObject(parent) {}

bool ImageViewerController::isSupportedImageExtension(const QString& ext) {
    static const QStringList exts = {
        QStringLiteral("png"), QStringLiteral("jpg"), QStringLiteral("jpeg"),
        QStringLiteral("webp"), QStringLiteral("bmp"), QStringLiteral("gif"),
        QStringLiteral("svg"), QStringLiteral("avif"), QStringLiteral("heif"),
        QStringLiteral("tif"), QStringLiteral("tiff")
    };
    return exts.contains(ext.toLower());
}

QString ImageViewerController::formatFileSize(qint64 bytes) {
    if (bytes < 1024)
        return QStringLiteral("%1 B").arg(bytes);
    if (bytes < 1024 * 1024)
        return QStringLiteral("%1 KiB").arg(static_cast<double>(bytes) / 1024.0, 0, 'f', 1);
    return QStringLiteral("%1 MiB").arg(static_cast<double>(bytes) / (1024.0 * 1024.0), 0, 'f', 2);
}

QVariantMap ImageViewerController::parseJpegExif(const QByteArray& jpegBytes) {
    QVariantMap out;
    const uchar* data = reinterpret_cast<const uchar*>(jpegBytes.constData());
    const int size = jpegBytes.size();
    if (size < 4 || data[0] != 0xFF || data[1] != 0xD8)
        return out;

    int pos = 2;
    while (pos + 4 <= size) {
        if (data[pos] != 0xFF)
            break;
        const uchar marker = data[pos + 1];
        if (marker == 0xD9 || marker == 0xDA)
            break;
        const quint16 segLen = readU16(data + pos + 2, true);
        if (segLen < 2 || pos + 2 + segLen > size)
            break;

        if (marker == 0xE1 && segLen >= 8 && std::memcmp(data + pos + 4, "Exif\0\0", 6) == 0) {
            const QByteArray tiff(
                reinterpret_cast<const char*>(data + pos + 10),
                segLen - 8);
            const uchar* t = reinterpret_cast<const uchar*>(tiff.constData());
            if (tiff.size() < 8)
                break;

            bool bigEndian = false;
            if (t[0] == 'M' && t[1] == 'M')
                bigEndian = true;
            else if (t[0] != 'I' || t[1] != 'I')
                break;

            if (readU16(t + 2, bigEndian) != 42)
                break;

            auto parseIfd = [&](quint32 ifdOffset, auto&& self) -> void {
                if (ifdOffset + 2 > static_cast<quint32>(tiff.size()))
                    return;
                const quint16 entries = readU16(t + ifdOffset, bigEndian);
                for (quint16 i = 0; i < entries; ++i) {
                    const quint32 eOff = ifdOffset + 2 + i * 12;
                    if (eOff + 12 > static_cast<quint32>(tiff.size()))
                        break;
                    const quint16 tag = readU16(t + eOff, bigEndian);
                    const quint16 type = readU16(t + eOff + 2, bigEndian);
                    const quint32 count = readU32(t + eOff + 4, bigEndian);
                    const quint32 valOrOff = readU32(t + eOff + 8, bigEndian);

                    if (tag == 0x010F && type == 2) {
                        const QString make = (count <= 4)
                            ? readAsciiTag(tiff, eOff + 8, count)
                            : readAsciiTag(tiff, valOrOff, count);
                        if (!make.isEmpty())
                            out.insert(QStringLiteral("make"), make);
                    } else if (tag == 0x0110 && type == 2) {
                        const QString model = (count <= 4)
                            ? readAsciiTag(tiff, eOff + 8, count)
                            : readAsciiTag(tiff, valOrOff, count);
                        if (!model.isEmpty())
                            out.insert(QStringLiteral("model"), model);
                    } else if (tag == 0x0112 && type == 3) {
                        out.insert(QStringLiteral("orientation"), readU16(t + eOff + 8, bigEndian));
                    } else if ((tag == 0x9003 || tag == 0x0132) && type == 2) {
                        const QString dt = readAsciiTag(tiff, valOrOff, count);
                        if (!dt.isEmpty() && !out.contains(QStringLiteral("dateTime")))
                            out.insert(QStringLiteral("dateTime"), dt);
                    } else if (tag == 0x8769 && (type == 4 || type == 3)) {
                        self(valOrOff, self);
                    }
                }
            };

            const quint32 firstIfd = readU32(t + 4, bigEndian);
            parseIfd(firstIfd, parseIfd);
            break;
        }
        pos += 2 + segLen;
    }
    return out;
}

void ImageViewerController::scanSiblings(const QString& dirPath, const QString& activeFilePath) {
    m_siblings.clear();
    m_siblingIndex = -1;

    QDir dir(dirPath);
    const QFileInfoList entries = dir.entryInfoList(QDir::Files | QDir::Readable, QDir::NoSort);
    for (const QFileInfo& info : entries) {
        if (isSupportedImageExtension(info.suffix()))
            m_siblings.push_back(info.absoluteFilePath());
    }

    QCollator collator;
    collator.setNumericMode(true);
    collator.setCaseSensitivity(Qt::CaseInsensitive);
    std::sort(m_siblings.begin(), m_siblings.end(), [&](const QString& a, const QString& b) {
        return collator.compare(QFileInfo(a).fileName(), QFileInfo(b).fileName()) < 0;
    });

    m_siblingIndex = m_siblings.indexOf(activeFilePath);
}

bool ImageViewerController::openPath(const QString& rawPath) {
    setError(QString());
    QString resolved = rawPath.trimmed();
    if (resolved.startsWith(QLatin1String("file://")))
        resolved = QUrl(resolved).toLocalFile();
    if (resolved.startsWith(QLatin1String("~/")))
        resolved = QDir::homePath() + resolved.mid(1);

    const QFileInfo info(resolved);
    if (!info.exists()) {
        setError(QStringLiteral("File not found: %1").arg(rawPath));
        return false;
    }

    QString targetPath = info.absoluteFilePath();
    if (info.isDir()) {
        scanSiblings(targetPath, QString());
        if (m_siblings.isEmpty()) {
            setError(QStringLiteral("No supported images found in folder"));
            return false;
        }
        targetPath = m_siblings.first();
    }

    const QFileInfo fileInfo(targetPath);
    QImageReader reader(targetPath);
    reader.setAutoTransform(true);
    if (!reader.canRead()) {
        setError(QStringLiteral("Unsupported or unreadable image: %1").arg(fileInfo.fileName()));
        return false;
    }

    const QSize imgSize = reader.size();
    const QString fmt = QString::fromLatin1(reader.format()).toUpper();

    QVariantMap exif;
    if (fmt == QLatin1String("JPEG") || fmt == QLatin1String("JPG")) {
        QFile f(targetPath);
        if (f.open(QIODevice::ReadOnly)) {
            exif = parseJpegExif(f.read(256 * 1024));
        }
    }
    exif.insert(QStringLiteral("modified"), fileInfo.lastModified().toString(QStringLiteral("yyyy-MM-dd HH:mm")));

    m_currentPath = targetPath;
    m_fileName = fileInfo.fileName();
    m_imageWidth = imgSize.width();
    m_imageHeight = imgSize.height();
    m_imageFormat = fmt;
    m_fileSizeText = formatFileSize(fileInfo.size());
    m_exifInfo = exif;
    scanSiblings(fileInfo.absolutePath(), targetPath);

    m_fitMode = true;
    m_zoomFactor = 1.0;
    m_rotation = 0;
    m_flippedH = false;
    m_flippedV = false;

    emit imageChanged();
    emit viewChanged();
    setStatus(QStringLiteral("%1 (%2x%3 %4)").arg(m_fileName).arg(m_imageWidth).arg(m_imageHeight).arg(m_imageFormat));
    return true;
}

bool ImageViewerController::nextImage() {
    if (m_siblings.isEmpty() || m_siblingIndex < 0)
        return false;
    const int nextIdx = (m_siblingIndex + 1) % m_siblings.size();
    return openPath(m_siblings.at(nextIdx));
}

bool ImageViewerController::previousImage() {
    if (m_siblings.isEmpty() || m_siblingIndex < 0)
        return false;
    const int prevIdx = (m_siblingIndex - 1 + m_siblings.size()) % m_siblings.size();
    return openPath(m_siblings.at(prevIdx));
}

void ImageViewerController::setZoomFactor(double zoom) {
    const double clamped = std::clamp(zoom, 0.1, 16.0);
    if (qFuzzyCompare(clamped, m_zoomFactor) && !m_fitMode)
        return;
    m_fitMode = false;
    m_zoomFactor = clamped;
    emit viewChanged();
}

void ImageViewerController::setFitMode(bool fit) {
    if (m_fitMode == fit)
        return;
    m_fitMode = fit;
    if (fit)
        m_zoomFactor = 1.0;
    emit viewChanged();
}

void ImageViewerController::zoomIn() {
    setZoomFactor((m_fitMode ? 1.0 : m_zoomFactor) * 1.25);
}

void ImageViewerController::zoomOut() {
    setZoomFactor((m_fitMode ? 1.0 : m_zoomFactor) / 1.25);
}

void ImageViewerController::resetZoom() {
    setFitMode(true);
}

void ImageViewerController::actualSize() {
    m_fitMode = false;
    m_zoomFactor = 1.0;
    emit viewChanged();
}

void ImageViewerController::rotateCw() {
    m_rotation = (m_rotation + 90) % 360;
    emit viewChanged();
}

void ImageViewerController::rotateCcw() {
    m_rotation = (m_rotation + 270) % 360;
    emit viewChanged();
}

void ImageViewerController::toggleFlipH() {
    m_flippedH = !m_flippedH;
    emit viewChanged();
}

void ImageViewerController::toggleFlipV() {
    m_flippedV = !m_flippedV;
    emit viewChanged();
}

bool ImageViewerController::copyImageToClipboard() {
    if (m_currentPath.isEmpty())
        return false;
    QImage img(m_currentPath);
    if (img.isNull())
        return false;
    if (QClipboard* cb = QGuiApplication::clipboard()) {
        cb->setImage(img);
        setStatus(QStringLiteral("Image copied to clipboard"));
        return true;
    }
    return false;
}

bool ImageViewerController::setAsWallpaper(veyra::apps::VeyraAppBridge* bridge) {
    setError(QString());
    if (m_currentPath.isEmpty() || !bridge)
        return false;
    if (!bridge->setConfigValue(QStringLiteral("shell.wallpaper_path"), m_currentPath)) {
        setError(bridge->lastError());
        return false;
    }
    setStatus(bridge->trBi(
        QStringLiteral("Wallpaper updated via org.veyra.Services1"),
        QStringLiteral("已通过 org.veyra.Services1 设为桌面壁纸")));
    return true;
}

bool ImageViewerController::revealInFiles(veyra::apps::VeyraAppBridge* bridge) {
    if (m_currentPath.isEmpty())
        return false;
    QDBusConnection bus = bridge ? bridge->bus() : QDBusConnection::sessionBus();
    QDBusInterface fm(
        QStringLiteral("org.freedesktop.FileManager1"),
        QStringLiteral("/org/freedesktop/FileManager1"),
        QStringLiteral("org.freedesktop.FileManager1"),
        bus);
    if (!fm.isValid()) {
        setError(QStringLiteral("org.freedesktop.FileManager1 unavailable"));
        return false;
    }
    fm.call(QStringLiteral("ShowItems"), QStringList{ QUrl::fromLocalFile(m_currentPath).toString() }, QStringLiteral("veyra-viewer"));
    return true;
}

bool ImageViewerController::trashCurrentImage() {
    setError(QString());
    if (m_currentPath.isEmpty())
        return false;
    const QString doomed = m_currentPath;
    if (!QFile::moveToTrash(doomed)) {
        setError(QStringLiteral("Failed to move to trash"));
        return false;
    }

    m_siblings.removeAll(doomed);
    if (m_siblings.isEmpty()) {
        m_currentPath.clear();
        m_fileName.clear();
        m_imageWidth = 0;
        m_imageHeight = 0;
        m_siblingIndex = -1;
        emit imageChanged();
        return true;
    }

    const int nextIdx = std::min<int>(std::max<int>(0, m_siblingIndex), m_siblings.size() - 1);
    return openPath(m_siblings.at(nextIdx));
}

void ImageViewerController::setStatus(const QString& msg) {
    if (m_statusMessage == msg)
        return;
    m_statusMessage = msg;
    emit statusChanged();
}

void ImageViewerController::setError(const QString& err) {
    if (m_lastError == err)
        return;
    m_lastError = err;
    emit errorChanged();
}

} // namespace veyra::viewer
