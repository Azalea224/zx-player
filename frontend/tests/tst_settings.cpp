#include "settings.h"

#include <QDir>
#include <QFile>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

using namespace Qt::StringLiterals;

class TestSettings : public QObject
{
    Q_OBJECT

private slots:
    void aSettingIsSavedAndReadAgain()
    {
        QTemporaryDir dir;
        // The folder doesn't exist yet: the first save makes it.
        const QString file = dir.filePath(u"zx-player/settings.json"_s);
        {
            Settings settings;
            settings.setFile(file);
            QVERIFY(settings.values().isEmpty());
            QSignalSpy changed(&settings, &Settings::changed);
            settings.set(u"theme"_s, u"nord"_s);
            settings.set(u"fpsCap"_s, 90);
            QCOMPARE(changed.count(), 2);
            QCOMPARE(changed.at(0).at(0).toString(), u"theme"_s);
            QVERIFY(settings.error().isEmpty());
        }
        Settings again;
        again.setFile(file);
        QCOMPARE(again.value(u"theme"_s).toString(), u"nord"_s);
        QCOMPARE(again.value(u"fpsCap"_s).toInt(), 90);
        QCOMPARE(again.value(u"missing"_s, 7).toInt(), 7);
    }

    void theSameValueAgainChangesNothing()
    {
        QTemporaryDir dir;
        Settings settings;
        settings.setFile(dir.filePath(u"settings.json"_s));
        settings.set(u"theme"_s, u"nord"_s);
        QSignalSpy values(&settings, &Settings::valuesChanged);
        settings.set(u"theme"_s, u"nord"_s);
        QCOMPARE(values.count(), 0);
    }

    void anInvalidValueRemovesTheKey()
    {
        QTemporaryDir dir;
        const QString file = dir.filePath(u"settings.json"_s);
        Settings settings;
        settings.setFile(file);
        settings.set(u"theme"_s, u"nord"_s);
        settings.set(u"theme"_s, QVariant());
        QVERIFY(!settings.values().contains(u"theme"_s));
        Settings again;
        again.setFile(file);
        QVERIFY(again.values().isEmpty());
    }

    void aBrokenFileCountsAsEmpty()
    {
        QTemporaryDir dir;
        const QString file = dir.filePath(u"settings.json"_s);
        QFile broken(file);
        QVERIFY(broken.open(QIODevice::WriteOnly));
        broken.write("[1, 2");
        broken.close();
        QTest::ignoreMessage(QtWarningMsg, QRegularExpression(u"isn't a JSON object"_s));
        Settings settings;
        settings.setFile(file);
        QVERIFY(settings.values().isEmpty());
        // And the next change replaces it.
        settings.set(u"theme"_s, u"nord"_s);
        Settings again;
        again.setFile(file);
        QCOMPARE(again.value(u"theme"_s).toString(), u"nord"_s);
    }

    void aFileThatCantBeWrittenIsReported()
    {
        QTemporaryDir dir;
        // A file where the folder should be.
        QFile inTheWay(dir.filePath(u"zx-player"_s));
        QVERIFY(inTheWay.open(QIODevice::WriteOnly));
        inTheWay.close();
        Settings settings;
        settings.setFile(dir.filePath(u"zx-player/settings.json"_s));
        settings.set(u"theme"_s, u"nord"_s);
        QVERIFY(!settings.error().isEmpty());
        // The value still holds for this run.
        QCOMPARE(settings.value(u"theme"_s).toString(), u"nord"_s);
    }
};

QTEST_GUILESS_MAIN(TestSettings)
#include "tst_settings.moc"
