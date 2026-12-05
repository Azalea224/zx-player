#include "desktopstyle.h"

#include <QDir>
#include <QFile>
#include <QTemporaryDir>
#include <QTest>

using namespace Qt::StringLiterals;

using desktopstyle::iconTheme;
using desktopstyle::iconThemeCandidates;
using desktopstyle::quickStyle;

class TestDesktopStyle : public QObject
{
    Q_OBJECT

private slots:
    void theWindowsOwnStyleUnlessTheEnvironmentNamesOne()
    {
        QCOMPARE(quickStyle({ }), u"ZxPlayer.Style"_s);
        QCOMPARE(quickStyle(u"org.kde.desktop"_s), QString());
        QCOMPARE(quickStyle(u"Fusion"_s), QString());
    }

    void rubikComesBeforeTheSystemsFont()
    {
        QCOMPARE(desktopstyle::fontFamilies(u"Noto Sans"_s),
                 (QStringList { u"Rubik"_s, u"Noto Sans"_s }));
    }

    void noFontsWhereTheBinaryHasNone()
    {
        // This test has no fonts inside, like a build without ZX_FONTS_DIR.
        QCOMPARE(desktopstyle::addFonts(desktopstyle::ownFontsDir()), QStringList());
    }

    void anIconThemeWithTheIconIsPicked()
    {
        const QString icon = u"system-shutdown-symbolic"_s;
        QTemporaryDir usr, home;
        const auto theme = [](const QTemporaryDir &root, const QString &name, const QString &file) {
            QDir dir(root.path());
            QVERIFY(dir.mkpath(name + u"/symbolic/actions"_s));
            QFile index(dir.filePath(name + u"/index.theme"_s));
            QVERIFY(index.open(QIODevice::WriteOnly));
            if (!file.isEmpty()) {
                QFile icon(dir.filePath(name + u"/symbolic/actions/"_s + file));
                QVERIFY(icon.open(QIODevice::WriteOnly));
            }
        };
        // breeze is there without the icon, Papirus with it as a PNG, in the
        // second search path.
        theme(usr, u"breeze"_s, { });
        theme(home, u"Papirus"_s, icon + u".png"_s);
        const QStringList paths { usr.path(), home.path() };
        const QStringList candidates { u"Adwaita"_s, u"breeze"_s, u"Papirus"_s };
        QCOMPARE(iconTheme(icon, candidates, paths), u"Papirus"_s);
        // The first candidate with it wins.
        theme(usr, u"Adwaita"_s, icon + u".svg"_s);
        QCOMPARE(iconTheme(icon, candidates, paths), u"Adwaita"_s);
        // A directory without its index.theme isn't a theme.
        QVERIFY(QFile::remove(usr.filePath(u"Adwaita/index.theme"_s)));
        QCOMPARE(iconTheme(icon, candidates, paths), u"Papirus"_s);
        QCOMPARE(iconTheme(u"no-such-icon"_s, candidates, paths), QString());
        QCOMPARE(iconTheme(icon, candidates, { }), QString());
        QCOMPARE(iconThemeCandidates().first(), u"Adwaita"_s);
    }

private:
};

QTEST_GUILESS_MAIN(TestDesktopStyle)
#include "tst_desktopstyle.moc"
