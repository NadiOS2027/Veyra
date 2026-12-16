#include "app_init.hpp"
#include "polkit_agent_controller.hpp"
#include "veyra_app_bridge.hpp"

#include <PolkitQt1/Details>
#include <PolkitQt1/Identity>

#include <QCoreApplication>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QtTest/QtTest>

class TestVeyraPolkitAgent final : public QObject {
    Q_OBJECT

private slots:
    void promptLabelLocalization() {
        QCOMPARE(veyra::polkit_agent::formatPromptLabel(QStringLiteral("Password: "), true),
                 QStringLiteral("密码"));
        QCOMPARE(veyra::polkit_agent::formatPromptLabel(QStringLiteral("Password:"), false),
                 QStringLiteral("Password"));
        QCOMPARE(veyra::polkit_agent::formatPromptLabel(QStringLiteral("PIN："), true),
                 QStringLiteral("PIN"));
    }

    void detailRowsIncludeActionIdAndValues() {
        PolkitQt1::Details details;
        details.insert(QStringLiteral("program"), QStringLiteral("/usr/bin/timedatectl"));
        const QVariantList rows = veyra::polkit_agent::buildDetailRows(
            QStringLiteral("org.freedesktop.timedate1.set-timezone"),
            details);
        QVERIFY(rows.size() >= 2);
        QCOMPARE(rows.at(0).toMap().value(QStringLiteral("key")).toString(),
                 QStringLiteral("Action ID"));
        QCOMPARE(rows.at(0).toMap().value(QStringLiteral("value")).toString(),
                 QStringLiteral("org.freedesktop.timedate1.set-timezone"));
        QCOMPARE(rows.at(1).toMap().value(QStringLiteral("key")).toString(),
                 QStringLiteral("program"));
        QCOMPARE(rows.at(1).toMap().value(QStringLiteral("value")).toString(),
                 QStringLiteral("/usr/bin/timedatectl"));
    }

    void demoLifecycleAndQmlLoad() {
        veyra::apps::VeyraAppBridge bridge;
        veyra::polkit_agent::PolkitAgentController controller(true);

        QQmlApplicationEngine engine;
        veyra::apps::addVeyraUiImportPath(engine);
        engine.rootContext()->setContextProperty(QStringLiteral("AppBridge"), &bridge);
        engine.rootContext()->setContextProperty(QStringLiteral("Agent"), &controller);
        engine.load(QUrl::fromLocalFile(QStringLiteral(VEYRA_POLKIT_AGENT_QML)));
        QVERIFY(!engine.rootObjects().isEmpty());

        QVERIFY(!controller.active());
        controller.triggerDemoRequest();
        QVERIFY(controller.active());
        QCOMPARE(controller.actionId(), QStringLiteral("org.freedesktop.timedate1.set-timezone"));
        QVERIFY(!controller.identities().isEmpty());
        QVERIFY(!controller.detailRows().isEmpty());

        controller.submitResponse(QStringLiteral("wrong"));
        QVERIFY(controller.active());
        QVERIFY(!controller.errorMessage().isEmpty());

        controller.cancel();
        QVERIFY(!controller.active());
    }
};

QTEST_MAIN(TestVeyraPolkitAgent)
#include "test_veyra_polkit_agent.moc"
