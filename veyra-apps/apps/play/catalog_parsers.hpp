#pragma once

#include "store_types.hpp"

#include <QByteArray>
#include <QIODevice>
#include <QString>
#include <QVector>

namespace nadi::play {

struct FlatpakAppStreamEntry {
    QString appId;
    QString origin;
    QString installation;
    QString name;
    QString nameZh;
    QString summary;
    QString summaryZh;
    QString description;
    QString descriptionZh;
    QString developer;
    QString license;
    QString homepage;
    QString bugtracker;
    QString iconSource;
    QString stockIconName;
    QString latestVersion;
    QStringList categories;
    QStringList keywords;
    QStringList screenshots;
    bool nadiOptimized = false;
    QStringList nadiTags;
    QString nadiNote;
};

struct FlatpakInstalledEntry {
    QString appId;
    QString name;
    QString version;
    QString origin;
    QString sizeText;
    QString branch;
    QString installation;
};

struct FlatpakUpdateEntry {
    QString appId;
    QString name;
    QString newVersion;
    QString origin;
    QString branch;
};

struct LinyapsCatalogEntry {
    QString appId;
    QString name;
    QString zhName;
    QString description;
    QString version;
    QString repo;
    QString channel;
    QString kind;
    QString moduleName;
    QString base;
    QString runtime;
    QString categoryName;
    QString iconUrl;
    QString devName;
    qint64 sizeBytes = 0;
    qint64 installCount = 0;
    bool isWelcome = false;
};

struct LinyapsUpdateEntry {
    QString appId;
    QString version;
};

QString normalizeAppKey(const QString& rawId);
QString canonicalCategoryForRaw(const QString& rawCategory);

QVector<FlatpakAppStreamEntry> parseFlatpakAppStreamXml(
    QIODevice* device,
    const QString& origin,
    const QString& appStreamDir,
    const QString& installation);

QVector<FlatpakInstalledEntry> parseFlatpakInstalledOutput(const QString& output);
QVector<FlatpakUpdateEntry> parseFlatpakUpdatesOutput(const QString& output);
QVector<StoreRepo> parseFlatpakRemotesOutput(const QString& output);

QVector<LinyapsCatalogEntry> parseLinyapsInstalledJson(const QByteArray& json);
QVector<LinyapsUpdateEntry> parseLinyapsUpgradableJson(const QByteArray& json);
QVector<LinyapsCatalogEntry> parseLinyapsSearchNdjson(const QByteArray& output);
QVector<LinyapsCatalogEntry> parseLinyapsStoreApiJson(const QByteArray& json, bool welcomeList = false, qint64* totalOut = nullptr);
QVector<StoreRepo> parseLinyapsReposOutput(const QString& output);

QVector<StoreApp> aggregateCatalog(
    const QVector<FlatpakAppStreamEntry>& flatpakCatalog,
    const QVector<FlatpakInstalledEntry>& flatpakInstalled,
    const QVector<FlatpakUpdateEntry>& flatpakUpdates,
    const QVector<LinyapsCatalogEntry>& linyapsCatalog,
    const QVector<LinyapsCatalogEntry>& linyapsInstalled,
    const QVector<LinyapsUpdateEntry>& linyapsUpdates,
    const QVector<LinyapsCatalogEntry>& linyapsApiRecords);

bool parseTaskProgressLine(
    const QString& backend,
    const QString& line,
    int& progressOut,
    QString& statusOut);

} // namespace nadi::play
