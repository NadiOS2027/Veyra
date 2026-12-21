#include "app_init.hpp"
#include "store_controller.hpp"
#include "veyra_app_bridge.hpp"

#include <QCommandLineOption>
#include <QCommandLineParser>
#include <QCoreApplication>
#include <QEventLoop>
#include <QGuiApplication>
#include <QIcon>
#include <QJsonDocument>
#include <QJsonObject>
#include <QPixmap>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQuickImageProvider>
#include <QTimer>

#include <cstdio>

namespace {

class ThemeIconImageProvider : public QQuickImageProvider {
public:
    ThemeIconImageProvider()
        : QQuickImageProvider(QQuickImageProvider::Pixmap) {}

    QPixmap requestPixmap(const QString& id, QSize* size, const QSize& requestedSize) override {
        const QString name = id.trimmed();
        const int target = (requestedSize.isValid() && requestedSize.width() > 0) ? requestedSize.width() : 128;
        QIcon icon = QIcon::fromTheme(name);
        if (icon.isNull() && name.contains(QLatin1Char('.')))
            icon = QIcon::fromTheme(name.toLower());
        if (icon.isNull()) {
            const int dot = name.lastIndexOf(QLatin1Char('.'));
            if (dot > 0)
                icon = QIcon::fromTheme(name.mid(dot + 1).toLower());
        }
        if (icon.isNull())
            return {};
        const QPixmap pm = icon.pixmap(QSize(target, target));
        if (size)
            *size = pm.size();
        return pm;
    }
};

} // namespace

int main(int argc, char* argv[]) {
    QGuiApplication app(argc, argv);
    QCoreApplication::setApplicationName(QStringLiteral("nadi-play"));
    QCoreApplication::setOrganizationName(QStringLiteral("Nadi OS"));
    QCoreApplication::setApplicationVersion(QStringLiteral(VEYRA_APP_VERSION));
    QGuiApplication::setDesktopFileName(QStringLiteral("org.nadios.Play"));
    app.setWindowIcon(QIcon::fromTheme(QStringLiteral("software-store")));

    QCommandLineParser parser;
    parser.setApplicationDescription(QStringLiteral("Nadi Play — Unified Flatpak & Linyaps App Store for Nadi OS"));
    parser.addHelpOption();
    parser.addVersionOption();

    const QCommandLineOption uiPathOpt(
        QStringLiteral("ui-path"),
        QStringLiteral("Override QML import path containing Veyra/UI"),
        QStringLiteral("dir"));
    const QCommandLineOption dumpStatsOpt(
        QStringLiteral("dump-stats"),
        QStringLiteral("Load local Flatpak/Linyaps catalog, print JSON summary, and exit"));

    parser.addOption(uiPathOpt);
    parser.addOption(dumpStatsOpt);
    parser.addPositionalArgument(
        QStringLiteral("package"),
        QStringLiteral("Optional local .flatpak/.flatpakref/.uab/.layer package or app ID to open"),
        QStringLiteral("[package]"));
    parser.process(app);

    veyra::apps::VeyraAppBridge bridge;
    nadi::play::StoreController controller;
    controller.setChineseUi(bridge.isChinese());
    QObject::connect(&bridge, &veyra::apps::VeyraAppBridge::stateChanged, &controller, [&bridge, &controller]() {
        controller.setChineseUi(bridge.isChinese());
    });

    if (parser.isSet(dumpStatsOpt)) {
        QEventLoop loop;
        QObject::connect(&controller, &nadi::play::StoreController::loadingStateChanged, &loop, [&controller, &loop]() {
            if (!controller.loadingCatalog() && !controller.checkingUpdates() && !controller.syncingRemoteMetadata())
                loop.quit();
        });
        QTimer::singleShot(35000, &loop, &QEventLoop::quit);
        controller.initialize();
        loop.exec();
        const QJsonObject obj = QJsonObject::fromVariantMap(controller.dumpDiagnostics());
        const QByteArray json = QJsonDocument(obj).toJson(QJsonDocument::Indented);
        std::fwrite(json.constData(), 1, static_cast<size_t>(json.size()), stdout);
        return 0;
    }

    const QStringList pos = parser.positionalArguments();
    if (!pos.isEmpty()) {
        const QString first = pos.first();
        QTimer::singleShot(200, &controller, [&controller, first]() {
            controller.installLocalPackage(first);
        });
    }

    QQmlApplicationEngine engine;
    veyra::apps::addVeyraUiImportPath(engine, parser.value(uiPathOpt));
    engine.addImageProvider(QStringLiteral("themeicon"), new ThemeIconImageProvider());
    engine.rootContext()->setContextProperty(QStringLiteral("AppBridge"), &bridge);
    engine.rootContext()->setContextProperty(QStringLiteral("Store"), &controller);
    engine.loadFromModule(QStringLiteral("Nadi.Play"), QStringLiteral("Main"));
    if (engine.rootObjects().isEmpty())
        return 1;

    QTimer::singleShot(0, &controller, &nadi::play::StoreController::initialize);
    return app.exec();
}
