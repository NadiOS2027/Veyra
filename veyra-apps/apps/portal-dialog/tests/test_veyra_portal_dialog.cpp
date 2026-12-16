#include "portal_dialog_controller.hpp"

#include <QDir>
#include <QFile>
#include <QTemporaryDir>
#include <QTest>

using namespace veyra::portal_dialog;

class VeyraPortalDialogTest : public QObject {
    Q_OBJECT

private slots:
    void parsesLocalizedDesktopEntryAndResolvesLastChoice() {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());

        {
            QFile f(QDir(dir.path()).filePath(QStringLiteral("mpv.desktop")));
            QVERIFY(f.open(QIODevice::WriteOnly | QIODevice::Text));
            f.write(
                "[Desktop Entry]\n"
                "Type=Application\n"
                "Name=mpv Media Player\n"
                "Name[zh_CN]=mpv 媒体播放器\n"
                "Comment=Play movies and songs\n"
                "Comment[zh_CN]=播放视频与音频\n"
                "Icon=mpv\n"
                "\n"
                "[Desktop Action Fullscreen]\n"
                "Name=Wrong Section Name\n");
        }

        const DesktopAppInfo zhInfo = resolveDesktopAppInfo(
            QStringLiteral("mpv"), true, { dir.path() });
        QCOMPARE(zhInfo.id, QStringLiteral("mpv"));
        QCOMPARE(zhInfo.name, QStringLiteral("mpv 媒体播放器"));
        QCOMPARE(zhInfo.description, QStringLiteral("播放视频与音频"));
        QCOMPARE(zhInfo.iconName, QStringLiteral("mpv"));

        const DesktopAppInfo enInfo = resolveDesktopAppInfo(
            QStringLiteral("mpv"), false, { dir.path() });
        QCOMPARE(enInfo.name, QStringLiteral("mpv Media Player"));
        QCOMPARE(enInfo.description, QStringLiteral("Play movies and songs"));

        const DesktopAppInfo missingInfo = resolveDesktopAppInfo(
            QStringLiteral("unknown-player.desktop"), true, { dir.path() });
        QCOMPARE(missingInfo.id, QStringLiteral("unknown-player.desktop"));
        QCOMPARE(missingInfo.name, QStringLiteral("unknown-player"));
        QVERIFY(missingInfo.iconName.isEmpty());

        QVariantMap req;
        req.insert(QStringLiteral("filename"), QStringLiteral("clip.mp4"));
        req.insert(QStringLiteral("content_type"), QStringLiteral("video/mp4"));
        req.insert(QStringLiteral("choices"), QStringList{ QStringLiteral("vlc"), QStringLiteral("mpv") });
        req.insert(QStringLiteral("last_choice"), QStringLiteral("mpv"));

        PortalDialogController ctrl(QStringLiteral("app_chooser"), req, true, { dir.path() });
        QCOMPARE(ctrl.choices().size(), 2);
        QCOMPARE(ctrl.selectedId(), QStringLiteral("mpv"));
        QCOMPARE(ctrl.choices().at(1).toMap().value(QStringLiteral("name")).toString(),
                 QStringLiteral("mpv 媒体播放器"));
        QVERIFY(ctrl.subtitle().contains(QStringLiteral("clip.mp4")));
    }
};

QTEST_MAIN(VeyraPortalDialogTest)
#include "test_veyra_portal_dialog.moc"
