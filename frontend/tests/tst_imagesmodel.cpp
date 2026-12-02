#include "api.h"
#include "daemonclient.h"
#include "imagesmodel.h"
#include "mockdaemon.h"

#include <QDBusConnection>
#include <QDBusConnectionInterface>
#include <QSignalSpy>
#include <QTest>

using namespace Qt::StringLiterals;

namespace {

/// A daemon that can change Android's images (docs/api.md).
const QVariantMap kImages = {
    { u"Capabilities"_s, QStringList { u"launch"_s, u"images"_s } },
};

/// What GetImages answers on the development machine (docs/api.md).
QVariantMap installed()
{
    return {
        { u"initialized"_s, true },
        { u"system_type"_s, u"GAPPS"_s },
        { u"rom_type"_s, u"lineage"_s },
        { u"system_channel"_s, u"https://ota.waydro.id/system"_s },
        { u"vendor_channel"_s, u"https://ota.waydro.id/vendor"_s },
        { u"default_system_channel"_s, u"https://ota.waydro.id/system"_s },
        { u"default_vendor_channel"_s, u"https://ota.waydro.id/vendor"_s },
        { u"vendor_type"_s, u"MAINLINE"_s },
        { u"system_datetime"_s, qlonglong(1790512621) },
        { u"vendor_datetime"_s, qlonglong(1792667170) },
        { u"preinstalled"_s, false },
        { u"official"_s, true },
        { u"nvidia_setup"_s, false },
        { u"nvidia_mode"_s, QString() },
        { u"nvidia_native_gl"_s, false },
        { u"job"_s, QString() },
    };
}

QVariantMap build(const QString &type, qlonglong datetime, qulonglong size)
{
    return {
        { u"type"_s, type },         { u"version"_s, u"20.0"_s }, { u"android"_s, u"13"_s },
        { u"datetime"_s, datetime }, { u"size"_s, size },
    };
}

/// What CheckImages answers: the two types, the vendor image, and the
/// installed build, with nothing newer.
QVariantMap offer()
{
    return {
        { u"system"_s,
          QVariant::fromValue(QList<QVariantMap> {
                  build(u"VANILLA"_s, 1790539062, 847449341),
                  build(u"GAPPS"_s, 1790512621, 1191198089),
          }) },
        { u"vendor"_s, build(u"MAINLINE"_s, 1792667170, 189818691) },
        { u"installed"_s, build(u"GAPPS"_s, 1790512621, 1191198089) },
        { u"update"_s, false },
    };
}

} // namespace

class TestImagesModel : public QObject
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

    void readsTheInstalledImages()
    {
        MockDaemon daemon;
        daemon.set(kImages);
        daemon.setImages(installed());
        QVERIFY(daemon.up());
        DaemonClient client;
        ImagesModel model;
        model.setClient(&client);
        QTRY_VERIFY(model.supported());
        QTRY_VERIFY(model.loaded());
        QCOMPARE(model.systemType(), u"GAPPS"_s);
        QVERIFY(model.initialized() && model.official() && !model.preinstalled());
        QCOMPARE(model.defaultVendorChannel(), u"https://ota.waydro.id/vendor"_s);
        QCOMPARE(model.systemBuilt().toSecsSinceEpoch(), 1790512621);
        QVERIFY(!model.nvidiaSetup());
        // Nothing asks the servers until the page shows.
        QCOMPARE(daemon.callsOf(u"CheckImages"_s), 0);
    }

    void aDaemonWithoutImagesIsNotAsked()
    {
        MockDaemon daemon;
        QVERIFY(daemon.up());
        DaemonClient client;
        ImagesModel model;
        model.setClient(&client);
        QTRY_VERIFY(client.available());
        QVERIFY(!model.supported());
        model.refresh();
        model.check();
        model.change({ { u"system_type"_s, u"VANILLA"_s } });
        QTest::qWait(50);
        QCOMPARE(daemon.calls(), QStringList());
    }

    void readsWhatTheServersOffer()
    {
        MockDaemon daemon;
        daemon.set(kImages);
        daemon.setImages(installed());
        daemon.setOffer(offer());
        QVERIFY(daemon.up());
        DaemonClient client;
        ImagesModel model;
        model.setClient(&client);
        QTRY_VERIFY(model.loaded());

        model.check();
        QVERIFY(model.checking());
        QTRY_VERIFY(model.checked());
        QVERIFY(!model.checking());
        QCOMPARE(model.offered().size(), 2);
        const QVariantMap vanilla = model.offered().at(0).toMap();
        QCOMPARE(vanilla.value(u"type"_s).toString(), u"VANILLA"_s);
        QCOMPARE(vanilla.value(u"android"_s).toString(), u"13"_s);
        QCOMPARE(vanilla.value(u"size"_s).toDouble(), 847449341.0);
        QCOMPARE(vanilla.value(u"built"_s).toDateTime().toSecsSinceEpoch(), 1790539062);
        QCOMPARE(model.installedVersion(), u"20.0"_s);
        QCOMPARE(model.installedAndroid(), u"13"_s);
        QVERIFY(!model.updateAvailable());
        QVERIFY(model.checkError().isEmpty());
    }

    void aFailedCheckSaysWhy()
    {
        MockDaemon daemon;
        daemon.set(kImages);
        daemon.setImages(installed());
        daemon.script(u"CheckImages"_s,
                      { .error = api::errorPrefix() + u"Failed"_s,
                        .message = u"couldn't read https://ota.waydro.id"_s });
        QVERIFY(daemon.up());
        DaemonClient client;
        ImagesModel model;
        model.setClient(&client);
        QTRY_VERIFY(model.loaded());
        model.check();
        QTRY_VERIFY(!model.checking());
        QVERIFY(!model.checked());
        QCOMPARE(model.checkError(), u"couldn't read https://ota.waydro.id"_s);
    }

    void followsAChangeToItsEnd()
    {
        MockDaemon daemon;
        daemon.set(kImages);
        daemon.setImages(installed());
        daemon.setOffer(offer());
        QVERIFY(daemon.up());
        DaemonClient client;
        ImagesModel model;
        model.setClient(&client);
        QTRY_VERIFY(model.loaded());
        QSignalSpy finished(&model, &ImagesModel::finished);

        model.change({ { u"system_type"_s, u"VANILLA"_s } });
        QCOMPARE(model.job(), u"stopping"_s);
        QTRY_COMPARE(daemon.imageChanges().size(), 1);
        QCOMPARE(daemon.imageChanges().at(0).value(u"system_type"_s).toString(), u"VANILLA"_s);

        daemon.emitImagesProgress(u"downloading"_s, u"Downloading the system image"_s, 412500000,
                                  847449341);
        QTRY_COMPARE(model.job(), u"downloading"_s);
        QCOMPARE(model.jobMessage(), u"Downloading the system image"_s);
        QCOMPARE(model.jobDone(), 412500000.0);
        QCOMPARE(model.jobTotal(), 847449341.0);

        QVariantMap after = installed();
        after[u"system_type"_s] = u"VANILLA"_s;
        daemon.setImages(after);
        const qsizetype reads = daemon.callsOf(u"GetImages"_s);
        daemon.emitImagesFinished(u"changed"_s, { });
        QTRY_COMPARE(finished.size(), 1);
        QCOMPARE(finished.at(0).at(0).toString(), u"changed"_s);
        QVERIFY(model.job().isEmpty());
        // What is installed now, and what the servers offer for it.
        QTRY_COMPARE(model.systemType(), u"VANILLA"_s);
        QCOMPARE(daemon.callsOf(u"GetImages"_s), reads + 1);
        QTRY_COMPARE(daemon.callsOf(u"CheckImages"_s), 1);
    }

    void aRefusedChangeEndsAtOnce()
    {
        MockDaemon daemon;
        daemon.set(kImages);
        daemon.setImages(installed());
        daemon.script(u"ChangeImages"_s,
                      { .error = api::errorPrefix() + u"InvalidArgument"_s,
                        .message = u"waydroid-nvidia isn't installed"_s });
        QVERIFY(daemon.up());
        DaemonClient client;
        ImagesModel model;
        model.setClient(&client);
        QTRY_VERIFY(model.loaded());
        QSignalSpy failed(&model, &ImagesModel::failed);

        model.change({ { u"nvidia_mode"_s, u"venus"_s } });
        QTRY_COMPARE(failed.size(), 1);
        QCOMPARE(failed.at(0).at(0).toString(), u"ChangeImages"_s);
        QCOMPARE(failed.at(0).at(1).toString(), u"waydroid-nvidia isn't installed"_s);
        QVERIFY(model.job().isEmpty());
    }

    void picksUpAChangeAlreadyUnderway()
    {
        MockDaemon daemon;
        daemon.set(kImages);
        QVariantMap busy = installed();
        busy[u"job"_s] = u"downloading"_s;
        daemon.setImages(busy);
        QVERIFY(daemon.up());
        DaemonClient client;
        ImagesModel model;
        model.setClient(&client);
        QTRY_COMPARE(model.job(), u"downloading"_s);

        model.cancel();
        QTRY_COMPARE(daemon.callsOf(u"CancelImages"_s), 1);
        // The daemon ends the job before it says so.
        daemon.setImages(installed());
        daemon.emitImagesFinished(u"cancelled"_s, u"Cancelled"_s);
        QTRY_VERIFY(model.job().isEmpty());
    }
};

QTEST_GUILESS_MAIN(TestImagesModel)
#include "tst_imagesmodel.moc"
