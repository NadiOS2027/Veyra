#include "app_init.hpp"
#include "app_list_model.hpp"
#include "catalog_parsers.hpp"
#include "store_controller.hpp"
#include "veyra_app_bridge.hpp"

#include <QBuffer>
#include <QCoreApplication>
#include <QQmlApplicationEngine>
#include <QQmlComponent>
#include <QQmlContext>
#include <QtTest>

using namespace nadi::play;

class TestNadiPlay : public QObject {
    Q_OBJECT

private slots:
    void parsesFlatpakAppStreamAndRemotes();
    void parsesLinyapsOutputsAndApi();
    void aggregatesDualSourceAppPreservingOffers();
    void filtersCatalogModelBySourceCategoryAndQuery();
    void parsesTaskProgressOutputs();
    void parsesAndPrioritizesNadiOptimizedZone();
    void loadsQmlModuleWithoutErrors();
};

void TestNadiPlay::parsesFlatpakAppStreamAndRemotes() {
    const QByteArray xmlData = R"(<?xml version="1.0" encoding="UTF-8"?>
<components version="0.8" origin="flatpak">
  <component type="runtime">
    <id>org.freedesktop.Platform</id>
    <name>Freedesktop Platform</name>
  </component>
  <component type="desktop-application">
    <id>com.tencent.WeChat.desktop</id>
    <name>WeChat</name>
    <name xml:lang="zh_CN">微信</name>
    <summary>Messaging and calling app</summary>
    <summary xml:lang="zh_CN">跨平台即时通讯工具</summary>
    <project_license>Proprietary</project_license>
    <description>
      <p>Connect with friends.</p>
      <ul><li>Voice</li><li>Moments</li></ul>
    </description>
    <description xml:lang="zh_CN">
      <p>微信桌面端支持聊天与文件传输。</p>
    </description>
    <developer><name>Tencent</name></developer>
    <icon type="remote" width="128">https://dl.flathub.org/wechat.png</icon>
    <icon type="stock">com.tencent.WeChat</icon>
    <url type="homepage">https://weixin.qq.com</url>
    <categories><category>Network</category><category>Chat</category></categories>
    <screenshots>
      <screenshot>
        <image type="thumbnail" width="752">https://dl.flathub.org/s1.png</image>
        <image type="source" width="1200">https://dl.flathub.org/s1_orig.png</image>
      </screenshot>
    </screenshots>
    <releases><release version="4.1.0" timestamp="1700000000"/></releases>
  </component>
</components>)";

    QBuffer buf;
    buf.setData(xmlData);
    QVERIFY(buf.open(QIODevice::ReadOnly));

    const auto entries = parseFlatpakAppStreamXml(&buf, QStringLiteral("flathub"), QString(), QStringLiteral("system"));
    QCOMPARE(entries.size(), 1);
    const auto& e = entries.first();
    QCOMPARE(e.appId, QStringLiteral("com.tencent.WeChat"));
    QCOMPARE(e.name, QStringLiteral("WeChat"));
    QCOMPARE(e.nameZh, QStringLiteral("微信"));
    QCOMPARE(e.summaryZh, QStringLiteral("跨平台即时通讯工具"));
    QVERIFY(e.description.contains(QStringLiteral("• Voice")));
    QCOMPARE(e.developer, QStringLiteral("Tencent"));
    QCOMPARE(e.latestVersion, QStringLiteral("4.1.0"));
    QCOMPARE(e.categories, QStringList { QStringLiteral("internet") });
    QCOMPARE(e.screenshots, QStringList { QStringLiteral("https://dl.flathub.org/s1.png") });
    QCOMPARE(e.iconSource, QStringLiteral("https://dl.flathub.org/wechat.png"));

    const auto inst = parseFlatpakInstalledOutput(QStringLiteral("com.tencent.WeChat\tWeChat\t4.0.9\tflathub\t450.2 MB\tstable\tsystem\n"));
    QCOMPARE(inst.size(), 1);
    QCOMPARE(inst.first().origin, QStringLiteral("flathub"));

    const auto upd = parseFlatpakUpdatesOutput(QStringLiteral("com.tencent.WeChat\tWeChat\t4.1.0\tflathub\tstable\n"));
    QCOMPARE(upd.size(), 1);
    QCOMPARE(upd.first().newVersion, QStringLiteral("4.1.0"));

    const auto rem = parseFlatpakRemotesOutput(QStringLiteral("flathub\tFlathub\thttps://dl.flathub.org/repo/\tsystem\naiextra\tAI Extra\thttps://example.com/repo\tsystem,no-enumerate\n"));
    QCOMPARE(rem.size(), 2);
    QCOMPARE(rem.at(0).name, QStringLiteral("flathub"));
    QCOMPARE(rem.at(1).scope, QStringLiteral("system"));
}

void TestNadiPlay::parsesLinyapsOutputsAndApi() {
    const QByteArray searchOut = R"({"message":"searching","percentage":50.0}
{"stable":[{"id":"com.tencent.wechat","kind":"app","module":"runtime","name":"WeChat Runtime","version":"4.0.0.1","size":1000},{"id":"com.tencent.wechat","kind":"app","module":"binary","name":"WeChat","version":"4.1.13.33","channel":"main","base":"org.deepin.base/25.2.2","runtime":"","size":791675173,"description":"WeChat desktop"}]}
)";
    const auto searched = parseLinyapsSearchNdjson(searchOut);
    QCOMPARE(searched.size(), 1);
    QCOMPARE(searched.first().moduleName, QStringLiteral("binary"));
    QCOMPARE(searched.first().version, QStringLiteral("4.1.13.33"));

    const QByteArray installedJson = R"([{"id":"com.tencent.wechat","kind":"app","module":"binary","name":"WeChat","version":"4.1.13.0","channel":"main","size":791675173}])";
    const auto installed = parseLinyapsInstalledJson(installedJson);
    QCOMPARE(installed.size(), 1);
    QCOMPARE(installed.first().version, QStringLiteral("4.1.13.0"));

    const QByteArray upgradableJson = R"([{"id":"com.tencent.wechat","version":"4.1.13.33"}])";
    const auto upgradable = parseLinyapsUpgradableJson(upgradableJson);
    QCOMPARE(upgradable.size(), 1);
    QCOMPARE(upgradable.first().version, QStringLiteral("4.1.13.33"));

    const QByteArray apiJson = R"({"code":200,"data":{"total":1,"records":[{"appId":"com.tencent.wechat","zhName":"微信","name":"WeChat","icon":"https://app-store-files.uniontech.com/icon/wechat.png","categoryName":"网络应用","installCount":5778,"devName":"tencent","version":"4.1.13.33","size":"791675173","repoName":"stable"}]}})";
    qint64 total = 0;
    const auto apiRecords = parseLinyapsStoreApiJson(apiJson, true, &total);
    QCOMPARE(total, qint64(1));
    QCOMPARE(apiRecords.size(), 1);
    QCOMPARE(apiRecords.first().zhName, QStringLiteral("微信"));
    QCOMPARE(apiRecords.first().installCount, qint64(5778));

    const auto repos = parseLinyapsReposOutput(QStringLiteral(
        "Default: stable\n"
        "Name    Url                                      Alias   Priority\n"
        "stable  https://mirror-repo-linglong.deepin.com  stable  0\n"));
    QCOMPARE(repos.size(), 1);
    QVERIFY(repos.first().isDefault);
}

void TestNadiPlay::aggregatesDualSourceAppPreservingOffers() {
    FlatpakAppStreamEntry fp;
    fp.appId = QStringLiteral("com.tencent.WeChat");
    fp.origin = QStringLiteral("flathub");
    fp.name = QStringLiteral("WeChat");
    fp.summary = QStringLiteral("Chat globally");
    fp.latestVersion = QStringLiteral("4.1.0");
    fp.categories = { QStringLiteral("internet") };
    fp.screenshots = { QStringLiteral("https://dl.flathub.org/s1.png") };

    LinyapsCatalogEntry ll;
    ll.appId = QStringLiteral("com.tencent.wechat");
    ll.repo = QStringLiteral("stable");
    ll.name = QStringLiteral("WeChat");
    ll.version = QStringLiteral("4.1.13.33");
    ll.moduleName = QStringLiteral("binary");
    ll.sizeBytes = 791675173;

    LinyapsCatalogEntry llInst = ll;
    llInst.version = QStringLiteral("4.1.13.0");

    LinyapsUpdateEntry llUpd;
    llUpd.appId = QStringLiteral("com.tencent.wechat");
    llUpd.version = QStringLiteral("4.1.13.33");

    LinyapsCatalogEntry llApi = ll;
    llApi.zhName = QStringLiteral("微信");
    llApi.iconUrl = QStringLiteral("https://app-store-files.uniontech.com/icon/wechat.png");
    llApi.categoryName = QStringLiteral("网络应用");
    llApi.installCount = 5778;
    llApi.isWelcome = true;

    const auto apps = aggregateCatalog(
        { fp },
        {},
        {},
        { ll },
        { llInst },
        { llUpd },
        { llApi });

    QCOMPARE(apps.size(), 1);
    const auto& app = apps.first();
    QCOMPARE(app.canonicalKey, QStringLiteral("com.tencent.wechat"));
    QCOMPARE(app.displayName(true), QStringLiteral("微信"));
    QVERIFY(app.hasFlatpak());
    QVERIFY(app.hasLinyaps());
    QVERIFY(app.isMultiSource());
    QVERIFY(app.isInstalled());
    QVERIFY(app.hasUpdate());
    QCOMPARE(app.offers.size(), 2);

    // Linyaps offer is installed & updatable, Flatpak offer is uninstalled
    int llIdx = -1;
    int fpIdx = -1;
    for (int i = 0; i < app.offers.size(); ++i) {
        if (app.offers.at(i).backend == QStringLiteral("linyaps"))
            llIdx = i;
        else
            fpIdx = i;
    }
    QVERIFY(llIdx >= 0 && fpIdx >= 0);
    QVERIFY(app.offers.at(llIdx).installed);
    QVERIFY(app.offers.at(llIdx).hasUpdate);
    QVERIFY(!app.offers.at(fpIdx).installed);
    QCOMPARE(app.preferredOfferIndex(true), llIdx);
}

void TestNadiPlay::filtersCatalogModelBySourceCategoryAndQuery() {
    StoreApp a1;
    a1.canonicalKey = QStringLiteral("com.tencent.wechat");
    a1.name = QStringLiteral("WeChat");
    a1.nameZh = QStringLiteral("微信");
    a1.categories = { QStringLiteral("internet") };
    a1.offers = {
        SourceOffer { .backend = QStringLiteral("flatpak"), .origin = QStringLiteral("flathub"), .appId = QStringLiteral("com.tencent.WeChat") },
        SourceOffer { .backend = QStringLiteral("linyaps"), .origin = QStringLiteral("stable"), .appId = QStringLiteral("com.tencent.wechat"), .installed = true },
    };

    StoreApp a2;
    a2.canonicalKey = QStringLiteral("org.gimp.gimp");
    a2.name = QStringLiteral("GIMP");
    a2.categories = { QStringLiteral("graphics") };
    a2.offers = {
        SourceOffer { .backend = QStringLiteral("flatpak"), .origin = QStringLiteral("flathub"), .appId = QStringLiteral("org.gimp.GIMP") },
    };

    AppListModel model;
    model.setApps({ a1, a2 });
    QCOMPARE(model.rowCount(), 2);

    model.setSourceFilter(QStringLiteral("dual"));
    QCOMPARE(model.rowCount(), 1);
    QCOMPARE(model.itemAt(0).value(QStringLiteral("canonicalKey")).toString(), QStringLiteral("com.tencent.wechat"));
    QCOMPARE(normalizeAppKey(QStringLiteral("com.qq.wemeet")), QStringLiteral("com.tencent.wemeet"));

    model.setSourceFilter(QStringLiteral("flatpak"));
    model.setCategoryFilter(QStringLiteral("graphics"));
    QCOMPARE(model.rowCount(), 1);
    QCOMPARE(model.itemAt(0).value(QStringLiteral("canonicalKey")).toString(), QStringLiteral("org.gimp.gimp"));

    model.setCategoryFilter(QStringLiteral("all"));
    model.setSearchQuery(QStringLiteral("微信"));
    QCOMPARE(model.rowCount(), 1);
}

void TestNadiPlay::parsesTaskProgressOutputs() {
    int pct = -1;
    QString status;
    QVERIFY(parseTaskProgressLine(QStringLiteral("linyaps"), QStringLiteral("{\"message\":\"pulling objects\",\"percentage\":42.6}"), pct, status));
    QCOMPARE(pct, 43);
    QCOMPARE(status, QStringLiteral("pulling objects"));

    QVERIFY(parseTaskProgressLine(QStringLiteral("flatpak"), QStringLiteral("Receiving delta parts: 78%"), pct, status));
    QCOMPARE(pct, 78);
}

void TestNadiPlay::parsesAndPrioritizesNadiOptimizedZone() {
    const QByteArray nadiXml = R"(<?xml version="1.0" encoding="UTF-8"?>
<components version="0.8" origin="flatpak">
  <component type="desktop-application">
    <id>com.qq.QQ.desktop</id>
    <name>QQ</name>
    <name xml:lang="zh_CN">QQ (Nadi 优化版)</name>
    <summary>Instant messaging</summary>
    <categories><category>Network</category><category>Chat</category></categories>
    <custom>
      <value key="X-Nadi-Optimized">true</value>
      <value key="X-Nadi-Tags">Wayland 原生;fcitx5 输入法;HiDPI 缩放</value>
      <value key="X-Nadi-Note">已默认注入 Wayland Ozone 与 fcitx5 v3 支持。</value>
    </custom>
    <releases><release version="3.2.40"/></releases>
  </component>
</components>)";

    QBuffer buf;
    buf.setData(nadiXml);
    QVERIFY(buf.open(QIODevice::ReadOnly));

    const auto nadiEntries = parseFlatpakAppStreamXml(&buf, QStringLiteral("nadi"), QString(), QStringLiteral("system"));
    QCOMPARE(nadiEntries.size(), 1);
    QVERIFY(nadiEntries.first().nadiOptimized);
    QCOMPARE(nadiEntries.first().nadiTags, QStringList({ QStringLiteral("Wayland 原生"), QStringLiteral("fcitx5 输入法"), QStringLiteral("HiDPI 缩放") }));
    QCOMPARE(nadiEntries.first().nadiNote, QStringLiteral("已默认注入 Wayland Ozone 与 fcitx5 v3 支持。"));

    // Competing Flathub + Linyaps + Nadi entries
    FlatpakAppStreamEntry fp;
    fp.appId = QStringLiteral("com.qq.QQ");
    fp.origin = QStringLiteral("flathub");
    fp.name = QStringLiteral("QQ");
    fp.latestVersion = QStringLiteral("3.2.36");

    LinyapsCatalogEntry ll;
    ll.appId = QStringLiteral("com.qq.QQ");
    ll.repo = QStringLiteral("stable");
    ll.name = QStringLiteral("QQ");
    ll.version = QStringLiteral("3.2.36");
    ll.moduleName = QStringLiteral("binary");

    const auto apps = aggregateCatalog(
        { fp, nadiEntries.first() },
        {},
        {},
        { ll },
        {},
        {},
        {});

    QCOMPARE(apps.size(), 1);
    const auto& app = apps.first();
    QVERIFY(app.isNadiOptimized());
    QCOMPARE(app.offers.size(), 3);

    const int prefIdx = app.preferredOfferIndex(true);
    QVERIFY(prefIdx >= 0);
    QCOMPARE(app.offers.at(prefIdx).origin, QStringLiteral("nadi"));
    QVERIFY(app.offers.at(prefIdx).nadiOptimized);
    QCOMPARE(app.offers.at(prefIdx).displayOriginLabel(), QStringLiteral("Nadi 优化"));

    AppListModel model;
    model.setApps(apps);
    model.setSourceFilter(QStringLiteral("nadi"));
    QCOMPARE(model.rowCount(), 1);
    QVERIFY(model.itemAt(0).value(QStringLiteral("nadiOptimized")).toBool());
}

void TestNadiPlay::loadsQmlModuleWithoutErrors() {
    veyra::apps::VeyraAppBridge bridge;
    StoreController controller;
    QQmlApplicationEngine engine;
    veyra::apps::addVeyraUiImportPath(engine, QStringLiteral(VEYRA_UI_SOURCE_DIR));
    engine.addImportPath(QStringLiteral(NADI_PLAY_QML_IMPORT_DIR));
    engine.rootContext()->setContextProperty(QStringLiteral("AppBridge"), &bridge);
    engine.rootContext()->setContextProperty(QStringLiteral("Store"), &controller);

    QQmlComponent comp(&engine, QUrl::fromLocalFile(QStringLiteral(NADI_PLAY_MAIN_QML)));
    if (comp.isError()) {
        for (const auto& err : comp.errors())
            qWarning().noquote() << err.toString();
    }
    QVERIFY2(!comp.isError(), "Nadi Play Main.qml failed to load");
}

QTEST_MAIN(TestNadiPlay)
#include "test_nadi_play.moc"
