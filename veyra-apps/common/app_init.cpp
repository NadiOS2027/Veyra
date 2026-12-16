#include "app_init.hpp"

#include <QCoreApplication>
#include <QDir>

namespace veyra::apps {

void addVeyraUiImportPath(QQmlApplicationEngine& engine, const QString& explicitUiPath) {
    const QString envUiPath = qEnvironmentVariable("VEYRA_UI_IMPORT_PATH");
    if (!explicitUiPath.isEmpty()) {
        engine.addImportPath(explicitUiPath);
        return;
    }
    if (!envUiPath.isEmpty()) {
        engine.addImportPath(envUiPath);
        return;
    }
    const QString workspaceRoot = qEnvironmentVariable("VEYRA_WORKSPACE_DIR");
    if (!workspaceRoot.isEmpty()) {
        const QString workspaceUi = QDir(workspaceRoot).filePath(QStringLiteral("veyra-ui"));
        if (QDir(workspaceUi).exists()) {
            engine.addImportPath(workspaceUi);
            return;
        }
    }
    const QString siblingUi = QDir(QCoreApplication::applicationDirPath() + QStringLiteral("/../../veyra-ui")).canonicalPath();
    if (!siblingUi.isEmpty() && QDir(siblingUi).exists())
        engine.addImportPath(siblingUi);
}

} // namespace veyra::apps
