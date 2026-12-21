#include "app_init.hpp"
#include "portal_dialog_controller.hpp"
#include "veyra_app_bridge.hpp"

#include <QCommandLineOption>
#include <QCommandLineParser>
#include <QCoreApplication>
#include <QFile>
#include <QGuiApplication>
#include <QJsonDocument>
#include <QJsonObject>
#include <QQmlApplicationEngine>
#include <QQmlContext>

int main(int argc, char* argv[]) {
    QGuiApplication app(argc, argv);
    QCoreApplication::setApplicationName(QStringLiteral("veyra-portal-dialog"));
    QCoreApplication::setOrganizationName(QStringLiteral("Veyra"));
    QCoreApplication::setApplicationVersion(QStringLiteral(VEYRA_APP_VERSION));

    QCommandLineParser parser;
    parser.setApplicationDescription(QStringLiteral("Material 3 Portal Dialog helper for Veyra Desktop"));
    parser.addHelpOption();
    parser.addVersionOption();

    const QCommandLineOption uiPathOpt(
        QStringLiteral("ui-path"),
        QStringLiteral("Override QML import path containing Veyra/UI"),
        QStringLiteral("dir"));
    const QCommandLineOption appChooserOpt(
        QStringLiteral("app-chooser"),
        QStringLiteral("Run in AppChooser portal dialog mode"));
    const QCommandLineOption consentOpt(
        QStringLiteral("consent"),
        QStringLiteral("Run in Consent/Access portal dialog mode"));
    const QCommandLineOption reqOpt(
        QStringLiteral("req"),
        QStringLiteral("JSON request payload"),
        QStringLiteral("json"));
    const QCommandLineOption reqStdinOpt(
        QStringLiteral("req-stdin"),
        QStringLiteral("Read JSON request payload from stdin"));

    parser.addOption(uiPathOpt);
    parser.addOption(appChooserOpt);
    parser.addOption(consentOpt);
    parser.addOption(reqOpt);
    parser.addOption(reqStdinOpt);
    parser.process(app);

    const bool isConsent = parser.isSet(consentOpt) && !parser.isSet(appChooserOpt);
    QGuiApplication::setDesktopFileName(
        isConsent ? QStringLiteral("org.veyra.PortalDialog") : QStringLiteral("org.veyra.AppChooser"));

    QByteArray rawJson = parser.value(reqOpt).toUtf8();
    if (rawJson.isEmpty() && parser.isSet(reqStdinOpt)) {
        QFile in;
        if (in.open(stdin, QIODevice::ReadOnly))
            rawJson = in.readAll();
    }

    QVariantMap reqMap;
    QJsonParseError err{};
    const QJsonDocument doc = QJsonDocument::fromJson(rawJson, &err);
    if (err.error == QJsonParseError::NoError && doc.isObject())
        reqMap = doc.object().toVariantMap();

    veyra::apps::VeyraAppBridge bridge;
    veyra::portal_dialog::PortalDialogController controller(
        isConsent ? QStringLiteral("consent") : QStringLiteral("app_chooser"),
        reqMap,
        bridge.isChinese());

    QQmlApplicationEngine engine;
    veyra::apps::addVeyraUiImportPath(engine, parser.value(uiPathOpt));
    engine.addImageProvider(
        QStringLiteral("appicon"),
        new veyra::portal_dialog::ThemeIconProvider());
    engine.rootContext()->setContextProperty(QStringLiteral("AppBridge"), &bridge);
    engine.rootContext()->setContextProperty(QStringLiteral("PortalDialog"), &controller);
    engine.loadFromModule(
        QStringLiteral("Veyra.PortalDialog"),
        isConsent ? QStringLiteral("ConsentDialog") : QStringLiteral("AppChooser"));

    if (engine.rootObjects().isEmpty())
        return 1;

    return app.exec();
}
