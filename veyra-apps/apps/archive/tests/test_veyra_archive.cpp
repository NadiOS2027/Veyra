#include "archive_controller.hpp"
#include "archive_model.hpp"

#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QtTest>

using namespace veyra::archive;

namespace {

void writeFile(const QString& path, const QByteArray& content) {
    QDir().mkpath(QFileInfo(path).absolutePath());
    QFile f(path);
    QVERIFY2(f.open(QIODevice::WriteOnly), qPrintable(path));
    f.write(content);
    f.close();
}

} // namespace

class TestVeyraArchive : public QObject {
    Q_OBJECT

private slots:
    void formatDetectionAndStemNames();
    void parsersHandleAllBackendOutputs();
    void modelBuildsVirtualTreeAndFilters();
    void roundTripZip7zTarZstAndSmartExtract();
};

void TestVeyraArchive::formatDetectionAndStemNames() {
    QVERIFY(ArchiveController::isArchiveFile(QStringLiteral("/tmp/demo.zip")));
    QVERIFY(ArchiveController::isArchiveFile(QStringLiteral("/tmp/demo.7z")));
    QVERIFY(ArchiveController::isArchiveFile(QStringLiteral("/tmp/demo.rar")));
    QVERIFY(ArchiveController::isArchiveFile(QStringLiteral("/tmp/demo.tar.zst")));
    QVERIFY(ArchiveController::isArchiveFile(QStringLiteral("/tmp/demo.tar.gz")));
    QVERIFY(!ArchiveController::isArchiveFile(QStringLiteral("/tmp/readme.txt")));
    QVERIFY(!ArchiveController::isArchiveFile(QStringLiteral("/tmp/.zip")));

    QCOMPARE(ArchiveController::archiveStemName(QStringLiteral("/tmp/project.tar.gz")), QStringLiteral("project"));
    QCOMPARE(ArchiveController::archiveStemName(QStringLiteral("/tmp/project.tar.zst")), QStringLiteral("project"));
    QCOMPARE(ArchiveController::archiveStemName(QStringLiteral("/tmp/release-1.0.7z")), QStringLiteral("release-1.0"));
    QCOMPARE(ArchiveController::archiveStemName(QStringLiteral("/tmp/notes.rar")), QStringLiteral("notes"));

    QVERIFY(ArchiveController::detectArchiveKind(QStringLiteral("/tmp/a.tar.zst")) == ArchiveKind::Tar);
    QVERIFY(ArchiveController::detectArchiveKind(QStringLiteral("/tmp/a.tgz")) == ArchiveKind::Tar);
    QVERIFY(ArchiveController::detectArchiveKind(QStringLiteral("/tmp/a.rar")) == ArchiveKind::Rar);
    QVERIFY(ArchiveController::detectArchiveKind(QStringLiteral("/tmp/a.zst")) == ArchiveKind::SingleZstd);
    QVERIFY(ArchiveController::detectArchiveKind(QStringLiteral("/tmp/a.zip")) == ArchiveKind::SevenZip);

    QVERIFY(ArchiveController::isWritableArchivePath(QStringLiteral("/tmp/a.zip")));
    QVERIFY(ArchiveController::isWritableArchivePath(QStringLiteral("/tmp/a.7z")));
    QVERIFY(!ArchiveController::isWritableArchivePath(QStringLiteral("/tmp/a.tar.gz")));
}

void TestVeyraArchive::parsersHandleAllBackendOutputs() {
    const QString sltSample = QStringLiteral(
        "Path = docs\n"
        "Folder = +\n"
        "Size = 0\n"
        "Packed Size = 0\n"
        "Modified = 2026-12-10 10:00:00\n"
        "Encrypted = -\n"
        "\n"
        "Path = docs/secret file.txt\n"
        "Folder = -\n"
        "Size = 2048\n"
        "Packed Size = 512\n"
        "Modified = 2026-12-10 10:05:12.123\n"
        "Encrypted = +\n"
        "Method = AES-256 Deflate\n");
    bool encrypted = false;
    const QVector<ArchiveEntry> sltEntries = ArchiveController::parse7zSltOutput(sltSample, &encrypted);
    QCOMPARE(sltEntries.size(), 2);
    QVERIFY(sltEntries.at(0).isDir);
    QVERIFY(!sltEntries.at(1).isDir);
    QCOMPARE(sltEntries.at(1).path, QStringLiteral("docs/secret file.txt"));
    QCOMPARE(sltEntries.at(1).size, qint64(2048));
    QCOMPARE(sltEntries.at(1).packedSize, qint64(512));
    QCOMPARE(sltEntries.at(1).modifiedText, QStringLiteral("2026-12-10 10:05"));
    QVERIFY(encrypted);

    const QString tarSample = QStringLiteral(
        "drwxr-xr-x  0 edfork users       0 Dec 10 12:34 app/\n"
        "-rw-r--r--  0 edfork users    4096 Dec 10 12:35 app/hello world.txt\n");
    const QVector<ArchiveEntry> tarEntries = ArchiveController::parseBsdtarListOutput(tarSample);
    QCOMPARE(tarEntries.size(), 2);
    QVERIFY(tarEntries.at(0).isDir);
    QCOMPARE(tarEntries.at(1).path, QStringLiteral("app/hello world.txt"));
    QCOMPARE(tarEntries.at(1).size, qint64(4096));

    const QByteArray lsarJson = R"({
        "lsarContents": [
            {
                "XADFileName": "comic/page 01.png",
                "XADIsDirectory": false,
                "XADFileSize": 102400,
                "XADCompressedSize": 81920,
                "XADIsEncrypted": true,
                "XADCompressionName": "RAR5",
                "XADLastModificationDate": "2026-12-10 11:22:00 +0800"
            }
        ]
    })";
    bool rarEnc = false;
    const QVector<ArchiveEntry> rarEntries = ArchiveController::parseLsarJsonOutput(lsarJson, &rarEnc);
    QCOMPARE(rarEntries.size(), 1);
    QCOMPARE(rarEntries.at(0).path, QStringLiteral("comic/page 01.png"));
    QCOMPARE(rarEntries.at(0).size, qint64(102400));
    QVERIFY(rarEnc);

    QCOMPARE(ArchiveController::parse7zProgressChunk(QStringLiteral("  12% 3 files")), 12);
    QCOMPARE(ArchiveController::parse7zProgressChunk(QStringLiteral(" 45%\r 89%")), 89);
}

void TestVeyraArchive::modelBuildsVirtualTreeAndFilters() {
    ArchiveModel model;
    ArchiveEntry e1;
    e1.path = QStringLiteral("/../../src/deep/main.cpp");
    e1.size = 1500;
    e1.packedSize = 500;
    ArchiveEntry e2;
    e2.path = QStringLiteral("README.md");
    e2.size = 300;
    e2.packedSize = 150;

    model.setEntries({ e1, e2 });
    QCOMPARE(model.totalFileCount(), 2);
    QCOMPARE(model.totalFolderCount(), 2); // synthesized 'src' and 'src/deep'
    QCOMPARE(model.visibleCount(), 2);     // root: 'src' and 'README.md'
    QCOMPARE(model.entryAt(0).value(QStringLiteral("name")).toString(), QStringLiteral("src"));

    model.enterFolder(QStringLiteral("src/deep"));
    QCOMPARE(model.visibleCount(), 1);
    QCOMPARE(model.breadcrumbs().size(), 3);
    QCOMPARE(model.entryAt(0).value(QStringLiteral("name")).toString(), QStringLiteral("main.cpp"));

    model.navigateBreadcrumb(QString());
    model.setFilterText(QStringLiteral("main"));
    QCOMPARE(model.visibleCount(), 1);
    QCOMPARE(model.entryAt(0).value(QStringLiteral("path")).toString(), QStringLiteral("src/deep/main.cpp"));
}

void TestVeyraArchive::roundTripZip7zTarZstAndSmartExtract() {
    if (ArchiveController::findBackendExecutable(QStringLiteral("7zz")).isEmpty()
        || ArchiveController::findBackendExecutable(QStringLiteral("bsdtar")).isEmpty()) {
        QSKIP("7zz or bsdtar not installed in test environment");
    }

    QTemporaryDir tmp;
    QVERIFY(tmp.isValid());
    const QString root = tmp.path();

    // Multi-item sources + single-root folder source
    writeFile(root + QStringLiteral("/src_alpha/one.txt"), "hello alpha");
    writeFile(root + QStringLiteral("/src_alpha/sub/two.txt"), "hello sub");
    writeFile(root + QStringLiteral("/loose.txt"), "loose payload");

    ArchiveController ctrl;

    // 1. Create & browse ZIP, add/delete/test
    {
        QSignalSpy doneSpy(&ctrl, &ArchiveController::operationSucceeded);
        ctrl.createArchive(
            { root + QStringLiteral("/src_alpha"), root + QStringLiteral("/loose.txt") },
            root + QStringLiteral("/out"),
            QStringLiteral("bundle"),
            QStringLiteral("zip"),
            2);
        QVERIFY(doneSpy.wait(10000));
        QCOMPARE(doneSpy.first().at(0).toString(), QStringLiteral("create"));
        const QString zipPath = root + QStringLiteral("/out/bundle.zip");
        QVERIFY(QFileInfo::exists(zipPath));

        doneSpy.clear();
        ctrl.openArchive(zipPath);
        QVERIFY(doneSpy.wait(10000));
        QCOMPARE(ctrl.model()->totalFileCount(), 3);

        // Add one more file to the open .zip
        writeFile(root + QStringLiteral("/extra.txt"), "extra line");
        doneSpy.clear();
        ctrl.addFilesToOpenArchive({ root + QStringLiteral("/extra.txt") });
        QVERIFY(doneSpy.wait(10000));
        // add triggers reload list as well
        if (doneSpy.size() < 2)
            QVERIFY(doneSpy.wait(10000));
        QCOMPARE(ctrl.model()->totalFileCount(), 4);

        // Delete extra.txt from .zip
        doneSpy.clear();
        ctrl.deleteEntriesFromOpenArchive({ QStringLiteral("extra.txt") });
        QVERIFY(doneSpy.wait(10000));
        if (doneSpy.size() < 2)
            QVERIFY(doneSpy.wait(10000));
        QCOMPARE(ctrl.model()->totalFileCount(), 3);

        // Smart extract of multi-item ZIP creates out/ext_multi/bundle/src_alpha/...
        doneSpy.clear();
        ctrl.extractArchive(
            zipPath,
            root + QStringLiteral("/ext_multi"),
            true,
            QStringLiteral("overwrite"),
            false);
        QVERIFY(doneSpy.wait(10000));
        QVERIFY(QFileInfo::exists(root + QStringLiteral("/ext_multi/bundle/src_alpha/sub/two.txt")));
        QVERIFY(QFileInfo::exists(root + QStringLiteral("/ext_multi/bundle/loose.txt")));
    }

    // 2. Single-root TAR.ZST smart extract must NOT double-nest (src_alpha/src_alpha)
    {
        QSignalSpy doneSpy(&ctrl, &ArchiveController::operationSucceeded);
        ctrl.createArchive(
            { root + QStringLiteral("/src_alpha") },
            root + QStringLiteral("/out"),
            QStringLiteral("single"),
            QStringLiteral("tar.zst"),
            1);
        QVERIFY(doneSpy.wait(10000));
        const QString tarPath = root + QStringLiteral("/out/single.tar.zst");
        QVERIFY(QFileInfo::exists(tarPath));

        doneSpy.clear();
        ctrl.openArchive(tarPath);
        QVERIFY(doneSpy.wait(10000));
        QCOMPARE(ctrl.model()->totalFileCount(), 2);

        doneSpy.clear();
        ctrl.extractArchive(
            tarPath,
            root + QStringLiteral("/ext_single"),
            true,
            QStringLiteral("overwrite"),
            false);
        QVERIFY(doneSpy.wait(10000));
        QVERIFY(QFileInfo::exists(root + QStringLiteral("/ext_single/src_alpha/one.txt")));
        QVERIFY(!QFileInfo::exists(root + QStringLiteral("/ext_single/single/src_alpha/one.txt")));
    }

    // 3. Encrypted 7z (-mhe=on) prompts password when opened without password, then unlocks
    {
        QSignalSpy doneSpy(&ctrl, &ArchiveController::operationSucceeded);
        ctrl.createArchive(
            { root + QStringLiteral("/loose.txt") },
            root + QStringLiteral("/out"),
            QStringLiteral("vault"),
            QStringLiteral("7z"),
            2,
            QStringLiteral("VeyraSecret!"),
            true);
        QVERIFY(doneSpy.wait(10000));
        const QString szPath = root + QStringLiteral("/out/vault.7z");
        QVERIFY(QFileInfo::exists(szPath));

        QSignalSpy pwSpy(&ctrl, &ArchiveController::passwordRequested);
        ctrl.openArchive(szPath);
        QVERIFY(pwSpy.wait(10000));
        QVERIFY(ctrl.passwordRequired());

        doneSpy.clear();
        ctrl.submitPassword(QStringLiteral("VeyraSecret!"));
        QVERIFY(doneSpy.wait(10000));
        QVERIFY(!ctrl.passwordRequired());
        QCOMPARE(ctrl.model()->totalFileCount(), 1);
    }
}

QTEST_MAIN(TestVeyraArchive)
#include "test_veyra_archive.moc"
