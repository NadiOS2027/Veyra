#pragma once

#include <qfilesystemwatcher.h>
#include <qhash.h>
#include <qobject.h>
#include <qqmlintegration.h>
#include <qstringlist.h>
#include <qtimer.h>

namespace caelestia::shell::models {

struct ParsedDesktopEntry {
    QString id;
    QString name;
    QString comment;
    QString genericName;
    QString icon;
    QString execString;
    QStringList command;
    QString workingDirectory;
    QString startupClass;
    QStringList categories;
    QStringList keywords;
    bool runInTerminal = false;
};

class DesktopAppEntry : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("DesktopAppEntry instances can only be retrieved from DesktopAppRegistry")

    Q_PROPERTY(QString id READ id CONSTANT)
    Q_PROPERTY(QString name READ name NOTIFY nameChanged)
    Q_PROPERTY(QString comment READ comment NOTIFY commentChanged)
    Q_PROPERTY(QString genericName READ genericName NOTIFY genericNameChanged)
    Q_PROPERTY(QString icon READ icon NOTIFY iconChanged)
    Q_PROPERTY(QString execString READ execString NOTIFY execStringChanged)
    Q_PROPERTY(QStringList command READ command NOTIFY commandChanged)
    Q_PROPERTY(QString workingDirectory READ workingDirectory NOTIFY workingDirectoryChanged)
    Q_PROPERTY(QString startupClass READ startupClass NOTIFY startupClassChanged)
    Q_PROPERTY(QStringList categories READ categories NOTIFY categoriesChanged)
    Q_PROPERTY(QStringList keywords READ keywords NOTIFY keywordsChanged)
    Q_PROPERTY(bool runInTerminal READ runInTerminal NOTIFY runInTerminalChanged)

public:
    explicit DesktopAppEntry(const ParsedDesktopEntry& data, QObject* parent = nullptr);

    [[nodiscard]] QString id() const;
    [[nodiscard]] QString name() const;
    [[nodiscard]] QString comment() const;
    [[nodiscard]] QString genericName() const;
    [[nodiscard]] QString icon() const;
    [[nodiscard]] QString execString() const;
    [[nodiscard]] QStringList command() const;
    [[nodiscard]] QString workingDirectory() const;
    [[nodiscard]] QString startupClass() const;
    [[nodiscard]] QStringList categories() const;
    [[nodiscard]] QStringList keywords() const;
    [[nodiscard]] bool runInTerminal() const;

    bool updateFrom(const ParsedDesktopEntry& data);

    Q_INVOKABLE void execute() const;

signals:
    void nameChanged();
    void commentChanged();
    void genericNameChanged();
    void iconChanged();
    void execStringChanged();
    void commandChanged();
    void workingDirectoryChanged();
    void startupClassChanged();
    void categoriesChanged();
    void keywordsChanged();
    void runInTerminalChanged();

private:
    const QString m_id;
    QString m_name;
    QString m_comment;
    QString m_genericName;
    QString m_icon;
    QString m_execString;
    QStringList m_command;
    QString m_workingDirectory;
    QString m_startupClass;
    QStringList m_categories;
    QStringList m_keywords;
    bool m_runInTerminal = false;
};

class DesktopAppRegistry : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_SINGLETON

    Q_PROPERTY(QObjectList entries READ entries NOTIFY entriesChanged)

public:
    explicit DesktopAppRegistry(QObject* parent = nullptr);

    [[nodiscard]] QObjectList entries() const;

    Q_INVOKABLE void refresh();
    Q_INVOKABLE [[nodiscard]] QObject* heuristicLookup(const QString& name) const;

signals:
    void entriesChanged();

private:
    QFileSystemWatcher* m_watcher;
    QTimer* m_rescanTimer;
    QHash<QString, DesktopAppEntry*> m_byId;
    QObjectList m_entries;

    void scheduleRescan();
    void rebuildWatchers();
    void scanNow();
};

} // namespace caelestia::shell::models
