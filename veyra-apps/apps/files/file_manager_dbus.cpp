#include "file_manager_dbus.hpp"

#include <QFileInfo>
#include <QUrl>

namespace veyra::files {

FileManagerDBusAdaptor::FileManagerDBusAdaptor(FileManagerController* controller, QObject* parent)
    : QObject(parent)
    , m_controller(controller) {}

bool FileManagerDBusAdaptor::registerOnBus(QDBusConnection bus) {
    if (!bus.isConnected())
        return false;
    bus.registerService(QStringLiteral("org.freedesktop.FileManager1"));
    return bus.registerObject(
        QStringLiteral("/org/freedesktop/FileManager1"),
        this,
        QDBusConnection::ExportAllSlots);
}

QString FileManagerDBusAdaptor::firstLocalPath(const QStringList& uris) {
    if (uris.isEmpty())
        return {};
    const QString first = uris.first().trimmed();
    if (first.startsWith(QLatin1String("file://")))
        return QUrl(first).toLocalFile();
    return first;
}

void FileManagerDBusAdaptor::ShowFolders(const QStringList& uris, const QString& /*startupId*/) {
    const QString target = firstLocalPath(uris);
    if (!target.isEmpty() && m_controller) {
        m_controller->navigateTo(target);
        emit m_controller->activationRequested();
    }
}

void FileManagerDBusAdaptor::ShowItems(const QStringList& uris, const QString& /*startupId*/) {
    const QString target = firstLocalPath(uris);
    if (!target.isEmpty() && m_controller) {
        m_controller->revealTarget(target);
    }
}

void FileManagerDBusAdaptor::ShowItemProperties(const QStringList& uris, const QString& /*startupId*/) {
    const QString target = firstLocalPath(uris);
    if (!target.isEmpty() && m_controller) {
        m_controller->revealTarget(target);
        emit m_controller->propertiesRequested(QFileInfo(target).absoluteFilePath());
    }
}

} // namespace veyra::files
