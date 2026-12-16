#pragma once

#include <QQmlApplicationEngine>
#include <QString>

namespace veyra::apps {

/// Register clean-room `Veyra.UI` QML import path cleanly across first-party utilities.
void addVeyraUiImportPath(QQmlApplicationEngine& engine, const QString& explicitUiPath = {});

} // namespace veyra::apps
