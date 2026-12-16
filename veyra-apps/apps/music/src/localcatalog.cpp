#include "localcatalog.h"

#include <QCryptographicHash>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QProcess>
#include <QSet>
#include <algorithm>
#include <cmath>
#include <set>

namespace localcatalog {

namespace {

const QStringList &artExtensions() {
  static const QStringList exts = {
      QStringLiteral(".gif"),  QStringLiteral(".webp"), QStringLiteral(".mp4"),
      QStringLiteral(".webm"), QStringLiteral(".jpg"),  QStringLiteral(".jpeg"),
      QStringLiteral(".png"),
  };
  return exts;
}

bool isMotionArtSuffix(const QString &suffixWithDot) {
  const auto lower = suffixWithDot.toLower();
  return lower == QLatin1String(".gif") || lower == QLatin1String(".webp") ||
         lower == QLatin1String(".mp4") || lower == QLatin1String(".webm");
}

int sampleDepth(const QJsonObject &stream) {
  const auto raw = stream.value(QLatin1String("bits_per_raw_sample"));
  bool ok = false;
  int depth = 0;
  if (raw.isString())
    depth = raw.toString().toInt(&ok);
  else if (raw.isDouble()) {
    depth = raw.toInt();
    ok = true;
  }
  if (ok && depth > 0 && depth <= 64)
    return depth;

  const auto codec = stream.value(QLatin1String("codec_name")).toString().toLower();
  static const QSet<QString> losslessCodecs = {
      QStringLiteral("flac"),      QStringLiteral("alac"),      QStringLiteral("wavpack"),
      QStringLiteral("pcm_s16le"), QStringLiteral("pcm_s24le"), QStringLiteral("pcm_s32le"),
      QStringLiteral("tta"),       QStringLiteral("ape"),
  };
  if (!losslessCodecs.contains(codec))
    return 0;

  const auto fmt = stream.value(QLatin1String("sample_fmt")).toString().toLower();
  if (fmt == QLatin1String("s16") || fmt == QLatin1String("s16p"))
    return 16;
  if (fmt == QLatin1String("s32") || fmt == QLatin1String("s32p") ||
      fmt == QLatin1String("fltp") || fmt == QLatin1String("flt"))
    return 32;
  if (fmt == QLatin1String("u8") || fmt == QLatin1String("u8p"))
    return 8;
  return 0;
}

int tagNumber(const QString &raw) {
  if (raw.isEmpty())
    return 1;
  bool ok = false;
  const int val = raw.split(QLatin1Char('/')).first().trimmed().toInt(&ok);
  if (!ok)
    return 1;
  return qBound(1, val, 9999);
}

QString fileStampNsSize(const QFileInfo &info) {
  const qint64 mtimeMs = info.lastModified().toMSecsSinceEpoch();
  return QStringLiteral("%1:%2").arg(mtimeMs * 1000000LL).arg(info.size());
}

QString localCover(const QFileInfo &audioFile,
                   QHash<QString, QHash<QString, QString>> &dirCache) {
  const QString parentDir = audioFile.absolutePath();
  if (!dirCache.contains(parentDir)) {
    QHash<QString, QString> matches;
    const QDir dir(parentDir);
    const auto entries = dir.entryInfoList(QDir::Files | QDir::Readable);
    for (const auto &entry : entries) {
      const QString lower = entry.fileName().toLower();
      bool isArt = false;
      for (const auto &ext : artExtensions()) {
        if (lower.endsWith(ext)) {
          isArt = true;
          break;
        }
      }
      if (!isArt)
        continue;
      const QString key = entry.fileName().toCaseFolded();
      if (!matches.contains(key) || entry.fileName() < matches.value(key))
        matches.insert(key, entry.absoluteFilePath());
    }
    dirCache.insert(parentDir, matches);
  }

  const auto &names = dirCache.value(parentDir);
  const QStringList stems = {audioFile.completeBaseName(), QStringLiteral("cover"),
                             QStringLiteral("folder"),     QStringLiteral("front"),
                             QStringLiteral("artwork")};
  for (const auto &stem : stems) {
    for (const auto &ext : artExtensions()) {
      const QString candidate = names.value((stem + ext).toCaseFolded());
      if (!candidate.isEmpty())
        return candidate;
    }
  }
  return {};
}

QString localStamp(const QFileInfo &audioInfo, const QString &coverPath) {
  QString stamp = fileStampNsSize(audioInfo);
  if (!coverPath.isEmpty()) {
    const QFileInfo coverInfo(coverPath);
    if (coverInfo.exists()) {
      stamp += QStringLiteral("|%1:%2").arg(coverInfo.fileName(), fileStampNsSize(coverInfo));
    }
  }
  return stamp;
}

qint64 directoryJpgBytes(const QDir &dir) {
  qint64 total = 0;
  const auto files = dir.entryInfoList({QStringLiteral("*.jpg")}, QDir::Files);
  for (const auto &f : files)
    total += f.size();
  return total;
}

struct CoverPoster {
  QString art;
  QString motion;
};

CoverPoster buildCoverPoster(const QString &coverPath, const QString &artDirectory) {
  if (coverPath.isEmpty() || artDirectory.isEmpty())
    return {};
  const QFileInfo coverInfo(coverPath);
  if (!coverInfo.isFile() || !coverInfo.isReadable() || coverInfo.size() > 128LL * 1024 * 1024)
    return {};

  QProcess probe;
  probe.start(QStringLiteral("ffprobe"),
              {QStringLiteral("-v"), QStringLiteral("error"),
               QStringLiteral("-protocol_whitelist"), QStringLiteral("file,crypto,data"),
               QStringLiteral("-select_streams"), QStringLiteral("v:0"),
               QStringLiteral("-show_entries"), QStringLiteral("stream=width,height"),
               QStringLiteral("-of"), QStringLiteral("json"), coverInfo.absoluteFilePath()});
  if (!probe.waitForFinished(5000)) {
    probe.kill();
    probe.waitForFinished(500);
    return {};
  }
  const auto probeOut = probe.readAllStandardOutput();
  if (probe.exitStatus() != QProcess::NormalExit || probe.exitCode() != 0 ||
      probeOut.size() >= 16384)
    return {};

  const auto doc = QJsonDocument::fromJson(probeOut);
  const auto streams = doc.object().value(QLatin1String("streams")).toArray();
  if (streams.isEmpty())
    return {};
  const auto st0 = streams.first().toObject();
  const int w = st0.value(QLatin1String("width")).toInt();
  const int h = st0.value(QLatin1String("height")).toInt();
  if (w <= 0 || w > 4096 || h <= 0 || h > 4096)
    return {};

  QDir dir(artDirectory);
  if (!dir.mkpath(QStringLiteral(".")))
    return {};

  const QByteArray identity =
      QCryptographicHash::hash(coverInfo.absoluteFilePath().toUtf8(), QCryptographicHash::Sha256)
          .toHex();
  const QString targetPath = dir.filePath(QStringLiteral("cover_%1.jpg").arg(QString::fromLatin1(identity)));
  const QString stampPath = dir.filePath(QStringLiteral("cover_%1.stamp").arg(QString::fromLatin1(identity)));
  const QString stamp = fileStampNsSize(coverInfo);

  QString existingStamp;
  if (QFile stampFile(stampPath); stampFile.open(QIODevice::ReadOnly))
    existingStamp = QString::fromUtf8(stampFile.readAll());

  if (!QFileInfo::exists(targetPath) || existingStamp != stamp) {
    if (!QFileInfo::exists(targetPath) && directoryJpgBytes(dir) >= 48LL * 1024 * 1024)
      return {};

    const QString tmpPath =
        dir.filePath(QStringLiteral("cover_%1.tmp.jpg").arg(QString::fromLatin1(identity)));
    QProcess extract;
    extract.start(
        QStringLiteral("ffmpeg"),
        {QStringLiteral("-nostdin"), QStringLiteral("-v"), QStringLiteral("error"),
         QStringLiteral("-threads"), QStringLiteral("1"), QStringLiteral("-protocol_whitelist"),
         QStringLiteral("file,crypto,data"), QStringLiteral("-i"), coverInfo.absoluteFilePath(),
         QStringLiteral("-map"), QStringLiteral("0:v:0"), QStringLiteral("-frames:v"),
         QStringLiteral("1"), QStringLiteral("-vf"),
         QStringLiteral("scale=512:512:force_original_aspect_ratio=decrease"),
         QStringLiteral("-threads"), QStringLiteral("1"), QStringLiteral("-q:v"), QStringLiteral("4"),
         QStringLiteral("-y"), tmpPath});
    if (!extract.waitForFinished(5000)) {
      extract.kill();
      extract.waitForFinished(500);
      QFile::remove(tmpPath);
      return {};
    }
    const QFileInfo tmpInfo(tmpPath);
    if (extract.exitStatus() != QProcess::NormalExit || extract.exitCode() != 0 ||
        !tmpInfo.isFile() || tmpInfo.size() > 262144) {
      QFile::remove(tmpPath);
      return {};
    }
    QFile::remove(targetPath);
    if (!QFile::rename(tmpPath, targetPath)) {
      QFile::remove(tmpPath);
      return {};
    }
    if (QFile marker(stampPath); marker.open(QIODevice::WriteOnly | QIODevice::Truncate)) {
      marker.write(stamp.toUtf8());
    }
  }

  CoverPoster out;
  out.art = QUrl::fromLocalFile(targetPath).toString() + QStringLiteral("?v=") + stamp;
  const QString suffixDot = QLatin1Char('.') + coverInfo.suffix();
  if (isMotionArtSuffix(suffixDot)) {
    out.motion = QUrl::fromLocalFile(coverInfo.absoluteFilePath()).toString() + QStringLiteral("?v=") + stamp;
  }
  return out;
}

QVariantMap lowerCaseTags(const QJsonObject &tagsObj) {
  QVariantMap out;
  for (auto it = tagsObj.constBegin(); it != tagsObj.constEnd(); ++it) {
    out.insert(it.key().toLower(), it.value().toVariant());
  }
  return out;
}

} // namespace

QStringList audioFileExtensions() {
  static const QStringList exts = {
      QStringLiteral(".mp3"),  QStringLiteral(".flac"), QStringLiteral(".ogg"),
      QStringLiteral(".opus"), QStringLiteral(".m4a"),  QStringLiteral(".aac"),
      QStringLiteral(".wav"),  QStringLiteral(".aiff"), QStringLiteral(".aif"),
      QStringLiteral(".wma"),
  };
  return exts;
}

bool isSupportedAudioFile(const QString &path) {
  const QString lower = QFileInfo(path).suffix().toLower();
  if (lower.isEmpty())
    return false;
  return audioFileExtensions().contains(QLatin1Char('.') + lower);
}

ScanResult scanFolders(const QStringList &folders, const QVariantMap &known) {
  ScanResult result;
  std::set<QString> seenFiles;
  QSet<QString> visitedDirs;
  QHash<QString, QHash<QString, QString>> dirCoverCache;
  int entryCounter = 0;
  qint64 payloadBytes = 0;

  std::function<void(const QString &, int)> scan = [&](const QString &directory, int depth) {
    if (result.limited)
      return;
    if (depth > 64) {
      result.limited = true;
      return;
    }
    const QFileInfo dirInfo(directory);
    if (!dirInfo.isDir() || !dirInfo.isReadable()) {
      ++result.failed;
      return;
    }
    const QString canonical = dirInfo.canonicalFilePath();
    if (canonical.isEmpty() || visitedDirs.contains(canonical))
      return;
    visitedDirs.insert(canonical);

    const QDir dir(canonical);
    const auto entries =
        dir.entryInfoList(QDir::Dirs | QDir::Files | QDir::NoDotAndDotDot | QDir::Readable);
    for (const auto &entry : entries) {
      ++entryCounter;
      if (entryCounter > 100000) {
        result.limited = true;
        return;
      }
      if (entry.isDir() && !entry.isSymLink()) {
        scan(entry.absoluteFilePath(), depth + 1);
      } else if (entry.isFile() && isSupportedAudioFile(entry.fileName())) {
        const QString resolved = entry.canonicalFilePath();
        if (resolved.isEmpty() || !seenFiles.insert(resolved).second)
          continue;
        const QFileInfo resolvedInfo(resolved);
        const QString cover = localCover(resolvedInfo, dirCoverCache);
        const QString stamp = localStamp(resolvedInfo, cover);
        if (known.value(resolved).toString() == stamp)
          continue;
        const qint64 pathBytes = resolved.toUtf8().size();
        if (result.files.size() >= 10000 || payloadBytes + pathBytes > 1048576) {
          result.limited = true;
          return;
        }
        result.files.append(resolved);
        payloadBytes += pathBytes;
      }
      if (result.limited)
        return;
    }
  };

  QStringList roots;
  const int folderLimit = qMin(64, int(folders.size()));
  for (int i = 0; i < folderLimit; ++i) {
    const QString rootPath = folders.at(i);
    scan(rootPath, 0);
    const QString resolvedRoot = QFileInfo(rootPath).canonicalFilePath();
    if (!resolvedRoot.isEmpty())
      roots.append(resolvedRoot);
  }

  if (result.failed == 0 && !result.limited) {
    for (auto it = known.cbegin(); it != known.cend(); ++it) {
      const QString &knownPath = it.key();
      bool underRoot = false;
      for (const auto &r : roots) {
        if (knownPath.startsWith(r + QLatin1Char('/'))) {
          underRoot = true;
          break;
        }
      }
      if (underRoot && seenFiles.find(knownPath) == seenFiles.end())
        result.missing.append(knownPath);
    }
  }

  QStringList dirs = visitedDirs.values();
  dirs.sort();
  if (dirs.size() > 4096)
    dirs = dirs.mid(0, 4096);

  QStringList filesList;
  filesList.reserve(int(seenFiles.size()));
  for (const auto &p : seenFiles)
    filesList.append(p);
  if (filesList.size() > 10000)
    filesList = filesList.mid(0, 10000);

  result.watchPaths = dirs + filesList;
  for (const auto &rawRoot : folders.mid(0, 64)) {
    if (!QFileInfo(rawRoot).isDir()) {
      QDir ancestor(QFileInfo(rawRoot).absolutePath());
      while (!ancestor.exists() && ancestor.absolutePath() != QLatin1String("/")) {
        if (!ancestor.cdUp())
          break;
      }
      if (ancestor.exists())
        result.watchPaths.append(ancestor.absolutePath());
    }
  }

  return result;
}

ProbeResult probeFiles(const QStringList &files, const QString &artDirectory) {
  ProbeResult result;
  QHash<QString, QHash<QString, QString>> dirCoverCache;
  static const QHash<QString, QString> gainTags = {
      {QStringLiteral("replaygain_track_gain"), QStringLiteral("replaygainTrackGain")},
      {QStringLiteral("replaygain_album_gain"), QStringLiteral("replaygainAlbumGain")},
      {QStringLiteral("r128_track_gain"), QStringLiteral("r128TrackGain")},
  };

  for (const auto &name : files) {
    const QFileInfo info(name);
    const QString resolved = info.canonicalFilePath();
    if (resolved.isEmpty() || !info.isFile() || !isSupportedAudioFile(resolved)) {
      result.failed.append(info.fileName());
      continue;
    }

    QProcess probe;
    probe.start(
        QStringLiteral("ffprobe"),
        {QStringLiteral("-v"), QStringLiteral("error"), QStringLiteral("-protocol_whitelist"),
         QStringLiteral("file,crypto,data"), QStringLiteral("-show_entries"),
         QStringLiteral(
             "format=duration:format_tags=title,artist,album,album_artist,albumartist,track,disc,"
             "date,year,genre,composer,replaygain_track_gain,replaygain_album_gain,"
             "r128_track_gain:stream=codec_type,codec_name,sample_rate,bit_rate,channels,"
             "bits_per_raw_sample,sample_fmt:stream_tags=genre,composer,replaygain_track_gain,"
             "replaygain_album_gain,r128_track_gain:stream_disposition=attached_pic"),
         QStringLiteral("-of"), QStringLiteral("json"), resolved});
    if (!probe.waitForFinished(5000)) {
      probe.kill();
      probe.waitForFinished(500);
      result.failed.append(info.fileName());
      continue;
    }
    const QByteArray stdoutBytes = probe.readAllStandardOutput();
    if (probe.exitStatus() != QProcess::NormalExit || probe.exitCode() != 0 ||
        stdoutBytes.size() > 262144) {
      result.failed.append(info.fileName());
      continue;
    }

    const QJsonObject root = QJsonDocument::fromJson(stdoutBytes).object();
    const QJsonArray streams = root.value(QLatin1String("streams")).toArray();
    QJsonObject audioStream;
    bool hasAudio = false;
    bool hasAttachedPic = false;
    for (const auto &sv : streams) {
      const auto sObj = sv.toObject();
      if (!hasAudio && sObj.value(QLatin1String("codec_type")).toString() == QLatin1String("audio")) {
        hasAudio = true;
        audioStream = sObj;
      }
      if (sObj.value(QLatin1String("disposition")).toObject().value(QLatin1String("attached_pic")).toInt() != 0) {
        hasAttachedPic = true;
      }
    }
    if (!hasAudio) {
      result.failed.append(info.fileName());
      continue;
    }

    const QJsonObject formatObj = root.value(QLatin1String("format")).toObject();
    QVariantMap tags = lowerCaseTags(audioStream.value(QLatin1String("tags")).toObject());
    const QVariantMap formatTags = lowerCaseTags(formatObj.value(QLatin1String("tags")).toObject());
    for (auto it = formatTags.constBegin(); it != formatTags.constEnd(); ++it)
      tags.insert(it.key(), it.value());

    QVariantMap gains;
    const QVariantMap streamTags = lowerCaseTags(audioStream.value(QLatin1String("tags")).toObject());
    for (auto it = gainTags.constBegin(); it != gainTags.constEnd(); ++it) {
      QString val = tags.value(it.key()).toString();
      if (val.isEmpty())
        val = streamTags.value(it.key()).toString();
      if (!val.isEmpty())
        gains.insert(it.value(), val.left(32));
    }

    double seconds = formatObj.value(QLatin1String("duration")).toString().toDouble();
    if (seconds == 0.0 && formatObj.value(QLatin1String("duration")).isDouble())
      seconds = formatObj.value(QLatin1String("duration")).toDouble();
    if (!std::isfinite(seconds) || seconds < 0.0 || seconds > 604800.0)
      seconds = 0.0;

    const QString identity =
        QStringLiteral("local_") +
        QString::fromLatin1(
            QCryptographicHash::hash(resolved.toUtf8(), QCryptographicHash::Sha256).toHex());
    const QFileInfo resolvedInfo(resolved);
    const QString coverPath = localCover(resolvedInfo, dirCoverCache);
    CoverPoster poster = buildCoverPoster(coverPath, artDirectory);

    if (poster.art.isEmpty() && !artDirectory.isEmpty() && hasAttachedPic) {
      QDir artDir(artDirectory);
      if (artDir.mkpath(QStringLiteral("."))) {
        const QString target = artDir.filePath(identity + QStringLiteral(".jpg"));
        if (QFileInfo::exists(target) || directoryJpgBytes(artDir) < 48LL * 1024 * 1024) {
          QProcess extract;
          extract.start(
              QStringLiteral("ffmpeg"),
              {QStringLiteral("-nostdin"), QStringLiteral("-v"), QStringLiteral("error"),
               QStringLiteral("-threads"), QStringLiteral("1"),
               QStringLiteral("-protocol_whitelist"), QStringLiteral("file,crypto,data"),
               QStringLiteral("-i"), resolved, QStringLiteral("-map"), QStringLiteral("0:v:0"),
               QStringLiteral("-frames:v"), QStringLiteral("1"), QStringLiteral("-vf"),
               QStringLiteral("scale=512:512:force_original_aspect_ratio=decrease"),
               QStringLiteral("-threads"), QStringLiteral("1"), QStringLiteral("-q:v"),
               QStringLiteral("4"), QStringLiteral("-y"), target});
          if (extract.waitForFinished(5000) && extract.exitStatus() == QProcess::NormalExit &&
              extract.exitCode() == 0 && QFileInfo::exists(target) &&
              QFileInfo(target).size() <= 262144) {
            poster.art = QUrl::fromLocalFile(target).toString() + QStringLiteral("?v=") +
                         QString::number(resolvedInfo.lastModified().toMSecsSinceEpoch() * 1000000LL);
          } else {
            QFile::remove(target);
          }
        }
      }
    }

    const int roundSec = qRound(seconds);
    const QString durText = roundSec > 0
                                ? QStringLiteral("%1:%2")
                                      .arg(roundSec / 60)
                                      .arg(roundSec % 60, 2, 10, QLatin1Char('0'))
                                : QString();
    QString title = tags.value(QStringLiteral("title")).toString().left(512);
    if (title.isEmpty())
      title = resolvedInfo.completeBaseName().left(512);
    QString year = tags.value(QStringLiteral("date")).toString();
    if (year.isEmpty())
      year = tags.value(QStringLiteral("year")).toString();

    QVariantMap item{
        {QStringLiteral("id"), identity},
        {QStringLiteral("kind"), QStringLiteral("song")},
        {QStringLiteral("source"), QStringLiteral("local")},
        {QStringLiteral("localPath"), resolved},
        {QStringLiteral("localStamp"), localStamp(resolvedInfo, coverPath)},
        {QStringLiteral("title"), title},
        {QStringLiteral("artist"), tags.value(QStringLiteral("artist")).toString().left(512)},
        {QStringLiteral("album"), tags.value(QStringLiteral("album")).toString().left(512)},
        {QStringLiteral("albumArtist"),
         (!tags.value(QStringLiteral("album_artist")).toString().isEmpty()
              ? tags.value(QStringLiteral("album_artist")).toString()
              : tags.value(QStringLiteral("albumartist")).toString())
             .left(512)},
        {QStringLiteral("trackNumber"), tagNumber(tags.value(QStringLiteral("track")).toString())},
        {QStringLiteral("discNumber"), tagNumber(tags.value(QStringLiteral("disc")).toString())},
        {QStringLiteral("year"), year.left(4)},
        {QStringLiteral("seconds"), roundSec},
        {QStringLiteral("duration"), durText},
        {QStringLiteral("art"), poster.art},
        {QStringLiteral("motionArt"), poster.motion},
        {QStringLiteral("codec"), audioStream.value(QLatin1String("codec_name")).toString().toUpper()},
        {QStringLiteral("sampleRate"),
         audioStream.value(QLatin1String("sample_rate")).toString().toInt()},
        {QStringLiteral("bitrate"), audioStream.value(QLatin1String("bit_rate")).toString().toInt()},
        {QStringLiteral("channels"), audioStream.value(QLatin1String("channels")).toInt()},
        {QStringLiteral("bitDepth"), sampleDepth(audioStream)},
        {QStringLiteral("genre"), tags.value(QStringLiteral("genre")).toString().left(120)},
        {QStringLiteral("composer"), tags.value(QStringLiteral("composer")).toString().left(512)},
        {QStringLiteral("available"), true},
    };
    for (auto gi = gains.constBegin(); gi != gains.constEnd(); ++gi)
      item.insert(gi.key(), gi.value());
    result.items.append(item);
  }

  return result;
}

QString chooseArtworkCover(const QString &path, const QString &artDirectory) {
  const QFileInfo info(path);
  const QString resolved = info.canonicalFilePath();
  if (resolved.isEmpty() || !info.isFile() || !info.isReadable())
    return {};
  const QString suffixDot = QLatin1Char('.') + info.suffix().toLower();
  if (!isMotionArtSuffix(suffixDot))
    return {};
  const CoverPoster poster = buildCoverPoster(resolved, artDirectory);
  if (poster.art.isEmpty() && poster.motion.isEmpty())
    return {};
  return !poster.motion.isEmpty() ? poster.motion
                                  : QUrl::fromLocalFile(resolved).toString();
}

QList<CleanupIssue> inspectPlaylistCleanup(const QVariantList &rows) {
  QList<CleanupIssue> issues;
  QSet<QString> seen;
  for (int i = 0; i < rows.size(); ++i) {
    const auto row = rows.at(i).toMap();
    const QString path = row.value(QLatin1String("localPath")).toString();
    bool missing = false;
    QString key;
    if (!path.isEmpty()) {
      const QFileInfo info(path);
      const QString canonical = info.canonicalFilePath();
      missing = canonical.isEmpty() || !info.isFile();
      key = QStringLiteral("file:") + (canonical.isEmpty() ? path : canonical);
    } else {
      missing = true;
      key = QStringLiteral("missing:") + row.value(QLatin1String("id"), QString::number(i)).toString();
    }
    const bool duplicate = seen.contains(key);
    seen.insert(key);
    if (missing || duplicate)
      issues.append({i, duplicate, missing});
  }
  return issues;
}

} // namespace localcatalog
