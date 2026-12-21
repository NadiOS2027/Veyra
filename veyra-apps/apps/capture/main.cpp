// SPDX-License-Identifier: MIT
#include "app_init.hpp"
#include "capture_canvas_item.hpp"
#include "capture_controller.hpp"
#include "veyra_app_bridge.hpp"

#include <QCommandLineOption>
#include <QCommandLineParser>
#include <QCoreApplication>
#include <QDir>
#include <QGuiApplication>
#include <QIcon>
#include <QLockFile>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQmlEngine>
#include <QStandardPaths>
#include <QTimer>

#include <memory>

int main(int argc, char* argv[]) {
    QGuiApplication app(argc, argv);
    QCoreApplication::setApplicationName(QStringLiteral("veyra-capture"));
    QCoreApplication::setOrganizationName(QStringLiteral("Veyra"));
    QCoreApplication::setApplicationVersion(QStringLiteral(VEYRA_APP_VERSION));
    QGuiApplication::setDesktopFileName(QStringLiteral("org.veyra.Capture"));
    QGuiApplication::setWindowIcon(QIcon::fromTheme(QStringLiteral("org.veyra.Capture")));

    QCommandLineParser parser;
    parser.setApplicationDescription(QStringLiteral("Veyra Capture — Clean-room Qt6/QML Screenshot & Annotation Utility"));
    parser.addHelpOption();
    parser.addVersionOption();
    const QCommandLineOption uiPathOpt(
        QStringLiteral("ui-path"),
        QStringLiteral("Override QML import path containing Veyra/UI"),
        QStringLiteral("dir"));
    const QCommandLineOption daemonOpt(
        QStringLiteral("daemon"),
        QStringLiteral("Run resident background capture daemon listening to compositor IPC"));
    const QCommandLineOption regionOpt(
        QStringLiteral("region"),
        QStringLiteral("Immediately snapshot and start interactive region capture"));
    const QCommandLineOption fullscreenOpt(
        QStringLiteral("fullscreen"),
        QStringLiteral("Immediately capture fullscreen to clipboard and file"));
    const QCommandLineOption settingsOpt(
        QStringLiteral("settings"),
        QStringLiteral("Open capture settings tab"));
    parser.addOption(uiPathOpt);
    parser.addOption(daemonOpt);
    parser.addOption(regionOpt);
    parser.addOption(fullscreenOpt);
    parser.addOption(settingsOpt);
    parser.process(app);

    const bool isDaemon = parser.isSet(daemonOpt);
    const bool wantRegion = parser.isSet(regionOpt);
    const bool wantFullscreen = parser.isSet(fullscreenOpt);
    const bool wantSettings = parser.isSet(settingsOpt);

    if (!isDaemon) {
        const QString cmd = wantRegion
            ? QStringLiteral("region")
            : (wantFullscreen ? QStringLiteral("fullscreen")
                              : (wantSettings ? QStringLiteral("settings") : QStringLiteral("show")));
        if (veyra::capture::CaptureController::sendCommandToRunningInstance(cmd))
            return 0;
    }

    std::unique_ptr<QLockFile> daemonLock;
    if (isDaemon) {
        QString runtimeDir = qEnvironmentVariable("XDG_RUNTIME_DIR");
        if (runtimeDir.isEmpty())
            runtimeDir = QStandardPaths::writableLocation(QStandardPaths::RuntimeLocation);
        if (runtimeDir.isEmpty())
            runtimeDir = QDir::tempPath();
        const QString lockPath = QDir(runtimeDir).filePath(QStringLiteral("veyra-capture-daemon.lock"));
        daemonLock = std::make_unique<QLockFile>(lockPath);
        daemonLock->setStaleLockTime(0);
        if (!daemonLock->tryLock(0))
            return 0;
        QGuiApplication::setQuitOnLastWindowClosed(false);
    }

    qmlRegisterType<veyra::capture::CaptureCanvasItem>("Veyra.CaptureNative", 1, 0, "CaptureCanvasItem");
    qmlRegisterType<veyra::capture::LoupePreviewItem>("Veyra.CaptureNative", 1, 0, "LoupePreviewItem");

    auto* imageProvider = new veyra::capture::CaptureImageProvider();
    veyra::apps::VeyraAppBridge bridge;
    veyra::capture::CaptureController controller(&bridge, imageProvider, isDaemon);
    if (isDaemon)
        controller.startLocalServer();

    QQmlApplicationEngine engine;
    engine.addImageProvider(QStringLiteral("capture"), imageProvider);
    veyra::apps::addVeyraUiImportPath(engine, parser.value(uiPathOpt));
    engine.rootContext()->setContextProperty(QStringLiteral("AppBridge"), &bridge);
    engine.rootContext()->setContextProperty(QStringLiteral("Capture"), &controller);
    engine.loadFromModule(QStringLiteral("Veyra.Capture"), QStringLiteral("Main"));
    if (engine.rootObjects().isEmpty())
        return 1;

    if (wantRegion) {
        QTimer::singleShot(0, &controller, [&controller]() { controller.startRegionCapture(0); });
    } else if (wantFullscreen) {
        QTimer::singleShot(0, &controller, [&controller]() { controller.startFullscreenCapture(0); });
    } else if (!isDaemon) {
        if (wantSettings)
            controller.setActivePage(1);
        controller.setMainWindowVisible(true);
    }

    return app.exec();
}
