#include "installhints.h"

#include <QTest>

using namespace Qt::StringLiterals;

class TestInstallHints : public QObject
{
    Q_OBJECT

private slots:
    void valuesAreReadWithoutTheirQuotes()
    {
        const QString file = u"NAME=\"Linux Mint\"\nID=linuxmint\nID_LIKE=\"ubuntu debian\"\n"
                             "VERSION_ID='22.3'\n  PRETTY=x \n"_s;
        QCOMPARE(InstallHints::osReleaseValue(file, u"ID"_s), u"linuxmint"_s);
        QCOMPARE(InstallHints::osReleaseValue(file, u"ID_LIKE"_s), u"ubuntu debian"_s);
        QCOMPARE(InstallHints::osReleaseValue(file, u"NAME"_s), u"Linux Mint"_s);
        QCOMPARE(InstallHints::osReleaseValue(file, u"VERSION_ID"_s), u"22.3"_s);
        QCOMPARE(InstallHints::osReleaseValue(file, u"PRETTY"_s), u"x"_s);
        // Not a key's tail, and not a missing one.
        QCOMPARE(InstallHints::osReleaseValue(file, u"LIKE"_s), QString());
        QCOMPARE(InstallHints::osReleaseValue(file, u"VARIANT_ID"_s), QString());
    }

    void theCommandGoesByTheSystemsBase_data()
    {
        QTest::addColumn<QString>("osRelease");
        QTest::addColumn<bool>("ostree");
        QTest::addColumn<QString>("command");
        QTest::newRow("Arch") << u"ID=arch\n"_s << false << u"sudo pacman -S waydroid"_s;
        QTest::newRow("CachyOS") << u"ID=cachyos\nID_LIKE=arch\n"_s << false
                                 << u"sudo pacman -S waydroid"_s;
        QTest::newRow("EndeavourOS")
                << u"ID=endeavouros\nID_LIKE=\"arch\"\n"_s << false << u"sudo pacman -S waydroid"_s;
        QTest::newRow("SteamOS") << u"ID=steamos\nID_LIKE=arch\n"_s << false << QString();
        QTest::newRow("Debian") << u"ID=debian\n"_s << false << u"sudo apt install waydroid"_s;
        QTest::newRow("Ubuntu") << u"ID=ubuntu\nID_LIKE=debian\n"_s << false
                                << u"sudo apt install waydroid"_s;
        QTest::newRow("Mint") << u"ID=linuxmint\nID_LIKE=\"ubuntu debian\"\n"_s << false
                              << u"sudo apt install waydroid"_s;
        QTest::newRow("Pop!_OS") << u"ID=pop\nID_LIKE=\"ubuntu debian\"\n"_s << false
                                 << u"sudo apt install waydroid"_s;
        QTest::newRow("Fedora") << u"ID=fedora\nVARIANT_ID=kde\n"_s << false
                                << u"sudo dnf install waydroid"_s;
        QTest::newRow("Nobara") << u"ID=nobara\nID_LIKE=\"rhel centos fedora\"\n"_s << false
                                << u"sudo dnf install waydroid"_s;
        QTest::newRow("Fedora Kinoite")
                << u"ID=fedora\nVARIANT_ID=kinoite\n"_s << true << u"rpm-ostree install waydroid"_s;
        QTest::newRow("Bazzite") << u"ID=bazzite\nID_LIKE=\"fedora\"\n"_s << true
                                 << u"ujust configure-waydroid"_s;
        QTest::newRow("openSUSE") << u"ID=\"opensuse-tumbleweed\"\nID_LIKE=\"opensuse suse\"\n"_s
                                  << false << QString();
        QTest::newRow("NixOS") << u"ID=nixos\n"_s << false << QString();
        QTest::newRow("nothing") << QString() << false << QString();
    }

    void theCommandGoesByTheSystemsBase()
    {
        QFETCH(QString, osRelease);
        QFETCH(bool, ostree);
        QFETCH(QString, command);
        QCOMPARE(InstallHints::waydroid(osRelease, ostree).command, command);
    }

    void aNoteWhereTheCommandAloneIsNotEnough()
    {
        QVERIFY(InstallHints::waydroid(u"ID=arch\n"_s, false).note.isEmpty());
        QVERIFY(InstallHints::waydroid(u"ID=debian\n"_s, false).note.contains(u"repository"_s));
        QVERIFY(InstallHints::waydroid(u"ID=fedora\n"_s, true).note.contains(u"Restart"_s));
        QVERIFY(InstallHints::waydroid(u"ID=nixos\n"_s, false).note.isEmpty());
    }

    void thisSystemsOwnFileIsRead()
    {
        // Whatever it says: the tests run on any system.
        InstallHints hints;
        QVERIFY(hints.waydroidNote().isEmpty() || !hints.waydroidCommand().isEmpty());
    }
};

QTEST_GUILESS_MAIN(TestInstallHints)
#include "tst_installhints.moc"
