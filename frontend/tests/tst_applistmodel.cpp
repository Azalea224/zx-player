#include "api.h"
#include "applistmodel.h"
#include "daemonclient.h"
#include "mockdaemon.h"

#include <QDBusConnection>
#include <QDBusConnectionInterface>
#include <QDateTime>
#include <QFile>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

using namespace Qt::StringLiterals;

namespace {

/// One app as ListApps describes it (docs/api.md).
QVariantMap app(const QString &package, const QString &name, bool launchable = true,
                const QString &icon = { }, const QStringList &categories = { })
{
    return {
        { u"package"_s, package },       { u"name"_s, name }, { u"launchable"_s, launchable },
        { u"categories"_s, categories }, { u"icon"_s, icon },
    };
}

QStringList names(const AppListModel &model)
{
    QStringList names;
    for (int i = 0; i < model.rowCount(); ++i)
        names << model.data(model.index(i), AppListModel::NameRole).toString();
    return names;
}

QString busy(const AppListModel &model, int row)
{
    return model.data(model.index(row), AppListModel::BusyRole).toString();
}

void setModified(const QString &path, qint64 secs)
{
    QFile file(path);
    QVERIFY(file.open(QIODevice::ReadWrite));
    QVERIFY(file.setFileTime(QDateTime::fromSecsSinceEpoch(secs),
                             QFileDevice::FileModificationTime));
}

const QVariantMap kRunning = { { u"State"_s, u"running"_s }, { u"Ready"_s, true } };

/// A daemon with ListCachedApps (docs/frontend.md, "F6").
const QVariantMap kCachedList = {
    { u"Capabilities"_s, QStringList { u"launch"_s, u"install"_s, u"remove"_s, u"cached-list"_s } },
};

} // namespace

class TestAppListModel : public QObject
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

    void listsOnceAndroidIsReady()
    {
        MockDaemon daemon;
        daemon.set({ { u"State"_s, u"running"_s }, { u"Ready"_s, false } });
        daemon.setApps(
                { app(u"org.example.b"_s, u"Bravo"_s), app(u"org.example.a"_s, u"alpha"_s) });
        QVERIFY(daemon.up());
        DaemonClient client;
        AppListModel model;
        model.setClient(&client);
        QTRY_VERIFY(client.available());
        // Still booting: Android's list would be partial.
        QTest::qWait(50);
        QCOMPARE(daemon.callsOf(u"ListApps"_s), 0);
        QVERIFY(!model.loaded());

        daemon.set({ { u"Ready"_s, true } });
        QTRY_VERIFY(model.loaded());
        QCOMPARE(names(model), (QStringList { u"alpha"_s, u"Bravo"_s }));
        QCOMPARE(daemon.callsOf(u"ListApps"_s), 1);
        QCOMPARE(model.nameOf(u"org.example.b"_s), u"Bravo"_s);
        QCOMPARE(model.nameOf(u"org.example.gone"_s), u"org.example.gone"_s);
        QCOMPARE(model.rowOf(u"org.example.b"_s), 1);
        QCOMPARE(model.rowOf(u"org.example.gone"_s), -1);
    }

    void showsLauncherAppsByDefaultAndEveryPackageOnRequest()
    {
        MockDaemon daemon;
        daemon.set(kRunning);
        daemon.setApps({
                app(u"com.android.calculator2"_s, u"Calculator"_s),
                app(u"android"_s, u"Android System"_s, false),
                app(u"org.example.ten"_s, u"app 10"_s),
                app(u"org.example.nine"_s, u"app 9"_s),
        });
        QVERIFY(daemon.up());
        DaemonClient client;
        AppListModel model;
        model.setClient(&client);
        QTRY_VERIFY(model.loaded());
        // Sorted as people read: "app 9" before "app 10".
        QCOMPARE(names(model), (QStringList { u"app 9"_s, u"app 10"_s, u"Calculator"_s }));

        model.setShowAll(true);
        QCOMPARE(names(model),
                 (QStringList { u"Android System"_s, u"app 9"_s, u"app 10"_s, u"Calculator"_s }));
        // Filtering needs no new list.
        QCOMPARE(daemon.callsOf(u"ListApps"_s), 1);
    }

    void theSearchShowsMatchingNamesAndPackages()
    {
        MockDaemon daemon;
        daemon.set(kRunning);
        daemon.setApps({
                app(u"com.android.calculator2"_s, u"Calculator"_s, true, u"/icons/calc.png"_s),
                app(u"com.android.deskclock"_s, u"Clock"_s),
                app(u"org.fdroid.fdroid"_s, u"F-Droid"_s),
        });
        QVERIFY(daemon.up());
        DaemonClient client;
        AppListModel model;
        model.setClient(&client);
        QTRY_VERIFY(model.loaded());

        QSignalSpy packages(&model, &AppListModel::packagesChanged);
        model.setFilterText(u"cl"_s);
        QCOMPARE(names(model), (QStringList { u"Clock"_s }));
        // Every package is still known, as Home's offer of a store needs.
        QCOMPARE(model.packages().size(), 3);
        QVERIFY(model.packages().contains(u"org.fdroid.fdroid"_s));
        QCOMPARE(packages.count(), 0);
        // The package counts too, in any case.
        model.setFilterText(u" ANDROID "_s);
        QCOMPARE(names(model), (QStringList { u"Calculator"_s, u"Clock"_s }));
        model.setFilterText(u"nothing like it"_s);
        QCOMPARE(model.count(), 0);
        // Its icon, also while hidden.
        QCOMPARE(model.iconUrlOf(u"com.android.calculator2"_s).toLocalFile(), u"/icons/calc.png"_s);
        QCOMPARE(model.iconUrlOf(u"org.example.none"_s), QUrl());
        model.setFilterText(QString());
        QCOMPARE(model.count(), 3);
        QCOMPARE(daemon.callsOf(u"ListApps"_s), 1);
    }

    void appsChangedUpdatesTheRowsInPlace()
    {
        MockDaemon daemon;
        daemon.set(kRunning);
        daemon.setApps({ app(u"org.example.a"_s, u"alpha"_s), app(u"org.example.b"_s, u"bravo"_s),
                         app(u"org.example.c"_s, u"charlie"_s) });
        QVERIFY(daemon.up());
        DaemonClient client;
        AppListModel model;
        model.setClient(&client);
        QTRY_VERIFY(model.loaded());
        QSignalSpy reset(&model, &AppListModel::modelReset);
        QSignalSpy inserted(&model, &AppListModel::rowsInserted);
        QSignalSpy removed(&model, &AppListModel::rowsRemoved);
        QSignalSpy changed(&model, &AppListModel::dataChanged);

        // bravo removed, delta installed, alpha updated.
        daemon.setApps({ app(u"org.example.a"_s, u"alpha"_s, true, { }, { u"GAME"_s }),
                         app(u"org.example.c"_s, u"charlie"_s),
                         app(u"org.example.d"_s, u"delta"_s) });
        daemon.emitAppsChanged();
        QTRY_COMPARE(names(model), (QStringList { u"alpha"_s, u"charlie"_s, u"delta"_s }));
        QCOMPARE(reset.count(), 0);
        QCOMPARE(removed.count(), 1);
        QCOMPARE(inserted.count(), 1);
        QCOMPARE(changed.count(), 1);
        QCOMPARE(model.data(model.index(0), AppListModel::CategoriesRole).toStringList(),
                 QStringList { u"GAME"_s });
    }

    void refreshesAskedForDuringOneRunOnceMore()
    {
        MockDaemon daemon;
        daemon.script(u"ListApps"_s, { .delayMs = 150 });
        daemon.set(kRunning);
        daemon.setApps({ app(u"org.example.a"_s, u"alpha"_s) });
        QVERIFY(daemon.up());
        DaemonClient client;
        AppListModel model;
        model.setClient(&client);
        QTRY_VERIFY(model.loaded());
        QTRY_VERIFY(!model.loading());
        QCOMPARE(daemon.callsOf(u"ListApps"_s), 1);

        // AppsChanged can come twice for one change (api.md).
        daemon.emitAppsChanged();
        daemon.emitAppsChanged();
        daemon.emitAppsChanged();
        QTest::qWait(800);
        QVERIFY(!model.loading());
        QCOMPARE(daemon.callsOf(u"ListApps"_s), 3);
    }

    void neverListsOnFreezingOrWaking()
    {
        MockDaemon daemon;
        daemon.set(kRunning);
        daemon.setApps({ app(u"org.example.a"_s, u"alpha"_s) });
        QVERIFY(daemon.up());
        DaemonClient client;
        AppListModel model;
        model.setClient(&client);
        QTRY_VERIFY(model.loaded());

        // ListApps would thaw a frozen Android (api.md).
        daemon.set({ { u"State"_s, u"frozen"_s } });
        QTRY_COMPARE(client.state(), u"frozen"_s);
        daemon.set({ { u"State"_s, u"running"_s } });
        QTRY_COMPARE(client.state(), u"running"_s);
        QTest::qWait(50);
        QCOMPARE(daemon.callsOf(u"ListApps"_s), 1);
    }

    void keepsTheListWhileAndroidIsOff()
    {
        MockDaemon daemon;
        daemon.set(kRunning);
        daemon.setApps(
                { app(u"org.example.a"_s, u"alpha"_s), app(u"org.example.b"_s, u"bravo"_s) });
        QVERIFY(daemon.up());
        DaemonClient client;
        AppListModel model;
        model.setClient(&client);
        QTRY_VERIFY(model.loaded());

        daemon.set({ { u"State"_s, u"stopped"_s }, { u"Ready"_s, false } });
        QTRY_COMPARE(client.state(), u"stopped"_s);
        QCOMPARE(model.count(), 2);

        // Started again: listed again once Ready.
        daemon.set({ { u"State"_s, u"running"_s } });
        QTRY_COMPARE(client.state(), u"running"_s);
        QTest::qWait(50);
        QCOMPARE(daemon.callsOf(u"ListApps"_s), 1);
        daemon.set({ { u"Ready"_s, true } });
        QTRY_COMPARE(daemon.callsOf(u"ListApps"_s), 2);
    }

    void listsAgainWhenTheDaemonComesBack()
    {
        DaemonClient client;
        AppListModel model;
        model.setClient(&client);
        {
            MockDaemon daemon;
            daemon.set(kRunning);
            daemon.setApps({ app(u"org.example.a"_s, u"alpha"_s) });
            QVERIFY(daemon.up());
            QTRY_COMPARE(names(model), QStringList { u"alpha"_s });
            daemon.down();
            QTRY_VERIFY(!client.available());
        }
        MockDaemon again;
        again.set(kRunning);
        again.setApps({ app(u"org.example.a"_s, u"alpha"_s), app(u"org.example.b"_s, u"bravo"_s) });
        QVERIFY(again.up());
        QTRY_COMPARE(names(model), (QStringList { u"alpha"_s, u"bravo"_s }));
    }

    void launchingMarksTheAppUntilAnswered()
    {
        MockDaemon daemon;
        daemon.script(u"LaunchApp"_s, { .delayMs = 200 });
        daemon.set(kRunning);
        daemon.setApps({ app(u"org.example.a"_s, u"alpha"_s) });
        QVERIFY(daemon.up());
        DaemonClient client;
        AppListModel model;
        model.setClient(&client);
        QTRY_VERIFY(model.loaded());
        QSignalSpy changed(&model, &AppListModel::dataChanged);

        model.launch(u"org.example.a"_s);
        QCOMPARE(busy(model, 0), u"opening"_s);
        QCOMPARE(changed.count(), 1);
        QCOMPARE(changed.at(0).at(2).value<QList<int>>(), QList<int> { AppListModel::BusyRole });
        // A second click meanwhile asks nothing.
        model.launch(u"org.example.a"_s);
        QTRY_COMPARE(busy(model, 0), QString());
        QCOMPARE(daemon.launched(), QStringList { u"org.example.a"_s });
    }

    void aFailedLaunchIsReported()
    {
        MockDaemon daemon;
        daemon.script(u"LaunchApp"_s,
                      { .error = api::errorPrefix() + u"NotRunning"_s,
                        .message = u"Waydroid session is stopped"_s });
        daemon.set(kRunning);
        daemon.setApps({ app(u"org.example.a"_s, u"alpha"_s) });
        QVERIFY(daemon.up());
        DaemonClient client;
        AppListModel model;
        model.setClient(&client);
        QTRY_VERIFY(model.loaded());
        QSignalSpy failed(&model, &AppListModel::failed);

        model.launch(u"org.example.a"_s);
        QTRY_COMPARE(failed.count(), 1);
        QCOMPARE(failed.at(0),
                 (QVariantList { u"LaunchApp"_s, u"org.example.a"_s, u"NotRunning"_s,
                                 u"Waydroid session is stopped"_s }));
        QCOMPARE(busy(model, 0), QString());
    }

    void listsTheLauncherEntriesInEveryState()
    {
        MockDaemon daemon;
        daemon.set(kCachedList);
        daemon.setCachedApps(
                { app(u"org.example.b"_s, u"bravo"_s), app(u"org.example.a"_s, u"alpha"_s) });
        QVERIFY(daemon.up());
        DaemonClient client;
        AppListModel model;
        model.setClient(&client);
        // Android is off, and the apps are there all the same.
        QTRY_VERIFY(model.loaded());
        QCOMPARE(names(model), (QStringList { u"alpha"_s, u"bravo"_s }));
        QCOMPARE(daemon.callsOf(u"ListCachedApps"_s), 1);

        // Android's state alone changes nothing: no listing, so no thaw.
        const QList<QVariantMap> states = {
            { { u"State"_s, u"starting"_s } },
            { { u"State"_s, u"running"_s } },
            kRunning,
            { { u"State"_s, u"frozen"_s } },
            { { u"State"_s, u"stopped"_s }, { u"Ready"_s, false } },
        };
        for (const QVariantMap &state : states) {
            daemon.set(state);
            QTRY_COMPARE(client.state(), state.value(u"State"_s).toString());
            QVERIFY(!model.loading());
        }
        QCOMPARE(daemon.callsOf(u"ListCachedApps"_s), 1);
        QCOMPARE(daemon.callsOf(u"ListApps"_s), 0);

        // The entries changed.
        daemon.setCachedApps({ app(u"org.example.a"_s, u"alpha"_s) });
        daemon.emitAppsChanged();
        QTRY_COMPARE(model.count(), 1);
        QCOMPARE(daemon.callsOf(u"ListCachedApps"_s), 2);
    }

    void everyPackageComesFromAndroid()
    {
        MockDaemon daemon;
        daemon.set(kCachedList);
        daemon.set(kRunning);
        daemon.setCachedApps({ app(u"org.example.a"_s, u"alpha"_s) });
        daemon.setApps({ app(u"org.example.a"_s, u"alpha"_s),
                         app(u"org.example.lib"_s, u"lib"_s, false) });
        QVERIFY(daemon.up());
        DaemonClient client;
        AppListModel model;
        model.setClient(&client);
        QTRY_VERIFY(model.loaded());

        model.setShowAll(true);
        QTRY_COMPARE(model.count(), 2);
        QCOMPARE(daemon.callsOf(u"ListApps"_s), 1);

        // Back to the launcher apps, from their entries.
        model.setShowAll(false);
        QCOMPARE(model.count(), 1);
        QTRY_COMPARE(daemon.callsOf(u"ListCachedApps"_s), 2);
        QTRY_VERIFY(!model.loading());

        // With Android off, every package can't be listed: the list stays.
        daemon.set({ { u"State"_s, u"stopped"_s }, { u"Ready"_s, false } });
        QTRY_COMPARE(client.state(), u"stopped"_s);
        model.setShowAll(true);
        QVERIFY(!model.loading());
        QCOMPARE(daemon.callsOf(u"ListApps"_s), 1);
        QCOMPARE(model.count(), 1);
    }

    void aDaemonWithCachedListIsListedFromIt()
    {
        // An older daemon first, replaced by one with ListCachedApps.
        MockDaemon daemon;
        daemon.set(kRunning);
        daemon.setApps({ app(u"org.example.a"_s, u"alpha"_s) });
        daemon.setCachedApps({ app(u"org.example.a"_s, u"alpha"_s) });
        QVERIFY(daemon.up());
        DaemonClient client;
        AppListModel model;
        model.setClient(&client);
        QTRY_VERIFY(model.loaded());
        QCOMPARE(daemon.callsOf(u"ListApps"_s), 1);
        QCOMPARE(daemon.callsOf(u"ListCachedApps"_s), 0);

        daemon.set(kCachedList);
        QTRY_COMPARE(daemon.callsOf(u"ListCachedApps"_s), 1);
        QCOMPARE(daemon.callsOf(u"ListApps"_s), 1);
    }

    void aClickWhileOffStartsAndroidThenLaunches()
    {
        MockDaemon daemon;
        daemon.set(kCachedList);
        daemon.setCachedApps(
                { app(u"org.example.a"_s, u"alpha"_s), app(u"org.example.b"_s, u"bravo"_s) });
        QVERIFY(daemon.up());
        DaemonClient client;
        AppListModel model;
        model.setClient(&client);
        QTRY_VERIFY(model.loaded());

        model.launch(u"org.example.a"_s);
        QCOMPARE(busy(model, 0), u"starting"_s);
        QTRY_COMPARE(daemon.callsOf(u"Start"_s), 1);
        // Android coming up: another click waits too, without a second Start.
        daemon.set({ { u"State"_s, u"running"_s } });
        QTRY_COMPARE(client.state(), u"running"_s);
        model.launch(u"org.example.b"_s);
        QCOMPARE(busy(model, 1), u"starting"_s);
        QCOMPARE(daemon.launched(), QStringList());

        // Ready: both launch, in the order clicked.
        daemon.set({ { u"Ready"_s, true } });
        QTRY_COMPARE(daemon.launched(), (QStringList { u"org.example.a"_s, u"org.example.b"_s }));
        QTRY_COMPARE(busy(model, 0), QString());
        QTRY_COMPARE(busy(model, 1), QString());
        QCOMPARE(daemon.callsOf(u"Start"_s), 1);
    }

    void aClickRightAfterStopStillStartsAndroid()
    {
        // The state says stopped before Stop has answered.
        MockDaemon daemon;
        daemon.script(u"Stop"_s, { .delayMs = 200 });
        daemon.set(kCachedList);
        daemon.setCachedApps({ app(u"org.example.a"_s, u"alpha"_s) });
        QVERIFY(daemon.up());
        DaemonClient client;
        AppListModel model;
        model.setClient(&client);
        QTRY_VERIFY(model.loaded());

        client.stop();
        QVERIFY(client.busy());
        model.launch(u"org.example.a"_s);
        QCOMPARE(busy(model, 0), u"starting"_s);
        QCOMPARE(daemon.callsOf(u"Start"_s), 0);
        QTRY_COMPARE(daemon.callsOf(u"Start"_s), 1);
        QCOMPARE(busy(model, 0), u"starting"_s);
    }

    void aFailedStartEndsTheWait()
    {
        MockDaemon daemon;
        daemon.script(u"Start"_s,
                      { .error = api::errorPrefix() + u"Failed"_s,
                        .message = u"Wayland socket /run/user/1000/wayland-1 does not exist"_s });
        daemon.set(kCachedList);
        daemon.setCachedApps({ app(u"org.example.a"_s, u"alpha"_s) });
        QVERIFY(daemon.up());
        DaemonClient client;
        AppListModel model;
        model.setClient(&client);
        QTRY_VERIFY(model.loaded());
        QSignalSpy failed(&model, &AppListModel::failed);

        model.launch(u"org.example.a"_s);
        QCOMPARE(busy(model, 0), u"starting"_s);
        QTRY_COMPARE(busy(model, 0), QString());
        QCOMPARE(daemon.launched(), QStringList());
        // The window's banner for Start says why: nothing more from the list.
        QCOMPARE(failed.count(), 0);
    }

    void waitingForAndroidHasALimit()
    {
        using namespace std::chrono_literals;
        MockDaemon daemon;
        daemon.set(kCachedList);
        daemon.setCachedApps({ app(u"org.example.a"_s, u"alpha"_s) });
        QVERIFY(daemon.up());
        DaemonClient client;
        AppListModel model;
        model.setLaunchWait(100ms);
        model.setClient(&client);
        QTRY_VERIFY(model.loaded());
        QSignalSpy failed(&model, &AppListModel::failed);

        model.launch(u"org.example.a"_s);
        QCOMPARE(busy(model, 0), u"starting"_s);
        QTRY_COMPARE(failed.count(), 1);
        QCOMPARE(failed.at(0).value(0), u"LaunchApp"_s);
        QCOMPARE(failed.at(0).value(1), u"org.example.a"_s);
        QCOMPARE(failed.at(0).value(2), u"Timeout"_s);
        QCOMPARE(busy(model, 0), QString());
        QCOMPARE(daemon.launched(), QStringList());
    }

    void aClickWhileBootingWaitsAndStopEndsIt()
    {
        MockDaemon daemon;
        daemon.set(kCachedList);
        daemon.set({ { u"State"_s, u"running"_s } });
        daemon.setCachedApps({ app(u"org.example.a"_s, u"alpha"_s) });
        QVERIFY(daemon.up());
        DaemonClient client;
        AppListModel model;
        model.setClient(&client);
        QTRY_VERIFY(model.loaded());
        QSignalSpy failed(&model, &AppListModel::failed);

        // Booting: no Start, just the wait.
        model.launch(u"org.example.a"_s);
        QCOMPARE(busy(model, 0), u"starting"_s);
        // Someone stops Android meanwhile: no more reason to wait.
        daemon.set({ { u"State"_s, u"stopping"_s } });
        QTRY_COMPARE(busy(model, 0), QString());
        QCOMPARE(daemon.callsOf(u"Start"_s), 0);
        QCOMPARE(daemon.launched(), QStringList());
        QCOMPARE(failed.count(), 0);
    }

    void aFailedListingSaysWhy()
    {
        const QString why = u"`waydroid app list` timed out after 15s"_s;
        MockDaemon daemon;
        daemon.script(u"ListApps"_s, { .error = api::errorPrefix() + u"Failed"_s, .message = why });
        daemon.set(kRunning);
        daemon.setApps({ app(u"org.example.a"_s, u"alpha"_s) });
        QVERIFY(daemon.up());
        DaemonClient client;
        AppListModel model;
        QSignalSpy failed(&model, &AppListModel::failed);
        model.setClient(&client);
        QTRY_COMPARE(model.listError(), why);
        QVERIFY(!model.loading());
        QVERIFY(!model.loaded());
        QCOMPARE(failed.count(), 1);
        QCOMPARE(failed.at(0), (QVariantList { u"ListApps"_s, QString(), u"Failed"_s, why }));

        // Trying again, this time with success.
        daemon.script(u"ListApps"_s, { });
        model.refresh();
        QTRY_VERIFY(model.loaded());
        QCOMPARE(model.listError(), QString());
        QCOMPARE(model.count(), 1);
    }

    void androidGoingDownWhileListingIsNoFailure()
    {
        MockDaemon daemon;
        daemon.script(u"ListApps"_s,
                      { .error = api::errorPrefix() + u"NotRunning"_s,
                        .message = u"Waydroid session is stopped"_s });
        daemon.set(kRunning);
        QVERIFY(daemon.up());
        DaemonClient client;
        AppListModel model;
        QSignalSpy failed(&model, &AppListModel::failed);
        model.setClient(&client);
        QTRY_COMPARE(daemon.callsOf(u"ListApps"_s), 1);
        QTRY_VERIFY(!model.loading());
        QCOMPARE(model.listError(), QString());
        QCOMPARE(failed.count(), 0);
    }

    void iconUrlsChangeWithTheirFile()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString icon = dir.filePath(u"org.example.a.png"_s);
        {
            QFile file(icon);
            QVERIFY(file.open(QIODevice::WriteOnly));
            file.write("not really a PNG");
        }
        setModified(icon, 1'700'000'000);
        MockDaemon daemon;
        daemon.set(kRunning);
        daemon.setApps({ app(u"org.example.a"_s, u"alpha"_s, true, icon),
                         app(u"org.example.b"_s, u"bravo"_s) });
        QVERIFY(daemon.up());
        DaemonClient client;
        AppListModel model;
        model.setClient(&client);
        QTRY_VERIFY(model.loaded());
        const QUrl first = model.data(model.index(0), AppListModel::IconRole).toUrl();
        QCOMPARE(first.toLocalFile(), icon);
        QCOMPARE(model.data(model.index(1), AppListModel::IconRole).toUrl(), QUrl());

        // An update rewrote the icon: Image must not keep the old one.
        setModified(icon, 1'700'000'060);
        daemon.emitAppsChanged();
        QTRY_VERIFY(model.data(model.index(0), AppListModel::IconRole).toUrl() != first);
        QCOMPARE(model.data(model.index(0), AppListModel::IconRole).toUrl().toLocalFile(), icon);
    }
};

QTEST_GUILESS_MAIN(TestAppListModel)
#include "tst_applistmodel.moc"
