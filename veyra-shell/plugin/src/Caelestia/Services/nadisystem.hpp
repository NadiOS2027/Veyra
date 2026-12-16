// Modified for Veyra (2026-12-05): Out-of-process D-Bus bridge from veyra-shell to org.nadios.System1 (Nadi OS M3).
#pragma once

#include <qobject.h>
#include <qqmlintegration.h>
#include <qstring.h>
#include <qvariant.h>

namespace caelestia::shell::services {

class NadiSystem : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_SINGLETON

    Q_PROPERTY(bool available READ available NOTIFY availableChanged)
    Q_PROPERTY(QVariantMap state READ state NOTIFY stateChanged)
    Q_PROPERTY(QVariantList overrides READ overrides NOTIFY stateChanged)
    Q_PROPERTY(QVariantList generations READ generations NOTIFY stateChanged)
    Q_PROPERTY(int activeGeneration READ activeGeneration NOTIFY stateChanged)
    Q_PROPERTY(QVariantMap job READ job NOTIFY jobChanged)
    Q_PROPERTY(QVariantMap updateInfo READ updateInfo NOTIFY updateInfoChanged)
    Q_PROPERTY(bool checkingUpdates READ checkingUpdates NOTIFY checkingUpdatesChanged)
    Q_PROPERTY(bool busy READ busy NOTIFY jobChanged)
    Q_PROPERTY(QString lastError READ lastError NOTIFY lastErrorChanged)
    Q_PROPERTY(int revision READ revision NOTIFY stateChanged)

public:
    explicit NadiSystem(QObject* parent = nullptr);

    [[nodiscard]] bool available() const { return m_available; }
    [[nodiscard]] QVariantMap state() const { return m_state; }
    [[nodiscard]] QVariantList overrides() const { return m_overrides; }
    [[nodiscard]] QVariantList generations() const { return m_generations; }
    [[nodiscard]] int activeGeneration() const { return m_activeGeneration; }
    [[nodiscard]] QVariantMap job() const { return m_job; }
    [[nodiscard]] QVariantMap updateInfo() const { return m_updateInfo; }
    [[nodiscard]] bool checkingUpdates() const { return m_checkingUpdates; }
    [[nodiscard]] bool busy() const { return m_job.value(QStringLiteral("status")).toString() == QStringLiteral("running"); }
    [[nodiscard]] QString lastError() const { return m_lastError; }
    [[nodiscard]] int revision() const { return m_revision; }

    Q_INVOKABLE void refresh();
    Q_INVOKABLE bool isOverridden(const QString& key) const;
    Q_INVOKABLE QString overrideReason(const QString& key) const;
    Q_INVOKABLE QVariantMap validatePatch(const QVariantMap& patch) const;
    Q_INVOKABLE bool applyPatch(const QVariantMap& patch, const QString& mode = QStringLiteral("auto"));
    Q_INVOKABLE bool rebuild(const QString& mode = QStringLiteral("switch"));
    Q_INVOKABLE bool rollback(int generation = 0);
    Q_INVOKABLE void checkUpdates(const QString& channel = QString());
    Q_INVOKABLE bool upgradeSystem(const QString& channel = QString(), const QString& mode = QStringLiteral("boot"));

signals:
    void availableChanged();
    void stateChanged();
    void jobChanged();
    void updateInfoChanged();
    void checkingUpdatesChanged();
    void lastErrorChanged();
    void callFailed(const QString& error);

private slots:
    void onDbusStateChanged(const QString& stateJson);
    void onDbusJobUpdated(const QString& jobJson);
    void onDbusNameOwnerChanged(const QString& name, const QString& oldOwner, const QString& newOwner);

private:
    bool startDbusJob(const QString& method, const QVariantList& args);
    void applySnapshotMap(const QVariantMap& snapshot);
    void setAvailable(bool available);
    void setLastError(const QString& error);

    bool m_available = false;
    QVariantMap m_state;
    QVariantList m_overrides;
    QVariantList m_generations;
    int m_activeGeneration = 0;
    QVariantMap m_job;
    QVariantMap m_updateInfo;
    bool m_checkingUpdates = false;
    QString m_lastError;
    int m_revision = 0;
};

} // namespace caelestia::shell::services
