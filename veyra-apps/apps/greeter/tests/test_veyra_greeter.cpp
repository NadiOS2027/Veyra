#include "greeter_controller.hpp"

#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLocalServer>
#include <QLocalSocket>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QThread>
#include <QtTest/QtTest>

#include <cstdint>
#include <cstring>

namespace {

QByteArray readGreetdPacket(QLocalSocket* sock) {
    while (sock->bytesAvailable() < 4) {
        if (!sock->waitForReadyRead(2000))
            return {};
    }
    const QByteArray hdr = sock->read(4);
    uint32_t len = 0;
    std::memcpy(&len, hdr.constData(), sizeof(len));
    while (sock->bytesAvailable() < static_cast<qint64>(len)) {
        if (!sock->waitForReadyRead(2000))
            return {};
    }
    return sock->read(static_cast<qint64>(len));
}

void writeGreetdPacket(QLocalSocket* sock, const QJsonObject& obj) {
    const QByteArray payload = QJsonDocument(obj).toJson(QJsonDocument::Compact);
    const auto len = static_cast<uint32_t>(payload.size());
    sock->write(reinterpret_cast<const char*>(&len), sizeof(len));
    sock->write(payload);
    sock->flush();
    sock->waitForBytesWritten(1000);
}

class MockGreetdServer final : public QThread {
public:
    QString socketPath;
    QString expectedPassword = QStringLiteral("nadi");
    QStringList observedTypes;
    QString startedCommand;
    bool sawCancel = false;
    bool sawStart = false;

    void stopSoon() {
        requestInterruption();
    }

protected:
    void run() override {
        QLocalServer server;
        QLocalServer::removeServer(socketPath);
        if (!server.listen(socketPath))
            return;

        QString currentUser;
        while (!isInterruptionRequested()) {
            if (!server.waitForNewConnection(50))
                continue;
            while (QLocalSocket* client = server.nextPendingConnection()) {
                const QByteArray reqBytes = readGreetdPacket(client);
                const QJsonObject req = QJsonDocument::fromJson(reqBytes).object();
                const QString type = req.value(QStringLiteral("type")).toString();
                observedTypes.append(type);

                if (type == QStringLiteral("create_session")) {
                    currentUser = req.value(QStringLiteral("username")).toString();
                    writeGreetdPacket(client, QJsonObject{
                        { QStringLiteral("type"), QStringLiteral("auth_message") },
                        { QStringLiteral("auth_message_type"), QStringLiteral("secret") },
                        { QStringLiteral("auth_message"), QStringLiteral("Password:") },
                    });
                } else if (type == QStringLiteral("post_auth_message_response")) {
                    const QString resp = req.value(QStringLiteral("response")).toString();
                    if (currentUser == QStringLiteral("nadi") && resp == expectedPassword) {
                        writeGreetdPacket(client, QJsonObject{
                            { QStringLiteral("type"), QStringLiteral("success") },
                        });
                    } else {
                        writeGreetdPacket(client, QJsonObject{
                            { QStringLiteral("type"), QStringLiteral("error") },
                            { QStringLiteral("error_type"), QStringLiteral("auth_error") },
                            { QStringLiteral("description"), QStringLiteral("bad password") },
                        });
                    }
                } else if (type == QStringLiteral("cancel_session")) {
                    sawCancel = true;
                    writeGreetdPacket(client, QJsonObject{
                        { QStringLiteral("type"), QStringLiteral("success") },
                    });
                } else if (type == QStringLiteral("start_session")) {
                    sawStart = true;
                    const QJsonArray cmd = req.value(QStringLiteral("cmd")).toArray();
                    QStringList parts;
                    for (const auto& v : cmd)
                        parts.append(v.toString());
                    startedCommand = parts.join(QLatin1Char(' '));
                    writeGreetdPacket(client, QJsonObject{
                        { QStringLiteral("type"), QStringLiteral("success") },
                    });
                }
                client->disconnectFromServer();
                delete client;
            }
        }
    }
};

class MockCompositorIpcServer final : public QThread {
public:
    QString socketPath;
    bool sawPrepareHandoff = false;

protected:
    void run() override {
        QLocalServer server;
        QLocalServer::removeServer(socketPath);
        if (!server.listen(socketPath))
            return;

        while (!isInterruptionRequested()) {
            if (!server.waitForNewConnection(50))
                continue;
            QLocalSocket* client = server.nextPendingConnection();
            if (!client)
                continue;
            client->write("{\"version\":1,\"type\":\"state\",\"greeter_mode\":true}\n");
            client->flush();
            if (client->waitForReadyRead(2000)) {
                const QByteArray line = client->readAll().trimmed();
                if (line.contains("\"prepare_handoff\"")) {
                    sawPrepareHandoff = true;
                    client->write("{\"version\":1,\"type\":\"reply\",\"ok\":true}\n");
                    client->flush();
                    client->waitForBytesWritten(1000);
                }
            }
            client->disconnectFromServer();
            delete client;
        }
    }
};

} // namespace

class TestVeyraGreeter final : public QObject {
    Q_OBJECT

private slots:
    void wrongAndValidLoginTriggerGreetdAndPrepareHandoff() {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());

        const QString passwdFile = dir.filePath(QStringLiteral("passwd"));
        QFile pf(passwdFile);
        QVERIFY(pf.open(QIODevice::WriteOnly | QIODevice::Text));
        pf.write("root:x:0:0:root:/root:/bin/sh\n");
        pf.write("greeter:x:991:991:greeter:/run/greeter:/sbin/nologin\n");
        pf.write("nadi:x:1000:100:Nadi User:/home/nadi:/bin/bash\n");
        pf.write("alice:x:1001:100:Alice:/home/alice:/bin/zsh\n");
        pf.close();

        MockGreetdServer greetdServer;
        greetdServer.socketPath = dir.filePath(QStringLiteral("greetd.sock"));
        greetdServer.start();

        MockCompositorIpcServer ipcServer;
        ipcServer.socketPath = dir.filePath(QStringLiteral("compositor.sock"));
        ipcServer.start();

        // Give local listener threads a brief moment to bind sockets cleanly.
        QTest::qWait(60);

        veyra::greeter::GreeterController ctrl;
        ctrl.setQuitOnHandoff(false);
        ctrl.setGreetdSocketPath(greetdServer.socketPath);
        ctrl.setCompositorIpcSocketPath(ipcServer.socketPath);
        ctrl.setHandoffSocketPath(dir.filePath(QStringLiteral("handoff.sock")));
        ctrl.setSessionCommand({ QStringLiteral("veyra-session"), QStringLiteral("--handoff-socket"), QStringLiteral("/run/veyra-greeter/handoff.sock") });
        ctrl.loadUsersFromPasswd(passwdFile);

        QCOMPARE(ctrl.users().size(), 2);
        QCOMPARE(ctrl.selectedUser(), QStringLiteral("nadi"));

        QSignalSpy failedSpy(&ctrl, &veyra::greeter::GreeterController::authFailed);
        QSignalSpy authSpy(&ctrl, &veyra::greeter::GreeterController::authenticated);
        QSignalSpy handoffSpy(&ctrl, &veyra::greeter::GreeterController::handoffStarted);

        ctrl.authenticate(QStringLiteral("nadi"), QStringLiteral("wrong"));
        QCOMPARE(failedSpy.count(), 1);
        QCOMPARE(authSpy.count(), 0);
        QVERIFY(greetdServer.sawCancel);
        QVERIFY(!ctrl.errorMessage().isEmpty());

        ctrl.authenticate(QStringLiteral("nadi"), QStringLiteral("nadi"));
        QCOMPARE(authSpy.count(), 1);
        QVERIFY(ctrl.errorMessage().isEmpty());

        ctrl.completeHandoff();
        QCOMPARE(handoffSpy.count(), 1);
        QVERIFY(greetdServer.sawStart);
        QCOMPARE(greetdServer.startedCommand, QStringLiteral("veyra-session --handoff-socket /run/veyra-greeter/handoff.sock"));
        QVERIFY(ipcServer.sawPrepareHandoff);

        greetdServer.stopSoon();
        greetdServer.wait(2000);
        ipcServer.requestInterruption();
        ipcServer.wait(2000);
    }
};

QTEST_MAIN(TestVeyraGreeter)
#include "test_veyra_greeter.moc"
