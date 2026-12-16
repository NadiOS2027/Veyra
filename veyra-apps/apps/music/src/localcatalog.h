#pragma once

#include <QString>
#include <QStringList>
#include <QVariantList>
#include <QVariantMap>

namespace localcatalog {

struct ScanResult {
  QStringList files;
  QStringList missing;
  QStringList watchPaths;
  int failed = 0;
  bool limited = false;
};

struct ProbeResult {
  QVariantList items;
  QStringList failed;
};

struct CleanupIssue {
  int index = -1;
  bool duplicate = false;
  bool missing = false;
};

bool isSupportedAudioFile(const QString &path);
QStringList audioFileExtensions();

/// Recursively scan `folders` for local audio files newer or changed relative to `known`
/// (`localPath -> localStamp`), while collecting filesystem watch paths and missing paths.
ScanResult scanFolders(const QStringList &folders, const QVariantMap &known);

/// Probe local audio files with `ffprobe` and extract bounded sidecar/embedded cover art
/// into `artDirectory` using `ffmpeg`.
ProbeResult probeFiles(const QStringList &files, const QString &artDirectory);

/// Validate and copy/register a local animated or static cover file chosen by the user.
QString chooseArtworkCover(const QString &path, const QString &artDirectory);

/// Inspect playlist rows for duplicate local file paths or missing/unreadable files.
QList<CleanupIssue> inspectPlaylistCleanup(const QVariantList &rows);

} // namespace localcatalog
