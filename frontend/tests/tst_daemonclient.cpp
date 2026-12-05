#include "api.h"
#include "daemonclient.h"
#include "mockdaemon.h"

#include <QDBusConnection>
#include <QDBusConnectionInterface>
#include <QSignalSpy>
#include <QTest>

#include <optional>

using namespace Qt::StringLiterals;

class TestDaemonClient : public QObject
{
    Q_OBJECT

private slots:
    void initTestCase()
    {
        // Never on a real session bus: the client would reach the real daemon,
        // and a test's Start would boot Android.
        auto *bus = QDBusConnection::sessionBus().interface();
        QVERIFY2(bus, "no session bus");
        QVERIFY2(!bus->activatableServiceNames().value().contains(api::service())
                         && !bus->isServiceRegistered(api::service()).value(),
                 "not on a private bus: run the tests through ctest");
    }

    void readsThePropertiesOfARunningDaemon()
    {
        MockDaemon daemon;
        QVERIFY(daemon.up());
        DaemonClient client;
        QTRY_VERIFY(client.available());
        QCOMPARE(client.backend(), u"waydroid"_s);
        QCOMPARE(client.state(), u"stopped"_s);
        QCOMPARE(client.ready(), false);
        QCOMPARE(client.capabilities(), (QStringList { u"launch"_s, u"install"_s, u"remove"_s }));
        QCOMPARE(client.lastError(), QString());
        QCOMPARE(client.gpu(), QString());
    }

    void followsPropertiesChanged()
    {
        MockDaemon daemon;
        QVERIFY(daemon.up());
        DaemonClient client;
        QTRY_VERIFY(client.available());
        QSignalSpy state(&client, &DaemonClient::stateChanged);
        QSignalSpy ready(&client, &DaemonClient::readyChanged);
        QSignalSpy capabilities(&client, &DaemonClient::capabilitiesChanged);

        daemon.set({ { u"State"_s, u"running"_s }, { u"Ready"_s, true } });
        QTRY_COMPARE(client.state(), u"running"_s);
        QVERIFY(client.ready());
        QCOMPARE(state.count(), 1);
        QCOMPARE(ready.count(), 1);
        QCOMPARE(capabilities.count(), 0);

        daemon.set({ { u"Capabilities"_s, QStringList { u"launch"_s } } });
        QTRY_COMPARE(client.capabilities(), QStringList { u"launch"_s });
    }

    void followsTheGpu()
    {
        MockDaemon daemon;
        QVERIFY(daemon.up());
        DaemonClient client;
        QTRY_VERIFY(client.available());
        QSignalSpy gpu(&client, &DaemonClient::gpuChanged);

        // Known shortly after Ready, and gone with the session.
        daemon.set({ { u"Gpu"_s, u"software"_s } });
        QTRY_COMPARE(client.gpu(), u"software"_s);
        daemon.set({ { u"Gpu"_s, QString() } });
        QTRY_COMPARE(client.gpu(), QString());
        QCOMPARE(gpu.count(), 2);
    }

    void tellsAnotherVersion()
    {
        QCOMPARE(DaemonClient::compareVersions(u"0.3.0"_s, u"0.3.0"_s), QString());
        QCOMPARE(DaemonClient::compareVersions(u"0.2.0"_s, u"0.3.0"_s), u"older"_s);
        QCOMPARE(DaemonClient::compareVersions(u"0.10.0"_s, u"0.9.1"_s), u"newer"_s);
        // A daemon from before the property.
        QCOMPARE(DaemonClient::compareVersions(QString(), u"0.3.1"_s), u"older"_s);

        MockDaemon daemon;
        DaemonClient client;
        // No daemon is no other version.
        QCOMPARE(client.versionState(), QString());
        QVERIFY(daemon.up());
        QTRY_VERIFY(client.available());
        QCOMPARE(client.version(), DaemonClient::ownVersion());
        QCOMPARE(client.versionState(), QString());

        // The package was updated under a running daemon, which then restarts.
        QSignalSpy state(&client, &DaemonClient::versionStateChanged);
        daemon.down();
        QTRY_VERIFY(!client.available());
        daemon.set({ { u"Version"_s, u"0.0.1"_s } });
        QVERIFY(daemon.up());
        QTRY_COMPARE(client.versionState(), u"older"_s);
        daemon.down();
        QTRY_COMPARE(client.versionState(), QString());
        daemon.set({ { u"Version"_s, DaemonClient::ownVersion() } });
        QVERIFY(daemon.up());
        QTRY_VERIFY(client.available());
        QCOMPARE(client.versionState(), QString());
        QCOMPARE(state.count(), 2);
    }

    void saysWhenTheServiceCannotRestart()
    {
        MockDaemon daemon;
        QVERIFY(daemon.up());
        DaemonClient client;
        QTRY_VERIFY(client.available());
        QSignalSpy failed(&client, &DaemonClient::failed);

        // The test's bus has no systemd.
        client.restartService();
        QTRY_COMPARE(failed.count(), 1);
        QCOMPARE(failed.first().at(0).toString(), u"RestartService"_s);
        QVERIFY(!failed.first().at(2).toString().isEmpty());
    }

    void followsTheDisplay()
    {
        MockDaemon daemon;
        QVERIFY(daemon.up());
        DaemonClient client;
        QTRY_VERIFY(client.available());
        QCOMPARE(client.display(), QString());
        QSignalSpy display(&client, &DaemonClient::displayChanged);

        daemon.set({ { u"Display"_s, u"zx-player-1"_s } });
        QTRY_COMPARE(client.display(), u"zx-player-1"_s);
        daemon.set({ { u"Display"_s, QString() } });
        QTRY_COMPARE(client.display(), QString());
        QCOMPARE(display.count(), 2);
    }

    void startOnNamesItsDisplayAndIsBusyUntilAnswered()
    {
        MockDaemon daemon;
        daemon.script(u"StartOn"_s, { .delayMs = 200 });
        QVERIFY(daemon.up());
        DaemonClient client;
        QTRY_VERIFY(client.available());
        QSignalSpy failed(&client, &DaemonClient::failed);

        client.startOn(u"zx-player-1"_s);
        QVERIFY(client.busy());
        QTRY_VERIFY(!client.busy());
        QCOMPARE(daemon.startedOn(), (QStringList { u"zx-player-1"_s }));
        QCOMPARE(failed.count(), 0);

        daemon.script(u"StartOn"_s,
                      { .error = api::errorPrefix() + u"Busy"_s, .message = u"on wayland-1"_s });
        client.startOn(u"zx-player-1"_s);
        QTRY_COMPARE(failed.count(), 1);
        QCOMPARE(failed.at(0).at(0).toString(), u"StartOn"_s);
        QCOMPARE(failed.at(0).at(1).toString(), u"Busy"_s);
    }

    void startUsesTheOwnDisplayWhereTheDaemonCan()
    {
        MockDaemon daemon;
        daemon.set({ { u"Capabilities"_s, QStringList { u"launch"_s, u"display"_s } } });
        QVERIFY(daemon.up());
        DaemonClient client;
        QTRY_VERIFY(client.available());

        client.start();
        QTRY_VERIFY(!client.busy());
        client.setOwnDisplay(u"zx-player-1"_s);
        client.start();
        QTRY_VERIFY(!client.busy());
        QCOMPARE(daemon.calls(), (QStringList { u"Start"_s, u"StartOn"_s }));
        QCOMPARE(daemon.startedOn(), (QStringList { u"zx-player-1"_s }));

        // A daemon without StartOn.
        daemon.set({ { u"Capabilities"_s, QStringList { u"launch"_s } } });
        QTRY_VERIFY(!client.capabilities().contains(u"display"_s));
        client.start();
        QTRY_VERIFY(!client.busy());
        QCOMPARE(daemon.calls().last(), u"Start"_s);
    }

    void readsInvalidatedPropertiesAgain()
    {
        MockDaemon daemon;
        QVERIFY(daemon.up());
        DaemonClient client;
        QTRY_VERIFY(client.available());
        daemon.set({ { u"LastError"_s, u"no Wayland socket"_s } }, true);
        QTRY_COMPARE(client.lastError(), u"no Wayland socket"_s);
    }

    void noticesTheDaemonComingAndGoing()
    {
        DaemonClient client;
        QSignalSpy available(&client, &DaemonClient::availableChanged);
        {
            MockDaemon daemon;
            QVERIFY(daemon.up());
            QTRY_VERIFY(client.available());
            daemon.down();
            QTRY_VERIFY(!client.available());
        }
        // A restarted daemon may be in another state: read it all again.
        MockDaemon again;
        again.set({ { u"State"_s, u"running"_s } });
        QVERIFY(again.up());
        QTRY_VERIFY(client.available());
        QCOMPARE(client.state(), u"running"_s);
        QCOMPARE(available.count(), 3);
    }

    void startAndStopAreBusyUntilAnswered()
    {
        MockDaemon daemon;
        daemon.script(u"Start"_s, { .delayMs = 200 });
        QVERIFY(daemon.up());
        DaemonClient client;
        QTRY_VERIFY(client.available());
        QSignalSpy busy(&client, &DaemonClient::busyChanged);
        QSignalSpy failed(&client, &DaemonClient::failed);

        client.start();
        QVERIFY(client.busy());
        QTRY_VERIFY(!client.busy());
        QCOMPARE(busy.count(), 2);
        client.stop();
        QTRY_VERIFY(!client.busy());
        QCOMPARE(daemon.calls(), (QStringList { u"Start"_s, u"Stop"_s }));
        QCOMPARE(failed.count(), 0);
    }

    void reportsTheDaemonsErrors()
    {
        MockDaemon daemon;
        daemon.script(
                u"Start"_s,
                { .error = api::errorPrefix() + u"Busy"_s, .message = u"Waydroid is stopping"_s });
        QVERIFY(daemon.up());
        DaemonClient client;
        QTRY_VERIFY(client.available());
        QSignalSpy failed(&client, &DaemonClient::failed);

        client.start();
        QTRY_COMPARE(failed.count(), 1);
        QCOMPARE(failed.at(0), (QVariantList { u"Start"_s, u"Busy"_s, u"Waydroid is stopping"_s }));
        QVERIFY(!client.busy());
    }

    void callsWithoutADaemonFailWithNoService()
    {
        DaemonClient client;
        std::optional<DaemonClient::Failure> failure;
        client.call(
                u"Stop"_s, { }, [](const QDBusMessage &) { },
                [&](const DaemonClient::Failure &f) { failure = f; });
        QTRY_VERIFY(failure.has_value());
        QCOMPARE(failure->name, u"NoService"_s);
        QVERIFY(!client.available());
    }

    void callsThatOutlastTheirTimeoutFailWithNoReply()
    {
        MockDaemon daemon;
        daemon.script(u"Start"_s, { .delayMs = 2000 });
        QVERIFY(daemon.up());
        DaemonClient client;
        QTRY_VERIFY(client.available());
        std::optional<DaemonClient::Failure> failure;
        client.call(
                u"Start"_s, { }, 100, [](const QDBusMessage &) { },
                [&](const DaemonClient::Failure &f) { failure = f; });
        QTRY_VERIFY(failure.has_value());
        QCOMPARE(failure->name, u"NoReply"_s);
    }

    void forwardsAppsChanged()
    {
        MockDaemon daemon;
        QVERIFY(daemon.up());
        DaemonClient client;
        QTRY_VERIFY(client.available());
        QSignalSpy apps(&client, &DaemonClient::appsChanged);
        daemon.emitAppsChanged();
        QTRY_COMPARE(apps.count(), 1);
    }

    void setsTheDensityAndSaysWhyNot()
    {
        MockDaemon daemon;
        QVERIFY(daemon.up());
        DaemonClient client;
        QTRY_VERIFY(client.available());
        QSignalSpy errors(&client, &DaemonClient::densityErrorChanged);
        client.setDensity(320);
        client.setDensity(0);
        // Nothing below 0 is a density.
        client.setDensity(-1);
        QTRY_COMPARE(daemon.densityCalls(), (QList<uint> { 320, 0 }));
        QCOMPARE(daemon.callsOf(u"SetDensity"_s), 2);
        QVERIFY(client.densityError().isEmpty());
        QCOMPARE(errors.count(), 0);

        daemon.script(u"SetDensity"_s,
                      { .error = api::errorPrefix() + u"Failed"_s,
                        .message = u"Android didn't take the density"_s });
        client.setDensity(480);
        QTRY_COMPARE(client.densityError(), u"Android didn't take the density"_s);
        // Android not being up is no error: it is asked again when it is.
        daemon.script(u"SetDensity"_s,
                      { .error = api::errorPrefix() + u"NotRunning"_s,
                        .message = u"Android isn't up"_s });
        client.setDensity(480);
        QTRY_VERIFY(client.densityError().isEmpty());
        QCOMPARE(daemon.densityCalls().size(), 4);
    }

    void followsTheBackgroundLevel()
    {
        MockDaemon daemon;
        daemon.set({ { u"Background"_s, u"muted"_s } });
        QVERIFY(daemon.up());
        DaemonClient client;
        QSignalSpy changes(&client, &DaemonClient::backgroundChanged);
        QTRY_COMPARE(client.background(), u"muted"_s);
        daemon.set({ { u"Background"_s, u"frozen"_s } });
        QTRY_COMPARE(client.background(), u"frozen"_s);
        // A daemon that is gone holds no level.
        daemon.down();
        QTRY_VERIFY(!client.available());
        QCOMPARE(client.background(), QString());
        QCOMPARE(changes.count(), 3);
        // The unfreeze, the adb channel and two calls.
        QVERIFY(DaemonClient::timeoutFor(u"SetBackground"_s) >= 65'000);
    }

    void timeoutsCoverTheDaemonsOwnLimits()
    {
        // docs/frontend.md: Start gives up after 90 s, Stop after about 75 s,
        // ListApps and LaunchApp wait up to 60 s for Ready plus their CLI
        // calls, InstallApk takes up to about 5 min, RemoveApp about 7.5.
        QVERIFY(DaemonClient::timeoutFor(u"Start"_s) > 90'000);
        QVERIFY(DaemonClient::timeoutFor(u"StartOn"_s) > 90'000);
        QVERIFY(DaemonClient::timeoutFor(u"Stop"_s) > 75'000);
        QVERIFY(DaemonClient::timeoutFor(u"ListApps"_s) > 75'000);
        QVERIFY(DaemonClient::timeoutFor(u"LaunchApp"_s) > 95'000);
        // An app in several files: 10 min for its APKs over adb, and 20
        // for each data file, of which most have one or two.
        QVERIFY(DaemonClient::timeoutFor(u"InstallApk"_s) >= 50 * 60'000);
        QVERIFY(DaemonClient::timeoutFor(u"RemoveApp"_s) >= 7 * 60'000 + 30'000);
        // GitHub gets 25 s from the daemon.
        QCOMPARE(DaemonClient::timeoutFor(u"CheckUpdate"_s), 40'000);
        QCOMPARE(DaemonClient::timeoutFor(u"SetTranslation"_s), 45 * 60'000);
        // The adb channel may take 15 s to open, and three calls follow.
        QVERIFY(DaemonClient::timeoutFor(u"SetDensity"_s) >= 75'000);
        // And more than libdbus's default of 25 s for everything else.
        QVERIFY(DaemonClient::timeoutFor(u"GetAll"_s) > 25'000);
    }
};

QTEST_GUILESS_MAIN(TestDaemonClient)
#include "tst_daemonclient.moc"
