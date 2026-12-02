#include "api.h"
#include "daemonclient.h"
#include "mockdaemon.h"
#include "updatemodel.h"

#include <QDBusConnection>
#include <QDBusConnectionInterface>
#include <QSignalSpy>
#include <QTest>

using namespace Qt::StringLiterals;

namespace {

/// A daemon that can check for updates (docs/api.md).
const QVariantMap kUpdate = {
    { u"Capabilities"_s, QStringList { u"launch"_s, u"images"_s, u"update"_s } },
};

/// What CheckUpdate answers for a package from the AUR, with 0.2.0 out.
QVariantMap release(bool newer = true)
{
    return {
        { u"current"_s, u"0.1.0"_s },
        { u"latest"_s, newer ? u"0.2.0"_s : u"0.1.0"_s },
        { u"newer"_s, newer },
        { u"url"_s, u"https://github.com/Azalea224/zx-player/releases/tag/v0.2.0"_s },
        { u"install"_s, u"pacman"_s },
        { u"package"_s, u"zx-player-bin"_s },
    };
}

} // namespace

class TestUpdateModel : public QObject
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

    void aDaemonWithoutUpdatesIsNotAsked()
    {
        MockDaemon daemon;
        QVERIFY(daemon.up());
        DaemonClient client;
        UpdateModel model;
        model.setClient(&client);
        QTRY_VERIFY(client.available());
        QVERIFY(!model.available());
        model.check();
        QVERIFY(!model.checking());
        QTest::qWait(50);
        QCOMPARE(daemon.calls(), QStringList());

        // A newer daemon takes its place.
        QSignalSpy available(&model, &UpdateModel::availableChanged);
        daemon.set(kUpdate);
        QTRY_VERIFY(model.available());
        QCOMPARE(available.size(), 1);
    }

    void checksOnlyWhenAsked()
    {
        MockDaemon daemon;
        daemon.set(kUpdate);
        daemon.setUpdate(release());
        QVERIFY(daemon.up());
        DaemonClient client;
        UpdateModel model;
        model.setClient(&client);
        QTRY_VERIFY(model.available());
        QTest::qWait(50);
        QCOMPARE(daemon.callsOf(u"CheckUpdate"_s), 0);
        QVERIFY(!model.checked() && !model.checking());
        QVERIFY(model.current().isEmpty() && model.error().isEmpty());

        model.check();
        QVERIFY(model.checking());
        QTRY_VERIFY(model.checked());
        QVERIFY(!model.checking());
        QCOMPARE(model.current(), u"0.1.0"_s);
        QCOMPARE(model.latest(), u"0.2.0"_s);
        QVERIFY(model.newer());
        QCOMPARE(model.url(), u"https://github.com/Azalea224/zx-player/releases/tag/v0.2.0"_s);
        QCOMPARE(model.install(), u"pacman"_s);
        QCOMPARE(model.package(), u"zx-player-bin"_s);
        QVERIFY(model.error().isEmpty());
        QCOMPARE(daemon.callsOf(u"CheckUpdate"_s), 1);
    }

    void theNewestIsNotNewer()
    {
        MockDaemon daemon;
        daemon.set(kUpdate);
        daemon.setUpdate(release(false));
        QVERIFY(daemon.up());
        DaemonClient client;
        UpdateModel model;
        model.setClient(&client);
        QTRY_VERIFY(model.available());
        model.check();
        QTRY_VERIFY(model.checked());
        QVERIFY(!model.newer());
        QCOMPARE(model.latest(), model.current());
    }

    void oneCheckAtATime()
    {
        MockDaemon daemon;
        daemon.set(kUpdate);
        daemon.setUpdate(release());
        // GitHub takes a moment.
        daemon.script(u"CheckUpdate"_s, { .delayMs = 200 });
        QVERIFY(daemon.up());
        DaemonClient client;
        UpdateModel model;
        model.setClient(&client);
        QTRY_VERIFY(model.available());

        model.check();
        model.check();
        QTRY_COMPARE(daemon.callsOf(u"CheckUpdate"_s), 1);
        QVERIFY(model.checking());
        model.check();
        QTRY_VERIFY(model.checked());
        QVERIFY(!model.checking());
        QTest::qWait(50);
        QCOMPARE(daemon.callsOf(u"CheckUpdate"_s), 1);

        // Again once it has answered.
        model.check();
        QTRY_COMPARE(daemon.callsOf(u"CheckUpdate"_s), 2);
    }

    void aFailureSaysWhy()
    {
        MockDaemon daemon;
        daemon.set(kUpdate);
        daemon.setUpdate(release());
        daemon.script(u"CheckUpdate"_s,
                      { .error = api::errorPrefix() + u"Failed"_s,
                        .message = u"GitHub didn't answer: the network is unreachable"_s });
        QVERIFY(daemon.up());
        DaemonClient client;
        UpdateModel model;
        model.setClient(&client);
        QTRY_VERIFY(model.available());

        model.check();
        QVERIFY(model.checking());
        QTRY_VERIFY(!model.checking());
        QCOMPARE(model.error(), u"GitHub didn't answer: the network is unreachable"_s);
        QVERIFY(!model.checked());
        QVERIFY(model.current().isEmpty());

        // The next try starts clean.
        daemon.script(u"CheckUpdate"_s, { });
        model.check();
        QVERIFY(model.error().isEmpty());
        QTRY_VERIFY(model.checked());
        QVERIFY(model.newer());
        QVERIFY(model.error().isEmpty());
    }
};

QTEST_GUILESS_MAIN(TestUpdateModel)
#include "tst_updatemodel.moc"
