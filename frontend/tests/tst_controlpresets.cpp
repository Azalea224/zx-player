#include "controlpresets.h"

#include <QFile>
#include <QRegularExpression>
#include <QSet>
#include <QTemporaryDir>
#include <QTest>

using namespace Qt::StringLiterals;

namespace {

const QStringList templateIds { u"pan-wasd"_s, u"stick-buttons"_s, u"swipe-arrows"_s, u"tap-grid"_s,
                                u"twin-stick"_s };

QStringList ids(const QList<ControlPreset> &presets)
{
    QStringList ids;
    for (const ControlPreset &preset : presets)
        ids << preset.id;
    return ids;
}

bool sameControls(const QList<Control> &a, const QList<Control> &b)
{
    return std::equal(
            a.cbegin(), a.cend(), b.cbegin(), b.cend(), [](const Control &x, const Control &y) {
                return x.type == y.type && x.at == y.at && x.to == y.to && x.radius == y.radius
                        && x.keys == y.keys && x.duration == y.duration && x.rate == y.rate;
            });
}

void write(const QTemporaryDir &dir, const QString &name, const QByteArray &json)
{
    QFile file(dir.filePath(name));
    QVERIFY(file.open(QIODevice::WriteOnly));
    file.write(json);
}

QByteArray preset(const QByteArray &id, const QByteArray &rest)
{
    return "{\"id\":\"" + id + "\",\"name\":\"N\",\"description\":\"D\"," + rest + "}";
}

QByteArray layout(const QByteArray &controls)
{
    return "\"profile\":{\"version\":1,\"controls\":[" + controls + "]}";
}

const QByteArray tapQ = "{\"type\":\"tap\",\"keys\":[81],\"x\":0.25,\"y\":0.75}";

} // namespace

class TestControlPresets : public QObject
{
    Q_OBJECT

private slots:
    // Every preset in the binary: read without a warning, with controls the
    // mapper knows, on the screen, each with its keys.
    void theBundledPresetsAreRight()
    {
        QTest::failOnWarning(QRegularExpression(u".*"_s));
        const ControlPresets presets;
        const QList<ControlPreset> all = presets.presets();
        QCOMPARE(all.size(), 18);
        QCOMPARE(ids(all).mid(13), templateIds);

        QSet<QString> packages;
        for (const ControlPreset &preset : all) {
            const QByteArray id = preset.id.toUtf8();
            QVERIFY2(!preset.name.isEmpty() && !preset.description.isEmpty(), id);
            QVERIFY2(!preset.controls.isEmpty(), id);
            // One preset an app: the editor offers the first.
            for (const QString &package : preset.packages) {
                QVERIFY2(!packages.contains(package), id);
                packages << package;
            }
            QSet<int> keys;
            for (const Control &control : preset.controls) {
                QVERIFY2(!Control::typeName(control.type).isEmpty(), id);
                for (const QPointF &point : { control.at, control.to }) {
                    QVERIFY2(point.x() >= 0 && point.x() <= 1, id);
                    QVERIFY2(point.y() >= 0 && point.y() <= 1, id);
                }
                QCOMPARE(control.keys.size(), Control::keyCount(control.type));
                for (int key : control.keys) {
                    QVERIFY2(key > 0 && !keys.contains(key), id);
                    QVERIFY2(!ControlsModel::keyName(key).isEmpty(), id);
                    keys << key;
                }
                if (control.type == Control::Type::DPad) {
                    // The whole pad on the screen, also on a 16:9 one, where
                    // its reach is the smallest part of the width.
                    const qreal reachX = control.radius * 9 / 16;
                    QVERIFY2(control.at.y() - control.radius >= 0, id);
                    QVERIFY2(control.at.y() + control.radius <= 1, id);
                    QVERIFY2(control.at.x() - reachX >= 0 && control.at.x() + reachX <= 1, id);
                }
                if (control.type == Control::Type::Swipe)
                    QVERIFY2(control.at != control.to, id);
            }
        }
        // A starting layout says that it is one.
        for (const ControlPreset &preset : all) {
            if (!preset.packages.isEmpty() && preset.id != u"clash-of-clans"_s)
                QVERIFY2(preset.description.startsWith(u"A starting layout to adjust"_s),
                         preset.id.toUtf8());
        }
    }

    void anAppsOwnPresetComesFirst()
    {
        const ControlPresets presets;
        QCOMPARE(ids(presets.presetsFor(u"com.supercell.clashofclans"_s)),
                 QStringList { u"clash-of-clans"_s } + templateIds);
        QCOMPARE(ids(presets.presetsFor(u"org.example.game"_s)), templateIds);
        QCOMPARE(ids(presets.presetsFor(QString())), templateIds);

        const QVariantList fitting = presets.fitting(u"com.roblox.client"_s);
        QCOMPARE(fitting.size(), 6);
        QCOMPARE(fitting.at(0).toMap().value(u"id"_s).toString(), u"roblox"_s);
        QCOMPARE(fitting.at(0).toMap().value(u"name"_s).toString(), u"Roblox"_s);
        QVERIFY(fitting.at(0).toMap().value(u"forApp"_s).toBool());
        QVERIFY(!fitting.at(1).toMap().value(u"forApp"_s).toBool());
        QVERIFY(!fitting.at(1).toMap().value(u"description"_s).toString().isEmpty());
    }

    void aPresetHasItsProfile()
    {
        const ControlPresets presets;
        ControlPreset clash;
        QVERIFY(presets.find(u"clash-of-clans"_s, &clash));
        QCOMPARE(clash.packages, QStringList { u"com.supercell.clashofclans"_s });
        QCOMPARE(clash.controls.size(), 3);
        QCOMPARE(clash.controls.at(0).type, Control::Type::Tap);
        QCOMPARE(clash.controls.at(0).keys, QList<int> { Qt::Key_Q });
        QCOMPARE(clash.controls.at(2).type, Control::Type::DPad);
        QCOMPARE(clash.controls.at(2).keys,
                 (QList<int> { Qt::Key_W, Qt::Key_A, Qt::Key_S, Qt::Key_D }));
        QCOMPARE(clash.controls.at(2).at, QPointF(0.49, 0.389));
        QVERIFY(clash.mouseAsFinger);

        // A starting layout is its template's.
        ControlPreset roblox;
        ControlPreset stick;
        QVERIFY(presets.find(u"roblox"_s, &roblox));
        QVERIFY(presets.find(u"stick-buttons"_s, &stick));
        QVERIFY(stick.packages.isEmpty());
        QVERIFY(sameControls(roblox.controls, stick.controls));
        QVERIFY(!presets.find(u"nothing"_s, &roblox));
    }

    void applyingReplacesTheControls()
    {
        const ControlPresets presets;
        // Without a package, so nothing is saved.
        ControlsModel model;
        model.add(u"repeat"_s, 0.5, 0.5);
        model.setMouseAsFinger(false);
        QVERIFY(!presets.apply(u"nothing"_s, &model));
        QVERIFY(!presets.apply(u"tap-grid"_s, nullptr));
        QCOMPARE(model.count(), 1);

        QVERIFY(presets.apply(u"tap-grid"_s, &model));
        QCOMPARE(model.count(), 4);
        QVERIFY(model.mouseAsFinger());
        for (int key : { Qt::Key_1, Qt::Key_2, Qt::Key_3, Qt::Key_4 })
            QVERIFY(model.hasKey(key));
        QCOMPARE(model.controls().at(0).type, Control::Type::Tap);
    }

    // What an applied preset saves is a profile like any other.
    void anAppliedPresetIsSavedAsAProfile()
    {
        QTemporaryDir dir;
        const ControlPresets presets;
        ControlPreset swipes;
        QVERIFY(presets.find(u"swipe-arrows"_s, &swipes));
        {
            ControlsModel model;
            model.setDirectory(dir.path());
            model.setPackageName(u"org.example.game"_s);
            QVERIFY(presets.apply(u"swipe-arrows"_s, &model));
            QVERIFY(model.error().isEmpty());
        }
        ControlsModel model;
        model.setDirectory(dir.path());
        model.setPackageName(u"org.example.game"_s);
        QVERIFY(sameControls(model.controls(), swipes.controls));
    }

    void aWrongFileIsLeftOut_data()
    {
        QTest::addColumn<QByteArray>("json");
        QTest::addColumn<QString>("why");

        QTest::newRow("not json") << QByteArray("{ not json") << u"unterminated"_s;
        QTest::newRow("a list") << QByteArray("[]") << u"not an object"_s;
        QTest::newRow("another id") << preset("other", layout(tapQ)) << u"\"id\""_s;
        QTest::newRow("no name") << QByteArray("{\"id\":\"bad\",\"description\":\"D\","
                                               + layout(tapQ) + "}")
                                 << u"\"name\""_s;
        QTest::newRow("no layout") << preset("bad", "\"packages\":[]") << u"\"profile\""_s;
        QTest::newRow("both") << preset("bad", layout(tapQ) + ",\"template\":\"good\"")
                              << u"not both"_s;
        QTest::newRow("no controls") << preset("bad", layout("")) << u"no controls"_s;
        QTest::newRow("another version")
                << preset("bad", "\"profile\":{\"version\":2,\"controls\":[" + tapQ + "]}")
                << u"version 1"_s;
        QTest::newRow("a package")
                << preset("bad", "\"packages\":[\"../etc\"]," + layout(tapQ)) << u"package name"_s;
        QTest::newRow("packages") << preset("bad",
                                            "\"packages\":\"org.example.game\"," + layout(tapQ))
                                  << u"isn't a list"_s;
        QTest::newRow("a joystick") << preset(
                "bad", layout("{\"type\":\"joystick\",\"keys\":[81],\"x\":0.5,\"y\":0.5}"))
                                    << u"unknown control type"_s;
        QTest::newRow("off the screen")
                << preset("bad", layout("{\"type\":\"tap\",\"keys\":[81],\"x\":1.2,\"y\":0.5}"))
                << u"isn't on the screen"_s;
        QTest::newRow("pixels") << preset(
                "bad", layout("{\"type\":\"tap\",\"keys\":[81],\"x\":640,\"y\":360}"))
                                << u"isn't on the screen"_s;
        QTest::newRow("no place") << preset("bad", layout("{\"type\":\"tap\",\"keys\":[81]}"))
                                  << u"isn't on the screen"_s;
        QTest::newRow("no key") << preset(
                "bad", layout("{\"type\":\"tap\",\"keys\":[0],\"x\":0.5,\"y\":0.5}"))
                                << u"needs 1 key"_s;
        QTest::newRow("a pad with one key")
                << preset("bad", layout("{\"type\":\"dpad\",\"keys\":[87],\"x\":0.5,\"y\":0.5}"))
                << u"needs 4 key"_s;
        QTest::newRow("a swipe to nowhere")
                << preset("bad", layout("{\"type\":\"swipe\",\"keys\":[81],\"x\":0.5,\"y\":0.5}"))
                << u"doesn't end on the screen"_s;
        QTest::newRow("a wide pad")
                << preset("bad",
                          layout("{\"type\":\"dpad\",\"keys\":[1,2,3,4],\"x\":0.5,\"y\":0.5,"
                                 "\"radius\":0.9}"))
                << u"out of range"_s;
        QTest::newRow("no such template")
                << preset("bad", "\"packages\":[\"org.example.game\"],\"template\":\"nothing\"")
                << u"isn't a template"_s;
        // Only a template for every app can be taken, not an app's layout
        // or another starting layout.
        QTest::newRow("an app's layout as template")
                << preset("bad", "\"packages\":[\"org.example.game\"],\"template\":\"made\"")
                << u"isn't a template"_s;
        QTest::newRow("a template for no app")
                << preset("bad", "\"template\":\"good\"") << u"needs \"packages\""_s;
    }

    void aWrongFileIsLeftOut()
    {
        QFETCH(QByteArray, json);
        QFETCH(QString, why);

        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        write(dir, u"good.json"_s, preset("good", layout(tapQ)));
        write(dir, u"made.json"_s,
              preset("made", "\"packages\":[\"org.example.other\"]," + layout(tapQ)));
        write(dir, u"from.json"_s,
              preset("from", "\"packages\":[\"org.example.game\"],\"template\":\"good\""));
        write(dir, u"bad.json"_s, json);
        write(dir, u"notes.txt"_s, "not a preset");

        ControlPresets presets;
        presets.setDirectory(dir.path());
        QTest::ignoreMessage(
                QtWarningMsg,
                QRegularExpression(u"Leaving out the controls preset .*bad\\.json - .*"_s
                                   + QRegularExpression::escape(why)));
        // The rest is there, with one warning.
        QTest::failOnWarning(QRegularExpression(u".*"_s));
        QCOMPARE(ids(presets.presets()), (QStringList { u"from"_s, u"made"_s, u"good"_s }));
        QCOMPARE(ids(presets.presetsFor(u"org.example.game"_s)),
                 (QStringList { u"from"_s, u"good"_s }));
        ControlPreset from;
        QVERIFY(presets.find(u"from"_s, &from));
        QCOMPARE(from.controls.size(), 1);
        QCOMPARE(from.controls.at(0).at, QPointF(0.25, 0.75));
    }

    void noDirectoryNoPresets()
    {
        ControlPresets presets;
        presets.setDirectory(u"/nonexistent/presets"_s);
        QVERIFY(presets.presets().isEmpty());
        QVERIFY(presets.fitting(u"org.example.game"_s).isEmpty());
        presets.setDirectory(u":/presets"_s);
        QCOMPARE(presets.presets().size(), 18);
    }
};

QTEST_GUILESS_MAIN(TestControlPresets)
#include "tst_controlpresets.moc"
