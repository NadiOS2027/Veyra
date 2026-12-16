#include "thumbnail_provider.hpp"

#include <QCoreApplication>
#include <QCryptographicHash>
#include <QDir>
#include <QFileInfo>
#include <QImageReader>
#include <QMetaObject>
#include <QMutexLocker>
#include <QPointer>
#include <QProcess>
#include <QQuickTextureFactory>
#include <QRunnable>
#include <QStandardPaths>
#include <QUrlQuery>

#include <atomic>
#include <memory>

namespace veyra::files {
namespace {

class ThumbnailImageResponse final : public QQuickImageResponse {
public:
    explicit ThumbnailImageResponse(std::shared_ptr<std::atomic_bool> cancelled)
        : m_cancelled(std::move(cancelled)) {}

    QQuickTextureFactory* textureFactory() const override {
        return m_image.isNull() ? nullptr : QQuickTextureFactory::textureFactoryForImage(m_image);
    }

    QString errorString() const override {
        return m_error;
    }

    void cancel() override {
        m_cancelled->store(true);
    }

    void complete(QImage image, QString error) {
        m_image = std::move(image);
        m_error = std::move(error);
        emit finished();
    }

private:
    std::shared_ptr<std::atomic_bool> m_cancelled;
    QImage m_image;
    QString m_error;
};

QImage decodeImageThumbnail(const QString& path, int maxPx) {
    QImageReader reader(path);
    reader.setAutoTransform(true);
    if (!reader.canRead())
        return {};

    QSize origSize = reader.size();
    if (origSize.isValid() && (origSize.width() > maxPx || origSize.height() > maxPx)) {
        origSize.scale(maxPx, maxPx, Qt::KeepAspectRatio);
        reader.setScaledSize(QSize(qMax(1, origSize.width()), qMax(1, origSize.height())));
    }
    QImage img = reader.read();
    if (!img.isNull() && (img.width() > maxPx || img.height() > maxPx))
        img = img.scaled(maxPx, maxPx, Qt::KeepAspectRatio, Qt::SmoothTransformation);
    return img;
}

QImage decodeVideoThumbnail(const QString& path, int maxPx) {
    const QString ffmpegBin = QStandardPaths::findExecutable(QStringLiteral("ffmpeg"));
    if (ffmpegBin.isEmpty())
        return {};

    auto runAtOffset = [&](const QString& seekTime) -> QImage {
        QProcess proc;
        const QStringList args = {
            QStringLiteral("-hide_banner"),
            QStringLiteral("-loglevel"), QStringLiteral("error"),
            QStringLiteral("-ss"), seekTime,
            QStringLiteral("-i"), path,
            QStringLiteral("-frames:v"), QStringLiteral("1"),
            QStringLiteral("-vf"), QStringLiteral("scale='min(%1,iw)':-2").arg(maxPx),
            QStringLiteral("-f"), QStringLiteral("image2pipe"),
            QStringLiteral("-vcodec"), QStringLiteral("png"),
            QStringLiteral("-"),
        };
        proc.start(ffmpegBin, args);
        if (!proc.waitForStarted(1500))
            return {};
        if (!proc.waitForFinished(4000)) {
            proc.kill();
            proc.waitForFinished(500);
            return {};
        }
        if (proc.exitStatus() != QProcess::NormalExit || proc.exitCode() != 0)
            return {};
        const QByteArray bytes = proc.readAllStandardOutput();
        if (bytes.isEmpty())
            return {};
        QImage img;
        if (!img.loadFromData(bytes, "PNG"))
            return {};
        if (img.width() > maxPx || img.height() > maxPx)
            img = img.scaled(maxPx, maxPx, Qt::KeepAspectRatio, Qt::SmoothTransformation);
        return img;
    };

    QImage img = runAtOffset(QStringLiteral("00:00:01"));
    if (img.isNull())
        img = runAtOffset(QStringLiteral("00:00:00"));
    return img;
}

} // namespace

ThumbnailImageProvider::ThumbnailImageProvider() {
    m_pool.setMaxThreadCount(4);
    m_memoryCache.setMaxCost(64 * 1024 * 1024);
}

ThumbnailImageProvider::~ThumbnailImageProvider() {
    m_pool.waitForDone(2000);
}

int ThumbnailImageProvider::normalizeBucketSize(int maxPx) {
    if (maxPx <= 128)
        return 128;
    if (maxPx <= 256)
        return 256;
    return 1024;
}

QString ThumbnailImageProvider::cacheDirectory() {
    const QString xdgCache = qEnvironmentVariable("XDG_CACHE_HOME");
    const QString base = !xdgCache.isEmpty()
        ? xdgCache
        : QStandardPaths::writableLocation(QStandardPaths::GenericCacheLocation);
    const QString fallback = base.isEmpty()
        ? QDir::home().filePath(QStringLiteral(".cache"))
        : base;
    return QDir(fallback).filePath(QStringLiteral("veyra/thumbnails"));
}

QString ThumbnailImageProvider::makeThumbnailUrl(
    const QString& path,
    qint64 modifiedMs,
    const QString& iconCategory,
    int maxPx) {
    if (path.isEmpty() || (iconCategory != QLatin1String("image") && iconCategory != QLatin1String("video")))
        return {};
    const QByteArray encoded = path.toUtf8().toBase64(QByteArray::Base64UrlEncoding | QByteArray::OmitTrailingEquals);
    const int bucket = normalizeBucketSize(maxPx);
    return QStringLiteral("image://veyra-thumb/%1?m=%2&c=%3&s=%4")
        .arg(QString::fromLatin1(encoded))
        .arg(modifiedMs)
        .arg(iconCategory)
        .arg(bucket);
}

bool ThumbnailImageProvider::parseThumbnailRequestId(
    const QString& id,
    QString* pathOut,
    qint64* modifiedMsOut,
    QString* categoryOut,
    int* maxPxOut) {
    const int qIdx = id.indexOf(QLatin1Char('?'));
    const QString b64 = (qIdx >= 0 ? id.left(qIdx) : id).trimmed();
    if (b64.isEmpty())
        return false;

    const auto decodedRes = QByteArray::fromBase64Encoding(
        b64.toLatin1(),
        QByteArray::Base64UrlEncoding | QByteArray::AbortOnBase64DecodingErrors);
    if (decodedRes.decodingStatus != QByteArray::Base64DecodingStatus::Ok)
        return false;

    const QString path = QString::fromUtf8(*decodedRes);
    if (path.isEmpty())
        return false;

    qint64 modifiedMs = 0;
    QString category;
    int bucket = 256;
    if (qIdx >= 0) {
        const QUrlQuery q(id.mid(qIdx + 1));
        modifiedMs = q.queryItemValue(QStringLiteral("m")).toLongLong();
        category = q.queryItemValue(QStringLiteral("c")).trimmed();
        const int parsedPx = q.queryItemValue(QStringLiteral("s")).toInt();
        if (parsedPx > 0)
            bucket = normalizeBucketSize(parsedPx);
    }

    if (category != QLatin1String("image") && category != QLatin1String("video"))
        return false;

    if (pathOut)
        *pathOut = path;
    if (modifiedMsOut)
        *modifiedMsOut = modifiedMs;
    if (categoryOut)
        *categoryOut = category;
    if (maxPxOut)
        *maxPxOut = bucket;
    return true;
}

QString ThumbnailImageProvider::diskCachePath(
    const QString& path,
    qint64 modifiedMs,
    const QString& category,
    int bucketPx) {
    const QByteArray payload = QStringLiteral("%1|%2|%3|%4")
                                   .arg(path)
                                   .arg(modifiedMs)
                                   .arg(category)
                                   .arg(bucketPx)
                                   .toUtf8();
    const QByteArray digest = QCryptographicHash::hash(payload, QCryptographicHash::Sha256).toHex();
    return QDir(cacheDirectory()).filePath(QString::fromLatin1(digest) + QStringLiteral(".png"));
}

QImage ThumbnailImageProvider::generateOrFetchThumbnail(
    const QString& path,
    qint64 modifiedMs,
    const QString& category,
    int bucketPx,
    bool* cacheHitOut) {
    if (cacheHitOut)
        *cacheHitOut = false;

    const QString memKey = QStringLiteral("%1|%2|%3|%4")
                               .arg(path)
                               .arg(modifiedMs)
                               .arg(category)
                               .arg(bucketPx);
    {
        QMutexLocker locker(&m_cacheMutex);
        if (const QImage* cached = m_memoryCache.object(memKey)) {
            if (cacheHitOut)
                *cacheHitOut = true;
            return *cached;
        }
    }

    const QString diskPath = diskCachePath(path, modifiedMs, category, bucketPx);
    if (QFileInfo::exists(diskPath)) {
        QImage diskImg(diskPath);
        if (!diskImg.isNull()) {
            QMutexLocker locker(&m_cacheMutex);
            const int cost = qMax(1, static_cast<int>(diskImg.sizeInBytes()));
            m_memoryCache.insert(memKey, new QImage(diskImg), cost);
            if (cacheHitOut)
                *cacheHitOut = true;
            return diskImg;
        }
    }

    const QFileInfo fi(path);
    if (!fi.exists() || !fi.isFile() || !fi.isReadable())
        return {};

    QImage img;
    if (category == QLatin1String("image"))
        img = decodeImageThumbnail(path, bucketPx);
    else if (category == QLatin1String("video"))
        img = decodeVideoThumbnail(path, bucketPx);

    if (img.isNull())
        return {};

    QDir().mkpath(cacheDirectory());
    img.save(diskPath, "PNG");

    {
        QMutexLocker locker(&m_cacheMutex);
        const int cost = qMax(1, static_cast<int>(img.sizeInBytes()));
        m_memoryCache.insert(memKey, new QImage(img), cost);
    }
    return img;
}

QQuickImageResponse* ThumbnailImageProvider::requestImageResponse(const QString& id, const QSize& requestedSize) {
    auto cancelled = std::make_shared<std::atomic_bool>(false);
    auto* response = new ThumbnailImageResponse(cancelled);

    QString path;
    qint64 modifiedMs = 0;
    QString category;
    int bucketPx = 256;
    if (!parseThumbnailRequestId(id, &path, &modifiedMs, &category, &bucketPx)) {
        QMetaObject::invokeMethod(response, [resp = QPointer<ThumbnailImageResponse>(response)]() {
            if (resp)
                resp->complete({}, QStringLiteral("Invalid thumbnail request"));
        }, Qt::QueuedConnection);
        return response;
    }

    if (requestedSize.isValid()) {
        const int reqMax = qMax(requestedSize.width(), requestedSize.height());
        if (reqMax > 0)
            bucketPx = normalizeBucketSize(qMax(bucketPx, reqMax));
    }

    QPointer<ThumbnailImageResponse> safeResponse(response);
    m_pool.start(QRunnable::create([this, cancelled, safeResponse, path, modifiedMs, category, bucketPx]() {
        if (cancelled->load()) {
            QMetaObject::invokeMethod(qApp, [safeResponse]() {
                if (safeResponse)
                    safeResponse->complete({}, QStringLiteral("Cancelled"));
            }, Qt::QueuedConnection);
            return;
        }

        QImage img = generateOrFetchThumbnail(path, modifiedMs, category, bucketPx);
        const QString err = img.isNull() ? QStringLiteral("Failed generating thumbnail") : QString();
        QObject* target = safeResponse.data();
        if (!target)
            return;
        QMetaObject::invokeMethod(target, [safeResponse, img = std::move(img), err]() mutable {
            if (safeResponse)
                safeResponse->complete(std::move(img), err);
        }, Qt::QueuedConnection);
    }));

    return response;
}

} // namespace veyra::files
