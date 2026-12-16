#pragma once

#include <QUrl>

namespace artworkurl {

// Only local file URIs are valid in Veyra Music; strip query strings such as
// `?v=<mtime>` when exporting `mpris:artUrl` so external shells resolve the file directly.
inline QUrl forDesktop(const QUrl &url) {
  return url.isLocalFile() ? QUrl::fromLocalFile(url.toLocalFile()) : QUrl();
}

} // namespace artworkurl
