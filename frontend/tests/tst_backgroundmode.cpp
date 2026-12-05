#include "api.h"
#include "backgroundmode.h"
#include "daemonclient.h"
#include "mockdaemon.h"

#include <QDBusConnection>
#include <QDBusConnectionInterface>
#include <QSignalSpy>
#include <QTest>

using namespace Qt::StringLiterals;

namespace {

/// A daemon with the background mode and adb, Android up (docs/api.md).
const QVariantMap kUp = {
    { u"Capabilities"_s, QStringList { u"launch"_s, u"background"_s, u"adb"_s } },
    { u"State"_s, u"running"_s },
    { u"Ready"_s, true },
};

/// The waits, short: muted after 150 ms unused, frozen after 450.
void shorten(BackgroundMode &mode)
{
    mode.setMuteAfter(150);
    mode.setFreezeAfter(450);
    mode.setRetryAfter(100);
}

/// The window with an app open, the setting on, and in use.
void open(BackgroundMode &mode, DaemonClient &client)
{
    shorten(mode);
    mode.setClient(&client);
    mode.setEnabled(true);
    mode.setEligible(true);
}

} // namespace

class TestBackgroundMode : public QObject
{
    Q_OBJECT

private slots:
    void initTestCase()
    {
        // As in tst_daemonclient: never on a real session bus.
        auto *bus = QDBusConnection::sessionBus().interface();
        QVERIFY2(bus, "no session bus");
        QVERIFY2(!bus->activatableServiceNames().value().contains(api::service())
                         && !bus->isServiceRegistered(api::service()).value(),
                 "not on a private bus: run the tests through ctest");
    }

    void mutesThenFreezesAndUndoesBothOnReturn()
    {
        MockDaemon daemon;
        daemon.set(kUp);
        QVERIFY(daemon.up());
        DaemonClient client;
        BackgroundMode mode;
        open(mode, client);
        QTRY_VERIFY(mode.available());
        QVERIFY(mode.canMute());

        // In use: nothing, however long.
        QTest::qWait(250);
        QVERIFY(daemon.backgroundCalls().isEmpty());

        mode.setUsed(false);
        // Not at once.
        QTest::qWait(60);
        QVERIFY(daemon.backgroundCalls().isEmpty());
        QTRY_COMPARE(mode.level(), u"muted"_s);
        QCOMPARE(daemon.backgroundCalls(), QStringList { u"muted"_s });
        QTRY_COMPARE(mode.level(), u"frozen"_s);
        QCOMPARE(daemon.backgroundCalls(), (QStringList { u"muted"_s, u"frozen"_s }));
        // And there it stays.
        QTest::qWait(250);
        QCOMPARE(daemon.backgroundCalls().size(), 2);

        mode.setUsed(true);
        QTRY_COMPARE(mode.level(), QString());
        QCOMPARE(daemon.backgroundCalls(), (QStringList { u"muted"_s, u"frozen"_s, QString() }));
        QTest::qWait(250);
        QCOMPARE(daemon.backgroundCalls().size(), 3);
    }

    void aShortAbsenceAsksNothing()
    {
        MockDaemon daemon;
        daemon.set(kUp);
        QVERIFY(daemon.up());
        DaemonClient client;
        BackgroundMode mode;
        open(mode, client);
        QTRY_VERIFY(mode.available());
        mode.setUsed(false);
        QTest::qWait(60);
        mode.setUsed(true);
        QTest::qWait(250);
        // The wait starts over each time.
        mode.setUsed(false);
        QTest::qWait(100);
        mode.setUsed(true);
        QTest::qWait(250);
        QVERIFY(daemon.backgroundCalls().isEmpty());
    }

    void offByDefaultAndTurningItOffUndoes()
    {
        MockDaemon daemon;
        daemon.set(kUp);
        QVERIFY(daemon.up());
        DaemonClient client;
        BackgroundMode mode;
        shorten(mode);
        mode.setClient(&client);
        mode.setEligible(true);
        QTRY_VERIFY(mode.available());
        QVERIFY(!mode.enabled());
        mode.setUsed(false);
        QTest::qWait(600);
        QVERIFY(daemon.backgroundCalls().isEmpty());

        // Turned on while away: the wait starts then.
        mode.setEnabled(true);
        QTRY_COMPARE(mode.level(), u"frozen"_s);
        // Turned off while away (the settings' file, say): undone.
        mode.setEnabled(false);
        QTRY_COMPARE(mode.level(), QString());
        QCOMPARE(daemon.backgroundCalls().last(), QString());
    }

    void onlyWithAnAppOpenHere()
    {
        MockDaemon daemon;
        daemon.set(kUp);
        QVERIFY(daemon.up());
        DaemonClient client;
        BackgroundMode mode;
        open(mode, client);
        mode.setEligible(false);
        QTRY_VERIFY(mode.available());
        mode.setUsed(false);
        QTest::qWait(600);
        QVERIFY(daemon.backgroundCalls().isEmpty());

        mode.setEligible(true);
        QTRY_COMPARE(mode.level(), u"muted"_s);
        // The last app closes while away: awake again, for Android to
        // go to sleep by itself.
        mode.setEligible(false);
        QTRY_COMPARE(mode.level(), QString());
        QCOMPARE(daemon.backgroundCalls(), (QStringList { u"muted"_s, QString() }));
    }

    void withoutAdbItOnlyFreezes()
    {
        MockDaemon daemon;
        QVariantMap props = kUp;
        props[u"Capabilities"_s] = QStringList { u"launch"_s, u"background"_s };
        daemon.set(props);
        QVERIFY(daemon.up());
        DaemonClient client;
        BackgroundMode mode;
        open(mode, client);
        QTRY_VERIFY(mode.available());
        QVERIFY(!mode.canMute());
        mode.setUsed(false);
        QTRY_COMPARE(mode.level(), u"frozen"_s);
        QCOMPARE(daemon.backgroundCalls(), QStringList { u"frozen"_s });
    }

    void aDaemonWithoutItIsNeverAsked()
    {
        MockDaemon daemon;
        QVariantMap props = kUp;
        props[u"Capabilities"_s] = QStringList { u"launch"_s, u"adb"_s };
        daemon.set(props);
        QVERIFY(daemon.up());
        DaemonClient client;
        BackgroundMode mode;
        open(mode, client);
        QTRY_VERIFY(client.available());
        QVERIFY(!mode.available());
        QVERIFY(!mode.canMute());
        mode.setUsed(false);
        QTest::qWait(600);
        QVERIFY(daemon.calls().filter(u"SetBackground"_s).isEmpty());
    }

    void notFrozenWhileTheWindowInstalls()
    {
        MockDaemon daemon;
        daemon.set(kUp);
        QVERIFY(daemon.up());
        DaemonClient client;
        BackgroundMode mode;
        open(mode, client);
        QTRY_VERIFY(mode.available());
        mode.setBusy(true);
        mode.setUsed(false);
        QTRY_COMPARE(mode.level(), u"muted"_s);
        QTest::qWait(600);
        QCOMPARE(daemon.backgroundCalls(), QStringList { u"muted"_s });
        // The install is done: frozen at the next look.
        mode.setBusy(false);
        QTRY_COMPARE(mode.level(), u"frozen"_s);
    }

    void aBusyDaemonIsAskedAgain()
    {
        MockDaemon daemon;
        daemon.set(kUp);
        QVERIFY(daemon.up());
        DaemonClient client;
        BackgroundMode mode;
        open(mode, client);
        QTRY_VERIFY(mode.available());
        mode.setUsed(false);
        QTRY_COMPARE(mode.level(), u"muted"_s);
        daemon.script(u"SetBackground"_s,
                      { .error = api::errorPrefix() + u"Busy"_s,
                        .message = u"a store is being installed: Android stays awake"_s });
        QTRY_VERIFY(daemon.backgroundCalls().count(u"frozen"_s) >= 2);
        QCOMPARE(mode.level(), u"muted"_s);
        daemon.script(u"SetBackground"_s, { });
        QTRY_COMPARE(mode.level(), u"frozen"_s);
    }

    void comingBackWhileACallRunsStillUndoes()
    {
        MockDaemon daemon;
        daemon.set(kUp);
        daemon.script(u"SetBackground"_s, { .delayMs = 200 });
        QVERIFY(daemon.up());
        DaemonClient client;
        BackgroundMode mode;
        open(mode, client);
        QTRY_VERIFY(mode.available());
        mode.setUsed(false);
        QTRY_COMPARE(daemon.backgroundCalls(), QStringList { u"muted"_s });
        // Back before the daemon has answered.
        mode.setUsed(true);
        QTRY_COMPARE(daemon.backgroundCalls(), (QStringList { u"muted"_s, QString() }));
        QTRY_COMPARE(client.background(), QString());
        QTRY_COMPARE(mode.level(), QString());
        QTest::qWait(300);
        QCOMPARE(daemon.backgroundCalls().size(), 2);
    }

    void undoingThatFailsIsTriedAgain()
    {
        MockDaemon daemon;
        daemon.set(kUp);
        QVERIFY(daemon.up());
        DaemonClient client;
        BackgroundMode mode;
        open(mode, client);
        QTRY_VERIFY(mode.available());
        mode.setUsed(false);
        QTRY_COMPARE(mode.level(), u"frozen"_s);
        daemon.script(u"SetBackground"_s,
                      { .error = api::errorPrefix() + u"Timeout"_s,
                        .message = u"ContainerManager.Unfreeze did not return"_s });
        QTest::ignoreMessage(QtWarningMsg,
                             QRegularExpression(u"ending the background mode failed"_s));
        mode.setUsed(true);
        QTRY_COMPARE(daemon.backgroundCalls().last(), QString());
        QCOMPARE(mode.level(), u"frozen"_s);
        daemon.script(u"SetBackground"_s, { });
        // Two seconds later.
        QTRY_COMPARE_WITH_TIMEOUT(mode.level(), QString(), 4000);
    }

    void aLevelTheDaemonEndedStartsTheWaitOver()
    {
        MockDaemon daemon;
        daemon.set(kUp);
        QVERIFY(daemon.up());
        DaemonClient client;
        BackgroundMode mode;
        open(mode, client);
        QTRY_VERIFY(mode.available());
        mode.setUsed(false);
        QTRY_COMPARE(mode.level(), u"frozen"_s);
        // An app was opened from elsewhere: the daemon woke Android.
        daemon.set({ { u"Background"_s, QString() } });
        QTRY_COMPARE(mode.level(), QString());
        // Still unused: muted again after the first wait, not at once.
        QTest::qWait(60);
        QCOMPARE(daemon.backgroundCalls().size(), 2);
        QTRY_COMPARE(mode.level(), u"muted"_s);
        QTRY_COMPARE(mode.level(), u"frozen"_s);
        QCOMPARE(daemon.backgroundCalls(),
                 (QStringList { u"muted"_s, u"frozen"_s, u"muted"_s, u"frozen"_s }));
    }

    void aLevelSetByHandIsLeftAlone()
    {
        MockDaemon daemon;
        QVariantMap props = kUp;
        props[u"Background"_s] = u"muted"_s;
        daemon.set(props);
        QVERIFY(daemon.up());
        DaemonClient client;
        BackgroundMode mode;
        shorten(mode);
        mode.setClient(&client);
        mode.setEligible(true);
        // In use, the setting off: `zxctl background muted` stays.
        QTRY_COMPARE(mode.level(), u"muted"_s);
        QTest::qWait(300);
        QVERIFY(daemon.backgroundCalls().isEmpty());
    }

    void theDaemonGoingTakesTheLevelWithIt()
    {
        auto daemon = std::make_unique<MockDaemon>();
        daemon->set(kUp);
        QVERIFY(daemon->up());
        DaemonClient client;
        BackgroundMode mode;
        open(mode, client);
        QTRY_VERIFY(mode.available());
        mode.setUsed(false);
        QTRY_COMPARE(mode.level(), u"frozen"_s);
        daemon.reset();
        QTRY_VERIFY(!mode.available());
        QCOMPARE(mode.level(), QString());
        QCOMPARE(client.background(), QString());
        // A new one: asked anew, from the first wait on.
        MockDaemon next;
        next.set(kUp);
        QVERIFY(next.up());
        QTRY_COMPARE(mode.level(), u"frozen"_s);
        QCOMPARE(next.backgroundCalls(), (QStringList { u"muted"_s, u"frozen"_s }));
    }
};

QTEST_GUILESS_MAIN(TestBackgroundMode)
#include "tst_backgroundmode.moc"
