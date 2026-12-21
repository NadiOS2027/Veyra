#include "app_init.hpp"
#include "file_manager_controller.hpp"
#include "file_manager_dbus.hpp"
#include "thumbnail_provider.hpp"
#include "veyra_app_bridge.hpp"

#include <QCommandLineOption>
#include <QCommandLineParser>
#include <QCoreApplication>
#include <QFile>
#include <QGuiApplication>
#include <QIcon>
#include <QJsonDocument>
#include <QJsonObject>
#include <QQmlApplicationEngine>
#include <QQmlContext>

int main(int argc, char* argv[]) {
    QGuiApplication app(argc, argv);
    QCoreApplication::setApplicationName(QStringLiteral("veyra-files"));
    QCoreApplication::setOrganizationName(QStringLiteral("Veyra"));
    QCoreApplication::setApplicationVersion(QStringLiteral(VEYRA_APP_VERSION));
    QGuiApplication::setDesktopFileName(QStringLiteral("org.veyra.Files"));

    QCommandLineParser parser;
    parser.setApplicationDescription(QStringLiteral("Files — Clean-room Qt6/QML File Manager & Portal Chooser"));
    parser.addHelpOption();
    parser.addVersionOption();
    const QCommandLineOption uiPathOpt(
        QStringLiteral("ui-path"),
        QStringLiteral("Override QML import path containing Veyra/UI"),
        QStringLiteral("dir"));
    const QCommandLineOption chooserOpt(
        QStringLiteral("chooser"),
        QStringLiteral("Run as native modal File Chooser outputting selected paths to stdout"));
    const QCommandLineOption reqOpt(
        QStringLiteral("req"),
        QStringLiteral("JSON chooser request payload"),
        QStringLiteral("json"));
    const QCommandLineOption chooserStdinOpt(
        QStringLiteral("chooser-stdin"),
        QStringLiteral("Read JSON chooser request payload from stdin"));
    parser.addOption(uiPathOpt);
    parser.addOption(chooserOpt);
    parser.addOption(reqOpt);
    parser.addOption(chooserStdinOpt);
    parser.addPositionalArgument(QStringLiteral("path"), QStringLiteral("Initial directory or file to reveal"), QStringLiteral("[path]"));
    parser.process(app);

    const bool chooserMode = parser.isSet(chooserOpt) || parser.isSet(chooserStdinOpt);
    if (chooserMode)
        QGuiApplication::setDesktopFileName(QStringLiteral("org.veyra.FileChooser"));

    veyra::apps::VeyraAppBridge bridge;
    veyra::files::FileManagerController controller;
    controller.setDefaultApps(bridge.defaultApps());
    controller.setDefaultTerminal(bridge.defaultTerminal());
    QObject::connect(&bridge, &veyra::apps::VeyraAppBridge::stateChanged, &controller, [&]() {
        controller.setDefaultApps(bridge.defaultApps());
        controller.setDefaultTerminal(bridge.defaultTerminal());
    });

    QVariantMap chooserReq;
    if (chooserMode) {
        QByteArray rawJson = parser.value(reqOpt).toUtf8();
        if (rawJson.isEmpty() && parser.isSet(chooserStdinOpt)) {
            QFile in;
            if (in.open(stdin, QIODevice::ReadOnly))
                rawJson = in.readAll();
        }
        QJsonParseError err{};
        const QJsonDocument doc = QJsonDocument::fromJson(rawJson, &err);
        if (err.error == QJsonParseError::NoError && doc.isObject())
            chooserReq = doc.object().toVariantMap();

        const QString startDir = chooserReq.value(QStringLiteral("current_folder")).toString().trimmed();
        if (!startDir.isEmpty())
            controller.navigateTo(startDir);
    } else {
        const QStringList pos = parser.positionalArguments();
        if (!pos.isEmpty())
            controller.revealTarget(pos.first());
        controller.enableCompositorSync();
    }

    veyra::files::FileManagerDBusAdaptor dbusAdaptor(&controller);
    if (!chooserMode)
        dbusAdaptor.registerOnBus();

    veyra::files::FileChooserBridge chooserBridge(chooserReq);
    if (chooserMode)
        controller.model()->setDirectoriesOnly(chooserBridge.isDirectoryOnly());

    QQmlApplicationEngine engine;
    engine.addImageProvider(QStringLiteral("veyra-thumb"), new veyra::files::ThumbnailImageProvider());
    veyra::apps::addVeyraUiImportPath(engine, parser.value(uiPathOpt));
    engine.rootContext()->setContextProperty(QStringLiteral("AppBridge"), &bridge);
    engine.rootContext()->setContextProperty(QStringLiteral("Files"), &controller);
    if (chooserMode) {
        engine.rootContext()->setContextProperty(QStringLiteral("ChooserBridge"), &chooserBridge);
        engine.loadFromModule(QStringLiteral("Veyra.Files"), QStringLiteral("Chooser"));
    } else {
        engine.loadFromModule(QStringLiteral("Veyra.Files"), QStringLiteral("Main"));
    }
    if (engine.rootObjects().isEmpty())
        return 1;

    return app.exec();
}
