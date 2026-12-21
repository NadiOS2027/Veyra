#include "app_init.hpp"
#include "image_viewer_controller.hpp"
#include "veyra_app_bridge.hpp"

#include <QCommandLineOption>
#include <QCommandLineParser>
#include <QCoreApplication>
#include <QGuiApplication>
#include <QQmlApplicationEngine>
#include <QQmlContext>

int main(int argc, char* argv[]) {
    QGuiApplication app(argc, argv);
    QCoreApplication::setApplicationName(QStringLiteral("veyra-viewer"));
    QCoreApplication::setOrganizationName(QStringLiteral("Veyra"));
    QCoreApplication::setApplicationVersion(QStringLiteral(VEYRA_APP_VERSION));
    QGuiApplication::setDesktopFileName(QStringLiteral("org.veyra.Viewer"));

    QCommandLineParser parser;
    parser.setApplicationDescription(QStringLiteral("Veyra Viewer — Clean-room Qt6/QML Image Viewer"));
    parser.addHelpOption();
    parser.addVersionOption();
    const QCommandLineOption uiPathOpt(
        QStringLiteral("ui-path"),
        QStringLiteral("Override QML import path containing Veyra/UI"),
        QStringLiteral("dir"));
    parser.addOption(uiPathOpt);
    parser.addPositionalArgument(QStringLiteral("image"), QStringLiteral("Image or directory to open"), QStringLiteral("[image]"));
    parser.process(app);

    veyra::apps::VeyraAppBridge bridge;
    veyra::viewer::ImageViewerController controller;

    const QStringList pos = parser.positionalArguments();
    if (!pos.isEmpty())
        controller.openPath(pos.first());

    QQmlApplicationEngine engine;
    veyra::apps::addVeyraUiImportPath(engine, parser.value(uiPathOpt));
    engine.rootContext()->setContextProperty(QStringLiteral("AppBridge"), &bridge);
    engine.rootContext()->setContextProperty(QStringLiteral("Viewer"), &controller);
    engine.loadFromModule(QStringLiteral("Veyra.Viewer"), QStringLiteral("Main"));
    if (engine.rootObjects().isEmpty())
        return 1;

    return app.exec();
}
