#include "compatlist.h"

#include <QTest>

using namespace Qt::StringLiterals;

namespace {

QByteArray file(const QByteArray &apps)
{
    return "{\"version\": 1, \"apps\": [" + apps + "]}";
}

} // namespace

class TestCompatList : public QObject
{
    Q_OBJECT

private slots:
    void theShippedListIsRightAndNamesTheGamesThatBan()
    {
        CompatList list;
        QVERIFY(!list.entries().isEmpty());
        for (const QString &package :
             { u"com.tencent.ig"_s, u"com.activision.callofduty.shooter"_s }) {
            const QVariantMap entry = list.entry(package);
            QCOMPARE(entry.value(u"state"_s).toString(), u"unsupported"_s);
            QVERIFY(!entry.value(u"note"_s).toString().isEmpty());
            QCOMPARE(list.state(package), u"unsupported"_s);
        }
        // Nothing is said of an app nobody ran.
        QVERIFY(list.entry(u"org.example.app"_s).isEmpty());
        QCOMPARE(list.state(u"org.example.app"_s), QString());
        // Only what was seen: every other state carries when and on what.
        for (const CompatEntry &entry : list.entries()) {
            if (entry.state != u"unsupported"_s)
                QVERIFY2(!entry.checked.isEmpty() && !entry.hardware.isEmpty(),
                         qPrintable(entry.name));
        }
    }

    void anEntryIsReadWithWhatItWasSeenOn()
    {
        QList<CompatEntry> entries;
        QString why;
        QVERIFY2(CompatList::parse(
                         file(R"({"name": "A game", "packages": ["org.example.a", "org.example.b"],
                               "state": "issues", "note": "Menus flicker.", "layer": "libndk",
                               "hardware": "RX 580", "checked": "2026-12-03"},
                              {"name": "Another", "packages": ["org.example.c"],
                               "state": "works"})"),
                         &entries, &why),
                 qPrintable(why));
        QCOMPARE(entries.size(), 2);
        QCOMPARE(entries.at(0).packages, (QStringList { u"org.example.a"_s, u"org.example.b"_s }));
        QCOMPARE(entries.at(0).state, u"issues"_s);
        QCOMPARE(entries.at(0).layer, u"libndk"_s);
        QCOMPARE(entries.at(0).hardware, u"RX 580"_s);
        QCOMPARE(entries.at(0).checked, u"2026-12-03"_s);
        QCOMPARE(entries.at(1).note, QString());
    }

    void aWrongFileIsRefusedWhole_data()
    {
        QTest::addColumn<QByteArray>("json");
        QTest::addColumn<QString>("why");
        const QByteArray good = R"({"name": "Fine", "packages": ["org.example.fine"],
                                    "state": "works"},)";
        QTest::newRow("not json") << QByteArray("{") << QString();
        QTest::newRow("a list") << QByteArray("[]") << u"it isn't a JSON object"_s;
        QTest::newRow("version") << QByteArray(R"({"version": 2, "apps": []})")
                                 << u"its version isn't 1"_s;
        QTest::newRow("no apps") << QByteArray(R"({"version": 1})") << u"it has no \"apps\" list"_s;
        QTest::newRow("no name") << file(good + R"({"packages": ["org.example.a"],
                                                    "state": "works"})")
                                 << u"app 2 has no name"_s;
        QTest::newRow("no packages")
                << file(R"({"name": "X", "state": "works"})") << u"X has no packages"_s;
        QTest::newRow("a package that isn't one")
                << file(R"({"name": "X", "packages": ["rm -rf"], "state": "works"})")
                << u"X has a package that isn't a package name"_s;
        QTest::newRow("twice") << file(good + R"({"name": "X", "packages": ["org.example.fine"],
                                                  "state": "works"})")
                               << u"org.example.fine is there twice"_s;
        QTest::newRow("unknown state")
                << file(R"({"name": "X", "packages": ["org.example.x"], "state": "great"})")
                << u"X has no state that is known"_s;
        QTest::newRow("trouble without a note")
                << file(R"({"name": "X", "packages": ["org.example.x"], "state": "broken"})")
                << u"X doesn't say what is wrong"_s;
        QTest::newRow("a note that isn't text")
                << file(R"({"name": "X", "packages": ["org.example.x"], "state": "works",
                            "note": 3})")
                << u"X has a member that isn't text"_s;
        QTest::newRow("a day that isn't one")
                << file(R"({"name": "X", "packages": ["org.example.x"], "state": "works",
                            "checked": "last week"})")
                << u"X's day isn't a date"_s;
    }

    void aWrongFileIsRefusedWhole()
    {
        QFETCH(QByteArray, json);
        QFETCH(QString, why);
        QList<CompatEntry> entries;
        QString said;
        QVERIFY(!CompatList::parse(json, &entries, &said));
        QVERIFY(!said.isEmpty());
        if (!why.isEmpty())
            QCOMPARE(said, why);
    }

    void aFileThatIsNotThereCountsAsEmpty()
    {
        CompatList list;
        list.setFile(u":/compat/none.json"_s);
        QTest::ignoreMessage(QtWarningMsg, QRegularExpression(u"can't be read"_s));
        QVERIFY(list.entries().isEmpty());
        QVERIFY(list.entry(u"com.tencent.ig"_s).isEmpty());
    }
};

QTEST_GUILESS_MAIN(TestCompatList)
#include "tst_compatlist.moc"
