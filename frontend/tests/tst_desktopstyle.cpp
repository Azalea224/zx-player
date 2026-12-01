#include "desktopstyle.h"

#include <QDir>
#include <QFile>
#include <QTemporaryDir>
#include <QTest>

using namespace Qt::StringLiterals;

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

private:
    QTemporaryDir m_without;
    QTemporaryDir m_with;
    QStringList m_paths;
};

QTEST_GUILESS_MAIN(TestDesktopStyle)
#include "tst_desktopstyle.moc"
