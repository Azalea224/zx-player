#include "framecounter.h"

#include <QSignalSpy>
#include <QTest>
#include <QWaylandSurface>

class TestFrameCounter : public QObject
{
    Q_OBJECT

private slots:
    void aRateIsFramesASecond()
    {
        QCOMPARE(FrameCounter::rate(60, 1000), 60);
        QCOMPARE(FrameCounter::rate(31, 1020), 30);
        QCOMPARE(FrameCounter::rate(0, 1000), 0);
        QCOMPARE(FrameCounter::rate(10, 0), 0);
    }

    void countsTheSurfacesFramesPerPeriod()
    {
        QWaylandSurface surface;
        FrameCounter counter;
        QSignalSpy changed(&counter, &FrameCounter::fpsChanged);
        counter.setSurface(&surface);
        // Not running: nothing is counted.
        emit surface.redraw();
        counter.tick(1000);
        QCOMPARE(counter.fps(), 0);

        counter.setRunning(true);
        for (int i = 0; i < 45; ++i)
            emit surface.redraw();
        counter.tick(1000);
        QCOMPARE(counter.fps(), 45);
        QCOMPARE(changed.size(), 1);
        // The count starts over each period.
        for (int i = 0; i < 30; ++i)
            emit surface.redraw();
        counter.tick(500);
        QCOMPARE(counter.fps(), 60);
        counter.tick(1000);
        QCOMPARE(counter.fps(), 0);
    }

    void theLayerDrawnMostOftenIsTheRate()
    {
        // Android's layers are surfaces under the window's, which itself
        // is committed once.
        QWaylandSurface window, game, overlay;
        FrameCounter counter;
        counter.setSurface(&window);
        counter.setRunning(true);
        emit window.childAdded(&game);
        emit window.childAdded(&overlay);
        emit window.redraw();
        for (int i = 0; i < 60; ++i)
            emit game.redraw();
        for (int i = 0; i < 5; ++i)
            emit overlay.redraw();
        counter.tick(1000);
        QCOMPARE(counter.fps(), 60);
        // A layer added twice counts once.
        emit window.childAdded(&game);
        for (int i = 0; i < 30; ++i)
            emit game.redraw();
        counter.tick(1000);
        QCOMPARE(counter.fps(), 30);
    }

    void anotherSurfaceOrStoppingStartsOver()
    {
        QWaylandSurface first, second;
        FrameCounter counter;
        counter.setSurface(&first);
        counter.setRunning(true);
        for (int i = 0; i < 30; ++i)
            emit first.redraw();
        counter.tick(1000);
        QCOMPARE(counter.fps(), 30);

        counter.setSurface(&second);
        QCOMPARE(counter.fps(), 0);
        // The first one's frames no longer count.
        emit first.redraw();
        emit second.redraw();
        emit second.redraw();
        counter.tick(1000);
        QCOMPARE(counter.fps(), 2);

        counter.setRunning(false);
        QCOMPARE(counter.fps(), 0);
        emit second.redraw();
        counter.tick(1000);
        QCOMPARE(counter.fps(), 0);
    }

    void aSurfaceThatGoesAwayIsNoTrouble()
    {
        FrameCounter counter;
        counter.setRunning(true);
        {
            QWaylandSurface surface;
            counter.setSurface(&surface);
            emit surface.redraw();
        }
        QVERIFY(!counter.surface());
        // Its frames went with it.
        counter.tick(1000);
        QCOMPARE(counter.fps(), 0);
    }
};

QTEST_MAIN(TestFrameCounter)
#include "tst_framecounter.moc"
