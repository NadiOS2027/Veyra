#include "app_init.hpp"
#include "polkit_agent_controller.hpp"
#include "veyra_app_bridge.hpp"

#include <QCommandLineOption>
#include <QCommandLineParser>
#include <QCoreApplication>
#include <QGuiApplication>
#include <QQmlApplicationEngine>
#include <QQmlContext>

int main(int argc, char* argv[]) {
    QGuiApplication app(argc, argv);
    QCoreApplication::setApplicationName(QStringLiteral("veyra-polkit-agent"));
    QCoreApplication::setOrganizationName(QStringLiteral("Veyra"));
    QCoreApplication::setApplicationVersion(QStringLiteral(VEYRA_APP_VERSION));
    QGuiApplication::setDesktopFileName(QStringLiteral("org.veyra.PolkitAgent"));
    QGuiApplication::setQuitOnLastWindowClosed(false);

    QCommandLineParser parser;
    parser.setApplicationDescription(QStringLiteral("Veyra UI Polkit Authentication Agent"));
    parser.addHelpOption();
    parser.addVersionOption();

    const QCommandLineOption uiPathOpt(
        QStringLiteral("ui-path"),
        QStringLiteral("Override QML import path containing Veyra/UI"),
        QStringLiteral("dir"));
    const QCommandLineOption demoOpt(
        QStringLiteral("demo"),
        QStringLiteral("Display a sample Polkit authorization prompt for visual verification"));

    parser.addOption(uiPathOpt);
    parser.addOption(demoOpt);
    parser.process(app);

    veyra::apps::VeyraAppBridge bridge;
    veyra::polkit_agent::PolkitAgentController controller(bridge.isChinese());
    QObject::connect(&bridge, &veyra::apps::VeyraAppBridge::stateChanged, &controller, [&bridge, &controller]() {
        controller.setPreferChinese(bridge.isChinese());
    });

    QQmlApplicationEngine engine;
    veyra::apps::addVeyraUiImportPath(engine, parser.value(uiPathOpt));
    engine.rootContext()->setContextProperty(QStringLiteral("AppBridge"), &bridge);
    engine.rootContext()->setContextProperty(QStringLiteral("Agent"), &controller);
    engine.loadFromModule(QStringLiteral("Veyra.PolkitAgent"), QStringLiteral("Main"));

    if (engine.rootObjects().isEmpty())
        return 1;

    if (parser.isSet(demoOpt)) {
        controller.triggerDemoRequest();
    } else {
        controller.startAgent();
    }

    return app.exec();
}
