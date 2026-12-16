#include "backend.h"
#include "desktoptheme.h"
#include "i18n.h"
#include "localcatalog.h"
#include "veyra_app_bridge.hpp"

#include <QColor>
#include <QDir>
#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QProcess>
#include <QSaveFile>
#include <QSignalSpy>
#include <QStandardPaths>
#include <QTemporaryDir>
#include <QtTest/QtTest>

namespace {

bool writeSchemeJson(const QString &stateHome, const QString &colorScheme,
                     const QString &primary, const QString &surface) {
  const QString dirPath = stateHome + QStringLiteral("/veyra");
  if (!QDir().mkpath(dirPath))
    return false;
  QSaveFile out(dirPath + QStringLiteral("/scheme.json"));
  if (!out.open(QIODevice::WriteOnly))
    return false;
  const QJsonObject colours{
      {QStringLiteral("primary"), primary},
      {QStringLiteral("onPrimary"), QStringLiteral("#ffffff")},
      {QStringLiteral("primaryContainer"), QStringLiteral("#dbeafe")},
      {QStringLiteral("onPrimaryContainer"), QStringLiteral("#1e3a8a")},
      {QStringLiteral("secondary"), QStringLiteral("#64748b")},
      {QStringLiteral("onSecondary"), QStringLiteral("#ffffff")},
      {QStringLiteral("secondaryContainer"), QStringLiteral("#e2e8f0")},
      {QStringLiteral("onSecondaryContainer"), QStringLiteral("#0f172a")},
      {QStringLiteral("tertiary"), QStringLiteral("#0ea5e9")},
      {QStringLiteral("onTertiary"), QStringLiteral("#ffffff")},
      {QStringLiteral("tertiaryContainer"), QStringLiteral("#e0f2fe")},
      {QStringLiteral("onTertiaryContainer"), QStringLiteral("#0c4a6e")},
      {QStringLiteral("surface"), surface},
      {QStringLiteral("surfaceContainerLowest"), surface},
      {QStringLiteral("surfaceContainerLow"), surface},
      {QStringLiteral("surfaceContainer"), surface},
      {QStringLiteral("surfaceContainerHigh"), surface},
      {QStringLiteral("surfaceContainerHighest"), surface},
      {QStringLiteral("onSurface"), colorScheme == QLatin1String("light")
                                         ? QStringLiteral("#111827")
                                         : QStringLiteral("#f9fafb")},
      {QStringLiteral("onSurfaceVariant"), colorScheme == QLatin1String("light")
                                                ? QStringLiteral("#4b5563")
                                                : QStringLiteral("#9ca3af")},
      {QStringLiteral("outline"), QStringLiteral("#6b7280")},
      {QStringLiteral("outlineVariant"), QStringLiteral("#374151")},
  };
  const QJsonObject doc{
      {QStringLiteral("name"), QStringLiteral("veyra")},
      {QStringLiteral("mode"), colorScheme},
      {QStringLiteral("colours"), colours},
  };
  out.write(QJsonDocument(doc).toJson(QJsonDocument::Compact));
  return out.commit();
}

bool createAudioFixtureWithFfmpeg(const QString &path) {
  const QString ffmpeg = QStandardPaths::findExecutable(QStringLiteral("ffmpeg"));
  if (ffmpeg.isEmpty())
    return false;
  QProcess proc;
  proc.start(ffmpeg,
             {QStringLiteral("-y"),
              QStringLiteral("-f"), QStringLiteral("lavfi"),
              QStringLiteral("-i"), QStringLiteral("sine=frequency=440:duration=2"),
              QStringLiteral("-metadata"), QStringLiteral("title=Starlight"),
              QStringLiteral("-metadata"), QStringLiteral("artist=Nadi Ensemble"),
              QStringLiteral("-metadata"), QStringLiteral("album=Nightfall"),
              QStringLiteral("-c:a"), QStringLiteral("flac"),
              path});
  return proc.waitForFinished(10000) && proc.exitStatus() == QProcess::NormalExit &&
         proc.exitCode() == 0 && QFileInfo::exists(path);
}

} // namespace

class TestVeyraMusic : public QObject {
  Q_OBJECT

private slots:
  void initTestCase() {
    QVERIFY(m_home.isValid());
    qputenv("HOME", m_home.path().toUtf8());
    qputenv("XDG_CONFIG_HOME", (m_home.path() + QStringLiteral("/config")).toUtf8());
    qputenv("XDG_DATA_HOME", (m_home.path() + QStringLiteral("/data")).toUtf8());
    qputenv("XDG_CACHE_HOME", (m_home.path() + QStringLiteral("/cache")).toUtf8());
    qputenv("XDG_STATE_HOME", (m_home.path() + QStringLiteral("/state")).toUtf8());
    qunsetenv("DBUS_SESSION_BUS_ADDRESS");
    QCoreApplication::setApplicationName(QStringLiteral("veyra-music-test"));
    QCoreApplication::setOrganizationName(QStringLiteral("VeyraTest"));
  }

  void desktopThemeLiveMonetHotReload() {
    const QString stateHome = m_home.path() + QStringLiteral("/state");
    QVERIFY(writeSchemeJson(stateHome, QStringLiteral("dark"),
                            QStringLiteral("#ff6b9d"), QStringLiteral("#121318")));

    DesktopTheme theme;
    QVERIFY(theme.available());
    QVERIFY(theme.dark());
    QCOMPARE(theme.colors().value(QStringLiteral("primary")).value<QColor>(),
             QColor(QStringLiteral("#ff6b9d")));
    QCOMPARE(theme.colors().value(QStringLiteral("surface")).value<QColor>(),
             QColor(QStringLiteral("#121318")));

    QSignalSpy spy(&theme, &DesktopTheme::changed);
    QVERIFY(writeSchemeJson(stateHome, QStringLiteral("light"),
                            QStringLiteral("#006a60"), QStringLiteral("#f5fbf7")));
    QTRY_VERIFY_WITH_TIMEOUT(spy.count() >= 1, 3000);
    QCOMPARE(theme.dark(), false);
    QCOMPARE(theme.colors().value(QStringLiteral("primary")).value<QColor>(),
             QColor(QStringLiteral("#006a60")));
    QCOMPARE(theme.colors().value(QStringLiteral("surface")).value<QColor>(),
             QColor(QStringLiteral("#f5fbf7")));
  }

  void localCatalogScanProbeAndCleanup() {
    QVERIFY(localcatalog::isSupportedAudioFile(QStringLiteral("/tmp/song.flac")));
    QVERIFY(localcatalog::isSupportedAudioFile(QStringLiteral("/tmp/song.mp3")));
    QVERIFY(localcatalog::isSupportedAudioFile(QStringLiteral("/tmp/song.opus")));
    QVERIFY(!localcatalog::isSupportedAudioFile(QStringLiteral("/tmp/cover.jpg")));
    QVERIFY(!localcatalog::isSupportedAudioFile(QStringLiteral("/tmp/lyrics.lrc")));

    QTemporaryDir musicDir;
    QVERIFY(musicDir.isValid());
    const QString trackPath = musicDir.path() + QStringLiteral("/Starlight.flac");
    QVERIFY2(createAudioFixtureWithFfmpeg(trackPath), "ffmpeg must be available in check environment");

    const QString missingPath = musicDir.path() + QStringLiteral("/Gone.flac");
    const auto scan = localcatalog::scanFolders(
        {musicDir.path()},
        {{missingPath, QStringLiteral("1:1")}});
    QCOMPARE(scan.files, QStringList{trackPath});
    QCOMPARE(scan.missing, QStringList{missingPath});
    QVERIFY(scan.watchPaths.contains(QFileInfo(musicDir.path()).canonicalFilePath()));

    QTemporaryDir artDir;
    const auto probed = localcatalog::probeFiles(scan.files, artDir.path());
    QCOMPARE(probed.failed.size(), 0);
    QCOMPARE(probed.items.size(), 1);
    const QVariantMap item = probed.items.first().toMap();
    QCOMPARE(item.value(QStringLiteral("title")).toString(), QStringLiteral("Starlight"));
    QCOMPARE(item.value(QStringLiteral("artist")).toString(), QStringLiteral("Nadi Ensemble"));
    QCOMPARE(item.value(QStringLiteral("album")).toString(), QStringLiteral("Nightfall"));
    QCOMPARE(item.value(QStringLiteral("source")).toString(), QStringLiteral("local"));

    const QVariantList rows{
        QVariantMap{{QStringLiteral("id"), item.value(QStringLiteral("id"))},
                    {QStringLiteral("localPath"), trackPath}},
        QVariantMap{{QStringLiteral("id"), item.value(QStringLiteral("id"))},
                    {QStringLiteral("localPath"), trackPath}},
        QVariantMap{{QStringLiteral("id"), QStringLiteral("local_missing")},
                    {QStringLiteral("localPath"), missingPath}},
    };
    const auto issues = localcatalog::inspectPlaylistCleanup(rows);
    QCOMPARE(issues.size(), 2);
    QCOMPARE(issues.at(0).index, 1);
    QVERIFY(issues.at(0).duplicate);
    QVERIFY(!issues.at(0).missing);
    QCOMPARE(issues.at(1).index, 2);
    QVERIFY(issues.at(1).missing);
  }

  void backendLocalPlaybackSearchHomeLyricsAndExport() {
    QTemporaryDir dir;
    QVERIFY(dir.isValid());
    const QString flacPath = dir.path() + QStringLiteral("/Nebula.flac");
    QVERIFY(createAudioFixtureWithFfmpeg(flacPath));

    QFile lrc(dir.path() + QStringLiteral("/Nebula.lrc"));
    QVERIFY(lrc.open(QIODevice::WriteOnly));
    lrc.write("[00:00.00]Drift through neon\n[00:01.00]Silent starlight\n");
    lrc.close();

    Backend backend;
    QCOMPARE(backend.theme(), QStringLiteral("system"));
    QCOMPARE(backend.artworkAccent(), false);
    QCOMPARE(backend.startPage(), QStringLiteral("home"));

    backend.openLocalPaths({flacPath});
    QCOMPARE(backend.queue()->count(), 1);
    QCOMPARE(backend.current().value(QStringLiteral("title")).toString(), QStringLiteral("Starlight"));
    backend.fetchLyrics();
    QVERIFY(!backend.lyrics().isEmpty());
    QCOMPARE(backend.lyricsSource(), QStringLiteral("Local LRC"));
    QCOMPARE(backend.lyricLines().size(), 2);

    backend.search(QStringLiteral("Nadi"));
    QCOMPARE(backend.results()->count(), 1);
    backend.home();
    QVERIFY(!backend.sections().isEmpty());

    const QString playlistId = backend.createPlaylist(QStringLiteral("Evening"));
    QVERIFY(!playlistId.isEmpty());
    backend.addToPlaylist(playlistId, backend.current());
    backend.toggleLike(backend.current());
    QVERIFY(backend.liked());

    const QString smartId = backend.saveSmartPlaylist(
        {}, QStringLiteral("Liked Local"), {{QStringLiteral("likedOnly"), true}});
    QVERIFY(!smartId.isEmpty());
    QVERIFY(!backend.smartPlaylist(smartId).isEmpty());

    const QUrl exportUrl = QUrl::fromLocalFile(dir.path() + QStringLiteral("/library.json"));
    backend.exportLibrary(exportUrl);
    QFile exported(exportUrl.toLocalFile());
    QVERIFY(exported.open(QIODevice::ReadOnly));
    const QJsonObject exportedObj = QJsonDocument::fromJson(exported.readAll()).object();
    QCOMPARE(exportedObj.value(QStringLiteral("veyraMusic")).toInt(), 1);
  }

  void brandingUsesExpectedBridgeContract() {
    veyra::apps::VeyraAppBridge bridge(QDBusConnection::sessionBus());
    const QString enOrZh = bridge.appTitle(QStringLiteral("Music"), QStringLiteral("音乐"));
    QVERIFY(enOrZh == QStringLiteral("Music") || enOrZh == QStringLiteral("音乐") ||
            enOrZh == QStringLiteral("Veyra Music") || enOrZh == QStringLiteral("Veyra 音乐"));
  }

  void liveLocaleSwitchingTranslatesUiAndBackend() {
    DesktopTheme theme;
    Backend backend;
    const bool prevZh = i18n::isChinese();

    i18n::setChinese(true);
    QCOMPARE(i18n::tr(QStringLiteral("Listening sessions")), QStringLiteral("聆听会话"));
    QCOMPARE(i18n::format(QStringLiteral("%1 min"), {15}), QStringLiteral("15 分钟"));
    QCOMPARE(backend.sleepLabel(), QStringLiteral("关闭"));
    QCOMPARE(backend.audioDeviceName(), QStringLiteral("系统默认"));

    i18n::setChinese(false);
    QCOMPARE(i18n::tr(QStringLiteral("Listening sessions")), QStringLiteral("Listening sessions"));
    QCOMPARE(i18n::format(QStringLiteral("%1 min"), {15}), QStringLiteral("15 min"));
    QCOMPARE(backend.sleepLabel(), QStringLiteral("Off"));
    QCOMPARE(backend.audioDeviceName(), QStringLiteral("System default"));

    const QString kw = theme.searchKeywords(QStringLiteral("Listening sessions saved queues"));
    QVERIFY(kw.contains(QStringLiteral("Listening sessions")));
    QVERIFY(kw.contains(QStringLiteral("聆听")));
    QVERIFY(kw.contains(QStringLiteral("会话")));

    QCOMPARE(theme.translate(QStringLiteral("Close")),
             theme.isChinese() ? QStringLiteral("关闭") : QStringLiteral("Close"));
    QCOMPARE(theme.translateArgs(QStringLiteral("%1 s"), {5}),
             theme.isChinese() ? QStringLiteral("5 秒") : QStringLiteral("5 s"));

    QSignalSpy settingsSpy(&backend, &Backend::settingsChanged);
    QSignalSpy deviceSpy(&backend, &Backend::audioDevicesChanged);
    backend.refreshLocale();
    QCOMPARE(settingsSpy.count(), 1);
    QCOMPARE(deviceSpy.count(), 1);

    i18n::setChinese(prevZh);
  }

private:
  QTemporaryDir m_home;
};

QTEST_MAIN(TestVeyraMusic)
#include "test_veyra_music.moc"
