#include "backend.h"
#include "desktoptheme.h"
#include "freedmemory.h"
#include "motionbackdrop.h"
#include "mpris.h"
#include "roundedart.h"
#include "rowselection.h"
#include "windowresources.h"

#include <QCache>
#include <QDir>
#include <QFile>
#include <QFontDatabase>
#include <QGuiApplication>
#include <QLocalServer>
#include <QLocalSocket>
#include <QMutex>
#include <QMutexLocker>
#include <QPainter>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQuickImageProvider>
#include <QQuickStyle>
#include <QQuickWindow>
#include <QSvgRenderer>
#include <QTimer>
#include <cstdio>
#include <optional>
#include <unistd.h>

class Symbols : public QQuickImageProvider {
public:
  Symbols() : QQuickImageProvider(QQuickImageProvider::Image) {}
  QImage requestImage(const QString &id, QSize *size,
                      const QSize &requested) override {
    const auto parts = id.split('/');
    QString name = parts.value(0);
    if (name.contains(QStringLiteral("..")))
      return {};
    QSize s = !requested.isEmpty() ? requested : QSize(24, 24);
    s = s.boundedTo(QSize(256, 256));
    const int points = parts.value(1).toInt();
    if (points > 0 && points <= 22)
      name += QStringLiteral("_20");
    else if (points > 32)
      name += QStringLiteral("_40");
    QMutexLocker lock(&m_mutex);
    const QString key =
        name + QLatin1Char(':') + QString::number(s.width()) + QLatin1Char('x') + QString::number(s.height());
    QImage img;
    if (const auto *mask = m_masks.object(key)) {
      img = *mask;
    } else {
      QFile f(QStringLiteral(":/assets/icons/") + name + QStringLiteral(".svg"));
      if (!f.open(QIODevice::ReadOnly)) {
        f.setFileName(QStringLiteral(":/assets/icons/") + parts.value(0) + QStringLiteral(".svg"));
        if (!f.open(QIODevice::ReadOnly))
          return {};
      }
      QSvgRenderer svg(f.readAll());
      img = QImage(s, QImage::Format_ARGB32_Premultiplied);
      img.fill(Qt::transparent);
      QPainter painter(&img);
      svg.render(&painter);
      painter.end();
      m_masks.insert(key, new QImage(img), int(img.sizeInBytes()));
    }
    QPainter p(&img);
    p.setCompositionMode(QPainter::CompositionMode_SourceIn);
    p.fillRect(img.rect(), QColor(QLatin1Char('#') + parts.value(2, QStringLiteral("ffffff"))));
    p.end();
    if (size)
      *size = s;
    return img;
  }

private:
  QCache<QString, QImage> m_masks{512 * 1024};
  QMutex m_mutex;
};

namespace {

QStringList collectLocalArgs(const QStringList &args) {
  QStringList paths;
  for (int i = 1; i < args.size(); ++i) {
    const QString &arg = args.at(i);
    if (arg == QStringLiteral("--smoke-local") || arg == QStringLiteral("--screenshot")) {
      ++i; // Skip option value
      continue;
    }
    if (arg.startsWith(QLatin1Char('-')))
      continue;
    paths.append(arg);
  }
  return paths;
}

void applyDesktopFont(QGuiApplication &app, const DesktopTheme &theme) {
  QString family = theme.fontFamily().trimmed();
  if (family.isEmpty()) {
    family = QFontDatabase::families().contains(QStringLiteral("Google Sans Flex"))
                 ? QStringLiteral("Google Sans Flex")
                 : QStringLiteral("Noto Sans");
  }
  QFont font(family);
  font.setPixelSize(14);
  app.setFont(font);
}

} // namespace

int main(int argc, char **argv) {
  if (!qEnvironmentVariableIsSet("QT_FFMPEG_DECODING_HW_DEVICE_TYPES"))
    qputenv("QT_FFMPEG_DECODING_HW_DEVICE_TYPES", ",");
  if (!qEnvironmentVariableIsSet("QT_FFMPEG_ENCODING_HW_DEVICE_TYPES"))
    qputenv("QT_FFMPEG_ENCODING_HW_DEVICE_TYPES", ",");
  if (!qEnvironmentVariableIsSet("QSG_ATLAS_WIDTH"))
    qputenv("QSG_ATLAS_WIDTH", "1024");
  if (!qEnvironmentVariableIsSet("QSG_ATLAS_HEIGHT"))
    qputenv("QSG_ATLAS_HEIGHT", "1024");

  QGuiApplication app(argc, argv);
  app.setApplicationName(QStringLiteral("veyra-music"));
  app.setOrganizationName(QStringLiteral("Veyra"));
  app.setApplicationVersion(QStringLiteral(VEYRA_APP_VERSION));
  app.setDesktopFileName(QStringLiteral("org.veyra.Music"));

  const QStringList args = app.arguments();
  if (args.contains(QStringLiteral("--version"))) {
    std::fprintf(stdout, "Veyra Music " VEYRA_APP_VERSION "\n");
    return 0;
  }

  const QString socketName = QStringLiteral("veyra-music-") + QString::number(getuid());
  const QStringList initialLocalArgs = collectLocalArgs(args);

  QLocalSocket peer;
  peer.connectToServer(socketName);
  if (!args.contains(QStringLiteral("--isolated")) && peer.waitForConnected(120)) {
    QByteArray payload;
    if (args.contains(QStringLiteral("--mini"))) {
      payload = QByteArrayLiteral("--mini");
    } else if (!initialLocalArgs.isEmpty()) {
      payload = initialLocalArgs.join(QLatin1Char('\n')).toUtf8();
    } else {
      payload = QByteArrayLiteral("raise");
    }
    peer.write(payload);
    peer.flush();
    peer.waitForBytesWritten(150);
    return 0;
  }

  QLocalServer server;
  if (!args.contains(QStringLiteral("--isolated"))) {
    QLocalServer::removeServer(socketName);
    server.setSocketOptions(QLocalServer::UserAccessOption);
    server.listen(socketName);
  }

  QQuickStyle::setStyle(QStringLiteral("Basic"));

  DesktopTheme desktopTheme;
  app.setApplicationDisplayName(desktopTheme.appTitle());
  applyDesktopFont(app, desktopTheme);
  QObject::connect(&desktopTheme, &DesktopTheme::changed, &app, [&] {
    app.setApplicationDisplayName(desktopTheme.appTitle());
    applyDesktopFont(app, desktopTheme);
  });

  qmlRegisterType<RowSelection>("VeyraMusic.Native", 1, 0, "RowSelection");
  qmlRegisterType<RoundedArt>("VeyraMusic.Native", 1, 0, "RoundedArt");
  qmlRegisterType<MotionBackdrop>("VeyraMusic.Native", 1, 0, "MotionBackdrop");
  MotionArtwork motionArtwork;
  qmlRegisterUncreatableType<MotionArtwork>(
      "VeyraMusic.Native", 1, 0, "MotionArtwork",
      QStringLiteral("Shared current artwork"));

  std::optional<Backend> backendStorage;
  WindowResources windowResources;
  QQmlApplicationEngine engine;

  Backend &backend = backendStorage.emplace();
  if (args.contains(QStringLiteral("--isolated")))
    backend.setOnboarded(true);

  QObject::connect(&desktopTheme, &DesktopTheme::changed, &backend, &Backend::refreshLocale);

  QObject::connect(&backend, &Backend::artworkCacheCleared, &app,
                   [] { RoundedArt::clearCaches(); });

  if (!args.contains(QStringLiteral("--isolated")))
    registerMpris(&backend);

  engine.rootContext()->setContextProperty(QStringLiteral("windowResources"), &windowResources);
  engine.addImageProvider(QStringLiteral("symbols"), new Symbols);
  engine.rootContext()->setContextProperty(QStringLiteral("app"), &backend);
  engine.rootContext()->setContextProperty(QStringLiteral("motionArtwork"), &motionArtwork);
  engine.rootContext()->setContextProperty(QStringLiteral("desktopTheme"), &desktopTheme);

  QObject::connect(
      &engine, &QQmlApplicationEngine::objectCreationFailed, &app,
      [] { QCoreApplication::exit(1); }, Qt::QueuedConnection);
  engine.load(QUrl(QStringLiteral("qrc:/qml/Main.qml")));
  if (engine.rootObjects().isEmpty())
    return 1;

  auto *window = qobject_cast<QQuickWindow *>(engine.rootObjects().first());

  QMetaObject::Connection startupSettled;
  startupSettled = QObject::connect(window, &QQuickWindow::frameSwapped, &app, [&startupSettled] {
    QObject::disconnect(startupSettled);
    returnFreedMemory();
  }, Qt::QueuedConnection);

  QObject::connect(&app, &QGuiApplication::applicationStateChanged, &app,
                   [](Qt::ApplicationState state) {
                     if (state != Qt::ApplicationActive)
                       returnFreedMemory();
                   });

  QObject::connect(&backend, &Backend::raiseRequested, window, [window] {
    QMetaObject::invokeMethod(window, "restorePlayer");
    window->raise();
    window->requestActivate();
  });

  if (args.contains(QStringLiteral("--mini"))) {
    QTimer::singleShot(0, window,
                       [window] { QMetaObject::invokeMethod(window, "openMiniPlayer"); });
  }

  QObject::connect(&server, &QLocalServer::newConnection, &app, [&] {
    auto *socket = server.nextPendingConnection();
    QObject::connect(socket, &QLocalSocket::readyRead, &backend, [&, socket] {
      const QString payload = QString::fromUtf8(socket->readAll());
      if (payload == QStringLiteral("--mini")) {
        QMetaObject::invokeMethod(window, "openMiniPlayer");
      } else {
        if (payload != QStringLiteral("raise")) {
          const QStringList paths = payload.split(QLatin1Char('\n'), Qt::SkipEmptyParts);
          if (!paths.isEmpty())
            backend.openLocalPaths(paths);
        }
        emit backend.raiseRequested();
      }
      socket->disconnectFromServer();
    });
    QObject::connect(socket, &QLocalSocket::disconnected, socket, &QObject::deleteLater);
  });

  if (args.contains(QStringLiteral("--smoke-local"))) {
    const int i = args.indexOf(QStringLiteral("--smoke-local"));
    if (i + 1 < args.size())
      backend.localTestSource(QUrl::fromLocalFile(args[i + 1]));
    QTimer::singleShot(4000, &app, [&] {
      const bool ok = backend.playing() && backend.position() > 500;
      qInfo() << "LOCAL_PLAYBACK" << ok << backend.position();
      app.exit(ok ? 0 : 2);
    });
  } else if (!initialLocalArgs.isEmpty()) {
    QTimer::singleShot(0, &backend,
                       [&backend, initialLocalArgs] { backend.openLocalPaths(initialLocalArgs); });
  } else {
    QTimer::singleShot(0, &backend, &Backend::openStartPage);
  }

  if (args.contains(QStringLiteral("--screenshot"))) {
    const int i = args.indexOf(QStringLiteral("--screenshot"));
    const QString path = args.value(i + 1);
    QTimer::singleShot(2500, &app, [window, path] { window->grabWindow().save(path); });
    QTimer::singleShot(3000, &app, &QCoreApplication::quit);
  }

  return app.exec();
}
