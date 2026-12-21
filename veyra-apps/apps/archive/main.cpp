#include "app_init.hpp"
#include "archive_controller.hpp"
#include "veyra_app_bridge.hpp"

#include <QCommandLineOption>
#include <QCommandLineParser>
#include <QCoreApplication>
#include <QFileInfo>
#include <QGuiApplication>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QTimer>

int main(int argc, char* argv[]) {
    QGuiApplication app(argc, argv);
    QCoreApplication::setApplicationName(QStringLiteral("veyra-archive"));
    QCoreApplication::setOrganizationName(QStringLiteral("Veyra"));
    QCoreApplication::setApplicationVersion(QStringLiteral(VEYRA_APP_VERSION));
    QGuiApplication::setDesktopFileName(QStringLiteral("org.veyra.Archive"));

    QCommandLineParser parser;
    parser.setApplicationDescription(QStringLiteral("Archive — Clean-room Qt6/QML Archive Manager for Veyra Desktop"));
    parser.addHelpOption();
    parser.addVersionOption();

    const QCommandLineOption uiPathOpt(
        QStringLiteral("ui-path"),
        QStringLiteral("Override QML import path containing Veyra/UI"),
        QStringLiteral("dir"));
    const QCommandLineOption compressOpt(
        QStringLiteral("compress"),
        QStringLiteral("Open compress dialog pre-filled with positional source paths"));
    const QCommandLineOption extractHereOpt(
        QStringLiteral("extract-here"),
        QStringLiteral("Immediately extract archive to its parent directory"));
    const QCommandLineOption smartOpt(
        QStringLiteral("smart"),
        QStringLiteral("Use smart subfolder extraction (used with --extract-here)"));
    const QCommandLineOption extractToOpt(
        QStringLiteral("extract-to"),
        QStringLiteral("Open extract options dialog for archive"));

    parser.addOption(uiPathOpt);
    parser.addOption(compressOpt);
    parser.addOption(extractHereOpt);
    parser.addOption(smartOpt);
    parser.addOption(extractToOpt);
    parser.addPositionalArgument(
        QStringLiteral("paths"),
        QStringLiteral("Archive to inspect/extract, or files/folders to compress"),
        QStringLiteral("[paths...]"));
    parser.process(app);

    veyra::apps::VeyraAppBridge bridge;
    veyra::archive::ArchiveController controller;

    QObject::connect(&controller, &veyra::archive::ArchiveController::requestCloseWindow, &app, &QCoreApplication::quit);

    const QStringList pos = parser.positionalArguments();
    if (parser.isSet(compressOpt)) {
        controller.setStartupMode(QStringLiteral("compress"));
        controller.setCompressSources(pos);
    } else if (parser.isSet(extractHereOpt) && !pos.isEmpty()) {
        const QString archivePath = QFileInfo(pos.first()).absoluteFilePath();
        const QString destDir = QFileInfo(archivePath).absolutePath();
        const bool smart = parser.isSet(smartOpt);
        controller.setStartupMode(QStringLiteral("extract-here"));
        controller.setAutoCloseOnDone(true);
        QTimer::singleShot(0, &controller, [&controller, archivePath, destDir, smart]() {
            controller.extractArchive(
                archivePath,
                destDir,
                smart,
                QStringLiteral("overwrite"),
                false);
        });
    } else if (parser.isSet(extractToOpt) && !pos.isEmpty()) {
        const QString archivePath = QFileInfo(pos.first()).absoluteFilePath();
        controller.setStartupMode(QStringLiteral("extract-to"));
        QTimer::singleShot(0, &controller, [&controller, archivePath]() {
            controller.openArchive(archivePath);
        });
    } else if (!pos.isEmpty()) {
        controller.setStartupMode(QStringLiteral("browse"));
        const QString firstPath = QFileInfo(pos.first()).absoluteFilePath();
        QTimer::singleShot(0, &controller, [&controller, firstPath, pos]() {
            if (pos.size() > 1 || (QFileInfo(firstPath).isDir() && !veyra::archive::ArchiveController::isArchiveFile(firstPath))) {
                controller.switchToCompressMode();
                controller.setCompressSources(pos);
            } else {
                controller.openArchive(firstPath);
            }
        });
    }

    QQmlApplicationEngine engine;
    veyra::apps::addVeyraUiImportPath(engine, parser.value(uiPathOpt));
    engine.rootContext()->setContextProperty(QStringLiteral("AppBridge"), &bridge);
    engine.rootContext()->setContextProperty(QStringLiteral("Archive"), &controller);
    engine.loadFromModule(QStringLiteral("Veyra.Archive"), QStringLiteral("Main"));
    if (engine.rootObjects().isEmpty())
        return 1;

    return app.exec();
}
