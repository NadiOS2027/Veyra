// SPDX-License-Identifier: MIT
#pragma once

#include "compositor_ipc_client.hpp"
#include "wayland_screencopy.hpp"

#include <QColor>
#include <QElapsedTimer>
#include <QHash>
#include <QImage>
#include <QLocalServer>
#include <QObject>
#include <QQuickImageProvider>
#include <QRectF>
#include <QString>
#include <QTimer>
#include <QVariantList>

namespace veyra::apps {
class VeyraAppBridge;
}

namespace veyra::capture {

class CaptureCanvasItem;

/// Serves crisp pinned screenshot QImages to `PinWindow.qml` via `image://capture/pin/<id>`.
class CaptureImageProvider : public QQuickImageProvider {
public:
    CaptureImageProvider();

    QImage requestImage(const QString& id, QSize* size, const QSize& requestedSize) override;
    void setImage(const QString& id, const QImage& img);
    void removeImage(const QString& id);

private:
    QHash<QString, QImage> m_images;
};

/// Orchestrates screenshot grabbing, settings persistence, overlay workflow, clipboard/file output, and pinned windows.
class CaptureController : public QObject {
    Q_OBJECT

    Q_PROPERTY(QString saveDir READ saveDir WRITE setSaveDir NOTIFY settingsChanged)
    Q_PROPERTY(QString filenameTemplate READ filenameTemplate WRITE setFilenameTemplate NOTIFY settingsChanged)
    Q_PROPERTY(QString filenamePreview READ filenamePreview NOTIFY settingsChanged)
    Q_PROPERTY(QString imageFormat READ imageFormat WRITE setImageFormat NOTIFY settingsChanged)
    Q_PROPERTY(int jpegQuality READ jpegQuality WRITE setJpegQuality NOTIFY settingsChanged)
    Q_PROPERTY(bool autoCopyFullscreen READ autoCopyFullscreen WRITE setAutoCopyFullscreen NOTIFY settingsChanged)
    Q_PROPERTY(bool autoSaveFullscreen READ autoSaveFullscreen WRITE setAutoSaveFullscreen NOTIFY settingsChanged)
    Q_PROPERTY(bool autoSaveOnCopy READ autoSaveOnCopy WRITE setAutoSaveOnCopy NOTIFY settingsChanged)
    Q_PROPERTY(bool showMagnifier READ showMagnifier WRITE setShowMagnifier NOTIFY settingsChanged)
    Q_PROPERTY(bool includeCursor READ includeCursor WRITE setIncludeCursor NOTIFY settingsChanged)
    Q_PROPERTY(qreal scrimOpacity READ scrimOpacity WRITE setScrimOpacity NOTIFY settingsChanged)
    Q_PROPERTY(QColor defaultColor READ defaultColor WRITE setDefaultColor NOTIFY settingsChanged)
    Q_PROPERTY(int defaultStrokeWidth READ defaultStrokeWidth WRITE setDefaultStrokeWidth NOTIFY settingsChanged)
    Q_PROPERTY(int defaultFontSize READ defaultFontSize WRITE setDefaultFontSize NOTIFY settingsChanged)
    Q_PROPERTY(int delaySeconds READ delaySeconds WRITE setDelaySeconds NOTIFY settingsChanged)

    Q_PROPERTY(bool daemonMode READ daemonMode CONSTANT)
    Q_PROPERTY(bool mainWindowVisible READ mainWindowVisible WRITE setMainWindowVisible NOTIFY mainWindowVisibleChanged)
    Q_PROPERTY(bool overlayVisible READ overlayVisible NOTIFY overlayVisibleChanged)
    Q_PROPERTY(int countdownSeconds READ countdownSeconds NOTIFY uiStateChanged)
    Q_PROPERTY(qreal overlayWidth READ overlayWidth NOTIFY uiStateChanged)
    Q_PROPERTY(qreal overlayHeight READ overlayHeight NOTIFY uiStateChanged)
    Q_PROPERTY(double lastGrabMs READ lastGrabMs NOTIFY captureStatusChanged)
    Q_PROPERTY(QString lastSavedPath READ lastSavedPath NOTIFY captureStatusChanged)
    Q_PROPERTY(QString statusBanner READ statusBanner NOTIFY captureStatusChanged)
    Q_PROPERTY(int activePage READ activePage WRITE setActivePage NOTIFY uiStateChanged)

public:
    explicit CaptureController(
        veyra::apps::VeyraAppBridge* bridge,
        CaptureImageProvider* imageProvider,
        bool daemonMode,
        QObject* parent = nullptr);

    static QString instanceSocketName();
    static bool sendCommandToRunningInstance(const QString& cmd, int timeoutMs = 150);

    bool startLocalServer();
    Q_INVOKABLE void registerCanvas(QObject* canvas);
    Q_INVOKABLE bool configureOverlayWindow(QObject* windowObj);
    void registerCanvasItem(CaptureCanvasItem* canvas);

    [[nodiscard]] QString saveDir() const { return m_saveDir; }
    void setSaveDir(const QString& dir);
    [[nodiscard]] QString filenameTemplate() const { return m_filenameTemplate; }
    void setFilenameTemplate(const QString& tpl);
    [[nodiscard]] QString filenamePreview() const;
    [[nodiscard]] QString imageFormat() const { return m_imageFormat; }
    void setImageFormat(const QString& fmt);
    [[nodiscard]] int jpegQuality() const { return m_jpegQuality; }
    void setJpegQuality(int q);
    [[nodiscard]] bool autoCopyFullscreen() const { return m_autoCopyFullscreen; }
    void setAutoCopyFullscreen(bool on);
    [[nodiscard]] bool autoSaveFullscreen() const { return m_autoSaveFullscreen; }
    void setAutoSaveFullscreen(bool on);
    [[nodiscard]] bool autoSaveOnCopy() const { return m_autoSaveOnCopy; }
    void setAutoSaveOnCopy(bool on);
    [[nodiscard]] bool showMagnifier() const { return m_showMagnifier; }
    void setShowMagnifier(bool on);
    [[nodiscard]] bool includeCursor() const { return m_includeCursor; }
    void setIncludeCursor(bool on);
    [[nodiscard]] qreal scrimOpacity() const { return m_scrimOpacity; }
    void setScrimOpacity(qreal op);
    [[nodiscard]] QColor defaultColor() const { return m_defaultColor; }
    void setDefaultColor(const QColor& c);
    [[nodiscard]] int defaultStrokeWidth() const { return m_defaultStrokeWidth; }
    void setDefaultStrokeWidth(int w);
    [[nodiscard]] int defaultFontSize() const { return m_defaultFontSize; }
    void setDefaultFontSize(int sz);
    [[nodiscard]] int delaySeconds() const { return m_delaySeconds; }
    void setDelaySeconds(int s);

    [[nodiscard]] bool daemonMode() const { return m_daemonMode; }
    [[nodiscard]] bool mainWindowVisible() const { return m_mainWindowVisible; }
    void setMainWindowVisible(bool v);
    [[nodiscard]] bool overlayVisible() const { return m_overlayVisible; }
    [[nodiscard]] int countdownSeconds() const { return m_countdownSeconds; }
    [[nodiscard]] qreal overlayWidth() const { return m_overlayWidth; }
    [[nodiscard]] qreal overlayHeight() const { return m_overlayHeight; }
    [[nodiscard]] double lastGrabMs() const { return m_lastGrabMs; }
    [[nodiscard]] QString lastSavedPath() const { return m_lastSavedPath; }
    [[nodiscard]] QString statusBanner() const { return m_statusBanner; }
    [[nodiscard]] int activePage() const { return m_activePage; }
    void setActivePage(int page);

    Q_INVOKABLE void startRegionCapture(int overrideDelaySec = -1);
    Q_INVOKABLE void startFullscreenCapture(int overrideDelaySec = -1);
    Q_INVOKABLE void cancelCountdown();
    Q_INVOKABLE void cancelOverlay();

    Q_INVOKABLE bool copyCroppedToClipboard();
    Q_INVOKABLE bool saveCroppedToDefault();
    Q_INVOKABLE void saveCroppedAs();
    Q_INVOKABLE void pinCroppedImage();
    Q_INVOKABLE void closePin(const QString& pinId);
    Q_INVOKABLE void copyPinToClipboard(const QString& pinId);
    Q_INVOKABLE void savePinAs(const QString& pinId);
    Q_INVOKABLE bool copyHexToClipboard(const QString& hex);

    Q_INVOKABLE void chooseSaveDirectory();
    Q_INVOKABLE void openSaveDirectory();
    Q_INVOKABLE void openGlobalShortcuts();
    Q_INVOKABLE void resetSettingsToDefaults();
    Q_INVOKABLE QString formatTemplateName(const QString& tpl) const;

signals:
    void settingsChanged();
    void mainWindowVisibleChanged();
    void overlayVisibleChanged();
    void uiStateChanged();
    void captureStatusChanged();
    void pinRequested(const QString& pinId, int pixelWidth, int pixelHeight);
    void pinClosed(const QString& pinId);

private slots:
    void onNewLocalConnection();
    void onCountdownTick();
    void onFileChooserFinished(const QString& requestId, bool accepted, const QStringList& paths);

private:
    enum class PendingAction {
        None,
        Region,
        Fullscreen
    };

    static QString settingsFilePath();
    void loadSettings();
    void saveSettings();
    void executeGrabRegionNow();
    void executeGrabFullscreenNow();
    [[nodiscard]] bool writeImageToClipboard(const QImage& img);
    [[nodiscard]] QString saveImageAutoPath(const QImage& img);
    [[nodiscard]] bool saveImageAtomic(const QImage& img, const QString& filePath, const QString& formatOverride = QString()) const;
    void notifyDesktop(const QString& title, const QString& body);
    void finishOverlayAndMaybeExit();
    void setBanner(const QString& text);

    veyra::apps::VeyraAppBridge* m_bridge = nullptr;
    CaptureImageProvider* m_imageProvider = nullptr;
    bool m_daemonMode = false;

    WaylandScreencopy m_screencopy;
    CompositorIpcClient m_ipc;
    QLocalServer* m_localServer = nullptr;
    CaptureCanvasItem* m_canvas = nullptr;

    QString m_saveDir;
    QString m_filenameTemplate;
    QString m_imageFormat;
    int m_jpegQuality = 92;
    bool m_autoCopyFullscreen = true;
    bool m_autoSaveFullscreen = true;
    bool m_autoSaveOnCopy = false;
    bool m_showMagnifier = true;
    bool m_includeCursor = false;
    qreal m_scrimOpacity = 0.56;
    QColor m_defaultColor = QColor(QStringLiteral("#F48FB1"));
    int m_defaultStrokeWidth = 3;
    int m_defaultFontSize = 18;
    int m_delaySeconds = 0;

    bool m_mainWindowVisible = false;
    bool m_overlayVisible = false;
    int m_countdownSeconds = 0;
    int m_activePage = 0;
    qreal m_overlayWidth = 1280.0;
    qreal m_overlayHeight = 800.0;
    double m_lastGrabMs = 0.0;
    QString m_lastSavedPath;
    QString m_statusBanner;

    QTimer m_countdownTimer;
    QElapsedTimer m_fullscreenDebounce;
    PendingAction m_pendingAction = PendingAction::None;
    bool m_restoreMainAfterOverlay = false;

    int m_nextPinId = 1;
    QImage m_currentSnapshot;
    QVector<QRectF> m_currentWindowRects;
    QHash<QString, QImage> m_pinImages;
    QImage m_pendingSaveAsImage;
};

} // namespace veyra::capture
