// SPDX-License-Identifier: MIT
#include "capture_controller.hpp"
#include "capture_canvas_item.hpp"
#include "veyra_app_bridge.hpp"

#include <QBuffer>
#include <QClipboard>
#include <QCoreApplication>
#include <QDateTime>
#include <QDir>
#include <QFileInfo>
#include <QGuiApplication>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLocalSocket>
#include <QProcess>
#include <QSaveFile>
#include <QScreen>
#include <QSettings>
#include <QStandardPaths>
#include <QWindow>

#ifdef VEYRA_HAVE_LAYER_SHELL_QT
#include <LayerShellQt/Window>
#endif

#include <chrono>
#include <ctime>
#include <cstdio>

namespace veyra::capture {

namespace {

void launchWlCopyAsync(QObject* parent, const QString& mimeType, QByteArray payload) {
    auto* proc = new QProcess(parent);
    proc->setStandardOutputFile(QProcess::nullDevice());
    proc->setStandardErrorFile(QProcess::nullDevice());
    QObject::connect(proc, &QProcess::started, proc, [proc, payload = std::move(payload)]() {
        proc->write(payload);
        proc->closeWriteChannel();
    });
    QObject::connect(proc, &QProcess::finished, proc, &QProcess::deleteLater);
    QObject::connect(proc, &QProcess::errorOccurred, proc, &QProcess::deleteLater);
    proc->start(QStringLiteral("wl-copy"), { QStringLiteral("--type"), mimeType });
}

} // namespace

// ---------------------------------------------------------------------------
// CaptureImageProvider
// ---------------------------------------------------------------------------

CaptureImageProvider::CaptureImageProvider()
    : QQuickImageProvider(QQuickImageProvider::Image) {
}

QImage CaptureImageProvider::requestImage(const QString& id, QSize* size, const QSize& requestedSize) {
    QImage img = m_images.value(id);
    if (size)
        *size = img.size();
    if (!img.isNull() && requestedSize.isValid() && !requestedSize.isEmpty())
        return img.scaled(requestedSize, Qt::KeepAspectRatio, Qt::SmoothTransformation);
    return img;
}

void CaptureImageProvider::setImage(const QString& id, const QImage& img) {
    m_images.insert(id, img);
}

void CaptureImageProvider::removeImage(const QString& id) {
    m_images.remove(id);
}

// ---------------------------------------------------------------------------
// CaptureController
// ---------------------------------------------------------------------------

CaptureController::CaptureController(
    veyra::apps::VeyraAppBridge* bridge,
    CaptureImageProvider* imageProvider,
    bool daemonMode,
    QObject* parent)
    : QObject(parent)
    , m_bridge(bridge)
    , m_imageProvider(imageProvider)
    , m_daemonMode(daemonMode)
    , m_ipc(daemonMode, this) {
    loadSettings();

    m_countdownTimer.setInterval(1000);
    connect(&m_countdownTimer, &QTimer::timeout, this, &CaptureController::onCountdownTick);

    if (m_bridge) {
        connect(m_bridge, &veyra::apps::VeyraAppBridge::fileChooserFinished,
                this, &CaptureController::onFileChooserFinished);
    }

    if (m_daemonMode) {
        connect(&m_ipc, &CompositorIpcClient::captureRegionTriggered, this, [this]() {
            startRegionCapture(0);
        });
        connect(&m_ipc, &CompositorIpcClient::captureFullscreenTriggered, this, [this]() {
            startFullscreenCapture(0);
        });
    }
}

QString CaptureController::instanceSocketName() {
    QString runtimeDir = qEnvironmentVariable("XDG_RUNTIME_DIR");
    if (runtimeDir.isEmpty())
        runtimeDir = QStandardPaths::writableLocation(QStandardPaths::RuntimeLocation);
    if (runtimeDir.isEmpty())
        runtimeDir = QDir::tempPath();
    return QDir(runtimeDir).filePath(QStringLiteral("veyra-capture.sock"));
}

bool CaptureController::sendCommandToRunningInstance(const QString& cmd, int timeoutMs) {
    QLocalSocket sock;
    sock.connectToServer(instanceSocketName(), QIODevice::WriteOnly);
    if (!sock.waitForConnected(timeoutMs))
        return false;
    const QByteArray payload = QJsonDocument(QJsonObject{ { QStringLiteral("cmd"), cmd } })
                                   .toJson(QJsonDocument::Compact)
                               + '\n';
    sock.write(payload);
    sock.flush();
    sock.waitForBytesWritten(timeoutMs);
    sock.disconnectFromServer();
    return true;
}

bool CaptureController::startLocalServer() {
    if (m_localServer)
        return true;

    const QString sockPath = instanceSocketName();
    QLocalSocket probe;
    probe.connectToServer(sockPath, QIODevice::ReadWrite);
    if (probe.waitForConnected(60)) {
        probe.disconnectFromServer();
        return false;
    }
    QLocalServer::removeServer(sockPath);

    m_localServer = new QLocalServer(this);
    connect(m_localServer, &QLocalServer::newConnection, this, &CaptureController::onNewLocalConnection);
    return m_localServer->listen(sockPath);
}

void CaptureController::onNewLocalConnection() {
    while (m_localServer && m_localServer->hasPendingConnections()) {
        QLocalSocket* client = m_localServer->nextPendingConnection();
        if (!client)
            continue;
        connect(client, &QLocalSocket::readyRead, this, [this, client]() {
            const QByteArray data = client->readAll().trimmed();
            const QJsonDocument doc = QJsonDocument::fromJson(data);
            const QString cmd = doc.object().value(QStringLiteral("cmd")).toString();
            if (cmd == QLatin1String("ping")) {
                // Health probe no-op: keep main window closed.
            } else if (cmd == QLatin1String("region")) {
                startRegionCapture(0);
            } else if (cmd == QLatin1String("fullscreen")) {
                startFullscreenCapture(0);
            } else if (cmd == QLatin1String("settings")) {
                setActivePage(1);
                setMainWindowVisible(true);
            } else {
                setActivePage(0);
                setMainWindowVisible(true);
            }
            client->disconnectFromServer();
        });
        connect(client, &QLocalSocket::disconnected, client, &QLocalSocket::deleteLater);
    }
}

void CaptureController::registerCanvas(QObject* canvas) {
    registerCanvasItem(qobject_cast<CaptureCanvasItem*>(canvas));
}

bool CaptureController::configureOverlayWindow(QObject* windowObj) {
#ifdef VEYRA_HAVE_LAYER_SHELL_QT
    auto* win = qobject_cast<QWindow*>(windowObj);
    if (!win || !QGuiApplication::platformName().contains(QLatin1String("wayland"), Qt::CaseInsensitive))
        return false;
    auto* layerWin = LayerShellQt::Window::get(win);
    if (!layerWin)
        return false;
    layerWin->setLayer(LayerShellQt::Window::LayerOverlay);
    layerWin->setAnchors(LayerShellQt::Window::Anchors(
        LayerShellQt::Window::AnchorTop
        | LayerShellQt::Window::AnchorBottom
        | LayerShellQt::Window::AnchorLeft
        | LayerShellQt::Window::AnchorRight));
    layerWin->setExclusiveZone(-1);
    layerWin->setDesiredSize(QSize(0, 0));
    layerWin->setKeyboardInteractivity(LayerShellQt::Window::KeyboardInteractivityExclusive);
    layerWin->setActivateOnShow(true);
    layerWin->setScope(QStringLiteral("veyra-capture-overlay"));
    layerWin->setWantsToBeOnActiveScreen(true);
    return true;
#else
    Q_UNUSED(windowObj);
    return false;
#endif
}

void CaptureController::registerCanvasItem(CaptureCanvasItem* canvas) {
    m_canvas = canvas;
    if (m_canvas) {
        connect(m_canvas, &QObject::destroyed, this, [this, canvas]() {
            if (m_canvas == canvas)
                m_canvas = nullptr;
        });
        m_canvas->setScrimOpacity(m_scrimOpacity);
        m_canvas->setActiveColor(m_defaultColor);
        m_canvas->setStrokeWidth(m_defaultStrokeWidth);
        m_canvas->setFontSize(m_defaultFontSize);
        if (m_overlayVisible && !m_currentSnapshot.isNull())
            m_canvas->setSnapshot(m_currentSnapshot, m_currentWindowRects);
    }
}

QString CaptureController::settingsFilePath() {
    QString cfgDir = qEnvironmentVariable("XDG_CONFIG_HOME");
    if (cfgDir.isEmpty())
        cfgDir = QStandardPaths::writableLocation(QStandardPaths::ConfigLocation);
    if (cfgDir.isEmpty())
        cfgDir = QDir::home().filePath(QStringLiteral(".config"));
    return QDir(cfgDir).filePath(QStringLiteral("veyra/capture.ini"));
}

void CaptureController::loadSettings() {
    QSettings s(settingsFilePath(), QSettings::IniFormat);
    QString picDir = QStandardPaths::writableLocation(QStandardPaths::PicturesLocation);
    if (picDir.isEmpty())
        picDir = QDir::home().filePath(QStringLiteral("Pictures"));
    const QString defaultSaveDir = QDir(picDir).filePath(QStringLiteral("Screenshots"));

    m_saveDir = s.value(QStringLiteral("General/saveDir"), defaultSaveDir).toString();
    m_filenameTemplate = s.value(QStringLiteral("General/filenameTemplate"), QStringLiteral("Screenshot_%Y%m%d_%H%M%S")).toString();
    m_imageFormat = s.value(QStringLiteral("General/imageFormat"), QStringLiteral("png")).toString().toLower();
    if (m_imageFormat != QLatin1String("png") && m_imageFormat != QLatin1String("jpg") && m_imageFormat != QLatin1String("webp"))
        m_imageFormat = QStringLiteral("png");
    m_jpegQuality = std::clamp(s.value(QStringLiteral("General/jpegQuality"), 92).toInt(), 30, 100);
    m_autoCopyFullscreen = s.value(QStringLiteral("General/autoCopyFullscreen"), true).toBool();
    m_autoSaveFullscreen = s.value(QStringLiteral("General/autoSaveFullscreen"), true).toBool();
    m_autoSaveOnCopy = s.value(QStringLiteral("General/autoSaveOnCopy"), false).toBool();
    m_showMagnifier = s.value(QStringLiteral("General/showMagnifier"), true).toBool();
    m_includeCursor = s.value(QStringLiteral("General/includeCursor"), false).toBool();
    m_scrimOpacity = std::clamp(s.value(QStringLiteral("Appearance/scrimOpacity"), 0.56).toDouble(), 0.1, 0.9);
    const QColor loadedCol(s.value(QStringLiteral("Appearance/defaultColor"), QStringLiteral("#F48FB1")).toString());
    if (loadedCol.isValid())
        m_defaultColor = loadedCol;
    m_defaultStrokeWidth = std::clamp(s.value(QStringLiteral("Appearance/defaultStrokeWidth"), 3).toInt(), 1, 24);
    m_defaultFontSize = std::clamp(s.value(QStringLiteral("Appearance/defaultFontSize"), 18).toInt(), 10, 96);
    m_delaySeconds = std::clamp(s.value(QStringLiteral("General/delaySeconds"), 0).toInt(), 0, 15);
}

void CaptureController::saveSettings() {
    const QFileInfo fi(settingsFilePath());
    QDir().mkpath(fi.absolutePath());
    QSettings s(settingsFilePath(), QSettings::IniFormat);
    s.setValue(QStringLiteral("General/saveDir"), m_saveDir);
    s.setValue(QStringLiteral("General/filenameTemplate"), m_filenameTemplate);
    s.setValue(QStringLiteral("General/imageFormat"), m_imageFormat);
    s.setValue(QStringLiteral("General/jpegQuality"), m_jpegQuality);
    s.setValue(QStringLiteral("General/autoCopyFullscreen"), m_autoCopyFullscreen);
    s.setValue(QStringLiteral("General/autoSaveFullscreen"), m_autoSaveFullscreen);
    s.setValue(QStringLiteral("General/autoSaveOnCopy"), m_autoSaveOnCopy);
    s.setValue(QStringLiteral("General/showMagnifier"), m_showMagnifier);
    s.setValue(QStringLiteral("General/includeCursor"), m_includeCursor);
    s.setValue(QStringLiteral("Appearance/scrimOpacity"), m_scrimOpacity);
    s.setValue(QStringLiteral("Appearance/defaultColor"), m_defaultColor.name(QColor::HexRgb));
    s.setValue(QStringLiteral("Appearance/defaultStrokeWidth"), m_defaultStrokeWidth);
    s.setValue(QStringLiteral("Appearance/defaultFontSize"), m_defaultFontSize);
    s.setValue(QStringLiteral("General/delaySeconds"), m_delaySeconds);
    s.sync();
}

void CaptureController::setSaveDir(const QString& dir) {
    const QString cleaned = QDir::cleanPath(dir);
    if (cleaned.isEmpty() || m_saveDir == cleaned)
        return;
    m_saveDir = cleaned;
    saveSettings();
    emit settingsChanged();
}

void CaptureController::setFilenameTemplate(const QString& tpl) {
    const QString trimmed = tpl.trimmed().isEmpty() ? QStringLiteral("Screenshot_%Y%m%d_%H%M%S") : tpl.trimmed();
    if (m_filenameTemplate == trimmed)
        return;
    m_filenameTemplate = trimmed;
    saveSettings();
    emit settingsChanged();
}

QString CaptureController::formatTemplateName(const QString& tpl) const {
    const std::time_t nowT = std::time(nullptr);
    std::tm tmBuf{};
    localtime_r(&nowT, &tmBuf);
    char out[256];
    const QByteArray fmtBytes = tpl.toUtf8();
    const size_t n = std::strftime(out, sizeof(out), fmtBytes.constData(), &tmBuf);
    QString base = (n > 0) ? QString::fromUtf8(out, static_cast<qsizetype>(n)) : QStringLiteral("Screenshot");
    base.replace(QLatin1Char('/'), QLatin1Char('_'));
    return base + QLatin1Char('.') + m_imageFormat;
}

QString CaptureController::filenamePreview() const {
    return formatTemplateName(m_filenameTemplate);
}

void CaptureController::setImageFormat(const QString& fmt) {
    const QString lower = fmt.toLower();
    if ((lower != QLatin1String("png") && lower != QLatin1String("jpg") && lower != QLatin1String("webp"))
        || m_imageFormat == lower) {
        return;
    }
    m_imageFormat = lower;
    saveSettings();
    emit settingsChanged();
}

void CaptureController::setJpegQuality(int q) {
    const int next = std::clamp(q, 30, 100);
    if (m_jpegQuality == next)
        return;
    m_jpegQuality = next;
    saveSettings();
    emit settingsChanged();
}

void CaptureController::setAutoCopyFullscreen(bool on) {
    if (m_autoCopyFullscreen == on)
        return;
    m_autoCopyFullscreen = on;
    saveSettings();
    emit settingsChanged();
}

void CaptureController::setAutoSaveFullscreen(bool on) {
    if (m_autoSaveFullscreen == on)
        return;
    m_autoSaveFullscreen = on;
    saveSettings();
    emit settingsChanged();
}

void CaptureController::setAutoSaveOnCopy(bool on) {
    if (m_autoSaveOnCopy == on)
        return;
    m_autoSaveOnCopy = on;
    saveSettings();
    emit settingsChanged();
}

void CaptureController::setShowMagnifier(bool on) {
    if (m_showMagnifier == on)
        return;
    m_showMagnifier = on;
    saveSettings();
    emit settingsChanged();
}

void CaptureController::setIncludeCursor(bool on) {
    if (m_includeCursor == on)
        return;
    m_includeCursor = on;
    saveSettings();
    emit settingsChanged();
}

void CaptureController::setScrimOpacity(qreal op) {
    const qreal next = std::clamp<qreal>(op, 0.1, 0.9);
    if (std::abs(m_scrimOpacity - next) < 0.001)
        return;
    m_scrimOpacity = next;
    if (m_canvas)
        m_canvas->setScrimOpacity(m_scrimOpacity);
    saveSettings();
    emit settingsChanged();
}

void CaptureController::setDefaultColor(const QColor& c) {
    if (!c.isValid() || m_defaultColor == c)
        return;
    m_defaultColor = c;
    if (m_canvas)
        m_canvas->setActiveColor(m_defaultColor);
    saveSettings();
    emit settingsChanged();
}

void CaptureController::setDefaultStrokeWidth(int w) {
    const int next = std::clamp(w, 1, 24);
    if (m_defaultStrokeWidth == next)
        return;
    m_defaultStrokeWidth = next;
    if (m_canvas)
        m_canvas->setStrokeWidth(m_defaultStrokeWidth);
    saveSettings();
    emit settingsChanged();
}

void CaptureController::setDefaultFontSize(int sz) {
    const int next = std::clamp(sz, 10, 96);
    if (m_defaultFontSize == next)
        return;
    m_defaultFontSize = next;
    if (m_canvas)
        m_canvas->setFontSize(m_defaultFontSize);
    saveSettings();
    emit settingsChanged();
}

void CaptureController::setDelaySeconds(int s) {
    const int next = std::clamp(s, 0, 15);
    if (m_delaySeconds == next)
        return;
    m_delaySeconds = next;
    saveSettings();
    emit settingsChanged();
}

void CaptureController::setMainWindowVisible(bool v) {
    if (m_mainWindowVisible == v)
        return;
    m_mainWindowVisible = v;
    emit mainWindowVisibleChanged();
    emit uiStateChanged();
}

void CaptureController::setActivePage(int page) {
    const int next = std::clamp(page, 0, 2);
    if (m_activePage == next)
        return;
    m_activePage = next;
    emit uiStateChanged();
}

void CaptureController::setBanner(const QString& text) {
    if (m_statusBanner == text)
        return;
    m_statusBanner = text;
    emit captureStatusChanged();
}

void CaptureController::startRegionCapture(int overrideDelaySec) {
    if (m_overlayVisible)
        return;

    const int delay = (overrideDelaySec >= 0) ? overrideDelaySec : m_delaySeconds;
    m_restoreMainAfterOverlay = m_mainWindowVisible;

    if (delay > 0) {
        m_pendingAction = PendingAction::Region;
        m_countdownSeconds = delay;
        emit uiStateChanged();
        m_countdownTimer.start();
        return;
    }

    if (m_mainWindowVisible) {
        setMainWindowVisible(false);
        QCoreApplication::processEvents();
        QTimer::singleShot(140, this, &CaptureController::executeGrabRegionNow);
    } else {
        executeGrabRegionNow();
    }
}

void CaptureController::startFullscreenCapture(int overrideDelaySec) {
    if (overrideDelaySec == 0 && m_fullscreenDebounce.isValid() && m_fullscreenDebounce.elapsed() < 350)
        return;
    m_fullscreenDebounce.restart();

    const int delay = (overrideDelaySec >= 0) ? overrideDelaySec : m_delaySeconds;
    m_restoreMainAfterOverlay = m_mainWindowVisible;

    if (delay > 0) {
        m_pendingAction = PendingAction::Fullscreen;
        m_countdownSeconds = delay;
        emit uiStateChanged();
        m_countdownTimer.start();
        return;
    }

    if (m_mainWindowVisible) {
        setMainWindowVisible(false);
        QCoreApplication::processEvents();
        QTimer::singleShot(140, this, &CaptureController::executeGrabFullscreenNow);
    } else {
        executeGrabFullscreenNow();
    }
}

void CaptureController::cancelCountdown() {
    m_countdownTimer.stop();
    m_pendingAction = PendingAction::None;
    m_countdownSeconds = 0;
    emit uiStateChanged();
}

void CaptureController::onCountdownTick() {
    if (m_countdownSeconds > 1) {
        --m_countdownSeconds;
        emit uiStateChanged();
        return;
    }

    m_countdownTimer.stop();
    const PendingAction action = m_pendingAction;
    m_pendingAction = PendingAction::None;
    m_countdownSeconds = 0;
    emit uiStateChanged();

    if (m_mainWindowVisible) {
        setMainWindowVisible(false);
        QCoreApplication::processEvents();
        QTimer::singleShot(140, this, [this, action]() {
            if (action == PendingAction::Region)
                executeGrabRegionNow();
            else if (action == PendingAction::Fullscreen)
                executeGrabFullscreenNow();
        });
    } else {
        if (action == PendingAction::Region)
            executeGrabRegionNow();
        else if (action == PendingAction::Fullscreen)
            executeGrabFullscreenNow();
    }
}

void CaptureController::executeGrabRegionNow() {
    const auto tTotal0 = std::chrono::steady_clock::now();

    m_ipc.refreshSync(80);
    if (m_ipc.locked()) {
        setBanner(m_bridge ? m_bridge->trBi(QStringLiteral("Session is locked; screenshot blocked."),
                                            QStringLiteral("会话已锁定，已拒绝截图。"))
                           : QStringLiteral("Locked"));
        if (m_restoreMainAfterOverlay)
            setMainWindowVisible(true);
        return;
    }

    const GrabResult grab = m_screencopy.grabOutput(m_ipc.activeOutputName(), m_includeCursor);
    if (!grab.ok || grab.image.isNull()) {
        setBanner(grab.error.isEmpty() ? QStringLiteral("Capture failed") : grab.error);
        if (m_restoreMainAfterOverlay)
            setMainWindowVisible(true);
        return;
    }

    qreal logicalW = m_ipc.logicalOutputRect().width();
    qreal logicalH = m_ipc.logicalOutputRect().height();
    if (logicalW <= 0.0 || logicalH <= 0.0) {
        if (QScreen* scr = QGuiApplication::primaryScreen()) {
            logicalW = scr->size().width();
            logicalH = scr->size().height();
        } else {
            const qreal s = std::max(1, grab.outputScale);
            logicalW = grab.image.width() / s;
            logicalH = grab.image.height() / s;
        }
    }

    m_overlayWidth = logicalW;
    m_overlayHeight = logicalH;
    m_lastGrabMs = grab.grabMs;
    m_currentSnapshot = grab.image;
    m_currentWindowRects = m_ipc.windowRects();
    emit captureStatusChanged();

    if (m_canvas) {
        m_canvas->setScrimOpacity(m_scrimOpacity);
        m_canvas->setActiveColor(m_defaultColor);
        m_canvas->setStrokeWidth(m_defaultStrokeWidth);
        m_canvas->setFontSize(m_defaultFontSize);
        m_canvas->setSnapshot(m_currentSnapshot, m_currentWindowRects);
    }

    m_overlayVisible = true;
    emit overlayVisibleChanged();
    emit uiStateChanged();

    const auto tTotal1 = std::chrono::steady_clock::now();
    const double totalMs = std::chrono::duration<double, std::milli>(tTotal1 - tTotal0).count();
    if (qEnvironmentVariableIntValue("VEYRA_CAPTURE_TIMING_LOG") == 1) {
        std::fprintf(
            stderr,
            "[veyra-capture timing] shm_grab_ms=%.3f total_ms=%.3f snapshot=%dx%d logical=%.0fx%.0f windows=%lld\n",
            grab.grabMs,
            totalMs,
            grab.image.width(),
            grab.image.height(),
            logicalW,
            logicalH,
            static_cast<long long>(m_ipc.windowRects().size()));
        std::fflush(stderr);
    }
}

void CaptureController::executeGrabFullscreenNow() {
    m_ipc.refreshSync(80);
    if (m_ipc.locked()) {
        setBanner(m_bridge ? m_bridge->trBi(QStringLiteral("Session is locked; screenshot blocked."),
                                            QStringLiteral("会话已锁定，已拒绝截图。"))
                           : QStringLiteral("Locked"));
        if (m_restoreMainAfterOverlay)
            setMainWindowVisible(true);
        return;
    }

    const GrabResult grab = m_screencopy.grabOutput(m_ipc.activeOutputName(), m_includeCursor);
    if (!grab.ok || grab.image.isNull()) {
        setBanner(grab.error.isEmpty() ? QStringLiteral("Capture failed") : grab.error);
        if (m_restoreMainAfterOverlay)
            setMainWindowVisible(true);
        return;
    }

    m_lastGrabMs = grab.grabMs;
    bool copied = false;
    QString savedPath;
    if (m_autoCopyFullscreen || !m_autoSaveFullscreen)
        copied = writeImageToClipboard(grab.image);
    if (m_autoSaveFullscreen) {
        savedPath = saveImageAutoPath(grab.image);
        if (!savedPath.isEmpty())
            m_lastSavedPath = savedPath;
    }

    QString summary;
    if (copied && !savedPath.isEmpty()) {
        summary = m_bridge ? m_bridge->trBi(QStringLiteral("Copied and saved to %1").arg(savedPath),
                                            QStringLiteral("已复制到剪贴板并保存至 %1").arg(savedPath))
                           : savedPath;
    } else if (!savedPath.isEmpty()) {
        summary = m_bridge ? m_bridge->trBi(QStringLiteral("Saved to %1").arg(savedPath),
                                            QStringLiteral("已保存至 %1").arg(savedPath))
                           : savedPath;
    } else if (copied) {
        summary = m_bridge ? m_bridge->trBi(QStringLiteral("Copied screenshot to clipboard"),
                                            QStringLiteral("全屏截图已复制到剪贴板"))
                           : QStringLiteral("Copied");
    }

    setBanner(summary);
    if (!summary.isEmpty()) {
        notifyDesktop(m_bridge ? m_bridge->appTitle(QStringLiteral("Capture"), QStringLiteral("截图"))
                               : QStringLiteral("Capture"),
                      summary);
    }

    if (m_restoreMainAfterOverlay)
        setMainWindowVisible(true);
}

void CaptureController::cancelOverlay() {
    finishOverlayAndMaybeExit();
}

void CaptureController::finishOverlayAndMaybeExit() {
    m_overlayVisible = false;
    m_currentSnapshot = QImage();
    m_currentWindowRects.clear();
    emit overlayVisibleChanged();
    emit uiStateChanged();
    if (m_restoreMainAfterOverlay) {
        m_restoreMainAfterOverlay = false;
        setMainWindowVisible(true);
    } else if (!m_daemonMode && !m_mainWindowVisible && m_pinImages.isEmpty()) {
        QTimer::singleShot(350, qApp, &QCoreApplication::quit);
    }
}

bool CaptureController::copyCroppedToClipboard() {
    if (!m_canvas)
        return false;
    const QImage cropped = m_canvas->exportCroppedImage();
    if (cropped.isNull())
        return false;

    finishOverlayAndMaybeExit();

    const bool copied = writeImageToClipboard(cropped);
    QString savedPath;
    if (m_autoSaveOnCopy) {
        savedPath = saveImageAutoPath(cropped);
        if (!savedPath.isEmpty())
            m_lastSavedPath = savedPath;
    }

    const QString msg = !savedPath.isEmpty()
        ? (m_bridge ? m_bridge->trBi(QStringLiteral("Copied & saved: %1").arg(savedPath),
                                     QStringLiteral("已复制并保存：%1").arg(savedPath))
                    : savedPath)
        : (m_bridge ? m_bridge->trBi(QStringLiteral("Selection copied to clipboard"),
                                     QStringLiteral("截图已复制到剪贴板"))
                    : QStringLiteral("Copied"));
    setBanner(msg);
    notifyDesktop(m_bridge ? m_bridge->appTitle(QStringLiteral("Capture"), QStringLiteral("截图"))
                           : QStringLiteral("Capture"),
                  msg);
    return copied;
}

bool CaptureController::saveCroppedToDefault() {
    if (!m_canvas)
        return false;
    const QImage cropped = m_canvas->exportCroppedImage();
    if (cropped.isNull())
        return false;

    finishOverlayAndMaybeExit();

    const QString saved = saveImageAutoPath(cropped);
    if (saved.isEmpty())
        return false;

    m_lastSavedPath = saved;
    const QString msg = m_bridge
        ? m_bridge->trBi(QStringLiteral("Saved to %1").arg(saved), QStringLiteral("截图已保存：%1").arg(saved))
        : saved;
    setBanner(msg);
    notifyDesktop(m_bridge ? m_bridge->appTitle(QStringLiteral("Capture"), QStringLiteral("截图"))
                           : QStringLiteral("Capture"),
                  msg);
    return true;
}

void CaptureController::saveCroppedAs() {
    if (!m_canvas || !m_bridge)
        return;
    const QImage cropped = m_canvas->exportCroppedImage();
    if (cropped.isNull())
        return;

    m_pendingSaveAsImage = cropped;
    m_overlayVisible = false;
    m_currentSnapshot = QImage();
    m_currentWindowRects.clear();
    emit overlayVisibleChanged();
    emit uiStateChanged();

    QDir().mkpath(m_saveDir);
    const QVariantMap opts = {
        { QStringLiteral("mode"), QStringLiteral("SaveFile") },
        { QStringLiteral("title"), m_bridge->trBi(QStringLiteral("Save Screenshot"), QStringLiteral("保存截图")) },
        { QStringLiteral("current_folder"), m_saveDir },
        { QStringLiteral("current_name"), filenamePreview() },
    };
    m_bridge->openFileChooser(QStringLiteral("capture_save_as"), opts);
}

void CaptureController::pinCroppedImage() {
    if (!m_canvas || !m_imageProvider)
        return;
    const QImage cropped = m_canvas->exportCroppedImage();
    if (cropped.isNull())
        return;

    const QString pinId = QStringLiteral("pin_%1").arg(m_nextPinId++);
    m_pinImages.insert(pinId, cropped);
    m_imageProvider->setImage(pinId, cropped);

    const qreal scale = std::max<qreal>(1.0, m_ipc.outputScale());
    const int logW = std::max(80, static_cast<int>(std::round(cropped.width() / scale)));
    const int logH = std::max(60, static_cast<int>(std::round(cropped.height() / scale)));

    m_overlayVisible = false;
    m_currentSnapshot = QImage();
    m_currentWindowRects.clear();
    emit overlayVisibleChanged();
    emit uiStateChanged();
    QTimer::singleShot(30, this, [this, pinId, logW, logH]() {
        emit pinRequested(pinId, logW, logH);
    });
}

void CaptureController::closePin(const QString& pinId) {
    m_pinImages.remove(pinId);
    if (m_imageProvider)
        m_imageProvider->removeImage(pinId);
    emit pinClosed(pinId);
    if (!m_daemonMode && !m_mainWindowVisible && !m_overlayVisible && m_pinImages.isEmpty())
        QTimer::singleShot(100, qApp, &QCoreApplication::quit);
}

void CaptureController::copyPinToClipboard(const QString& pinId) {
    const QImage img = m_pinImages.value(pinId);
    if (!img.isNull())
        Q_UNUSED(writeImageToClipboard(img));
}

void CaptureController::savePinAs(const QString& pinId) {
    const QImage img = m_pinImages.value(pinId);
    if (img.isNull() || !m_bridge)
        return;
    m_pendingSaveAsImage = img;
    QDir().mkpath(m_saveDir);
    const QVariantMap opts = {
        { QStringLiteral("mode"), QStringLiteral("SaveFile") },
        { QStringLiteral("title"), m_bridge->trBi(QStringLiteral("Save Pinned Screenshot"), QStringLiteral("保存贴图")) },
        { QStringLiteral("current_folder"), m_saveDir },
        { QStringLiteral("current_name"), filenamePreview() },
    };
    m_bridge->openFileChooser(QStringLiteral("capture_save_as"), opts);
}

bool CaptureController::copyHexToClipboard(const QString& hex) {
    if (hex.isEmpty())
        return false;
    if (QClipboard* cb = QGuiApplication::clipboard())
        cb->setText(hex);
    launchWlCopyAsync(this, QStringLiteral("text/plain"), hex.toUtf8());
    setBanner(m_bridge ? m_bridge->trBi(QStringLiteral("Copied color %1").arg(hex),
                                        QStringLiteral("已复制颜色值 %1").arg(hex))
                       : hex);
    return true;
}

void CaptureController::chooseSaveDirectory() {
    if (!m_bridge)
        return;
    const QVariantMap opts = {
        { QStringLiteral("mode"), QStringLiteral("SelectFolder") },
        { QStringLiteral("title"), m_bridge->trBi(QStringLiteral("Choose Save Folder"), QStringLiteral("选择截图保存目录")) },
        { QStringLiteral("current_folder"), m_saveDir },
    };
    m_bridge->openFileChooser(QStringLiteral("capture_choose_dir"), opts);
}

void CaptureController::openSaveDirectory() {
    QDir().mkpath(m_saveDir);
    if (!QProcess::startDetached(QStringLiteral("veyra-files"), { m_saveDir }))
        QProcess::startDetached(QStringLiteral("xdg-open"), { m_saveDir });
}

void CaptureController::openGlobalShortcuts() {
    if (!QProcess::startDetached(QStringLiteral("veyra-open-settings"), {}))
        QProcess::startDetached(QStringLiteral("veyra-settings"), {});
}

void CaptureController::resetSettingsToDefaults() {
    QFile::remove(settingsFilePath());
    loadSettings();
    saveSettings();
    emit settingsChanged();
}

void CaptureController::onFileChooserFinished(const QString& requestId, bool accepted, const QStringList& paths) {
    if (requestId == QLatin1String("capture_choose_dir")) {
        if (accepted && !paths.isEmpty())
            setSaveDir(paths.first());
        return;
    }

    if (requestId == QLatin1String("capture_save_as")) {
        const QImage img = m_pendingSaveAsImage;
        m_pendingSaveAsImage = QImage();
        if (accepted && !paths.isEmpty() && !img.isNull()) {
            const QString target = paths.first();
            if (saveImageAtomic(img, target)) {
                m_lastSavedPath = target;
                setBanner(m_bridge ? m_bridge->trBi(QStringLiteral("Saved to %1").arg(target),
                                                    QStringLiteral("已保存至 %1").arg(target))
                                   : target);
            }
        }
        finishOverlayAndMaybeExit();
    }
}

bool CaptureController::writeImageToClipboard(const QImage& img) {
    if (img.isNull())
        return false;

    if (QClipboard* cb = QGuiApplication::clipboard())
        cb->setImage(img);

    QByteArray pngData;
    QBuffer buf(&pngData);
    buf.open(QIODevice::WriteOnly);
    if (!img.save(&buf, "PNG"))
        return false;

    // Persist clipboard content across Wayland clients via non-blocking wl-copy
    launchWlCopyAsync(this, QStringLiteral("image/png"), std::move(pngData));
    return true;
}

QString CaptureController::saveImageAutoPath(const QImage& img) {
    if (img.isNull())
        return {};
    QDir().mkpath(m_saveDir);
    QString candidate = QDir(m_saveDir).filePath(filenamePreview());
    if (QFileInfo::exists(candidate)) {
        const QFileInfo fi(candidate);
        const QString stem = fi.completeBaseName();
        const QString ext = fi.suffix();
        for (int idx = 1; idx < 1000; ++idx) {
            const QString next = QDir(m_saveDir).filePath(QStringLiteral("%1_%2.%3").arg(stem).arg(idx).arg(ext));
            if (!QFileInfo::exists(next)) {
                candidate = next;
                break;
            }
        }
    }
    return saveImageAtomic(img, candidate) ? candidate : QString();
}

bool CaptureController::saveImageAtomic(const QImage& img, const QString& filePath, const QString& formatOverride) const {
    if (img.isNull() || filePath.isEmpty())
        return false;

    const QFileInfo fi(filePath);
    QDir().mkpath(fi.absolutePath());

    QString fmt = formatOverride;
    if (fmt.isEmpty())
        fmt = fi.suffix().toLower();
    if (fmt.isEmpty())
        fmt = m_imageFormat;
    const QByteArray qtFmt = (fmt == QLatin1String("jpg") || fmt == QLatin1String("jpeg"))
        ? QByteArray("JPEG")
        : (fmt == QLatin1String("webp") ? QByteArray("WEBP") : QByteArray("PNG"));
    const int quality = (qtFmt == "PNG") ? -1 : m_jpegQuality;

    QSaveFile out(filePath);
    if (!out.open(QIODevice::WriteOnly))
        return false;
    if (!img.save(&out, qtFmt.constData(), quality)) {
        out.cancelWriting();
        return false;
    }
    return out.commit();
}

void CaptureController::notifyDesktop(const QString& title, const QString& body) {
    QProcess::startDetached(
        QStringLiteral("notify-send"),
        { QStringLiteral("--app-name"), title,
          QStringLiteral("--icon"), QStringLiteral("org.veyra.Capture"),
          title, body });
}

} // namespace veyra::capture
