#include "api.h"
#include "daemonclient.h"
#include "mockdaemon.h"
#include "tuningmodel.h"

#include <QDBusConnection>
#include <QDBusConnectionInterface>
#include <QSignalSpy>
#include <QTest>

using namespace Qt::StringLiterals;

namespace {

/// A daemon with Android's properties (docs/api.md).
const QVariantMap kTuning = {
    { u"Capabilities"_s, QStringList { u"launch"_s, u"tuning"_s } },
};

/// What GetTuning answers where the properties can be changed.
QVariantMap properties()
{
    return {
        { u"supported"_s, true },
        { u"reason"_s, QString() },
        { u"density"_s, QVariant::fromValue(240U) },
        { u"device"_s, QString() },
        { u"devices"_s, QStringList { u"pixel-7-pro"_s, u"rog-phone-7"_s } },
        { u"device_names"_s, QStringList { u"Google Pixel 7 Pro"_s, u"ASUS ROG Phone 7"_s } },
        { u"reconnect"_s, false },
        { u"reconnect_known"_s, true },
        { u"navbar"_s, false },
        { u"busy"_s, false },
    };
}

} // namespace

class TestTuningModel : public QObject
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

    void readsTheProperties()
    {
        MockDaemon daemon;
        daemon.set(kTuning);
        daemon.setTuning(properties());
        QVERIFY(daemon.up());
        DaemonClient client;
        TuningModel model;
        model.setClient(&client);
        QTRY_VERIFY(model.available());
        QTRY_VERIFY(model.loaded());
        QVERIFY(model.supported());
        QCOMPARE(model.density(), 240);
        QCOMPARE(model.device(), QString());
        QCOMPARE(model.devices(), (QStringList { u"pixel-7-pro"_s, u"rog-phone-7"_s }));
        QCOMPARE(model.deviceNames().size(), 2);
        QVERIFY(!model.reconnect());
        QVERIFY(model.reconnectKnown());
        QVERIFY(!model.navbar());
        QVERIFY(!model.busy());
        QVERIFY(model.reason().isEmpty() && model.error().isEmpty());
    }

    void aDaemonWithoutThemIsNotAsked()
    {
        MockDaemon daemon;
        QVERIFY(daemon.up());
        DaemonClient client;
        TuningModel model;
        model.setClient(&client);
        QTRY_VERIFY(client.available());
        QVERIFY(!model.available());
        model.refresh();
        model.set({ { u"density"_s, 320 } });
        QTest::qWait(50);
        QCOMPARE(daemon.calls(), QStringList());
        QVERIFY(!model.busy());
    }

    void optionsGoOutWithTheDaemonsTypes()
    {
        // As QML hands them over: numbers are doubles.
        const QVariantMap typed = TuningModel::typed({
                { u"density"_s, 320.0 },
                { u"device"_s, u"pixel-7-pro"_s },
                { u"reconnect"_s, true },
                { u"navbar"_s, false },
                { u"somethingElse"_s, 1 },
        });
        QCOMPARE(typed.size(), 4);
        QCOMPARE(typed.value(u"navbar"_s).metaType(), QMetaType::fromType<bool>());
        QCOMPARE(typed.value(u"density"_s).metaType(), QMetaType::fromType<uint>());
        QCOMPARE(typed.value(u"density"_s).toUInt(), 320U);
        QCOMPARE(typed.value(u"device"_s).metaType(), QMetaType::fromType<QString>());
        QCOMPARE(typed.value(u"reconnect"_s).metaType(), QMetaType::fromType<bool>());
        QVERIFY(TuningModel::typed({ }).isEmpty());
    }

    void changesOnlyWhatIsAsked()
    {
        MockDaemon daemon;
        daemon.set(kTuning);
        daemon.setTuning(properties());
        // Android stops, then the password dialog.
        daemon.script(u"SetTuning"_s, { .delayMs = 200 });
        QVERIFY(daemon.up());
        DaemonClient client;
        TuningModel model;
        model.setClient(&client);
        QTRY_VERIFY(model.loaded());
        QSignalSpy finished(&model, &TuningModel::finished);

        model.set({ { u"density"_s, 320.0 } });
        QVERIFY(model.busy());
        // One change at a time, and nothing for no options.
        model.set({ { u"reconnect"_s, true } });
        QTRY_COMPARE(daemon.tuningChanges().size(), 1);
        const QVariantMap sent = daemon.tuningChanges().constFirst();
        QCOMPARE(sent.keys(), QStringList { u"density"_s });
        QCOMPARE(sent.value(u"density"_s).metaType(), QMetaType::fromType<uint>());
        const qsizetype reads = daemon.callsOf(u"GetTuning"_s);
        QTRY_COMPARE(finished.size(), 1);
        QCOMPARE(finished.at(0).at(0).toString(), u"changed"_s);
        QVERIFY(!model.busy());
        // Read again: the daemon's word on what holds.
        QTRY_COMPARE(daemon.callsOf(u"GetTuning"_s), reads + 1);
        QTRY_COMPARE(model.density(), 320);
        QVERIFY(!model.reconnect());

        model.set({ });
        QVERIFY(!model.busy());
        model.set({ { u"reconnect"_s, true }, { u"density"_s, 0 } });
        QTRY_COMPARE(finished.size(), 2);
        QTRY_VERIFY(model.reconnect());
        QCOMPARE(model.density(), 0);
        QCOMPARE(daemon.tuningChanges().size(), 2);
    }

    void aDismissedDialogChangesNothing()
    {
        MockDaemon daemon;
        daemon.set(kTuning);
        daemon.setTuning(properties());
        daemon.script(u"SetTuning"_s,
                      { .error = api::errorPrefix() + u"Cancelled"_s,
                        .message = u"The password dialog was dismissed"_s });
        QVERIFY(daemon.up());
        DaemonClient client;
        TuningModel model;
        model.setClient(&client);
        QTRY_VERIFY(model.loaded());
        QSignalSpy finished(&model, &TuningModel::finished);

        model.set({ { u"density"_s, 320 } });
        QTRY_COMPARE(finished.size(), 1);
        QCOMPARE(finished.at(0).at(0).toString(), u"cancelled"_s);
        QVERIFY(!model.busy());
        QCOMPARE(model.density(), 240);
        // Not an error: the user said no.
        QVERIFY(model.error().isEmpty());
    }

    void aFailureSaysWhy()
    {
        MockDaemon daemon;
        daemon.set(kTuning);
        daemon.setTuning(properties());
        daemon.script(u"SetTuning"_s,
                      { .error = api::errorPrefix() + u"Busy"_s,
                        .message = u"ARM translation is being changed"_s });
        QVERIFY(daemon.up());
        DaemonClient client;
        TuningModel model;
        model.setClient(&client);
        QTRY_VERIFY(model.loaded());
        QSignalSpy finished(&model, &TuningModel::finished);

        model.set({ { u"density"_s, 320 } });
        QTRY_COMPARE(finished.size(), 1);
        QCOMPARE(finished.at(0).at(0).toString(), u"failed"_s);
        QCOMPARE(model.error(), u"ARM translation is being changed"_s);
        QVERIFY(!model.busy());

        // The next try starts clean.
        daemon.script(u"SetTuning"_s, { });
        model.set({ { u"density"_s, 320 } });
        QVERIFY(model.error().isEmpty());
        QTRY_COMPARE(model.density(), 320);
    }

    void aChangeFromElsewhereKeepsItBusy()
    {
        MockDaemon daemon;
        daemon.set(kTuning);
        QVariantMap busy = properties();
        busy[u"busy"_s] = true;
        daemon.setTuning(busy);
        QVERIFY(daemon.up());
        DaemonClient client;
        TuningModel model;
        model.setClient(&client);
        QTRY_VERIFY(model.loaded());
        QVERIFY(model.busy());
        model.set({ { u"density"_s, 320 } });
        QTest::qWait(50);
        QCOMPARE(daemon.callsOf(u"SetTuning"_s), 0);
    }
};

QTEST_GUILESS_MAIN(TestTuningModel)
#include "tst_tuningmodel.moc"
