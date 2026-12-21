#include "app_init.hpp"
#include "greeter_controller.hpp"

#include <QCommandLineOption>
#include <QCommandLineParser>
#include <QCoreApplication>
#include <QGuiApplication>
#include <QProcess>
#include <QQmlApplicationEngine>
#include <QQmlContext>

int main(int argc, char* argv[]) {
    QGuiApplication app(argc, argv);
    QCoreApplication::setApplicationName(QStringLiteral("veyra-greeter"));
    QCoreApplication::setOrganizationName(QStringLiteral("Veyra"));
    QCoreApplication::setApplicationVersion(QStringLiteral(VEYRA_APP_VERSION));

    QCommandLineParser parser;
    parser.setApplicationDescription(QStringLiteral("Veyra Greeter — Clean-room Qt6/QML greetd Login & DRM Handoff Client"));
    parser.addHelpOption();
    parser.addVersionOption();

    const QCommandLineOption uiPathOpt(
        QStringLiteral("ui-path"),
        QStringLiteral("Override QML import path containing Veyra/UI"),
        QStringLiteral("dir"));
    const QCommandLineOption greetdSockOpt(
        QStringLiteral("greetd-sock"),
        QStringLiteral("Override GREETD_SOCK Unix socket path"),
        QStringLiteral("path"));
    const QCommandLineOption ipcSockOpt(
        QStringLiteral("ipc-socket"),
        QStringLiteral("Override compositor VEYRA_IPC_SOCKET path"),
        QStringLiteral("path"));
    const QCommandLineOption handoffSockOpt(
        QStringLiteral("handoff-socket"),
        QStringLiteral("DRM handoff Unix socket passed through to veyra-session"),
        QStringLiteral("path"));
    const QCommandLineOption sessionCmdOpt(
        QStringLiteral("session-cmd"),
        QStringLiteral("Command line passed to greetd start_session"),
        QStringLiteral("command"));
    const QCommandLineOption wallpaperOpt(
        QStringLiteral("wallpaper"),
        QStringLiteral("Backdrop wallpaper image path"),
        QStringLiteral("path"));
    const QCommandLineOption defaultUserOpt(
        QStringLiteral("default-user"),
        QStringLiteral("Pre-selected login username"),
        QStringLiteral("username"));

    parser.addOption(uiPathOpt);
    parser.addOption(greetdSockOpt);
    parser.addOption(ipcSockOpt);
    parser.addOption(handoffSockOpt);
    parser.addOption(sessionCmdOpt);
    parser.addOption(wallpaperOpt);
    parser.addOption(defaultUserOpt);
    parser.process(app);

    veyra::greeter::GreeterController controller;
    if (parser.isSet(greetdSockOpt))
        controller.setGreetdSocketPath(parser.value(greetdSockOpt));
    if (parser.isSet(ipcSockOpt))
        controller.setCompositorIpcSocketPath(parser.value(ipcSockOpt));
    if (parser.isSet(handoffSockOpt))
        controller.setHandoffSocketPath(parser.value(handoffSockOpt));
    if (parser.isSet(sessionCmdOpt)) {
        const QStringList parts = QProcess::splitCommand(parser.value(sessionCmdOpt));
        if (!parts.isEmpty())
            controller.setSessionCommand(parts);
    }
    if (parser.isSet(wallpaperOpt))
        controller.setWallpaperPath(parser.value(wallpaperOpt));
    if (parser.isSet(defaultUserOpt))
        controller.loadUsersFromPasswd(QStringLiteral("/etc/passwd"), parser.value(defaultUserOpt));

    QQmlApplicationEngine engine;
    veyra::apps::addVeyraUiImportPath(engine, parser.value(uiPathOpt));
    engine.rootContext()->setContextProperty(QStringLiteral("Greeter"), &controller);
    engine.loadFromModule(QStringLiteral("Veyra.Greeter"), QStringLiteral("Main"));
    if (engine.rootObjects().isEmpty())
        return 1;

    return app.exec();
}
