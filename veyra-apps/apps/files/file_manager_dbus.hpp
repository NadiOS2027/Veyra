#pragma once

#include "file_manager_controller.hpp"

#include <QDBusConnection>
#include <QObject>
#include <QString>
#include <QStringList>

namespace veyra::files {

/// Implements standard `org.freedesktop.FileManager1` at `/org/freedesktop/FileManager1`.
class FileManagerDBusAdaptor : public QObject {
    Q_OBJECT
    Q_CLASSINFO("D-Bus Interface", "org.freedesktop.FileManager1")

public:
    explicit FileManagerDBusAdaptor(FileManagerController* controller, QObject* parent = nullptr);

    bool registerOnBus(QDBusConnection bus = QDBusConnection::sessionBus());

public slots:
    Q_NOREPLY void ShowFolders(const QStringList& uris, const QString& startupId);
    Q_NOREPLY void ShowItems(const QStringList& uris, const QString& startupId);
    Q_NOREPLY void ShowItemProperties(const QStringList& uris, const QString& startupId);

private:
    static QString firstLocalPath(const QStringList& uris);
    FileManagerController* m_controller;
};

} // namespace veyra::files
