#include "controls.h"

#include <QFile>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

using namespace Qt::StringLiterals;

class TestControls : public QObject
{
    Q_OBJECT

private slots:
    void aProfileComesBackAsSaved()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        {
            ControlsModel model;
            model.setDirectory(dir.path());
            model.setPackageName(u"org.example.game"_s);
            QCOMPARE(model.count(), 0);
            QVERIFY(model.mouseAsFinger());
            QVERIFY(model.shownWhilePlaying());

            QCOMPARE(model.add(u"tap"_s, 0.25, 0.5), 0);
            model.setKey(0, 0, Qt::Key_Space);
            QCOMPARE(model.add(u"dpad"_s, 0.15, 0.75), 1);
            model.setRadius(1, 0.2);
            QCOMPARE(model.add(u"swipe"_s, 0.5, 0.1), 2);
            model.moveEndTo(2, 0.9, 0.1);
            model.setKey(2, 0, Qt::Key_E);
            QCOMPARE(model.add(u"repeat"_s, 0.7, 0.4), 3);
            model.setKey(3, 0, Qt::Key_F);
            model.setMouseAsFinger(false);
            model.setShownWhilePlaying(false);
            QVERIFY(model.error().isEmpty());
        }

        ControlsModel model;
        model.setDirectory(dir.path());
        model.setPackageName(u"org.example.game"_s);
        QCOMPARE(model.count(), 4);
        QVERIFY(!model.mouseAsFinger());
        QVERIFY(!model.shownWhilePlaying());
        const QList<Control> controls = model.controls();
        QCOMPARE(controls.at(0).type, Control::Type::Tap);
        QCOMPARE(controls.at(0).at, QPointF(0.25, 0.5));
        QCOMPARE(controls.at(0).keys, QList<int> { Qt::Key_Space });
        QCOMPARE(controls.at(1).type, Control::Type::DPad);
        QCOMPARE(controls.at(1).radius, 0.2);
        QCOMPARE(controls.at(1).keys, (QList<int> { Qt::Key_W, Qt::Key_A, Qt::Key_S, Qt::Key_D }));
        QCOMPARE(controls.at(2).type, Control::Type::Swipe);
        // Near the top, a swipe starts going down; then its end was moved.
        QCOMPARE(controls.at(2).to, QPointF(0.9, 0.1));
        QCOMPARE(controls.at(3).type, Control::Type::Repeat);
        QCOMPARE(controls.at(3).rate, 10);

        const QModelIndex dpad = model.index(1);
        QCOMPARE(model.data(dpad, ControlsModel::TypeRole).toString(), u"dpad"_s);
        QCOMPARE(model.data(dpad, ControlsModel::KeyNamesRole).toStringList(),
                 (QStringList { u"W"_s, u"A"_s, u"S"_s, u"D"_s }));
        QVERIFY(model.hasKey(Qt::Key_E));
        QVERIFY(!model.hasKey(Qt::Key_Q));
        QVERIFY(!model.hasKey(0));
    }

    void placesStayOnTheScreen()
    {
        ControlsModel model;
        model.add(u"swipe"_s, 0.5, 0.5);
        QCOMPARE(model.controls().at(0).to, QPointF(0.5, 0.3));
        // Moving a swipe moves its end along, both kept on the screen.
        model.moveTo(0, 1.4, 0.4);
        QCOMPARE(model.controls().at(0).at, QPointF(1.0, 0.4));
        QCOMPARE(model.controls().at(0).to, QPointF(1.0, 0.2));
        model.moveEndTo(0, -1, 2);
        QCOMPARE(model.controls().at(0).to, QPointF(0, 1));
        model.add(u"dpad"_s, 0.5, 0.5);
        model.setRadius(1, 5);
        QCOMPARE(model.controls().at(1).radius, 0.4);
        model.setRadius(1, 0);
        QCOMPARE(model.controls().at(1).radius, 0.03);
        QCOMPARE(model.add(u"joystick"_s, 0.5, 0.5), -1);
        // Out of range rows and slots change nothing.
        model.setKey(0, 1, Qt::Key_Q);
        model.setKey(7, 0, Qt::Key_Q);
        QVERIFY(!model.hasKey(Qt::Key_Q));
    }

    void changesAreSavedAndSignalled()
    {
        QTemporaryDir dir;
        ControlsModel model;
        model.setDirectory(dir.path());
        model.setPackageName(u"org.example.game"_s);
        QSignalSpy changed(&model, &ControlsModel::controlsChanged);
        model.add(u"tap"_s, 0.5, 0.5);
        model.setKey(0, 0, Qt::Key_Q);
        model.remove(0);
        QCOMPARE(changed.count(), 3);

        QFile file(dir.filePath(u"org.example.game.json"_s));
        QVERIFY(file.open(QIODevice::ReadOnly));
        const QJsonObject root = QJsonDocument::fromJson(file.readAll()).object();
        QCOMPARE(root.value(u"version"_s).toInt(), 1);
        QVERIFY(root.value(u"controls"_s).toArray().isEmpty());
    }

    void onlyPackageNamesBecomeFiles()
    {
        QCOMPARE(ControlsModel::fileFor(u"/c"_s, u"org.example.game"_s),
                 u"/c/org.example.game.json"_s);
        QVERIFY(ControlsModel::fileFor(u"/c"_s, u"../../etc/passwd"_s).isEmpty());
        QVERIFY(ControlsModel::fileFor(u"/c"_s, u"game"_s).isEmpty());
        QVERIFY(ControlsModel::fileFor(u"/c"_s, u"org.example/game"_s).isEmpty());
        QVERIFY(ControlsModel::fileFor(QString(), u"org.example.game"_s).isEmpty());
    }

    void aBrokenProfileSaysSo()
    {
        QTemporaryDir dir;
        QFile file(dir.filePath(u"org.example.game.json"_s));
        QVERIFY(file.open(QIODevice::WriteOnly));
        file.write("{ not json");
        file.close();
        ControlsModel model;
        model.setDirectory(dir.path());
        model.setPackageName(u"org.example.game"_s);
        QCOMPARE(model.count(), 0);
        QVERIFY(model.error().contains(u"couldn't be read"_s));
    }

    void keysHaveNames()
    {
        QCOMPARE(ControlsModel::keyName(Qt::Key_W), u"W"_s);
        QCOMPARE(ControlsModel::keyName(Qt::Key_Space), u"Space"_s);
        QCOMPARE(ControlsModel::keyName(Qt::Key_Shift), u"Shift"_s);
        QCOMPARE(ControlsModel::keyName(0), QString());
        QVERIFY(!ControlsModel::keyName(Qt::Key_Up).isEmpty());
    }
};

QTEST_GUILESS_MAIN(TestControls)
#include "tst_controls.moc"
