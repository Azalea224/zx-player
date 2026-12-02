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
    void initTestCase()
    {
        // Two import paths, with KDE's style under the second.
        QVERIFY(m_without.isValid() && m_with.isValid());
        QVERIFY(QDir(m_with.path()).mkpath(u"org/kde/desktop"_s));
        QFile qmldir(m_with.filePath(u"org/kde/desktop/qmldir"_s));
        QVERIFY(qmldir.open(QIODevice::WriteOnly));
        m_paths = { m_without.path(), m_with.path() };
    }

    void qtsDefaultBecomesTheDesktopStyle()
    {
        QCOMPARE(quickStyle({ }, u"Fusion"_s, m_paths), u"org.kde.desktop"_s);
        QCOMPARE(quickStyle({ }, { }, m_paths), u"org.kde.desktop"_s);
    }

    void aStyleFromTheEnvironmentStays()
    {
        // Fusion too, when the environment names it.
        QCOMPARE(quickStyle(u"Fusion"_s, u"Fusion"_s, m_paths), QString());
        QCOMPARE(quickStyle(u"Material"_s, u"Material"_s, m_paths), QString());
    }

    void aStyleFromThePlatformThemeStays()
    {
        QCOMPARE(quickStyle({ }, u"Basic"_s, m_paths), QString());
        QCOMPARE(quickStyle({ }, u"org.kde.desktop"_s, m_paths), QString());
    }

    void fusionStaysWithoutTheDesktopStyle()
    {
        QCOMPARE(quickStyle({ }, u"Fusion"_s, { m_without.path() }), QString());
        QCOMPARE(quickStyle({ }, u"Fusion"_s, { }), QString());
        // A directory without its qmldir isn't the style.
        QTemporaryDir leftover;
        QVERIFY(QDir(leftover.path()).mkpath(u"org/kde/desktop"_s));
        QCOMPARE(quickStyle({ }, u"Fusion"_s, { leftover.path() }), QString());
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
    QTemporaryDir m_without;
    QTemporaryDir m_with;
    QStringList m_paths;
};

QTEST_GUILESS_MAIN(TestDesktopStyle)
#include "tst_desktopstyle.moc"
