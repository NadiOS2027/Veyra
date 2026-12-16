#pragma once

#include <QObject>
#include <QQuickImageProvider>
#include <QString>
#include <QStringList>
#include <QVariantList>
#include <QVariantMap>

namespace veyra::portal_dialog {

/// QML image provider resolving XDG icon theme names and icon file paths.
class ThemeIconProvider final : public QQuickImageProvider {
public:
    ThemeIconProvider();

    QPixmap requestPixmap(const QString& id, QSize* size, const QSize& requestedSize) override;
};

struct DesktopAppInfo {
    QString id;
    QString name;
    QString description;
    QString iconName;
};

/// Parse `[Desktop Entry]` metadata from `.desktop` content (matching English/Chinese localization).
DesktopAppInfo parseDesktopEntryContent(
    const QString& desktopId,
    const QString& content,
    bool preferChinese);

/// Discover and resolve metadata for `desktopId` across XDG application directories.
DesktopAppInfo resolveDesktopAppInfo(
    const QString& desktopId,
    bool preferChinese,
    const QStringList& extraSearchDirs = {});

/// Controller exposing portal dialog metadata, resolved choices, and exit actions to QML.
class PortalDialogController final : public QObject {
    Q_OBJECT

    Q_PROPERTY(QString mode READ mode CONSTANT)
    Q_PROPERTY(QString title READ title CONSTANT)
    Q_PROPERTY(QString subtitle READ subtitle CONSTANT)
    Q_PROPERTY(QString body READ body CONSTANT)
    Q_PROPERTY(QString contentType READ contentType CONSTANT)
    Q_PROPERTY(QString filename READ filename CONSTANT)
    Q_PROPERTY(QVariantList choices READ choices CONSTANT)
    Q_PROPERTY(QString selectedId READ selectedId WRITE setSelectedId NOTIFY selectedIdChanged)

public:
    explicit PortalDialogController(
        QString mode,
        QVariantMap request,
        bool preferChinese,
        QStringList searchDirs = {},
        QObject* parent = nullptr);

    [[nodiscard]] QString mode() const { return m_mode; }
    [[nodiscard]] QString title() const { return m_title; }
    [[nodiscard]] QString subtitle() const { return m_subtitle; }
    [[nodiscard]] QString body() const { return m_body; }
    [[nodiscard]] QString contentType() const { return m_contentType; }
    [[nodiscard]] QString filename() const { return m_filename; }
    [[nodiscard]] QVariantList choices() const { return m_choices; }
    [[nodiscard]] QString selectedId() const { return m_selectedId; }

    void setSelectedId(const QString& id);

    Q_INVOKABLE void acceptChoice(const QString& id);
    Q_INVOKABLE void acceptConsent();
    Q_INVOKABLE void cancel();

signals:
    void selectedIdChanged();

private:
    QString m_mode;
    QString m_title;
    QString m_subtitle;
    QString m_body;
    QString m_contentType;
    QString m_filename;
    QVariantList m_choices;
    QString m_selectedId;
    bool m_decided = false;
};

} // namespace veyra::portal_dialog
