#include "api.h"
#include "daemonclient.h"
#include "mockdaemon.h"
#include "storesmodel.h"

#include <QDBusConnection>
#include <QDBusConnectionInterface>
#include <QSignalSpy>
#include <QTest>

using namespace Qt::StringLiterals;

namespace {

/// A daemon with stores to add (docs/api.md).
const QVariantMap kStores = {
    { u"Capabilities"_s, QStringList { u"launch"_s, u"install"_s, u"stores"_s } },
};

/// One of ListStores' dicts.
QVariantMap store(const QString &id, const QString &name, bool installed = false,
                  const QString &reason = { })
{
    return {
        { u"id"_s, id },
        { u"name"_s, name },
        { u"package"_s, u"org.example."_s + id },
        { u"summary"_s, u"Apps from "_s + name },
        { u"source"_s, id + u".example.org"_s },
        { u"installed"_s, installed },
        { u"reason"_s, reason },
        { u"job"_s, QString() },
    };
}

} // namespace

class TestStoresModel : public QObject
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

    void listsTheStores()
    {
        MockDaemon daemon;
        daemon.set(kStores);
        daemon.setStores({ store(u"fdroid"_s, u"F-Droid"_s),
                           store(u"aurora"_s, u"Aurora Store"_s, false, u"it needs curl"_s) });
        QVERIFY(daemon.up());
        DaemonClient client;
        StoresModel model;
        QVERIFY(!model.loaded());
        model.setClient(&client);
        QTRY_VERIFY(model.available());
        QTRY_VERIFY(model.loaded());
        QCOMPARE(model.stores().size(), 2);
        QVERIFY(!model.anyInstalled());
        const QVariantMap fdroid = model.stores().at(0).toMap();
        QCOMPARE(fdroid.value(u"id"_s).toString(), u"fdroid"_s);
        QCOMPARE(fdroid.value(u"name"_s).toString(), u"F-Droid"_s);
        QCOMPARE(fdroid.value(u"package"_s).toString(), u"org.example.fdroid"_s);
        QCOMPARE(fdroid.value(u"summary"_s).toString(), u"Apps from F-Droid"_s);
        QCOMPARE(fdroid.value(u"source"_s).toString(), u"fdroid.example.org"_s);
        // Plain values, as the views compare them.
        QCOMPARE(fdroid.value(u"installed"_s).metaType(), QMetaType::fromType<bool>());
        QCOMPARE(fdroid.value(u"installed"_s).toBool(), false);
        QCOMPARE(fdroid.value(u"reason"_s).toString(), QString());
        QCOMPARE(fdroid.value(u"job"_s).toString(), QString());
        QCOMPARE(model.stores().at(1).toMap().value(u"reason"_s).toString(), u"it needs curl"_s);
    }

    void aDaemonWithoutStoresIsNotAsked()
    {
        MockDaemon daemon;
        QVERIFY(daemon.up());
        DaemonClient client;
        StoresModel model;
        model.setClient(&client);
        QTRY_VERIFY(client.available());
        QVERIFY(!model.available());
        model.refresh();
        QTest::qWait(50);
        QCOMPARE(daemon.calls(), QStringList());
        QVERIFY(!model.loaded());
    }

    void readsAgainWhenTheAppsChange()
    {
        MockDaemon daemon;
        daemon.set(kStores);
        daemon.setStores({ store(u"fdroid"_s, u"F-Droid"_s) });
        QVERIFY(daemon.up());
        DaemonClient client;
        StoresModel model;
        model.setClient(&client);
        QTRY_VERIFY(model.loaded());
        QVERIFY(!model.anyInstalled());

        // Installed, here or from inside Android.
        daemon.setStores({ store(u"fdroid"_s, u"F-Droid"_s, true) });
        daemon.emitAppsChanged();
        QTRY_VERIFY(model.anyInstalled());
        QCOMPARE(model.stores().at(0).toMap().value(u"installed"_s).toBool(), true);
        QCOMPARE(daemon.callsOf(u"ListStores"_s), 2);
    }

    void forgetsTheStoresWithTheDaemon()
    {
        auto daemon = std::make_unique<MockDaemon>();
        daemon->set(kStores);
        daemon->setStores({ store(u"fdroid"_s, u"F-Droid"_s, true) });
        QVERIFY(daemon->up());
        DaemonClient client;
        StoresModel model;
        model.setClient(&client);
        QTRY_VERIFY(model.loaded());
        QSignalSpy available(&model, &StoresModel::availableChanged);

        daemon.reset();
        QTRY_VERIFY(!model.available());
        QCOMPARE(available.count(), 1);
        QVERIFY(!model.loaded());
        QVERIFY(model.stores().isEmpty());
        QVERIFY(!model.anyInstalled());
    }

    void aFailedListingLeavesTheStoresAsTheyWere()
    {
        MockDaemon daemon;
        daemon.set(kStores);
        daemon.setStores({ store(u"fdroid"_s, u"F-Droid"_s) });
        QVERIFY(daemon.up());
        DaemonClient client;
        StoresModel model;
        model.setClient(&client);
        QTRY_VERIFY(model.loaded());

        daemon.script(u"ListStores"_s,
                      { .error = api::errorPrefix() + u"Failed"_s, .message = u"no"_s });
        QTest::ignoreMessage(QtWarningMsg, "listing the stores: \"no\"");
        model.refresh();
        QTRY_COMPARE(daemon.callsOf(u"ListStores"_s), 2);
        QTest::qWait(50);
        QVERIFY(model.loaded());
        QCOMPARE(model.stores().size(), 1);
    }
};

QTEST_GUILESS_MAIN(TestStoresModel)
#include "tst_storesmodel.moc"
