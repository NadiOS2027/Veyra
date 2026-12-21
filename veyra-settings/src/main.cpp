#include "servicesclient.hpp"

#include <QCommandLineOption>
#include <QCommandLineParser>
#include <QCoreApplication>
#include <QDir>
#include <QGuiApplication>
#include <QQmlApplicationEngine>
#include <QQmlContext>

int main(int argc, char* argv[]) {
    QGuiApplication app(argc, argv);
    QCoreApplication::setApplicationName(QStringLiteral("veyra-settings"));
    QCoreApplication::setOrganizationName(QStringLiteral("Veyra"));
    QCoreApplication::setApplicationVersion(QStringLiteral(VEYRA_APP_VERSION));

    QCommandLineParser parser;
    parser.setApplicationDescription(
        QStringLiteral("Veyra Desktop unified graphical settings center (org.veyra.Services1)"));
    parser.addHelpOption();
    parser.addVersionOption();

    const QCommandLineOption pageOpt(
        QStringLiteral("page"),
        QStringLiteral("Initial page: display|input|appearance|desktop|shell|power|services"),
        QStringLiteral("name"),
        QStringLiteral("display"));
    const QCommandLineOption uiPathOpt(
        QStringLiteral("ui-path"),
        QStringLiteral("Override QML import path containing Veyra/UI"),
        QStringLiteral("dir"));
    parser.addOption(pageOpt);
    parser.addOption(uiPathOpt);
    parser.process(app);

    veyra::settings::ServicesClient services;
    services.setInitialPage(parser.value(pageOpt));

    QQmlApplicationEngine engine;
    const QString envUiPath = qEnvironmentVariable("VEYRA_UI_IMPORT_PATH");
    if (!parser.value(uiPathOpt).isEmpty()) {
        engine.addImportPath(parser.value(uiPathOpt));
    } else if (!envUiPath.isEmpty()) {
        engine.addImportPath(envUiPath);
    } else {
        const QString workspaceRoot = qEnvironmentVariable("VEYRA_WORKSPACE_DIR");
        QString fallbackUi;
        if (!workspaceRoot.isEmpty()) {
            fallbackUi = QDir(workspaceRoot).filePath(QStringLiteral("veyra-ui"));
        }
        if (fallbackUi.isEmpty() || !QDir(fallbackUi).exists()) {
            fallbackUi = QDir(QCoreApplication::applicationDirPath() + QStringLiteral("/../../veyra-ui")).canonicalPath();
        }
        if (!fallbackUi.isEmpty() && QDir(fallbackUi).exists())
            engine.addImportPath(fallbackUi);
    }

    engine.rootContext()->setContextProperty(QStringLiteral("Services"), &services);
    engine.loadFromModule(QStringLiteral("Veyra.Settings"), QStringLiteral("Main"));
    if (engine.rootObjects().isEmpty())
        return 1;

    return app.exec();
}
