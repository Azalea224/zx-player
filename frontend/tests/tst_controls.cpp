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

    void placesFollowTheScreensShape()
    {
        // In the same shape, and where one isn't known, nothing moves.
        QCOMPARE(Control::place({ 0.9, 0.8 }, 1.6, 1.6), QPointF(0.9, 0.8));
        QCOMPARE(Control::place({ 0.9, 0.8 }, 0, 1.6), QPointF(0.9, 0.8));
        // A game's buttons are as large as the screen is high from 16:9
        // on, and as it is wide below.
        QCOMPARE(Control::unit(2.0), 1.0);
        QCOMPARE(Control::unit(16.0 / 9), 1.0);
        QCOMPARE(Control::unit(1.6), 0.9);

        // Star Rail's stick, measured on two screens narrower than 16:9
        // (2026-12-04): 0.193 of the width from the left and 0.126 of the
        // width from the bottom on both.
        const qreal windowed = 1220.0 / 744, full = 1962.0 / 1125;
        const QPointF stick(0.193, 1 - 0.126 * windowed);
        const QPointF moved = Control::place(stick, windowed, full);
        QVERIFY(qAbs(moved.x() - 0.193) < 1e-9);
        QVERIFY(qAbs((1 - moved.y()) / full - 0.126) < 1e-9);
        // A button on the right keeps its distance from the right edge
        // and one at the top from the top, in widths; the middle stays.
        const QPointF menu = Control::place({ 0.925, 0.05 }, windowed, full);
        QVERIFY(qAbs(menu.x() - 0.925) < 1e-9);
        QVERIFY(qAbs(menu.y() / full - 0.05 / windowed) < 1e-9);
        QCOMPARE(Control::place({ 0.5, 0.5 }, windowed, full), QPointF(0.5, 0.5));

        // Wider than 16:9 the buttons keep their size in heights: the
        // left keeps its distance from the left edge in heights, and
        // heights stay.
        const QPointF wide = Control::place({ 0.2, 0.8 }, 2.0, 2.4);
        QVERIFY(qAbs(wide.x() * 2.4 - 0.2 * 2.0) < 1e-9);
        QVERIFY(qAbs(wide.y() - 0.8) < 1e-9);
        // And back again.
        const QPointF back = Control::place(moved, full, windowed);
        QVERIFY(qAbs(back.x() - stick.x()) < 1e-9 && qAbs(back.y() - stick.y()) < 1e-9);
    }

    void aProfileFitsAnotherShape()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        {
            ControlsModel model;
            model.setDirectory(dir.path());
            model.setPackageName(u"org.example.game"_s);
            model.setAspect(2.0);
            model.add(u"tap"_s, 0.9, 0.8);
            model.add(u"swipe"_s, 0.2, 0.5);
            model.moveEndTo(1, 0.3, 0.5);
            model.add(u"dpad"_s, 0.2, 0.8);
            model.setRadius(2, 0.2);
            QCOMPARE(model.controls().at(0).aspect, 2.0);
        }
        ControlsModel model;
        model.setDirectory(dir.path());
        model.setPackageName(u"org.example.game"_s);
        // Before the screen is known: as set.
        QCOMPARE(model.controls().at(0).at, QPointF(0.9, 0.8));
        QSignalSpy changed(&model, &ControlsModel::controlsChanged);
        // A narrower screen, where the game's buttons are 0.9 as large.
        model.setAspect(1.6);
        QCOMPARE(changed.count(), 1);
        const QList<Control> narrow = model.controls();
        QVERIFY(qAbs((1 - narrow.at(0).at.x()) * 1.6 - 0.1 * 2.0 * 0.9) < 1e-9);
        QVERIFY(qAbs((1 - narrow.at(0).at.y()) - 0.2 * 0.9) < 1e-9);
        QVERIFY(qAbs(model.data(model.index(0), ControlsModel::XRole).toDouble()
                     - narrow.at(0).at.x())
                < 1e-9);
        // A swipe's path and a D-pad's reach shrink with them.
        QVERIFY(qAbs((narrow.at(1).to.x() - narrow.at(1).at.x()) * 1.6 - 0.1 * 2.0 * 0.9) < 1e-9);
        QVERIFY(qAbs(narrow.at(2).radius - 0.2 * 0.9) < 1e-9);
        // The old shape again: exactly where it was set, as nothing was
        // written for the other.
        model.setAspect(2.0);
        QCOMPARE(model.controls().at(0).at, QPointF(0.9, 0.8));
        QCOMPARE(model.controls().at(2).radius, 0.2);

        // Moved or resized on the narrow screen, it is set there.
        model.setAspect(1.6);
        model.moveTo(0, 0.5, 0.5);
        QCOMPARE(model.controls().at(0).at, QPointF(0.5, 0.5));
        QCOMPARE(model.controls().at(0).aspect, 1.6);
        model.setRadius(2, 0.1);
        QCOMPARE(model.controls().at(2).radius, 0.1);
        QCOMPARE(model.controls().at(2).aspect, 1.6);
    }

    void aProfileFromBeforeShapesTakesTheScreens()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        QFile file(dir.filePath(u"org.example.game.json"_s));
        QVERIFY(file.open(QIODevice::WriteOnly));
        file.write(R"({"version": 1, "controls": [{"type": "tap", "x": 0.9, "y": 0.8, "keys": [69]}]})");
        file.close();

        ControlsModel model;
        model.setDirectory(dir.path());
        model.setPackageName(u"org.example.game"_s);
        QCOMPARE(model.controls().at(0).aspect, 0.0);
        model.setAspect(1.6);
        QCOMPARE(model.controls().at(0).at, QPointF(0.9, 0.8));
        QCOMPARE(model.controls().at(0).aspect, 1.6);
        // And keeps it, in the file too.
        ControlsModel again;
        again.setDirectory(dir.path());
        again.setPackageName(u"org.example.game"_s);
        QCOMPARE(again.controls().at(0).aspect, 1.6);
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
