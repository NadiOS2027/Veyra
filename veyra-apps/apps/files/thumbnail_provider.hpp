#pragma once

#include <QCache>
#include <QImage>
#include <QMutex>
#include <QQuickAsyncImageProvider>
#include <QString>
#include <QThreadPool>

namespace veyra::files {

class ThumbnailImageProvider final : public QQuickAsyncImageProvider {
public:
    ThumbnailImageProvider();
    ~ThumbnailImageProvider() override;

    QQuickImageResponse* requestImageResponse(const QString& id, const QSize& requestedSize) override;

    [[nodiscard]] static QString makeThumbnailUrl(
        const QString& path,
        qint64 modifiedMs,
        const QString& iconCategory,
        int maxPx = 256);

    [[nodiscard]] static bool parseThumbnailRequestId(
        const QString& id,
        QString* pathOut,
        qint64* modifiedMsOut,
        QString* categoryOut,
        int* maxPxOut);

    [[nodiscard]] static QString cacheDirectory();
    [[nodiscard]] static int normalizeBucketSize(int maxPx);
    [[nodiscard]] static QString diskCachePath(
        const QString& path,
        qint64 modifiedMs,
        const QString& category,
        int bucketPx);

    [[nodiscard]] QImage generateOrFetchThumbnail(
        const QString& path,
        qint64 modifiedMs,
        const QString& category,
        int bucketPx,
        bool* cacheHitOut = nullptr);

private:
    QThreadPool m_pool;
    QMutex m_cacheMutex;
    QCache<QString, QImage> m_memoryCache;
};

} // namespace veyra::files
