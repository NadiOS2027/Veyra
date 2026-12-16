// Modified for Veyra (2026-12-03): Keep shell internal layout cache under ~/.config/veyra/shell rather than ~/.config/caelestia (ADR-014).
#include "common.hpp"

#include <qstandardpaths.h>

namespace caelestia::shell::config {

using Qt::StringLiterals::operator""_s;

Q_LOGGING_CATEGORY(lcConfig, "veyra.shell.config", QtInfoMsg)

QString configDir() {
    return QStandardPaths::writableLocation(QStandardPaths::GenericConfigLocation) + u"/veyra/shell"_s;
}

QString monitorConfigDir() {
    return configDir() + u"/monitors"_s;
}

} // namespace caelestia::shell::config
