#include "api.h"
#include "daemonclient.h"
#include "mockdaemon.h"
#include "networkmodel.h"

#include <QDBusConnection>
#include <QDBusConnectionInterface>
#include <QSignalSpy>
#include <QTest>

using namespace Qt::StringLiterals;

namespace {

/// A daemon with network options (docs/api.md).
const QVariantMap kNetwork = {
    { u"Capabilities"_s, QStringList { u"launch"_s, u"images"_s, u"network"_s } },
};

/// What GetNetwork answers on a machine that can block QUIC.
QVariantMap options(bool blocked = false)
{
    return {
        { u"supported"_s, true },
        { u"reason"_s, QString() },
        { u"quic_blocked"_s, blocked },
        { u"busy"_s, false },
    };
}

} // namespace

class TestNetworkModel : public QObject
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

    void readsTheOptions()
    {
        MockDaemon daemon;
        daemon.set(kNetwork);
        daemon.setNetwork(options(true));
        QVERIFY(daemon.up());
        DaemonClient client;
        NetworkModel model;
        model.setClient(&client);
        QTRY_VERIFY(model.available());
        QTRY_VERIFY(model.loaded());
        QVERIFY(model.supported());
        QVERIFY(model.quicBlocked());
        QVERIFY(!model.busy());
        QVERIFY(model.reason().isEmpty() && model.error().isEmpty());
    }

    void aDaemonWithoutNetworkIsNotAsked()
    {
        MockDaemon daemon;
        QVERIFY(daemon.up());
        DaemonClient client;
        NetworkModel model;
        model.setClient(&client);
        QTRY_VERIFY(client.available());
        QVERIFY(!model.available());
        model.refresh();
        model.setQuicBlocked(true);
        QTest::qWait(50);
        QCOMPARE(daemon.calls(), QStringList());
        QVERIFY(!model.busy());
    }

    void saysWhyItCantBlock()
    {
        MockDaemon daemon;
        daemon.set(kNetwork);
        daemon.setNetwork({
                { u"supported"_s, false },
                { u"reason"_s, u"it needs nftables (nft)"_s },
                { u"quic_blocked"_s, false },
                { u"busy"_s, false },
        });
        QVERIFY(daemon.up());
        DaemonClient client;
        NetworkModel model;
        model.setClient(&client);
        QTRY_VERIFY(model.loaded());
        QVERIFY(!model.supported());
        QCOMPARE(model.reason(), u"it needs nftables (nft)"_s);
    }

    void blocksQuic()
    {
        MockDaemon daemon;
        daemon.set(kNetwork);
        daemon.setNetwork(options());
        // The password dialog takes a moment.
        daemon.script(u"SetQuicBlocked"_s, { .delayMs = 200 });
        QVERIFY(daemon.up());
        DaemonClient client;
        NetworkModel model;
        model.setClient(&client);
        QTRY_VERIFY(model.loaded());
        QSignalSpy finished(&model, &NetworkModel::finished);

        model.setQuicBlocked(true);
        QVERIFY(model.busy());
        // One change at a time.
        model.setQuicBlocked(false);
        QTRY_COMPARE(daemon.quicChanges(), QList<bool> { true });
        const qsizetype reads = daemon.callsOf(u"GetNetwork"_s);
        QTRY_COMPARE(finished.size(), 1);
        QCOMPARE(finished.at(0).at(0).toString(), u"changed"_s);
        QVERIFY(!model.busy());
        QVERIFY(model.quicBlocked());
        QVERIFY(model.error().isEmpty());
        // Read again, to be sure.
        QTRY_COMPARE(daemon.callsOf(u"GetNetwork"_s), reads + 1);
        QCOMPARE(daemon.quicChanges(), QList<bool> { true });

        model.setQuicBlocked(false);
        QTRY_COMPARE(finished.size(), 2);
        QTRY_VERIFY(!model.quicBlocked());
    }

    void aDismissedDialogChangesNothing()
    {
        MockDaemon daemon;
        daemon.set(kNetwork);
        daemon.setNetwork(options());
        daemon.script(u"SetQuicBlocked"_s,
                      { .error = api::errorPrefix() + u"Cancelled"_s,
                        .message = u"The password dialog was dismissed"_s });
        QVERIFY(daemon.up());
        DaemonClient client;
        NetworkModel model;
        model.setClient(&client);
        QTRY_VERIFY(model.loaded());
        QSignalSpy finished(&model, &NetworkModel::finished);

        model.setQuicBlocked(true);
        QTRY_COMPARE(finished.size(), 1);
        QCOMPARE(finished.at(0).at(0).toString(), u"cancelled"_s);
        QVERIFY(!model.quicBlocked() && !model.busy());
        // Not an error: the user said no.
        QVERIFY(model.error().isEmpty());
    }

    void aFailureSaysWhy()
    {
        MockDaemon daemon;
        daemon.set(kNetwork);
        daemon.setNetwork(options());
        daemon.script(u"SetQuicBlocked"_s,
                      { .error = api::errorPrefix() + u"Failed"_s,
                        .message = u"Error: Could not process rule"_s });
        QVERIFY(daemon.up());
        DaemonClient client;
        NetworkModel model;
        model.setClient(&client);
        QTRY_VERIFY(model.loaded());
        QSignalSpy finished(&model, &NetworkModel::finished);

        model.setQuicBlocked(true);
        QTRY_COMPARE(finished.size(), 1);
        QCOMPARE(finished.at(0).at(0).toString(), u"failed"_s);
        QCOMPARE(model.error(), u"Error: Could not process rule"_s);
        QVERIFY(!model.quicBlocked() && !model.busy());

        // The next try starts clean.
        daemon.script(u"SetQuicBlocked"_s, { });
        model.setQuicBlocked(true);
        QVERIFY(model.error().isEmpty());
        QTRY_VERIFY(model.quicBlocked());
    }

    void aChangeFromElsewhereKeepsItBusy()
    {
        MockDaemon daemon;
        daemon.set(kNetwork);
        QVariantMap busy = options();
        busy[u"busy"_s] = true;
        daemon.setNetwork(busy);
        QVERIFY(daemon.up());
        DaemonClient client;
        NetworkModel model;
        model.setClient(&client);
        QTRY_VERIFY(model.loaded());
        QVERIFY(model.busy());
        model.setQuicBlocked(true);
        QTest::qWait(50);
        QCOMPARE(daemon.callsOf(u"SetQuicBlocked"_s), 0);
    }
};

QTEST_GUILESS_MAIN(TestNetworkModel)
#include "tst_networkmodel.moc"
