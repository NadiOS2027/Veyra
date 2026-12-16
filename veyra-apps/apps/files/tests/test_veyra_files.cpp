#include "file_manager_controller.hpp"
#include "file_manager_dbus.hpp"
#include "thumbnail_provider.hpp"
#include "veyra_app_bridge.hpp"

#include <QClipboard>
#include <QDBusConnection>
#include <QDBusInterface>
#include <QDir>
#include <QFile>
#include <QGuiApplication>
#include <QImage>
#include <QLocalServer>
#include <QLocalSocket>
#include <QMimeData>
#include <QProcess>
#include <QScopeGuard>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>
#include <QThread>
#include <QUrl>

using veyra::files::FileManagerController;
using veyra::files::FileManagerDBusAdaptor;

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

class VeyraFilesTest : public QObject {
    Q_OBJECT

private slots:
    void navigationSortingHiddenFilterAndFileOperations() {
        QTemporaryDir temp;
        QTemporaryDir cfgTemp;
        QVERIFY(temp.isValid());
        QVERIFY(cfgTemp.isValid());
        const QString rootPath = temp.path();

        {
            QFile a(rootPath + QStringLiteral("/alpha.txt"));
            QVERIFY(a.open(QIODevice::WriteOnly));
            a.write("hello veyra");
            QFile h(rootPath + QStringLiteral("/.secret"));
            QVERIFY(h.open(QIODevice::WriteOnly));
            h.write("hidden");
        }
        QDir(rootPath).mkdir(QStringLiteral("sub"));

        FileManagerController ctrl;
        QVERIFY(ctrl.navigateTo(rootPath));
        QCOMPARE(ctrl.currentPath(), QDir(rootPath).absolutePath());
        QCOMPARE(ctrl.model()->visibleCount(), 2); // sub + alpha.txt (.secret hidden by default)

        // Folders sort first
        QCOMPARE(ctrl.model()->entryAt(0).value(QStringLiteral("name")).toString(), QStringLiteral("sub"));
        QCOMPARE(ctrl.model()->entryAt(1).value(QStringLiteral("name")).toString(), QStringLiteral("alpha.txt"));

        // Toggle hidden files
        ctrl.model()->setShowHidden(true);
        QCOMPARE(ctrl.model()->visibleCount(), 3);

        // Filter substring
        ctrl.model()->setFilterText(QStringLiteral("alpha"));
        QCOMPARE(ctrl.model()->visibleCount(), 1);
        ctrl.model()->setFilterText(QString());
        ctrl.model()->setShowHidden(false);

        // Create folder & rename
        QVERIFY(ctrl.createFolder(QStringLiteral("notes")));
        QVERIFY(QDir(rootPath + QStringLiteral("/notes")).exists());
        QVERIFY(ctrl.renameItem(rootPath + QStringLiteral("/notes"), QStringLiteral("docs")));
        QVERIFY(QDir(rootPath + QStringLiteral("/docs")).exists());

        // Copy & conflict-safe paste
        ctrl.copyItem(rootPath + QStringLiteral("/alpha.txt"));
        QVERIFY(ctrl.pasteHere());
        QVERIFY(QFile::exists(rootPath + QStringLiteral("/alpha (1).txt")));

        // Cut & paste into subdir
        ctrl.cutItem(rootPath + QStringLiteral("/alpha (1).txt"));
        QVERIFY(ctrl.navigateTo(rootPath + QStringLiteral("/docs")));
        QVERIFY(ctrl.pasteHere());
        QVERIFY(QFile::exists(rootPath + QStringLiteral("/docs/alpha (1).txt")));
        QVERIFY(!QFile::exists(rootPath + QStringLiteral("/alpha (1).txt")));

        // History navigation
        QVERIFY(ctrl.canGoBack());
        QVERIFY(ctrl.goBack());
        QCOMPARE(ctrl.currentPath(), QDir(rootPath).absolutePath());

        // Properties inspection
        ctrl.setSelectedPath(rootPath + QStringLiteral("/alpha.txt"));
        const QVariantMap props = ctrl.selectedInfo();
        QCOMPARE(props.value(QStringLiteral("mimeType")).toString(), QStringLiteral("text/plain"));
        QCOMPARE(props.value(QStringLiteral("size")).toLongLong(), 11LL);
    }

    void freedesktopFileManager1DbusRoundtrip() {
        QTemporaryDir temp;
        QTemporaryDir cfgTemp;
        QVERIFY(temp.isValid());
        QVERIFY(cfgTemp.isValid());
        const QString folderA = temp.path() + QStringLiteral("/folderA");
        QVERIFY(QDir().mkdir(folderA));
        const QString itemPath = folderA + QStringLiteral("/report.txt");
        {
            QFile f(itemPath);
            QVERIFY(f.open(QIODevice::WriteOnly));
            f.write("data");
        }

        const QString dbusSock = temp.path() + QStringLiteral("/dbus.sock");
        const QString dbusConf = temp.path() + QStringLiteral("/session.conf");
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

        QDBusConnection bus = QDBusConnection::connectToBus(busAddress, QStringLiteral("veyra_files_test_bus"));
        QVERIFY(bus.isConnected());

        FileManagerController ctrl;
        FileManagerDBusAdaptor adaptor(&ctrl);
        QVERIFY(adaptor.registerOnBus(bus));

        QSignalSpy activateSpy(&ctrl, &FileManagerController::activationRequested);
        QSignalSpy propsSpy(&ctrl, &FileManagerController::propertiesRequested);

        QDBusInterface client(
            QStringLiteral("org.freedesktop.FileManager1"),
            QStringLiteral("/org/freedesktop/FileManager1"),
            QStringLiteral("org.freedesktop.FileManager1"),
            bus);
        QVERIFY(client.isValid());

        client.call(
            QStringLiteral("ShowItems"),
            QStringList{ QUrl::fromLocalFile(itemPath).toString() },
            QStringLiteral("test-startup"));
        QTRY_COMPARE_WITH_TIMEOUT(activateSpy.count(), 1, 2000);
        QCOMPARE(ctrl.currentPath(), QDir(folderA).absolutePath());
        QCOMPARE(ctrl.selectedPath(), itemPath);

        client.call(
            QStringLiteral("ShowItemProperties"),
            QStringList{ QUrl::fromLocalFile(itemPath).toString() },
            QStringLiteral("test-startup"));
        QTRY_COMPARE_WITH_TIMEOUT(propsSpy.count(), 1, 2000);

        QDBusConnection::disconnectFromBus(QStringLiteral("veyra_files_test_bus"));
    }

    void pinsPersistenceStorageFiltersTildeAndNadiOsTitle() {
        QTemporaryDir temp;
        QTemporaryDir cfgTemp;
        QVERIFY(temp.isValid());
        QVERIFY(cfgTemp.isValid());
        const QString dirA = temp.path() + QStringLiteral("/pinnedA");
        const QString dirB = temp.path() + QStringLiteral("/subDir");
        QVERIFY(QDir().mkdir(dirA));
        QVERIFY(QDir().mkdir(dirB));
        {
            QFile png(temp.path() + QStringLiteral("/shot.png"));
            QVERIFY(png.open(QIODevice::WriteOnly));
            png.write("png");
            QFile txt(temp.path() + QStringLiteral("/readme.txt"));
            QVERIFY(txt.open(QIODevice::WriteOnly));
            txt.write("txt");
        }

        const QByteArray prevCfg = qgetenv("XDG_CONFIG_HOME");
        const bool hadCfg = qEnvironmentVariableIsSet("XDG_CONFIG_HOME");
        const QByteArray prevOsId = qgetenv("VEYRA_OS_ID");
        const bool hadOsId = qEnvironmentVariableIsSet("VEYRA_OS_ID");
        const QByteArray prevOsName = qgetenv("VEYRA_OS_NAME");
        const bool hadOsName = qEnvironmentVariableIsSet("VEYRA_OS_NAME");
        const auto cleanup = qScopeGuard([&]() {
            if (hadCfg) qputenv("XDG_CONFIG_HOME", prevCfg); else qunsetenv("XDG_CONFIG_HOME");
            if (hadOsId) qputenv("VEYRA_OS_ID", prevOsId); else qunsetenv("VEYRA_OS_ID");
            if (hadOsName) qputenv("VEYRA_OS_NAME", prevOsName); else qunsetenv("VEYRA_OS_NAME");
        });

        qputenv("XDG_CONFIG_HOME", cfgTemp.path().toUtf8());

        {
            FileManagerController ctrl1;
            const QVariantList initialPins = ctrl1.pinnedPlaces();
            bool foundLocalizedHome = false;
            for (const QVariant& v : initialPins) {
                const QVariantMap m = v.toMap();
                if (m.value(QStringLiteral("path")).toString() == QDir(QDir::homePath()).absolutePath()) {
                    foundLocalizedHome = (m.value(QStringLiteral("zh")).toString() == QStringLiteral("家目录")
                        && m.value(QStringLiteral("en")).toString() == QStringLiteral("Home"));
                }
            }
            QVERIFY(foundLocalizedHome);

            QVERIFY(ctrl1.pinDirectory(dirA));
            QVERIFY(ctrl1.pinDirectory(dirB));
            QVERIFY(ctrl1.isPinned(dirA));
            QVERIFY(ctrl1.unpinDirectory(QDir::homePath()));
            QVERIFY(!ctrl1.isPinned(QDir::homePath()));

            // Unpinned Home should now appear in recommendedPlaces() (and /run or /tmp must never appear)
            const QVariantList recs = ctrl1.recommendedPlaces();
            bool recHasHome = false;
            for (const QVariant& v : recs) {
                const QVariantMap m = v.toMap();
                const QString rp = m.value(QStringLiteral("path")).toString();
                QVERIFY(!rp.startsWith(QLatin1String("/run/user")) && rp != QLatin1String("/run")
                    && rp != QLatin1String("/tmp") && rp != QLatin1String("/var/log"));
                if (rp == QDir(QDir::homePath()).absolutePath())
                    recHasHome = true;
            }
            QVERIFY(recHasHome);

            // Reorder pinned entries
            const int idxA = ctrl1.pinnedPlaces().size() - 2;
            const int idxB = ctrl1.pinnedPlaces().size() - 1;
            QVERIFY(ctrl1.movePinned(idxA, idxB));
            QCOMPARE(ctrl1.pinnedPlaces().last().toMap().value(QStringLiteral("path")).toString(), dirA);
        }

        {
            FileManagerController ctrl2;
            QVERIFY(ctrl2.isPinned(dirA));
            QCOMPARE(ctrl2.pinnedPlaces().last().toMap().value(QStringLiteral("path")).toString(), dirA);
            QVERIFY(!ctrl2.isPinned(QDir::homePath()));
            QVERIFY(ctrl2.unpinDirectory(dirA));
            QVERIFY(ctrl2.unpinDirectory(dirB));
            QVERIFY(!ctrl2.isPinned(dirA));

            // Tilde expansion & absolute path navigation
            QVERIFY(ctrl2.navigateTo(QStringLiteral("~")));
            QCOMPARE(ctrl2.currentPath(), QDir(QDir::homePath()).absolutePath());
            QVERIFY(ctrl2.navigateTo(temp.path()));

            // Storage info & terminal .desktop resolution
            const QVariantMap st = ctrl2.storageInfo();
            QVERIFY(st.value(QStringLiteral("valid")).toBool());
            QVERIFY(st.value(QStringLiteral("totalBytes")).toLongLong() > 0);
            QVERIFY(!st.value(QStringLiteral("displayName")).toString().isEmpty());
            QVERIFY(st.value(QStringLiteral("displayName")).toString() != QStringLiteral("/home"));
            const double ratio = st.value(QStringLiteral("usedRatio")).toDouble();
            QVERIFY(ratio >= 0.0 && ratio <= 1.0);

            const QString kittyExe = FileManagerController::resolveTerminalExecutable(QStringLiteral("kitty.desktop"));
            QVERIFY(!kittyExe.isEmpty());
            QVERIFY(QFileInfo(kittyExe).isExecutable());

            // Chooser filters (wildcard keeps directories + matching files)
            ctrl2.model()->setNameFilters({ QStringLiteral("*.png") });
            QCOMPARE(ctrl2.model()->visibleCount(), 3); // pinnedA, subDir, shot.png
            ctrl2.model()->setDirectoriesOnly(true);
            QCOMPARE(ctrl2.model()->visibleCount(), 2); // pinnedA, subDir
        }

        // Nadi OS vs non-Nadi OS app title prefix rule
        qputenv("VEYRA_OS_ID", "nadios");
        qputenv("VEYRA_OS_NAME", "Nadi OS");
        {
            veyra::apps::VeyraAppBridge nadiBridge(QDBusConnection(QStringLiteral("no_bus_1")));
            QVERIFY(nadiBridge.isNadiOs());
            QCOMPARE(nadiBridge.appTitle(QStringLiteral("Files"), QStringLiteral("文件")),
                     nadiBridge.isChinese() ? QStringLiteral("文件") : QStringLiteral("Files"));
        }

        qputenv("VEYRA_OS_ID", "arch");
        qputenv("VEYRA_OS_NAME", "Arch Linux");
        {
            veyra::apps::VeyraAppBridge archBridge(QDBusConnection(QStringLiteral("no_bus_2")));
            QVERIFY(!archBridge.isNadiOs());
            QCOMPARE(archBridge.appTitle(QStringLiteral("Files"), QStringLiteral("文件")),
                     archBridge.isChinese() ? QStringLiteral("Veyra 文件") : QStringLiteral("Veyra Files"));
        }
    }

    void gridViewPersistenceAndLiveStandardFolders() {
        QTemporaryDir homeTemp;
        QTemporaryDir cfgTemp;
        QVERIFY(homeTemp.isValid());
        QVERIFY(cfgTemp.isValid());

        const QByteArray prevHome = qgetenv("HOME");
        const bool hadHome = qEnvironmentVariableIsSet("HOME");
        const QByteArray prevCfg = qgetenv("XDG_CONFIG_HOME");
        const bool hadCfg = qEnvironmentVariableIsSet("XDG_CONFIG_HOME");
        const auto cleanup = qScopeGuard([&]() {
            if (hadHome) qputenv("HOME", prevHome); else qunsetenv("HOME");
            if (hadCfg) qputenv("XDG_CONFIG_HOME", prevCfg); else qunsetenv("XDG_CONFIG_HOME");
        });

        qputenv("HOME", homeTemp.path().toUtf8());
        qputenv("XDG_CONFIG_HOME", cfgTemp.path().toUtf8());

        const QString docsPath = QDir(homeTemp.path() + QStringLiteral("/Documents")).absolutePath();
        const QString videosPath = QDir(homeTemp.path() + QStringLiteral("/Videos")).absolutePath();

        {
            QFile userDirs(cfgTemp.path() + QStringLiteral("/user-dirs.dirs"));
            QVERIFY(userDirs.open(QIODevice::WriteOnly | QIODevice::Text));
            userDirs.write(QStringLiteral(
                "XDG_DOCUMENTS_DIR=\"%1\"\n"
                "XDG_VIDEOS_DIR=\"%2\"\n")
                               .arg(docsPath, videosPath)
                               .toUtf8());
        }

        auto hasPinnedPath = [](const FileManagerController& ctrl, const QString& target) -> bool {
            const QString cleanTarget = QDir(target).absolutePath();
            const QVariantList places = ctrl.pinnedPlaces();
            for (const QVariant& item : places) {
                if (QDir(item.toMap().value(QStringLiteral("path")).toString()).absolutePath() == cleanTarget)
                    return true;
            }
            return false;
        };

        {
            FileManagerController ctrl1;
            QVERIFY(!ctrl1.gridView());
            QVERIFY(!hasPinnedPath(ctrl1, docsPath));
            QVERIFY(!hasPinnedPath(ctrl1, videosPath));

            ctrl1.setGridView(true);
            QVERIFY(ctrl1.gridView());
        }

        {
            FileManagerController ctrl2;
            QVERIFY(ctrl2.gridView());
            QVERIFY(ctrl2.navigateTo(homeTemp.path()));

            QSignalSpy pinSpy(&ctrl2, &FileManagerController::pinnedPlacesChanged);
            QVERIFY(ctrl2.createFolder(QStringLiteral("Documents")));
            QVERIFY(pinSpy.count() >= 1);
            QVERIFY(hasPinnedPath(ctrl2, docsPath));

            // Unpinning a standard folder records it as dismissed so refresh/restart does not re-add it
            QVERIFY(ctrl2.unpinDirectory(docsPath));
            QVERIFY(!hasPinnedPath(ctrl2, docsPath));
            ctrl2.refresh();
            QVERIFY(!hasPinnedPath(ctrl2, docsPath));

            ctrl2.setGridView(false);
            QVERIFY(!ctrl2.gridView());
        }

        {
            FileManagerController ctrl3;
            QVERIFY(!ctrl3.gridView());
            QVERIFY(!hasPinnedPath(ctrl3, docsPath));
            QVERIFY(!hasPinnedPath(ctrl3, videosPath));

            // Creating Videos externally triggers live watcher update on sidebar
            QSignalSpy watcherSpy(&ctrl3, &FileManagerController::pinnedPlacesChanged);
            QVERIFY(QDir().mkpath(videosPath));
            QTRY_VERIFY_WITH_TIMEOUT(hasPinnedPath(ctrl3, videosPath), 3000);
            QVERIFY(watcherSpy.count() >= 1);
            QVERIFY(!hasPinnedPath(ctrl3, docsPath));
        }
    }

    void richFileIconDifferentiation() {
        QTemporaryDir temp;
        QVERIFY(temp.isValid());
        const QString root = temp.path();

        const QStringList files = {
            QStringLiteral("notes.txt"),
            QStringLiteral("system.conf"),
            QStringLiteral("README.md"),
            QStringLiteral("data.json"),
            QStringLiteral("flake.nix"),
            QStringLiteral("main.rs"),
            QStringLiteral("run.sh"),
            QStringLiteral("app.log"),
            QStringLiteral("report.pdf"),
            QStringLiteral("bundle.zip"),
            QStringLiteral("photo.png"),
            QStringLiteral("clip.mp4"),
            QStringLiteral("track.mp3"),
            QStringLiteral("app.desktop"),
            QStringLiteral("server.key"),
        };
        for (const QString& fname : files) {
            QFile f(root + QLatin1Char('/') + fname);
            QVERIFY(f.open(QIODevice::WriteOnly));
            f.write("sample");
        }

        FileManagerController ctrl;
        QVERIFY(ctrl.navigateTo(root));
        QCOMPARE(ctrl.model()->visibleCount(), files.size());

        auto findIconSpec = [&](const QString& name) -> QPair<QString, QString> {
            for (int i = 0; i < ctrl.model()->visibleCount(); ++i) {
                const QVariantMap entry = ctrl.model()->entryAt(i);
                if (entry.value(QStringLiteral("name")).toString() == name) {
                    return {
                        entry.value(QStringLiteral("iconName")).toString(),
                        entry.value(QStringLiteral("iconCategory")).toString(),
                    };
                }
            }
            return {};
        };

        const auto confSpec = findIconSpec(QStringLiteral("system.conf"));
        const auto txtSpec = findIconSpec(QStringLiteral("notes.txt"));
        QCOMPARE(confSpec.first, QStringLiteral("tune"));
        QCOMPARE(confSpec.second, QStringLiteral("config"));
        QCOMPARE(txtSpec.first, QStringLiteral("description"));
        QCOMPARE(txtSpec.second, QStringLiteral("document"));
        QVERIFY(confSpec.first != txtSpec.first);
        QVERIFY(confSpec.second != txtSpec.second);

        QCOMPARE(findIconSpec(QStringLiteral("README.md")), qMakePair(QStringLiteral("article"), QStringLiteral("document")));
        QCOMPARE(findIconSpec(QStringLiteral("data.json")), qMakePair(QStringLiteral("data_object"), QStringLiteral("data")));
        QCOMPARE(findIconSpec(QStringLiteral("flake.nix")), qMakePair(QStringLiteral("deployed_code"), QStringLiteral("config")));
        QCOMPARE(findIconSpec(QStringLiteral("main.rs")), qMakePair(QStringLiteral("code"), QStringLiteral("code")));
        QCOMPARE(findIconSpec(QStringLiteral("run.sh")), qMakePair(QStringLiteral("terminal"), QStringLiteral("executable")));
        QCOMPARE(findIconSpec(QStringLiteral("app.log")), qMakePair(QStringLiteral("receipt_long"), QStringLiteral("document")));
        QCOMPARE(findIconSpec(QStringLiteral("report.pdf")), qMakePair(QStringLiteral("picture_as_pdf"), QStringLiteral("pdf")));
        QCOMPARE(findIconSpec(QStringLiteral("bundle.zip")), qMakePair(QStringLiteral("folder_zip"), QStringLiteral("archive")));
        QCOMPARE(findIconSpec(QStringLiteral("photo.png")), qMakePair(QStringLiteral("image"), QStringLiteral("image")));
        QCOMPARE(findIconSpec(QStringLiteral("clip.mp4")), qMakePair(QStringLiteral("movie"), QStringLiteral("video")));
        QCOMPARE(findIconSpec(QStringLiteral("track.mp3")), qMakePair(QStringLiteral("audio_file"), QStringLiteral("audio")));
        QCOMPARE(findIconSpec(QStringLiteral("app.desktop")), qMakePair(QStringLiteral("apps"), QStringLiteral("package")));
        QCOMPARE(findIconSpec(QStringLiteral("server.key")), qMakePair(QStringLiteral("key"), QStringLiteral("security")));
    }

    void dragDropMoveCopyAndMultiItemOperations() {
        QTemporaryDir temp;
        QTemporaryDir cfgTemp;
        QVERIFY(temp.isValid());
        QVERIFY(cfgTemp.isValid());

        const QByteArray prevCfg = qgetenv("XDG_CONFIG_HOME");
        const bool hadCfg = qEnvironmentVariableIsSet("XDG_CONFIG_HOME");
        const auto cleanup = qScopeGuard([&]() {
            if (hadCfg) qputenv("XDG_CONFIG_HOME", prevCfg); else qunsetenv("XDG_CONFIG_HOME");
        });
        qputenv("XDG_CONFIG_HOME", cfgTemp.path().toUtf8());

        const QString root = temp.path();
        const QString targetDir = root + QStringLiteral("/target");
        const QString childDir = targetDir + QStringLiteral("/child");
        QVERIFY(QDir().mkpath(childDir));

        const QString fileA = root + QStringLiteral("/a.txt");
        const QString fileB = root + QStringLiteral("/b.txt");
        for (const QString& fp : { fileA, fileB }) {
            QFile f(fp);
            QVERIFY(f.open(QIODevice::WriteOnly));
            f.write("data");
        }

        FileManagerController ctrl;
        QVERIFY(ctrl.navigateTo(root));

        // Moving into own parent directory must be a clean no-op without duplicating
        QVERIFY(!ctrl.moveItemsToDirectory({ fileA }, root));
        QVERIFY(QFile::exists(fileA));
        QVERIFY(!QFile::exists(root + QStringLiteral("/a (1).txt")));
        QVERIFY(ctrl.lastError().isEmpty());

        // Cannot move or copy folder into itself or a child folder
        QVERIFY(!ctrl.moveItemsToDirectory({ targetDir }, targetDir));
        QVERIFY(!ctrl.lastError().isEmpty());
        QVERIFY(!ctrl.moveItemsToDirectory({ targetDir }, childDir));
        QVERIFY(!ctrl.lastError().isEmpty());

        // Move multiple items into targetDir
        QVERIFY(ctrl.moveItemsToDirectory({ fileA, fileB }, targetDir));
        QVERIFY(!QFile::exists(fileA));
        QVERIFY(!QFile::exists(fileB));
        QVERIFY(QFile::exists(targetDir + QStringLiteral("/a.txt")));
        QVERIFY(QFile::exists(targetDir + QStringLiteral("/b.txt")));

        // Copy moved items into childDir
        QVERIFY(ctrl.copyItemsToDirectory({ targetDir + QStringLiteral("/a.txt"), targetDir + QStringLiteral("/b.txt") }, childDir));
        QVERIFY(QFile::exists(targetDir + QStringLiteral("/a.txt")));
        QVERIFY(QFile::exists(childDir + QStringLiteral("/a.txt")));
        QVERIFY(QFile::exists(childDir + QStringLiteral("/b.txt")));

        // Multi-item copy / pasteHere conflict-safe rename & permanent delete
        QVERIFY(ctrl.navigateTo(childDir));
        ctrl.copyItems({ childDir + QStringLiteral("/a.txt"), childDir + QStringLiteral("/b.txt") });
        QCOMPARE(ctrl.clipboardPaths().size(), 2);
        QVERIFY(ctrl.pasteHere());
        QVERIFY(QFile::exists(childDir + QStringLiteral("/a (1).txt")));
        QVERIFY(QFile::exists(childDir + QStringLiteral("/b (1).txt")));

        QVERIFY(ctrl.deleteItemsPermanently({ childDir + QStringLiteral("/a (1).txt"), childDir + QStringLiteral("/b (1).txt") }));
        QVERIFY(!QFile::exists(childDir + QStringLiteral("/a (1).txt")));
        QVERIFY(!QFile::exists(childDir + QStringLiteral("/b (1).txt")));

        // Multi-item cut / pasteHere moves items across directories
        ctrl.cutItems({ childDir + QStringLiteral("/a.txt"), childDir + QStringLiteral("/b.txt") });
        QVERIFY(ctrl.navigateTo(root));
        QVERIFY(ctrl.pasteHere());
        QVERIFY(QFile::exists(fileA));
        QVERIFY(QFile::exists(fileB));
        QVERIFY(!QFile::exists(childDir + QStringLiteral("/a.txt")));
        QVERIFY(!QFile::exists(childDir + QStringLiteral("/b.txt")));
        QVERIFY(!ctrl.hasClipboardItem());
    }

    void systemClipboardCrossControllerCopyCutPaste() {
        QTemporaryDir temp;
        QTemporaryDir cfgTemp;
        QVERIFY(temp.isValid());
        QVERIFY(cfgTemp.isValid());

        const QByteArray prevCfg = qgetenv("XDG_CONFIG_HOME");
        const bool hadCfg = qEnvironmentVariableIsSet("XDG_CONFIG_HOME");
        const auto cleanup = qScopeGuard([&]() {
            if (QClipboard* cb = QGuiApplication::clipboard())
                cb->clear(QClipboard::Clipboard);
            if (hadCfg) qputenv("XDG_CONFIG_HOME", prevCfg); else qunsetenv("XDG_CONFIG_HOME");
        });
        qputenv("XDG_CONFIG_HOME", cfgTemp.path().toUtf8());

        const QString dirA = temp.path() + QStringLiteral("/winA");
        const QString dirB = temp.path() + QStringLiteral("/winB");
        QVERIFY(QDir().mkpath(dirA));
        QVERIFY(QDir().mkpath(dirB));

        const QString f1 = dirA + QStringLiteral("/doc1.txt");
        const QString f2 = dirA + QStringLiteral("/doc2.txt");
        for (const QString& fp : { f1, f2 }) {
            QFile f(fp);
            QVERIFY(f.open(QIODevice::WriteOnly));
            f.write("clipboard-body");
        }

        FileManagerController ctrlA;
        FileManagerController ctrlB;
        QVERIFY(ctrlA.navigateTo(dirA));
        QVERIFY(ctrlB.navigateTo(dirB));

        ctrlA.copyItems({ f1, f2 });
        const QClipboard* cb = QGuiApplication::clipboard();
        QVERIFY(cb != nullptr);
        const QMimeData* mime = cb->mimeData(QClipboard::Clipboard);
        QVERIFY(mime != nullptr);
        QVERIFY(mime->hasUrls());
        QVERIFY(mime->hasFormat(QStringLiteral("x-special/gnome-copied-files")));
        const QString gnomeCopy = QString::fromUtf8(mime->data(QStringLiteral("x-special/gnome-copied-files")));
        QVERIFY(gnomeCopy.startsWith(QStringLiteral("copy\n")));

        QTRY_VERIFY_WITH_TIMEOUT(ctrlB.hasClipboardItem(), 1000);
        QVERIFY(!ctrlB.clipboardIsCut());
        QCOMPARE(ctrlB.clipboardPaths(), QStringList({ QDir::cleanPath(f1), QDir::cleanPath(f2) }));

        QVERIFY(ctrlB.pasteHere());
        QVERIFY(QFile::exists(dirB + QStringLiteral("/doc1.txt")));
        QVERIFY(QFile::exists(dirB + QStringLiteral("/doc2.txt")));
        QVERIFY(QFile::exists(f1));

        ctrlA.cutItems({ f1 });
        const QMimeData* cutMime = cb->mimeData(QClipboard::Clipboard);
        QVERIFY(cutMime != nullptr);
        QVERIFY(QString::fromUtf8(cutMime->data(QStringLiteral("x-special/gnome-copied-files"))).startsWith(QStringLiteral("cut\n")));
        QCOMPARE(cutMime->data(QStringLiteral("application/x-kde-cutselection")), QByteArrayLiteral("1"));

        QTRY_VERIFY_WITH_TIMEOUT(ctrlB.clipboardIsCut(), 1000);
        QVERIFY(ctrlB.navigateTo(temp.path()));
        QVERIFY(ctrlB.pasteHere());
        QVERIFY(QFile::exists(temp.path() + QStringLiteral("/doc1.txt")));
        QVERIFY(!QFile::exists(f1));
        QTRY_VERIFY_WITH_TIMEOUT(!ctrlA.hasClipboardItem(), 1000);
        QVERIFY(!ctrlB.hasClipboardItem());

        ctrlA.cutItems({ f2 });
        QVERIFY(ctrlA.clipboardIsCut());
        ctrlA.clearClipboard();
        QVERIFY(!ctrlA.hasClipboardItem());
        QVERIFY(!ctrlA.clipboardIsCut());
    }

    void defaultAppsMimeResolutionAndDesktopLaunch() {
        QTemporaryDir temp;
        QVERIFY(temp.isValid());
        const QString root = temp.path();
        const QString userCfg = root + QStringLiteral("/user-cfg");
        const QString sysCfg = root + QStringLiteral("/sys-cfg");
        const QString userData = root + QStringLiteral("/user-data");
        const QString sysData = root + QStringLiteral("/sys-data");
        const QString userApps = userData + QStringLiteral("/applications");
        const QString sysApps = sysData + QStringLiteral("/applications");
        const QString binDir = root + QStringLiteral("/bin");
        QVERIFY(QDir().mkpath(userCfg));
        QVERIFY(QDir().mkpath(sysCfg));
        QVERIFY(QDir().mkpath(userApps));
        QVERIFY(QDir().mkpath(sysApps));
        QVERIFY(QDir().mkpath(binDir));

        struct EnvSave {
            const char* name;
            bool wasSet;
            QByteArray prev;
        };
        const QList<EnvSave> saved = {
            { "XDG_CONFIG_HOME", qEnvironmentVariableIsSet("XDG_CONFIG_HOME"), qgetenv("XDG_CONFIG_HOME") },
            { "XDG_CONFIG_DIRS", qEnvironmentVariableIsSet("XDG_CONFIG_DIRS"), qgetenv("XDG_CONFIG_DIRS") },
            { "XDG_DATA_HOME", qEnvironmentVariableIsSet("XDG_DATA_HOME"), qgetenv("XDG_DATA_HOME") },
            { "XDG_DATA_DIRS", qEnvironmentVariableIsSet("XDG_DATA_DIRS"), qgetenv("XDG_DATA_DIRS") },
            { "XDG_CURRENT_DESKTOP", qEnvironmentVariableIsSet("XDG_CURRENT_DESKTOP"), qgetenv("XDG_CURRENT_DESKTOP") },
        };
        const auto restoreEnv = qScopeGuard([&]() {
            for (const EnvSave& e : saved) {
                if (e.wasSet)
                    qputenv(e.name, e.prev);
                else
                    qunsetenv(e.name);
            }
        });

        qputenv("XDG_CONFIG_HOME", userCfg.toUtf8());
        qputenv("XDG_CONFIG_DIRS", sysCfg.toUtf8());
        qputenv("XDG_DATA_HOME", userData.toUtf8());
        qputenv("XDG_DATA_DIRS", sysData.toUtf8());
        qputenv("XDG_CURRENT_DESKTOP", "Veyra");

        // Sample files
        const QString txtFile = root + QStringLiteral("/sample.txt");
        const QString rsFile = root + QStringLiteral("/main.rs");
        const QString pngFile = root + QStringLiteral("/shot.png");
        for (const QString& fp : { txtFile, rsFile, pngFile }) {
            QFile f(fp);
            QVERIFY(f.open(QIODevice::WriteOnly | QIODevice::Text));
            f.write("content\n");
        }

        const QString markerFile = root + QStringLiteral("/opened_marker.txt");
        const QString handlerExe = binDir + QStringLiteral("/custom-open.sh");
        {
            QFile sh(handlerExe);
            QVERIFY(sh.open(QIODevice::WriteOnly | QIODevice::Text));
            sh.write(QStringLiteral("#!/bin/sh\nprintf '%s' \"$1\" > \"%1\"\n").arg(markerFile).toUtf8());
            QVERIFY(sh.setPermissions(QFileDevice::ReadOwner | QFileDevice::WriteOwner | QFileDevice::ExeOwner
                | QFileDevice::ReadGroup | QFileDevice::ExeGroup));
        }

        const QString termExe = binDir + QStringLiteral("/kitty");
        {
            QFile tf(termExe);
            QVERIFY(tf.open(QIODevice::WriteOnly | QIODevice::Text));
            tf.write("#!/bin/sh\nexit 0\n");
            QVERIFY(tf.setPermissions(QFileDevice::ReadOwner | QFileDevice::WriteOwner | QFileDevice::ExeOwner));
        }

        // System default handler & image viewer
        {
            QFile d(sysApps + QStringLiteral("/sys-default.desktop"));
            QVERIFY(d.open(QIODevice::WriteOnly | QIODevice::Text));
            d.write("[Desktop Entry]\nType=Application\nName=SysDefault\nExec=/bin/true %U\n");
        }
        {
            QFile d(userApps + QStringLiteral("/custom-user.desktop"));
            QVERIFY(d.open(QIODevice::WriteOnly | QIODevice::Text));
            d.write(QStringLiteral(
                "[Desktop Entry]\n"
                "Type=Application\n"
                "Name=CustomUser\n"
                "Exec=%1 %U\n"
                "\n"
                "[Desktop Action Wrong]\n"
                "Name=WrongAction\n"
                "Exec=/bin/false\n")
                        .arg(handlerExe)
                        .toUtf8());
        }
        {
            QFile d(userApps + QStringLiteral("/custom-editor.desktop"));
            QVERIFY(d.open(QIODevice::WriteOnly | QIODevice::Text));
            d.write(QStringLiteral(
                "[Desktop Entry]\n"
                "Type=Application\n"
                "Name=CustomEditor\n"
                "Exec=%1\n")
                        .arg(handlerExe)
                        .toUtf8());
        }
        {
            QFile d(userApps + QStringLiteral("/term-editor.desktop"));
            QVERIFY(d.open(QIODevice::WriteOnly | QIODevice::Text));
            d.write(QStringLiteral(
                "[Desktop Entry]\n"
                "Type=Application\n"
                "Name=TermEditor\n"
                "Terminal=true\n"
                "Exec=%1 %F\n")
                        .arg(handlerExe)
                        .toUtf8());
        }
        {
            QFile d(userApps + QStringLiteral("/custom-image.desktop"));
            QVERIFY(d.open(QIODevice::WriteOnly | QIODevice::Text));
            d.write(QStringLiteral(
                "[Desktop Entry]\n"
                "Type=Application\n"
                "Name=CustomImage\n"
                "Exec=%1 %f\n")
                        .arg(handlerExe)
                        .toUtf8());
        }

        // System mimeapps sets sys-default.desktop for text/plain and image/png
        {
            QFile sm(sysCfg + QStringLiteral("/mimeapps.list"));
            QVERIFY(sm.open(QIODevice::WriteOnly | QIODevice::Text));
            sm.write(
                "[Default Applications]\n"
                "text/plain=sys-default.desktop;\n"
                "image/png=sys-default.desktop;\n");
        }
        // User mimeapps sets custom-user.desktop ONLY for text/plain (not text/rust or image/png)
        {
            QFile um(userCfg + QStringLiteral("/mimeapps.list"));
            QVERIFY(um.open(QIODevice::WriteOnly | QIODevice::Text));
            um.write(
                "[Default Applications]\n"
                "text/plain=custom-user.desktop;\n");
        }

        const QVariantMap cfgDefaults = {
            { QStringLiteral("editor"), QStringLiteral("custom-editor.desktop") },
            { QStringLiteral("image"), QStringLiteral("custom-image") }, // test without .desktop suffix
        };

        // 1. User mimeapps exact MIME overrides system mimeapps & category default
        QCOMPARE(
            FileManagerController::resolveDefaultAppDesktopId(txtFile, cfgDefaults),
            QStringLiteral("custom-user.desktop"));

        // 2. Category default in shell.default_apps.editor resolves .rs files (unlisted in mimeapps.list) before text/plain ancestor
        QCOMPARE(
            FileManagerController::resolveDefaultAppDesktopId(rsFile, cfgDefaults),
            QStringLiteral("custom-editor.desktop"));

        // 3. Category default in shell.default_apps.image overrides system mimeapps for image/png
        QCOMPARE(
            FileManagerController::resolveDefaultAppDesktopId(pngFile, cfgDefaults),
            QStringLiteral("custom-image.desktop"));

        // 4. Desktop command builder ignores [Desktop Action], appends missing arg, and wraps Terminal=true
        QString prog;
        QStringList args;
        QString workDir;
        QVERIFY(FileManagerController::buildLaunchCommandForDesktopFile(
            userApps + QStringLiteral("/custom-user.desktop"),
            txtFile,
            termExe,
            &prog,
            &args,
            &workDir));
        QCOMPARE(prog, handlerExe);
        QCOMPARE(args, QStringList{ txtFile });
        QCOMPARE(workDir, QFileInfo(txtFile).absolutePath());

        QVERIFY(FileManagerController::buildLaunchCommandForDesktopFile(
            userApps + QStringLiteral("/custom-editor.desktop"),
            rsFile,
            termExe,
            &prog,
            &args,
            &workDir));
        QCOMPARE(prog, handlerExe);
        QCOMPARE(args, QStringList{ rsFile });

        QVERIFY(FileManagerController::buildLaunchCommandForDesktopFile(
            userApps + QStringLiteral("/term-editor.desktop"),
            txtFile,
            termExe,
            &prog,
            &args,
            &workDir));
        QCOMPARE(prog, termExe);
        QCOMPARE(args, QStringList({ QStringLiteral("--"), handlerExe, txtFile }));

        // 5. End-to-end FileManagerController::openItem() invokes configured default handler
        FileManagerController ctrl;
        ctrl.setDefaultApps(cfgDefaults);
        ctrl.setDefaultTerminal(termExe);
        QVERIFY(ctrl.openItem(txtFile));
        QTRY_VERIFY_WITH_TIMEOUT(QFile::exists(markerFile), 3000);
        {
            QFile mf(markerFile);
            QVERIFY(mf.open(QIODevice::ReadOnly | QIODevice::Text));
            QCOMPARE(QString::fromUtf8(mf.readAll()).trimmed(), QFileInfo(txtFile).absoluteFilePath());
        }
    }

    void udisksByteArrayDecodeAndRemovableDevicesApi() {
        QByteArray raw("USB_DRIVE\0\0", 11);
        QCOMPARE(FileManagerController::decodeUdisksByteArray(raw), QStringLiteral("USB_DRIVE"));
        QCOMPARE(FileManagerController::decodeUdisksByteArray(QByteArray("\0")), QString());

        FileManagerController ctrl;
        const QVariantList devs = ctrl.removableDevices();
        for (const QVariant& item : devs) {
            const QVariantMap m = item.toMap();
            QVERIFY(m.contains(QStringLiteral("name")));
            QVERIFY(m.contains(QStringLiteral("mounted")));
        }
    }

    void archiveIntegrationHelpers() {
        FileManagerController ctrl;
        QVERIFY(ctrl.isArchiveFile(QStringLiteral("/tmp/archive.zip")));
        QVERIFY(ctrl.isArchiveFile(QStringLiteral("/tmp/archive.tar.zst")));
        QVERIFY(ctrl.isArchiveFile(QStringLiteral("/tmp/archive.rar")));
        QVERIFY(!ctrl.isArchiveFile(QStringLiteral("/tmp/notes.txt")));
        QCOMPARE(ctrl.archiveStemName(QStringLiteral("/tmp/my-build.tar.xz")), QStringLiteral("my-build"));
        QCOMPARE(ctrl.archiveStemName(QStringLiteral("/tmp/release.7z")), QStringLiteral("release"));
    }

    void trashWorkflowRestoreAndEmpty() {
        QTemporaryDir temp;
        QVERIFY(temp.isValid());
        const QString root = temp.path();
        const QString xdgData = root + QStringLiteral("/xdg-data");
        const QString workDir = root + QStringLiteral("/work");
        QVERIFY(QDir().mkpath(xdgData));
        QVERIFY(QDir().mkpath(workDir));

        const QByteArray oldXdgData = qgetenv("XDG_DATA_HOME");
        const auto restoreEnv = qScopeGuard([&]() {
            if (oldXdgData.isEmpty())
                qunsetenv("XDG_DATA_HOME");
            else
                qputenv("XDG_DATA_HOME", oldXdgData);
        });
        qputenv("XDG_DATA_HOME", xdgData.toUtf8());

        // 1. Parse FreeDesktop .trashinfo with percent-encoded Unicode/spaces
        const QString sampleInfo = root + QStringLiteral("/sample.trashinfo");
        {
            QFile tf(sampleInfo);
            QVERIFY(tf.open(QIODevice::WriteOnly | QIODevice::Text));
            tf.write(
                "[Trash Info]\n"
                "Path=/home/user/my%20docs/%E6%B5%8B%E8%AF%95.txt\n"
                "DeletionDate=2026-12-10T20:55:00\n");
        }
        const QVariantMap parsed = FileManagerController::parseTrashInfoFile(sampleInfo);
        QVERIFY(parsed.value(QStringLiteral("valid")).toBool());
        QCOMPARE(parsed.value(QStringLiteral("originalPath")).toString(), QStringLiteral("/home/user/my docs/测试.txt"));
        QCOMPARE(parsed.value(QStringLiteral("deletionDate")).toString(), QStringLiteral("2026-12-10 20:55:00"));

        // 2. Trash files via controller & verify count / openTrash() / breadcrumbs / metadata
        const QString fRestore = workDir + QStringLiteral("/restore_me.txt");
        const QString fCollision = workDir + QStringLiteral("/collide.txt");
        const QString fPerm = workDir + QStringLiteral("/perm_del.txt");
        const QString fEmpty = workDir + QStringLiteral("/empty_del.txt");
        for (const QString& p : { fRestore, fCollision, fPerm, fEmpty }) {
            QFile f(p);
            QVERIFY(f.open(QIODevice::WriteOnly));
            f.write("payload");
        }

        FileManagerController ctrl;
        QCOMPARE(ctrl.trashItemCount(), 0);
        QVERIFY(ctrl.navigateTo(workDir));
        QVERIFY(ctrl.trashItems({ fRestore, fCollision, fPerm, fEmpty }));
        QVERIFY(!QFileInfo::exists(fRestore));
        QVERIFY(ctrl.trashItemCount() >= 4);

        QVERIFY(ctrl.openTrash());
        QVERIFY(ctrl.isInTrash());
        QVERIFY(ctrl.isTrashRoot());
        QVERIFY(!ctrl.canGoUp());
        const QVariantList crumbs = ctrl.breadcrumbs();
        QVERIFY(!crumbs.isEmpty());
        QVERIFY(crumbs.first().toMap().value(QStringLiteral("isTrash")).toBool());

        // Attempting to re-trash from inside Trash is rejected
        const QString trashedRestore = QDir(FileManagerController::trashFilesDir()).filePath(QStringLiteral("restore_me.txt"));
        QVERIFY(QFileInfo::exists(trashedRestore));
        QVERIFY(!ctrl.trashItems({ trashedRestore }));

        ctrl.setSelectedPath(trashedRestore);
        const QVariantMap info = ctrl.selectedInfo();
        QVERIFY(info.value(QStringLiteral("inTrash")).toBool());
        QCOMPARE(info.value(QStringLiteral("originalPath")).toString(), QFileInfo(fRestore).absoluteFilePath());
        QVERIFY(!info.value(QStringLiteral("deletionDate")).toString().isEmpty());

        // 3. Restore to original path + collision-safe restore
        {
            QFile replacement(fCollision);
            QVERIFY(replacement.open(QIODevice::WriteOnly));
            replacement.write("new-version");
        }
        const QString trashedCollision = QDir(FileManagerController::trashFilesDir()).filePath(QStringLiteral("collide.txt"));
        QVERIFY(ctrl.restoreTrashItems({ trashedRestore, trashedCollision }));
        QVERIFY(QFileInfo::exists(fRestore));
        QVERIFY(!QFileInfo::exists(trashedRestore));
        QVERIFY(!QFileInfo::exists(QDir(FileManagerController::trashInfoDir()).filePath(QStringLiteral("restore_me.txt.trashinfo"))));
        QVERIFY(QFileInfo::exists(workDir + QStringLiteral("/collide (1).txt")));

        // 4. Permanent delete inside Trash also removes .trashinfo sidecar
        const QString trashedPerm = QDir(FileManagerController::trashFilesDir()).filePath(QStringLiteral("perm_del.txt"));
        QVERIFY(ctrl.deleteItemsPermanently({ trashedPerm }));
        QVERIFY(!QFileInfo::exists(trashedPerm));
        QVERIFY(!QFileInfo::exists(QDir(FileManagerController::trashInfoDir()).filePath(QStringLiteral("perm_del.txt.trashinfo"))));

        // 5. Empty Trash clears everything
        QVERIFY(ctrl.emptyTrash());
        QCOMPARE(ctrl.trashItemCount(), 0);
        QCOMPARE(ctrl.model()->visibleCount(), 0);
    }

    void viewModePersistenceThumbnailAndPreviewHelpers() {
        QTemporaryDir cfgTemp;
        QTemporaryDir cacheTemp;
        QTemporaryDir workTemp;
        QVERIFY(cfgTemp.isValid());
        QVERIFY(cacheTemp.isValid());
        QVERIFY(workTemp.isValid());

        const QByteArray oldCfg = qgetenv("XDG_CONFIG_HOME");
        const QByteArray oldCache = qgetenv("XDG_CACHE_HOME");
        qputenv("XDG_CONFIG_HOME", cfgTemp.path().toUtf8());
        qputenv("XDG_CACHE_HOME", cacheTemp.path().toUtf8());
        const auto envGuard = qScopeGuard([&]() {
            if (oldCfg.isNull())
                qunsetenv("XDG_CONFIG_HOME");
            else
                qputenv("XDG_CONFIG_HOME", oldCfg);
            if (oldCache.isNull())
                qunsetenv("XDG_CACHE_HOME");
            else
                qputenv("XDG_CACHE_HOME", oldCache);
        });

        // 1. viewMode switching + gridView sync + persistence
        {
            FileManagerController ctrl;
            QCOMPARE(ctrl.viewMode(), QStringLiteral("list"));
            QVERIFY(!ctrl.gridView());

            QSignalSpy modeSpy(&ctrl, &FileManagerController::viewModeChanged);
            ctrl.setViewMode(QStringLiteral("grid"));
            QCOMPARE(ctrl.viewMode(), QStringLiteral("grid"));
            QVERIFY(ctrl.gridView());
            QCOMPARE(modeSpy.count(), 1);

            ctrl.setViewMode(QStringLiteral("invalid_mode"));
            QCOMPARE(ctrl.viewMode(), QStringLiteral("grid"));

            ctrl.setViewMode(QStringLiteral("preview"));
            QCOMPARE(ctrl.viewMode(), QStringLiteral("preview"));
            QVERIFY(!ctrl.gridView());
        }
        {
            FileManagerController reloaded;
            QCOMPARE(reloaded.viewMode(), QStringLiteral("preview"));
            QVERIFY(!reloaded.gridView());
        }

        // 2. Thumbnail URL roundtrip, image decoding, disk cache hit, and selectedInfo metadata
        const QString imgPath = workTemp.path() + QStringLiteral("/照片 test (1).png");
        {
            QImage src(300, 150, QImage::Format_ARGB32);
            src.fill(Qt::blue);
            QVERIFY(src.save(imgPath, "PNG"));
        }

        using veyra::files::ThumbnailImageProvider;
        QVERIFY(ThumbnailImageProvider::makeThumbnailUrl(imgPath, 12345, QStringLiteral("document"), 128).isEmpty());
        const QString url = ThumbnailImageProvider::makeThumbnailUrl(imgPath, 123456789LL, QStringLiteral("image"), 100);
        QVERIFY(url.startsWith(QStringLiteral("image://veyra-thumb/")));

        QString parsedPath;
        qint64 parsedMtime = 0;
        QString parsedCat;
        int parsedPx = 0;
        const QString reqId = url.mid(QStringLiteral("image://veyra-thumb/").size());
        QVERIFY(ThumbnailImageProvider::parseThumbnailRequestId(reqId, &parsedPath, &parsedMtime, &parsedCat, &parsedPx));
        QCOMPARE(parsedPath, imgPath);
        QCOMPARE(parsedMtime, 123456789LL);
        QCOMPARE(parsedCat, QStringLiteral("image"));
        QCOMPARE(parsedPx, 128);

        ThumbnailImageProvider provider;
        bool cacheHit = false;
        const QImage thumb1 = provider.generateOrFetchThumbnail(imgPath, 123456789LL, QStringLiteral("image"), 128, &cacheHit);
        QVERIFY(!thumb1.isNull());
        QVERIFY(!cacheHit);
        QCOMPARE(thumb1.width(), 128);
        QCOMPARE(thumb1.height(), 64);
        QVERIFY(QFileInfo::exists(ThumbnailImageProvider::diskCachePath(imgPath, 123456789LL, QStringLiteral("image"), 128)));

        const QImage thumb2 = provider.generateOrFetchThumbnail(imgPath, 123456789LL, QStringLiteral("image"), 128, &cacheHit);
        QVERIFY(!thumb2.isNull());
        QVERIFY(cacheHit);
        QCOMPARE(thumb2.size(), thumb1.size());

        QVERIFY(provider.generateOrFetchThumbnail(workTemp.path() + QStringLiteral("/missing.png"), 1, QStringLiteral("image"), 128).isNull());

        FileManagerController ctrl;
        QVERIFY(ctrl.navigateTo(workTemp.path()));
        ctrl.setSelectedPath(imgPath);
        const QVariantMap info = ctrl.selectedInfo();
        QCOMPARE(info.value(QStringLiteral("iconCategory")).toString(), QStringLiteral("image"));
        QCOMPARE(info.value(QStringLiteral("imageDimensions")).toString(), QStringLiteral("300 × 150"));
        QVERIFY(!info.value(QStringLiteral("sizeText")).toString().isEmpty());
        QVERIFY(info.value(QStringLiteral("modifiedMs")).toLongLong() > 0);

        // 3. readTextPreview reads UTF-8 text and rejects binary NUL bytes
        const QString txtPath = workTemp.path() + QStringLiteral("/notes.md");
        {
            QFile f(txtPath);
            QVERIFY(f.open(QIODevice::WriteOnly));
            f.write("# Hello Veyra\n正文内容\n");
        }
        const QString binPath = workTemp.path() + QStringLiteral("/blob.bin");
        {
            QFile f(binPath);
            QVERIFY(f.open(QIODevice::WriteOnly));
            f.write(QByteArray("ABC\0DEF", 7));
        }
        QCOMPARE(ctrl.readTextPreview(txtPath), QStringLiteral("# Hello Veyra\n正文内容\n"));
        QVERIFY(ctrl.readTextPreview(binPath).isEmpty());
    }

    void externalDragDesktopLookupAndCompositorIpcRoundtrip() {
        QTemporaryDir temp;
        QVERIFY(temp.isValid());
        const QString root = temp.path();
        const QString userData = root + QStringLiteral("/data");
        const QString appsDir = userData + QStringLiteral("/applications");
        const QString binDir = root + QStringLiteral("/bin");
        QVERIFY(QDir().mkpath(appsDir));
        QVERIFY(QDir().mkpath(binDir));

        const QByteArray oldDataHome = qgetenv("XDG_DATA_HOME");
        const QByteArray oldDataDirs = qgetenv("XDG_DATA_DIRS");
        const QByteArray oldIpcSock = qgetenv("VEYRA_IPC_SOCKET");
        qputenv("XDG_DATA_HOME", userData.toUtf8());
        qputenv("XDG_DATA_DIRS", root.toUtf8());
        const auto envGuard = qScopeGuard([&]() {
            if (oldDataHome.isNull())
                qunsetenv("XDG_DATA_HOME");
            else
                qputenv("XDG_DATA_HOME", oldDataHome);
            if (oldDataDirs.isNull())
                qunsetenv("XDG_DATA_DIRS");
            else
                qputenv("XDG_DATA_DIRS", oldDataDirs);
            if (oldIpcSock.isNull())
                qunsetenv("VEYRA_IPC_SOCKET");
            else
                qputenv("VEYRA_IPC_SOCKET", oldIpcSock);
        });

        const QString exePath = binDir + QStringLiteral("/mock-app");
        {
            QFile ex(exePath);
            QVERIFY(ex.open(QIODevice::WriteOnly));
            ex.write("#!/bin/sh\nexit 0\n");
            QVERIFY(ex.setPermissions(QFileDevice::ReadOwner | QFileDevice::WriteOwner | QFileDevice::ExeOwner));
        }

        const QString wmDesktop = appsDir + QStringLiteral("/custom.wm.desktop");
        {
            QFile d(wmDesktop);
            QVERIFY(d.open(QIODevice::WriteOnly | QIODevice::Text));
            d.write(QStringLiteral(
                "[Desktop Entry]\n"
                "Type=Application\n"
                "Name=MockApp\n"
                "StartupWMClass=MyCustomWmClass\n"
                "Exec=%1 %F\n")
                        .arg(exePath)
                        .toUtf8());
        }
        const QString lowerDesktop = appsDir + QStringLiteral("/sampleviewer.desktop");
        {
            QFile d(lowerDesktop);
            QVERIFY(d.open(QIODevice::WriteOnly | QIODevice::Text));
            d.write(QStringLiteral(
                "[Desktop Entry]\n"
                "Type=Application\n"
                "Name=SampleViewer\n"
                "Exec=%1 %f\n")
                        .arg(exePath)
                        .toUtf8());
        }

        QCOMPARE(FileManagerController::findDesktopFileForAppId(QStringLiteral("custom.wm")), wmDesktop);
        QCOMPARE(FileManagerController::findDesktopFileForAppId(QStringLiteral("MyCustomWmClass")), wmDesktop);
        QCOMPARE(FileManagerController::findDesktopFileForAppId(QStringLiteral("SampleViewer")), lowerDesktop);

        // Regression: Flatpak `@@u %U @@` rewrites `@@u` -> `@@` for local files so Electron apps receive POSIX doc paths
        const QString mockFlatpak = binDir + QStringLiteral("/flatpak");
        {
            QFile fp(mockFlatpak);
            QVERIFY(fp.open(QIODevice::WriteOnly));
            fp.write("#!/bin/sh\nexit 0\n");
            QVERIFY(fp.setPermissions(QFileDevice::ReadOwner | QFileDevice::WriteOwner | QFileDevice::ExeOwner));
        }
        const QString flatpakDesktop = appsDir + QStringLiteral("/ai.genoffice.GenOffice.desktop");
        {
            QFile d(flatpakDesktop);
            QVERIFY(d.open(QIODevice::WriteOnly | QIODevice::Text));
            d.write(QStringLiteral(
                "[Desktop Entry]\n"
                "Type=Application\n"
                "Name=GenOffice\n"
                "Exec=%1 run --branch=stable --arch=x86_64 --command=genoffice --file-forwarding ai.genoffice.GenOffice @@u %U @@\n")
                        .arg(mockFlatpak)
                        .toUtf8());
        }
        // Regression: exact MIME in mimeinfo.cache (.xlsx) beats system ancestor (application/zip -> archive)
        const QString sysCfg = root + QStringLiteral("/sys-cfg");
        const QString sysApps = root + QStringLiteral("/applications");
        QVERIFY(QDir().mkpath(sysCfg));
        QVERIFY(QDir().mkpath(sysApps));
        const QByteArray oldCfgDirs = qgetenv("XDG_CONFIG_DIRS");
        qputenv("XDG_CONFIG_DIRS", sysCfg.toUtf8());
        const auto cfgGuard = qScopeGuard([&]() {
            if (oldCfgDirs.isNull())
                qunsetenv("XDG_CONFIG_DIRS");
            else
                qputenv("XDG_CONFIG_DIRS", oldCfgDirs);
        });
        {
            QFile sm(sysCfg + QStringLiteral("/mimeapps.list"));
            QVERIFY(sm.open(QIODevice::WriteOnly | QIODevice::Text));
            sm.write("[Default Applications]\napplication/zip=org.veyra.Archive.desktop\n");
        }
        {
            QFile archiveDesk(sysApps + QStringLiteral("/org.veyra.Archive.desktop"));
            QVERIFY(archiveDesk.open(QIODevice::WriteOnly | QIODevice::Text));
            archiveDesk.write("[Desktop Entry]\nType=Application\nName=Archive\nExec=/bin/true %F\n");
        }
        {
            QFile mc(appsDir + QStringLiteral("/mimeinfo.cache"));
            QVERIFY(mc.open(QIODevice::WriteOnly | QIODevice::Text));
            mc.write("[MIME Cache]\napplication/vnd.openxmlformats-officedocument.spreadsheetml.sheet=ai.genoffice.GenOffice.desktop;\n");
        }
        const QString xlsxFile = root + QStringLiteral("/sheet.xlsx");
        {
            QFile xf(xlsxFile);
            QVERIFY(xf.open(QIODevice::WriteOnly));
            // Minimal ZIP local file header + xlsx filename so QMimeDatabase treats it as xlsx (inheriting application/zip)
            xf.write(QByteArrayLiteral("PK\x03\x04dummy"));
        }
        QCOMPARE(
            FileManagerController::resolveDefaultAppDesktopId(xlsxFile, {}),
            QStringLiteral("ai.genoffice.GenOffice.desktop"));

        QString prog;
        QStringList args;
        QString workDir;
        const QStringList multiFiles = {
            root + QStringLiteral("/a.txt"),
            root + QStringLiteral("/b.txt"),
        };
        QVERIFY(FileManagerController::buildLaunchCommandForDesktopFileMulti(
            flatpakDesktop, { xlsxFile }, QStringLiteral("foot"), &prog, &args, &workDir));
        QCOMPARE(prog, mockFlatpak);
        QVERIFY(!args.contains(QStringLiteral("@@u")));
        QVERIFY(args.contains(QStringLiteral("@@")));
        QVERIFY(args.contains(xlsxFile));

        QVERIFY(FileManagerController::buildLaunchCommandForDesktopFileMulti(
            wmDesktop, multiFiles, QStringLiteral("foot"), &prog, &args, &workDir));
        QCOMPARE(prog, exePath);
        QCOMPARE(args, multiFiles);

        QVERIFY(FileManagerController::buildLaunchCommandForDesktopFileMulti(
            lowerDesktop, multiFiles, QStringLiteral("foot"), &prog, &args, &workDir));
        QCOMPARE(args, QStringList({ multiFiles.first() }));

        FileManagerController ctrl;
        QVERIFY(!ctrl.openFilesWithAppId(QStringLiteral("org.veyra.Files"), multiFiles));

        // Run mock compositor IPC server in a background QThread so synchronous queries work cleanly.
        const QString sockPath = root + QStringLiteral("/mock-veyra-ipc.sock");
        qputenv("VEYRA_IPC_SOCKET", sockPath.toUtf8());

        QThread serverThread;
        QObject* worker = new QObject();
        worker->moveToThread(&serverThread);
        bool serverReady = false;
        QObject::connect(&serverThread, &QThread::started, worker, [worker, sockPath, &serverReady]() {
            auto* server = new QLocalServer(worker);
            serverReady = server->listen(sockPath);
            QObject::connect(server, &QLocalServer::newConnection, server, [server]() {
                while (QLocalSocket* client = server->nextPendingConnection()) {
                    client->write("{\"version\":1,\"type\":\"state\",\"windows\":[{\"app_id\":\"org.veyra.Files\",\"title\":\"Files\",\"focused\":true,\"floating\":true}]}\n");
                    client->flush();
                    QObject::connect(client, &QLocalSocket::readyRead, client, [client]() {
                        const QByteArray req = client->readAll();
                        if (req.contains("get_window_at_cursor")) {
                            client->write("{\"version\":1,\"type\":\"reply\",\"ok\":true,\"found\":true,\"cursor_x\":120.0,\"cursor_y\":240.0,\"id\":\"42\",\"app_id\":\"org.veyra.Viewer\",\"title\":\"Viewer\",\"floating\":false}\n");
                            client->flush();
                        }
                    });
                }
            });
        });
        QObject::connect(&serverThread, &QThread::finished, worker, &QObject::deleteLater);
        serverThread.start();
        QTRY_VERIFY_WITH_TIMEOUT(serverReady, 1000);
        const auto threadGuard = qScopeGuard([&]() {
            serverThread.quit();
            serverThread.wait(1500);
        });

        veyra::files::FilesCompositorIpc ipc;
        QSignalSpy floatSpy(&ipc, &veyra::files::FilesCompositorIpc::floatingChanged);
        ipc.startWatching();
        QTRY_VERIFY_WITH_TIMEOUT(ipc.isFloating(), 1000);
        QCOMPARE(floatSpy.count(), 1);

        const auto hit = ipc.queryWindowAtCursor(1000);
        QVERIFY(hit.found);
        QCOMPARE(hit.appId, QStringLiteral("org.veyra.Viewer"));
        QCOMPARE(hit.floating, false);
    }
};

QTEST_MAIN(VeyraFilesTest)
#include "test_veyra_files.moc"
