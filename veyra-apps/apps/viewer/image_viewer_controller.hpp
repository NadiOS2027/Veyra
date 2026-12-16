#pragma once

#include "veyra_app_bridge.hpp"

#include <QObject>
#include <QString>
#include <QStringList>
#include <QVariantMap>

namespace veyra::viewer {

class ImageViewerController : public QObject {
    Q_OBJECT

    Q_PROPERTY(QString currentPath READ currentPath NOTIFY imageChanged)
    Q_PROPERTY(QString fileName READ fileName NOTIFY imageChanged)
    Q_PROPERTY(int imageWidth READ imageWidth NOTIFY imageChanged)
    Q_PROPERTY(int imageHeight READ imageHeight NOTIFY imageChanged)
    Q_PROPERTY(QString imageFormat READ imageFormat NOTIFY imageChanged)
    Q_PROPERTY(QString fileSizeText READ fileSizeText NOTIFY imageChanged)
    Q_PROPERTY(QVariantMap exifInfo READ exifInfo NOTIFY imageChanged)
    Q_PROPERTY(int siblingIndex READ siblingIndex NOTIFY imageChanged)
    Q_PROPERTY(int siblingCount READ siblingCount NOTIFY imageChanged)
    Q_PROPERTY(double zoomFactor READ zoomFactor WRITE setZoomFactor NOTIFY viewChanged)
    Q_PROPERTY(bool fitMode READ fitMode WRITE setFitMode NOTIFY viewChanged)
    Q_PROPERTY(int rotation READ rotation NOTIFY viewChanged)
    Q_PROPERTY(bool flippedH READ flippedH NOTIFY viewChanged)
    Q_PROPERTY(bool flippedV READ flippedV NOTIFY viewChanged)
    Q_PROPERTY(QString statusMessage READ statusMessage NOTIFY statusChanged)
    Q_PROPERTY(QString lastError READ lastError NOTIFY errorChanged)

public:
    explicit ImageViewerController(QObject* parent = nullptr);

    [[nodiscard]] QString currentPath() const { return m_currentPath; }
    [[nodiscard]] QString fileName() const { return m_fileName; }
    [[nodiscard]] int imageWidth() const { return m_imageWidth; }
    [[nodiscard]] int imageHeight() const { return m_imageHeight; }
    [[nodiscard]] QString imageFormat() const { return m_imageFormat; }
    [[nodiscard]] QString fileSizeText() const { return m_fileSizeText; }
    [[nodiscard]] QVariantMap exifInfo() const { return m_exifInfo; }
    [[nodiscard]] int siblingIndex() const { return m_siblingIndex; }
    [[nodiscard]] int siblingCount() const { return m_siblings.size(); }
    [[nodiscard]] double zoomFactor() const { return m_zoomFactor; }
    [[nodiscard]] bool fitMode() const { return m_fitMode; }
    [[nodiscard]] int rotation() const { return m_rotation; }
    [[nodiscard]] bool flippedH() const { return m_flippedH; }
    [[nodiscard]] bool flippedV() const { return m_flippedV; }
    [[nodiscard]] QString statusMessage() const { return m_statusMessage; }
    [[nodiscard]] QString lastError() const { return m_lastError; }

    void setZoomFactor(double zoom);
    void setFitMode(bool fit);

    Q_INVOKABLE bool openPath(const QString& rawPath);
    Q_INVOKABLE bool nextImage();
    Q_INVOKABLE bool previousImage();
    Q_INVOKABLE void zoomIn();
    Q_INVOKABLE void zoomOut();
    Q_INVOKABLE void resetZoom();
    Q_INVOKABLE void actualSize();
    Q_INVOKABLE void rotateCw();
    Q_INVOKABLE void rotateCcw();
    Q_INVOKABLE void toggleFlipH();
    Q_INVOKABLE void toggleFlipV();
    Q_INVOKABLE bool copyImageToClipboard();
    Q_INVOKABLE bool setAsWallpaper(veyra::apps::VeyraAppBridge* bridge);
    Q_INVOKABLE bool revealInFiles(veyra::apps::VeyraAppBridge* bridge);
    Q_INVOKABLE bool trashCurrentImage();

    static QVariantMap parseJpegExif(const QByteArray& jpegBytes);

signals:
    void imageChanged();
    void viewChanged();
    void statusChanged();
    void errorChanged();

private:
    static bool isSupportedImageExtension(const QString& ext);
    static QString formatFileSize(qint64 bytes);
    void scanSiblings(const QString& dirPath, const QString& activeFilePath);
    void setStatus(const QString& msg);
    void setError(const QString& err);

    QString m_currentPath;
    QString m_fileName;
    int m_imageWidth = 0;
    int m_imageHeight = 0;
    QString m_imageFormat;
    QString m_fileSizeText;
    QVariantMap m_exifInfo;
    QStringList m_siblings;
    int m_siblingIndex = -1;
    double m_zoomFactor = 1.0;
    bool m_fitMode = true;
    int m_rotation = 0;
    bool m_flippedH = false;
    bool m_flippedV = false;
    QString m_statusMessage;
    QString m_lastError;
};

} // namespace veyra::viewer
