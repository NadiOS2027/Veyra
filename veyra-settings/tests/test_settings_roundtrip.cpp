#include "servicesclient.hpp"

#include <QCoreApplication>
#include <QDBusConnection>
#include <QDir>
#include <QFile>
#include <QProcess>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>
#include <QThread>

using veyra::settings::ServicesClient;

namespace {

class ScopedDaemon {
public:
    ~ScopedDaemon() { stop(); }

    void stop() {
        if (proc.state() != QProcess::NotRunning) {
            proc.terminate();
            if (!proc.waitForFinished(1500)) {
                proc.kill();
                proc.waitForFinished(1000);
            }
        }
    }

    QProcess proc;
};

} // namespace

class SettingsRoundtripTest : public QObject {
    Q_OBJECT

private slots:
    void guiDbusAndTomlFileBidirectionalRoundtrip() {
        QTemporaryDir tempDir;
        QVERIFY2(tempDir.isValid(), "Failed to create QTemporaryDir");

        const QString dbusSock = tempDir.path() + QStringLiteral("/dbus-session.sock");
        const QString dbusConf = tempDir.path() + QStringLiteral("/session.conf");
        const QString configPath = tempDir.path() + QStringLiteral("/veyra/config.toml");

        {
            QFile confFile(dbusConf);
            QVERIFY(confFile.open(QIODevice::WriteOnly | QIODevice::Text));
            const QByteArray body = QStringLiteral(
                "<!DOCTYPE busconfig PUBLIC \"-//freedesktop//DTD D-BUS Bus Configuration 1.0//EN\"\n"
                " \"http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd\">\n"
                "<busconfig>\n"
                "  <type>session</type>\n"
                "  <listen>unix:path=%1</listen>\n"
                "  <standard_session_servicedirs />\n"
                "  <policy context=\"default\">\n"
                "    <allow send_destination=\"*\"/>\n"
                "    <allow eavesdrop=\"true\"/>\n"
                "    <allow own=\"*\"/>\n"
                "  </policy>\n"
                "</busconfig>\n")
                                        .arg(dbusSock)
                                        .toUtf8();
            confFile.write(body);
        }

        ScopedDaemon dbusDaemon;
        dbusDaemon.proc.start(
            QStringLiteral("dbus-daemon"),
            { QStringLiteral("--config-file"), dbusConf, QStringLiteral("--nofork"),
              QStringLiteral("--nopidfile"), QStringLiteral("--print-address=1") });
        QVERIFY2(dbusDaemon.proc.waitForStarted(3000), "Failed to start private dbus-daemon");
        QVERIFY2(dbusDaemon.proc.waitForReadyRead(3000), "dbus-daemon did not print address");
        const QString busAddress = QString::fromUtf8(dbusDaemon.proc.readAllStandardOutput()).trimmed();
        QVERIFY2(!busAddress.isEmpty(), "Empty private dbus address");

        ScopedDaemon servicesDaemon;
        QProcessEnvironment env = QProcessEnvironment::systemEnvironment();
        env.insert(QStringLiteral("DBUS_SESSION_BUS_ADDRESS"), busAddress);
        servicesDaemon.proc.setProcessEnvironment(env);
        servicesDaemon.proc.start(
            QString::fromLatin1(VEYRA_SERVICES_BIN_DEFAULT),
            { QStringLiteral("--config"), configPath,
              QStringLiteral("--ipc-socket"), tempDir.path() + QStringLiteral("/missing.sock") });
        QVERIFY2(servicesDaemon.proc.waitForStarted(3000), "Failed to start veyra-services");

        QDBusConnection bus = QDBusConnection::connectToBus(busAddress, QStringLiteral("veyra_test_bus"));
        QVERIFY2(bus.isConnected(), "Failed to connect QDBusConnection to private bus");

        ServicesClient client(bus);
        for (int i = 0; i < 40 && !client.serviceConnected(); ++i) {
            QTest::qWait(50);
            client.refreshAll();
        }
        QVERIFY2(client.serviceConnected(), qPrintable(client.lastError()));
        QCOMPARE(client.configPath(), configPath);
        QCOMPARE(client.valueAt(QStringLiteral("appearance.color_scheme")).toString(), QStringLiteral("dark"));

        // 1. GUI/Client -> D-Bus -> TOML on disk.
        QVERIFY(client.setValue(QStringLiteral("appearance.color_scheme"), QStringLiteral("light")));
        QVERIFY(client.setValue(QStringLiteral("display.default_scale"), 1.5));
        QCOMPARE(client.valueAt(QStringLiteral("appearance.color_scheme")).toString(), QStringLiteral("light"));
        QCOMPARE(client.valueAt(QStringLiteral("display.default_scale")).toDouble(), 1.5);

        QFile diskFile(configPath);
        QVERIFY(diskFile.open(QIODevice::ReadOnly | QIODevice::Text));
        QString diskText = QString::fromUtf8(diskFile.readAll());
        diskFile.close();
        QVERIFY(diskText.contains(QStringLiteral("color_scheme = \"light\"")));
        QVERIFY(diskText.contains(QStringLiteral("default_scale = 1.5")));

        // 2. Direct external TOML file edits -> watcher -> D-Bus ConfigChanged -> ServicesClient GUI model.
        QSignalSpy changedSpy(&client, &ServicesClient::configChanged);
        diskText.replace(QStringLiteral("color_scheme = \"light\""), QStringLiteral("color_scheme = \"dark\""));
        diskText.replace(QStringLiteral("outer_gap = 12"), QStringLiteral("outer_gap = 24"));
        diskText.replace(QStringLiteral("ime_enabled = true"), QStringLiteral("ime_enabled = false"));
        {
            const QString tmpEdit = configPath + QStringLiteral(".edit");
            QFile editFile(tmpEdit);
            QVERIFY(editFile.open(QIODevice::WriteOnly | QIODevice::Text));
            editFile.write(diskText.toUtf8());
            editFile.close();
            QFile::remove(configPath);
            QVERIFY(QFile::rename(tmpEdit, configPath));
        }

        QTRY_VERIFY_WITH_TIMEOUT(
            client.valueAt(QStringLiteral("desktop.outer_gap")).toInt() == 24
                && client.valueAt(QStringLiteral("appearance.color_scheme")).toString() == QStringLiteral("dark")
                && client.valueAt(QStringLiteral("input.ime_enabled")).toBool() == false,
            3000);
        QVERIFY(changedSpy.count() >= 1);

        // 3. Invalid edits are rejected cleanly and do not overwrite valid config.toml.
        QVERIFY(!client.setValue(QStringLiteral("display.default_scale"), 99.0));
        QVERIFY(!client.lastError().isEmpty());
        QCOMPARE(client.valueAt(QStringLiteral("desktop.outer_gap")).toInt(), 24);
    }
};

QTEST_MAIN(SettingsRoundtripTest)
#include "test_settings_roundtrip.moc"
