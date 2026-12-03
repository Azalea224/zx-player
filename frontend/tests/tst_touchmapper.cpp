#include "touchmapper.h"

#include <QSignalSpy>
#include <QTest>

#include <cmath>
#include <utility>

using namespace Qt::StringLiterals;

namespace {

/// The touch points a mapper sent: id, phase and point.
struct Touch
{
    int id;
    int phase;
    QPointF point;
    bool operator==(const Touch &) const = default;
};

QDebug operator<<(QDebug debug, const Touch &touch)
{
    return debug << touch.id << touch.phase << touch.point;
}

/// A mapper on a 1000×500 screen, a clock of its own, and what it sent.
struct Rig
{
    ControlsModel model;
    TouchMapper mapper;
    qint64 time = 0;
    QList<Touch> touches;
    int frames = 0;

    explicit Rig(const QList<Control> &controls)
    {
        model.setControls(controls);
        mapper.setScreenSize({ 1000, 500 });
        mapper.setControls(&model);
        mapper.setClock([this] { return time; });
        QObject::connect(
                &mapper, &TouchMapper::touch, &mapper,
                [this](int id, int phase, const QPointF &p) { touches << Touch { id, phase, p }; });
        QObject::connect(&mapper, &TouchMapper::frame, &mapper, [this] { ++frames; });
    }

    QList<Touch> take() { return std::exchange(touches, { }); }

    void at(qint64 ms)
    {
        time = ms;
        mapper.tick();
    }
};

Control tap(qreal x, qreal y, int key)
{
    Control control;
    control.type = Control::Type::Tap;
    control.at = { x, y };
    control.keys = { key };
    return control;
}

constexpr int Down = TouchMapper::Down;
constexpr int Move = TouchMapper::Move;
constexpr int Up = TouchMapper::Up;

} // namespace

class TestTouchMapper : public QObject
{
    Q_OBJECT

private slots:
    void aTapHoldsAFingerWhileTheKeyIsDown()
    {
        Rig rig({ tap(0.25, 0.5, Qt::Key_Q) });
        QVERIFY(rig.mapper.press(Qt::Key_Q));
        QCOMPARE(rig.take(), (QList<Touch> { { 3, Down, { 250, 250 } } }));
        QCOMPARE(rig.mapper.fingersDown(), 1);
        // Held: nothing more, also on a second press.
        QVERIFY(rig.mapper.press(Qt::Key_Q));
        QVERIFY(rig.take().isEmpty());
        QVERIFY(rig.mapper.release(Qt::Key_Q));
        QCOMPARE(rig.take(), (QList<Touch> { { 3, Up, { 250, 250 } } }));
        QCOMPARE(rig.frames, 2);
        QCOMPARE(rig.mapper.fingersDown(), 0);
        // Keys without a control go on to Android.
        QVERIFY(!rig.mapper.press(Qt::Key_Z));
        QVERIFY(!rig.mapper.release(Qt::Key_Z));
        QVERIFY(rig.take().isEmpty());
    }

    void eachControlHasAFingerOfItsOwn()
    {
        Rig rig({ tap(0.1, 0.1, Qt::Key_Q), tap(0.9, 0.9, Qt::Key_E), tap(0.5, 0.5, Qt::Key_R) });
        rig.mapper.press(Qt::Key_Q);
        rig.mapper.press(Qt::Key_E);
        rig.mapper.release(Qt::Key_Q);
        rig.mapper.press(Qt::Key_R);
        QCOMPARE(rig.take(),
                 (QList<Touch> { { 3, Down, { 100, 50 } },
                                 { 4, Down, { 900, 450 } },
                                 { 3, Up, { 100, 50 } },
                                 { 3, Down, { 500, 250 } } }));
    }

    void fingersRunOutAtTen()
    {
        QList<Control> controls;
        const QList<int> keys { Qt::Key_1, Qt::Key_2, Qt::Key_3, Qt::Key_4,
                                Qt::Key_5, Qt::Key_6, Qt::Key_7, Qt::Key_8 };
        for (int key : keys)
            controls << tap(0.5, 0.5, key);
        Rig rig(controls);
        for (int key : keys)
            QVERIFY(rig.mapper.press(key));
        // Fingers 3 to 9: the eighth waits.
        QCOMPARE(rig.take().size(), 7);
        QCOMPARE(rig.mapper.fingersDown(), 7);
        rig.mapper.release(Qt::Key_8);
        QVERIFY(rig.take().isEmpty());
    }

    void theDPadGlidesFromItsCenter()
    {
        Control pad;
        pad.type = Control::Type::DPad;
        pad.at = { 0.5, 0.5 };
        pad.radius = 0.1;
        pad.keys = { Qt::Key_W, Qt::Key_A, Qt::Key_S, Qt::Key_D };
        Rig rig({ pad });
        // 0.1 of 500 pixels: 50 out from the center, in 60 ms. The finger
        // lands on the center and doesn't move in the same instant.
        rig.mapper.press(Qt::Key_W);
        QCOMPARE(rig.take(), (QList<Touch> { { 3, Down, { 500, 250 } } }));
        rig.at(30);
        rig.at(60);
        rig.at(90);
        QCOMPARE(rig.take(),
                 (QList<Touch> { { 3, Move, { 500, 225 } }, { 3, Move, { 500, 200 } } }));
        // Another key, later: it glides on from where it is, at the same
        // pace, not in one jump.
        rig.time = 200;
        rig.mapper.press(Qt::Key_D);
        QVERIFY(rig.take().isEmpty());
        rig.at(206);
        QCOMPARE(rig.take().size(), 1);
        rig.at(300);
        const qreal d = 50 / std::sqrt(2.0);
        const QList<Touch> diagonal = rig.take();
        QCOMPARE(diagonal.size(), 1);
        QCOMPARE(diagonal.at(0).phase, Move);
        QVERIFY(qAbs(diagonal.at(0).point.x() - (500 + d)) < 0.01);
        QVERIFY(qAbs(diagonal.at(0).point.y() - (250 - d)) < 0.01);
        rig.mapper.release(Qt::Key_W);
        rig.at(400);
        QCOMPARE(rig.take(), (QList<Touch> { { 3, Move, { 550, 250 } } }));
        // Turning around: with both keys down the finger heads for the
        // center without lifting, then on to the other side.
        rig.time = 500;
        rig.mapper.press(Qt::Key_A);
        rig.at(530);
        QCOMPARE(rig.take(), (QList<Touch> { { 3, Move, { 525, 250 } } }));
        rig.mapper.release(Qt::Key_D);
        rig.at(560);
        rig.at(590);
        QCOMPARE(rig.take(),
                 (QList<Touch> { { 3, Move, { 500, 250 } }, { 3, Move, { 475, 250 } } }));
        // It lifts where it is once no key is held.
        rig.mapper.release(Qt::Key_A);
        QCOMPARE(rig.take(), (QList<Touch> { { 3, Up, { 475, 250 } } }));
        rig.at(700);
        QVERIFY(rig.take().isEmpty());
        // A short tap on a key still moves the stick, if less.
        rig.time = 1000;
        rig.mapper.press(Qt::Key_D);
        rig.at(1012);
        rig.mapper.release(Qt::Key_D);
        QCOMPARE(rig.take(),
                 (QList<Touch> { { 3, Down, { 500, 250 } },
                                 { 3, Move, { 510, 250 } },
                                 { 3, Up, { 510, 250 } } }));
    }

    void aSwipeRunsToItsEnd()
    {
        Control swipe;
        swipe.type = Control::Type::Swipe;
        swipe.at = { 0.5, 0.8 };
        swipe.to = { 0.5, 0.4 };
        swipe.duration = 200;
        swipe.keys = { Qt::Key_K };
        Rig rig({ swipe });
        rig.mapper.press(Qt::Key_K);
        // Released early, it still runs to its end.
        rig.mapper.release(Qt::Key_K);
        rig.at(100);
        rig.at(200);
        QCOMPARE(rig.take(),
                 (QList<Touch> { { 3, Down, { 500, 400 } },
                                 { 3, Move, { 500, 300 } },
                                 { 3, Move, { 500, 200 } },
                                 { 3, Up, { 500, 200 } } }));
        rig.at(300);
        QVERIFY(rig.take().isEmpty());
    }

    void aRepeatTapsWhileHeld()
    {
        Control repeat;
        repeat.type = Control::Type::Repeat;
        repeat.at = { 0.2, 0.2 };
        repeat.rate = 10;
        repeat.keys = { Qt::Key_F };
        Rig rig({ repeat });
        // Ten a second: down for 40 ms of every 100.
        rig.mapper.press(Qt::Key_F);
        rig.at(20);
        rig.at(40);
        rig.at(100);
        rig.at(150);
        rig.at(210);
        rig.mapper.release(Qt::Key_F);
        rig.at(300);
        const QPointF p { 200, 100 };
        QCOMPARE(rig.take(),
                 (QList<Touch> { { 3, Down, p },
                                 { 3, Up, p },
                                 { 3, Down, p },
                                 { 3, Up, p },
                                 { 3, Down, p },
                                 { 3, Up, p } }));
    }

    void everythingLiftsAtOnce()
    {
        Control pad;
        pad.type = Control::Type::DPad;
        pad.at = { 0.5, 0.5 };
        pad.keys = { Qt::Key_W, Qt::Key_A, Qt::Key_S, Qt::Key_D };
        Rig rig({ tap(0.1, 0.1, Qt::Key_Q), pad });
        rig.mapper.press(Qt::Key_Q);
        rig.mapper.press(Qt::Key_S);
        QCOMPARE(rig.mapper.fingersDown(), 2);
        rig.take();
        rig.mapper.releaseAll();
        const QList<Touch> lifted = rig.take();
        QCOMPARE(lifted.size(), 2);
        QCOMPARE(lifted.at(0).phase, Up);
        QCOMPARE(lifted.at(1).phase, Up);
        QCOMPARE(rig.mapper.fingersDown(), 0);
        // And the keys' releases then change nothing.
        rig.mapper.release(Qt::Key_Q);
        rig.mapper.release(Qt::Key_S);
        QVERIFY(rig.take().isEmpty());
    }

    void editingTheControlsLiftsTheirFingers()
    {
        Rig rig({ tap(0.1, 0.1, Qt::Key_Q) });
        rig.mapper.press(Qt::Key_Q);
        rig.take();
        rig.model.moveTo(0, 0.6, 0.6);
        QCOMPARE(rig.take(), (QList<Touch> { { 3, Up, { 100, 50 } } }));
        rig.mapper.press(Qt::Key_Q);
        QCOMPARE(rig.take(), (QList<Touch> { { 3, Down, { 600, 300 } } }));
    }
};

QTEST_GUILESS_MAIN(TestTouchMapper)
#include "tst_touchmapper.moc"
