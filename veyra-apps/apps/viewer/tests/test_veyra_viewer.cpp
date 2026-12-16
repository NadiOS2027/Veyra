#include "image_viewer_controller.hpp"
#include "veyra_app_bridge.hpp"

#include <QDBusConnection>
#include <QDir>
#include <QFile>
#include <QImage>
#include <QProcess>
#include <QScopeGuard>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

using veyra::apps::VeyraAppBridge;
using veyra::viewer::ImageViewerController;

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

QByteArray makeMinimalExifJpeg(const QByteArray& makeStr, const QByteArray& modelStr) {
    // Build a valid little-endian TIFF EXIF APP1 payload with Make (0x010F) and Model (0x0110)
    auto appendU16 = [](QByteArray& out, quint16 v) {
        out.append(static_cast<char>(v & 0xFF));
        out.append(static_cast<char>((v >> 8) & 0xFF));
    };
    auto appendU32 = [](QByteArray& out, quint32 v) {
        out.append(static_cast<char>(v & 0xFF));
        out.append(static_cast<char>((v >> 8) & 0xFF));
        out.append(static_cast<char>((v >> 16) & 0xFF));
        out.append(static_cast<char>((v >> 24) & 0xFF));
    };

    QByteArray makeZ = makeStr + '\0';
    QByteArray modelZ = modelStr + '\0';
    // TIFF header: II, 42, offset 8
    QByteArray tiff;
    tiff.append("II", 2);
    appendU16(tiff, 42);
    appendU32(tiff, 8);
    // IFD0: 2 entries
    appendU16(tiff, 2);
    const quint32 dataStart = 8 + 2 + 2 * 12 + 4;
    const quint32 makeOff = dataStart;
    const quint32 modelOff = makeOff + static_cast<quint32>(makeZ.size());

    // Entry 0: Make (0x010F), ASCII (2)
    appendU16(tiff, 0x010F);
    appendU16(tiff, 2);
    appendU32(tiff, static_cast<quint32>(makeZ.size()));
    appendU32(tiff, makeOff);

    // Entry 1: Model (0x0110), ASCII (2)
    appendU16(tiff, 0x0110);
    appendU16(tiff, 2);
    appendU32(tiff, static_cast<quint32>(modelZ.size()));
    appendU32(tiff, modelOff);

    appendU32(tiff, 0); // Next IFD = 0
    tiff.append(makeZ);
    tiff.append(modelZ);

    QByteArray app1 = QByteArray("Exif\0\0", 6) + tiff;
    const quint16 segLen = static_cast<quint16>(app1.size() + 2);

    QByteArray jpeg;
    jpeg.append(static_cast<char>(0xFF));
    jpeg.append(static_cast<char>(0xD8));
    jpeg.append(static_cast<char>(0xFF));
    jpeg.append(static_cast<char>(0xE1));
    jpeg.append(static_cast<char>((segLen >> 8) & 0xFF));
    jpeg.append(static_cast<char>(segLen & 0xFF));
    jpeg.append(app1);
    jpeg.append(static_cast<char>(0xFF));
    jpeg.append(static_cast<char>(0xD9));
    return jpeg;
}

} // namespace

class VeyraViewerTest : public QObject {
    Q_OBJECT

private slots:
    void imageLoadSiblingNavigationTransformsAndExif() {
        QTemporaryDir temp;
        QVERIFY(temp.isValid());

        const QString img1 = temp.path() + QStringLiteral("/01_first.png");
        const QString img2 = temp.path() + QStringLiteral("/02_second.png");
        {
            QImage a(320, 180, QImage::Format_ARGB32);
            a.fill(Qt::magenta);
            QVERIFY(a.save(img1, "PNG"));

            QImage b(640, 480, QImage::Format_ARGB32);
            b.fill(Qt::cyan);
            QVERIFY(b.save(img2, "PNG"));
        }

        ImageViewerController viewer;
        QVERIFY(viewer.openPath(img1));
        QCOMPARE(viewer.imageWidth(), 320);
        QCOMPARE(viewer.imageHeight(), 180);
        QCOMPARE(viewer.siblingCount(), 2);
        QCOMPARE(viewer.siblingIndex(), 0);

        QVERIFY(viewer.nextImage());
        QCOMPARE(viewer.siblingIndex(), 1);
        QCOMPARE(viewer.imageWidth(), 640);
        QCOMPARE(viewer.imageHeight(), 480);

        QVERIFY(viewer.previousImage());
        QCOMPARE(viewer.siblingIndex(), 0);

        viewer.actualSize();
        QVERIFY(!viewer.fitMode());
        viewer.zoomIn();
        QVERIFY(viewer.zoomFactor() > 1.0);
        viewer.rotateCw();
        QCOMPARE(viewer.rotation(), 90);
        viewer.toggleFlipH();
        QVERIFY(viewer.flippedH());

        const QByteArray exifJpeg = makeMinimalExifJpeg("VeyraCam", "Prism-One");
        const QVariantMap exif = ImageViewerController::parseJpegExif(exifJpeg);
        QCOMPARE(exif.value(QStringLiteral("make")).toString(), QStringLiteral("VeyraCam"));
        QCOMPARE(exif.value(QStringLiteral("model")).toString(), QStringLiteral("Prism-One"));
    }

    void setAsWallpaperPersistsInVeyraServicesConfig() {
        QTemporaryDir temp;
        QVERIFY(temp.isValid());

        const QString wallPath = temp.path() + QStringLiteral("/custom_wall.png");
        {
            QImage w(128, 128, QImage::Format_ARGB32);
            w.fill(Qt::darkBlue);
            QVERIFY(w.save(wallPath, "PNG"));
        }

        const QString dbusSock = temp.path() + QStringLiteral("/dbus.sock");
        const QString dbusConf = temp.path() + QStringLiteral("/session.conf");
        const QString configPath = temp.path() + QStringLiteral("/veyra/config.toml");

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
        QVERIFY(dbusDaemon.proc.waitForStarted(3000));
        QVERIFY(dbusDaemon.proc.waitForReadyRead(3000));
        const QString busAddress = QString::fromUtf8(dbusDaemon.proc.readAllStandardOutput()).trimmed();

        ScopedDaemon servicesDaemon;
        QProcessEnvironment env = QProcessEnvironment::systemEnvironment();
        env.insert(QStringLiteral("DBUS_SESSION_BUS_ADDRESS"), busAddress);
        env.insert(QStringLiteral("VEYRA_DISABLE_GSETTINGS_SYNC"), QStringLiteral("1"));
        servicesDaemon.proc.setProcessEnvironment(env);
        servicesDaemon.proc.start(
            QString::fromLatin1(VEYRA_SERVICES_BIN_DEFAULT),
            { QStringLiteral("--config"), configPath,
              QStringLiteral("--ipc-socket"), temp.path() + QStringLiteral("/missing.sock") });
        QVERIFY(servicesDaemon.proc.waitForStarted(3000));
        QCOMPARE(servicesDaemon.proc.state(), QProcess::Running);

        QDBusConnection bus = QDBusConnection::connectToBus(busAddress, QStringLiteral("veyra_viewer_test_bus"));
        QVERIFY(bus.isConnected());

        VeyraAppBridge bridge(bus);
        for (int i = 0; i < 80 && !bridge.available(); ++i) {
            QTest::qWait(50);
            if (!bridge.available())
                bridge.refresh();
        }
        QVERIFY2(bridge.available(), qPrintable(QStringLiteral("bridge error: %1; services stderr: %2")
                                                  .arg(bridge.lastError(), QString::fromUtf8(servicesDaemon.proc.readAllStandardError()))));

        ImageViewerController viewer;
        QVERIFY(viewer.openPath(wallPath));
        QVERIFY(viewer.setAsWallpaper(&bridge));
        QCOMPARE(bridge.wallpaperPath(), wallPath);

        QFile tomlFile(configPath);
        QVERIFY(tomlFile.open(QIODevice::ReadOnly | QIODevice::Text));
        const QString tomlText = QString::fromUtf8(tomlFile.readAll());
        QVERIFY(tomlText.contains(wallPath));

        QDBusConnection::disconnectFromBus(QStringLiteral("veyra_viewer_test_bus"));
    }

    void monetSchemeJsonSyncAndLiveReload() {
        QTemporaryDir temp;
        QVERIFY(temp.isValid());

        const QByteArray prevState = qgetenv("XDG_STATE_HOME");
        const bool hadState = qEnvironmentVariableIsSet("XDG_STATE_HOME");
        const auto restoreEnv = qScopeGuard([&]() {
            if (hadState)
                qputenv("XDG_STATE_HOME", prevState);
            else
                qunsetenv("XDG_STATE_HOME");
        });

        qputenv("XDG_STATE_HOME", temp.path().toUtf8());
        QDir().mkpath(temp.path() + QStringLiteral("/veyra"));
        const QString schemePath = temp.path() + QStringLiteral("/veyra/scheme.json");

        {
            QFile f(schemePath);
            QVERIFY(f.open(QIODevice::WriteOnly | QIODevice::Text));
            f.write(R"({
                "name": "dynamic",
                "mode": "dark",
                "dynamic": true,
                "colours": {
                    "primary": "8cd4f5",
                    "surfaceContainerLow": "141c20",
                    "onSurface": "e0e6ea"
                }
            })");
        }

        veyra::apps::VeyraAppBridge bridge(QDBusConnection(QStringLiteral("no_such_bus")));
        QCOMPARE(bridge.schemeName(), QStringLiteral("dynamic"));
        QVERIFY(bridge.dynamicWallpaperColors());
        QVERIFY(bridge.darkMode());
        QCOMPARE(bridge.palette().value(QStringLiteral("primary")).toString(), QStringLiteral("#8cd4f5"));
        QCOMPARE(bridge.palette().value(QStringLiteral("surfaceContainerLow")).toString(), QStringLiteral("#141c20"));

        QSignalSpy spy(&bridge, &veyra::apps::VeyraAppBridge::stateChanged);
        const QString tmpWrite = schemePath + QStringLiteral(".tmp");
        {
            QFile f(tmpWrite);
            QVERIFY(f.open(QIODevice::WriteOnly | QIODevice::Text));
            f.write(R"({
                "name": "dynamic",
                "mode": "light",
                "dynamic": true,
                "colours": {
                    "primary": "1b6b8d",
                    "surfaceContainerLow": "f1f7fa",
                    "onSurface": "161d20"
                }
            })");
        }
        QFile::remove(schemePath);
        QVERIFY(QFile::rename(tmpWrite, schemePath));

        QTRY_VERIFY_WITH_TIMEOUT(spy.count() >= 1 && !bridge.darkMode(), 3000);
        QCOMPARE(bridge.palette().value(QStringLiteral("primary")).toString(), QStringLiteral("#1b6b8d"));
        QCOMPARE(bridge.palette().value(QStringLiteral("surfaceContainerLow")).toString(), QStringLiteral("#f1f7fa"));
    }
};

QTEST_MAIN(VeyraViewerTest)
#include "test_veyra_viewer.moc"
