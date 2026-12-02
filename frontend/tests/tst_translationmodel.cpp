#include "api.h"
#include "daemonclient.h"
#include "mockdaemon.h"
#include "translationmodel.h"

#include <QDBusConnection>
#include <QDBusConnectionInterface>
#include <QDBusMetaType>
#include <QSignalSpy>
#include <QTest>

using namespace Qt::StringLiterals;

namespace {

/// A daemon that knows about ARM translation (docs/api.md).
const QVariantMap kTranslation = {
    { u"Capabilities"_s, QStringList { u"launch"_s, u"translation"_s } },
};

/// What GetTranslation answers on a machine that can install a layer, with
/// the lists typed as the daemon sends them (`as` and `at`).
QVariantMap state(const QString &installed = { })
{
    return {
        { u"supported"_s, true },
        { u"reason"_s, QString() },
        { u"installed"_s, installed },
        { u"recommended"_s, u"libndk"_s },
        { u"android"_s, u"13"_s },
        { u"layers"_s, QStringList { u"libndk"_s, u"libhoudini"_s } },
        { u"names"_s, QStringList { u"libndk_translation"_s, u"libhoudini"_s } },
        { u"sources"_s, QStringList { u"github.com/a/ndk"_s, u"github.com/a/houdini"_s } },
        { u"sizes"_s, QVariant::fromValue(QList<qulonglong> { 17827087, 75152963 }) },
        { u"job"_s, QString() },
        { u"done"_s, qulonglong(0) },
        { u"total"_s, qulonglong(0) },
    };
}

} // namespace

class TestTranslationModel : public QObject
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
        qDBusRegisterMetaType<QList<qulonglong>>();
    }

    void readsTheState()
    {
        MockDaemon daemon;
        daemon.set(kTranslation);
        daemon.setTranslation(state(u"libhoudini"_s));
        QVERIFY(daemon.up());
        DaemonClient client;
        TranslationModel model;
        model.setClient(&client);
        QTRY_VERIFY(model.available());
        QTRY_VERIFY(model.loaded());
        QVERIFY(model.supported());
        QCOMPARE(model.installed(), u"libhoudini"_s);
        QCOMPARE(model.recommended(), u"libndk"_s);
        QVERIFY(!model.busy());
        const QVariantList layers = model.layers();
        QCOMPARE(layers.size(), 2);
        const QVariantMap ndk = layers.at(0).toMap();
        QCOMPARE(ndk.value(u"id"_s).toString(), u"libndk"_s);
        QCOMPARE(ndk.value(u"name"_s).toString(), u"libndk_translation"_s);
        QCOMPARE(ndk.value(u"source"_s).toString(), u"github.com/a/ndk"_s);
        QCOMPARE(ndk.value(u"size"_s).toDouble(), 17827087.0);
        QCOMPARE(layers.at(1).toMap().value(u"size"_s).toDouble(), 75152963.0);
    }

    void aDaemonWithoutTranslationIsNotAsked()
    {
        MockDaemon daemon;
        QVERIFY(daemon.up());
        DaemonClient client;
        TranslationModel model;
        model.setClient(&client);
        QTRY_VERIFY(client.available());
        QVERIFY(!model.available());
        model.refresh();
        model.set(u"libndk"_s);
        QTest::qWait(50);
        QCOMPARE(daemon.calls(), QStringList());
        QVERIFY(!model.busy());
    }

    void installsALayerAndFollowsItsSteps()
    {
        MockDaemon daemon;
        daemon.set(kTranslation);
        daemon.setTranslation(state());
        // The download and the password dialog take a while.
        daemon.script(u"SetTranslation"_s, { .delayMs = 1500 });
        QVERIFY(daemon.up());
        DaemonClient client;
        TranslationModel model;
        model.setClient(&client);
        QTRY_VERIFY(model.loaded());
        QSignalSpy finished(&model, &TranslationModel::finished);

        model.set(u"libndk"_s);
        QVERIFY(model.busy());
        // One change at a time.
        model.set(u"libhoudini"_s);
        QTRY_COMPARE(daemon.translationChanges(), QStringList { u"libndk"_s });
        // What the daemon says of the change underway is read as it goes.
        QVariantMap downloading = state();
        downloading[u"job"_s] = u"downloading"_s;
        downloading[u"done"_s] = qulonglong(5000000);
        downloading[u"total"_s] = qulonglong(17827087);
        daemon.setTranslation(downloading);
        QTRY_COMPARE_WITH_TIMEOUT(model.job(), u"downloading"_s, 3000);
        QCOMPARE(model.done(), 5000000.0);
        QCOMPARE(model.total(), 17827087.0);
        QVERIFY(finished.isEmpty());

        daemon.setTranslation(state(u"libndk"_s));
        QTRY_COMPARE_WITH_TIMEOUT(finished.size(), 1, 4000);
        QCOMPARE(finished.at(0).at(0).toString(), u"changed"_s);
        QVERIFY(!model.busy());
        QCOMPARE(model.installed(), u"libndk"_s);
        QVERIFY(model.error().isEmpty());

        // Removed with an empty layer.
        daemon.script(u"SetTranslation"_s, { });
        model.set(QString());
        QTRY_COMPARE(finished.size(), 2);
        QTRY_COMPARE(model.installed(), QString());
        QCOMPARE(daemon.translationChanges(), (QStringList { u"libndk"_s, QString() }));
    }

    void aDismissedDialogChangesNothing()
    {
        MockDaemon daemon;
        daemon.set(kTranslation);
        daemon.setTranslation(state());
        daemon.script(u"SetTranslation"_s,
                      { .error = api::errorPrefix() + u"Cancelled"_s,
                        .message = u"The password dialog was dismissed"_s });
        QVERIFY(daemon.up());
        DaemonClient client;
        TranslationModel model;
        model.setClient(&client);
        QTRY_VERIFY(model.loaded());
        QSignalSpy finished(&model, &TranslationModel::finished);

        model.set(u"libndk"_s);
        QTRY_COMPARE(finished.size(), 1);
        QCOMPARE(finished.at(0).at(0).toString(), u"cancelled"_s);
        QVERIFY(model.installed().isEmpty() && !model.busy());
        // Not an error: the user said no.
        QVERIFY(model.error().isEmpty());
    }

    void aFailureSaysWhy()
    {
        MockDaemon daemon;
        daemon.set(kTranslation);
        daemon.setTranslation(state());
        daemon.script(u"SetTranslation"_s,
                      { .error = api::errorPrefix() + u"Failed"_s,
                        .message = u"the download failed: curl: (6) no host"_s });
        QVERIFY(daemon.up());
        DaemonClient client;
        TranslationModel model;
        model.setClient(&client);
        QTRY_VERIFY(model.loaded());
        QSignalSpy finished(&model, &TranslationModel::finished);

        model.set(u"libndk"_s);
        QTRY_COMPARE(finished.size(), 1);
        QCOMPARE(finished.at(0).at(0).toString(), u"failed"_s);
        QCOMPARE(model.error(), u"the download failed: curl: (6) no host"_s);
        QVERIFY(model.installed().isEmpty() && !model.busy());
    }

    void aChangeFromElsewhereKeepsItBusy()
    {
        MockDaemon daemon;
        daemon.set(kTranslation);
        QVariantMap busy = state();
        busy[u"job"_s] = u"installing"_s;
        daemon.setTranslation(busy);
        QVERIFY(daemon.up());
        DaemonClient client;
        TranslationModel model;
        model.setClient(&client);
        QTRY_VERIFY(model.loaded());
        QVERIFY(model.busy());
        model.set(u"libndk"_s);
        QTest::qWait(50);
        QCOMPARE(daemon.callsOf(u"SetTranslation"_s), 0);
        // Its end is seen without being asked for.
        daemon.setTranslation(state(u"libhoudini"_s));
        QTRY_VERIFY_WITH_TIMEOUT(!model.busy(), 3000);
        QCOMPARE(model.installed(), u"libhoudini"_s);
    }
};

QTEST_GUILESS_MAIN(TestTranslationModel)
#include "tst_translationmodel.moc"
