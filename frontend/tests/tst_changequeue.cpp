#include "api.h"
#include "changequeue.h"
#include "daemonclient.h"
#include "mockdaemon.h"

#include <QDBusConnection>
#include <QDBusConnectionInterface>
#include <QDir>
#include <QSignalSpy>
#include <QTest>

using namespace Qt::StringLiterals;

namespace {

QString role(const ChangeQueue &queue, int row, ChangeQueue::Role role)
{
    return queue.data(queue.index(row), role).toString();
}

QString state(const ChangeQueue &queue, int row)
{
    return role(queue, row, ChangeQueue::StateRole);
}

QUrl apk(const QString &path)
{
    return QUrl::fromLocalFile(path);
}

} // namespace

class TestChangeQueue : public QObject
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

    void installsALocalFile()
    {
        MockDaemon daemon;
        daemon.script(u"InstallApk"_s, { .delayMs = 100 });
        QVERIFY(daemon.up());
        DaemonClient client;
        ChangeQueue queue;
        queue.setClient(&client);
        QSignalSpy installed(&queue, &ChangeQueue::installed);
        QSignalSpy active(&queue, &ChangeQueue::activeChanged);

        QVERIFY(queue.install(apk(u"/srv/apks/F-Droid.apk"_s)));
        QCOMPARE(queue.count(), 1);
        QCOMPARE(role(queue, 0, ChangeQueue::KindRole), u"install"_s);
        QCOMPARE(role(queue, 0, ChangeQueue::LabelRole), u"F-Droid.apk"_s);
        QCOMPARE(state(queue, 0), u"running"_s);
        QVERIFY(queue.active());

        QTRY_COMPARE(state(queue, 0), u"done"_s);
        // The package the daemon read from the APK.
        QCOMPARE(role(queue, 0, ChangeQueue::ResultRole), u"F-Droid"_s);
        QCOMPARE(installed.count(), 1);
        QCOMPARE(installed.at(0).at(0).toString(), u"F-Droid"_s);
        QCOMPARE(daemon.installed(), QStringList { u"/srv/apks/F-Droid.apk"_s });
        QVERIFY(!queue.active());
        QCOMPARE(active.count(), 2);
    }

    void takesOnlyLocalFilesAndMakesTheirPathsAbsolute()
    {
        MockDaemon daemon;
        QVERIFY(daemon.up());
        DaemonClient client;
        ChangeQueue queue;
        queue.setClient(&client);

        QVERIFY(!queue.install(QUrl(u"https://example.org/app.apk"_s)));
        QCOMPARE(queue.count(), 0);

        QVERIFY(queue.install(apk(u"apks/app.apk"_s)));
        QTRY_COMPARE(state(queue, 0), u"done"_s);
        QCOMPARE(daemon.installed(),
                 QStringList { QDir::current().absoluteFilePath(u"apks/app.apk"_s) });
    }

    void runsOneChangeAtATimeInOrder()
    {
        MockDaemon daemon;
        daemon.script(u"InstallApk"_s, { .delayMs = 200 });
        daemon.script(u"RemoveApp"_s, { .delayMs = 50 });
        QVERIFY(daemon.up());
        DaemonClient client;
        ChangeQueue queue;
        queue.setClient(&client);

        queue.install(apk(u"/srv/a.apk"_s));
        queue.install(apk(u"/srv/b.apk"_s));
        queue.remove(u"org.example.c"_s, u"Charlie"_s);
        QCOMPARE(state(queue, 0), u"running"_s);
        QCOMPARE(state(queue, 1), u"waiting"_s);
        QCOMPARE(state(queue, 2), u"waiting"_s);
        // The daemon hears of the second change only once the first is done.
        QTest::qWait(100);
        QCOMPARE(daemon.calls(), QStringList { u"InstallApk"_s });

        QTRY_COMPARE(state(queue, 2), u"done"_s);
        QCOMPARE(state(queue, 0), u"done"_s);
        QCOMPARE(state(queue, 1), u"done"_s);
        QCOMPARE(daemon.calls(),
                 (QStringList { u"InstallApk"_s, u"InstallApk"_s, u"RemoveApp"_s }));
        QCOMPARE(daemon.installed(), (QStringList { u"/srv/a.apk"_s, u"/srv/b.apk"_s }));
        QCOMPARE(daemon.removed(), QStringList { u"org.example.c"_s });
        QVERIFY(!queue.active());
    }

    void aFailedInstallSaysWhyAndTheNextOneRuns()
    {
        MockDaemon daemon;
        daemon.script(u"InstallApk"_s,
                      { .error = api::errorPrefix() + u"Failed"_s,
                        .message = u"Android did not install org.example.a"_s });
        QVERIFY(daemon.up());
        DaemonClient client;
        ChangeQueue queue;
        queue.setClient(&client);
        QSignalSpy installed(&queue, &ChangeQueue::installed);

        queue.install(apk(u"/srv/a.apk"_s));
        queue.remove(u"org.example.b"_s, u"Bravo"_s);
        QTRY_COMPARE(state(queue, 0), u"failed"_s);
        QCOMPARE(role(queue, 0, ChangeQueue::MessageRole),
                 u"Android did not install org.example.a"_s);
        QTRY_COMPARE(state(queue, 1), u"done"_s);
        QCOMPARE(installed.count(), 0);
    }

    void timeoutsKeepTheDaemonsReason()
    {
        // A Timeout before Android was ready: nothing was installed or
        // asked, so no words of ours about Android finishing it.
        const QString notReady = u"Android was not ready after 60s; it may still be booting, so "
                                 "try again in a moment"_s;
        const QString noAnswer = u"no answer in Android's uninstall dialog for org.example.b "
                                 "within 300s; it is still open"_s;
        MockDaemon daemon;
        daemon.script(u"InstallApk"_s,
                      { .error = api::errorPrefix() + u"Timeout"_s, .message = notReady });
        daemon.script(u"RemoveApp"_s,
                      { .error = api::errorPrefix() + u"Timeout"_s, .message = noAnswer });
        QVERIFY(daemon.up());
        DaemonClient client;
        ChangeQueue queue;
        queue.setClient(&client);

        queue.install(apk(u"/srv/a.apk"_s));
        queue.remove(u"org.example.b"_s, u"Bravo"_s);
        QTRY_COMPARE(state(queue, 1), u"failed"_s);
        QCOMPARE(state(queue, 0), u"failed"_s);
        QCOMPARE(role(queue, 0, ChangeQueue::MessageRole), notReady);
        QCOMPARE(role(queue, 1, ChangeQueue::MessageRole), noAnswer);
    }

    void aCancelIsAnAnswerNotAFailure()
    {
        MockDaemon daemon;
        daemon.script(u"RemoveApp"_s,
                      { .error = api::errorPrefix() + u"Cancelled"_s,
                        .message = u"the uninstall dialog was closed and org.example.a is "
                                   u"still installed"_s });
        QVERIFY(daemon.up());
        DaemonClient client;
        ChangeQueue queue;
        queue.setClient(&client);
        QSignalSpy removed(&queue, &ChangeQueue::removed);

        queue.remove(u"org.example.a"_s, u"Alpha"_s);
        QTRY_COMPARE(state(queue, 0), u"cancelled"_s);
        QCOMPARE(role(queue, 0, ChangeQueue::MessageRole), QString());
        QCOMPARE(removed.count(), 0);
    }

    void aRemovalReportsItsPackage()
    {
        MockDaemon daemon;
        QVERIFY(daemon.up());
        DaemonClient client;
        ChangeQueue queue;
        queue.setClient(&client);
        QSignalSpy removed(&queue, &ChangeQueue::removed);

        queue.remove(u"org.example.a"_s, QString());
        QCOMPARE(role(queue, 0, ChangeQueue::LabelRole), u"org.example.a"_s);
        QTRY_COMPARE(state(queue, 0), u"done"_s);
        QCOMPARE(removed.count(), 1);
        QCOMPARE(removed.at(0).at(0).toString(), u"org.example.a"_s);
    }

    void onlyFinishedChangesCanBeDismissed()
    {
        MockDaemon daemon;
        daemon.script(u"InstallApk"_s, { .delayMs = 100 });
        QVERIFY(daemon.up());
        DaemonClient client;
        ChangeQueue queue;
        queue.setClient(&client);

        queue.install(apk(u"/srv/a.apk"_s));
        queue.dismiss(0);
        QCOMPARE(queue.count(), 1);
        QTRY_COMPARE(state(queue, 0), u"done"_s);
        queue.dismiss(0);
        QCOMPARE(queue.count(), 0);
        queue.dismiss(5);
    }

    void changesWaitForAClient()
    {
        MockDaemon daemon;
        QVERIFY(daemon.up());
        DaemonClient client;
        ChangeQueue queue;
        queue.install(apk(u"/srv/a.apk"_s));
        QCOMPARE(state(queue, 0), u"waiting"_s);
        queue.setClient(&client);
        QTRY_COMPARE(state(queue, 0), u"done"_s);
    }
};

QTEST_GUILESS_MAIN(TestChangeQueue)
#include "tst_changequeue.moc"
