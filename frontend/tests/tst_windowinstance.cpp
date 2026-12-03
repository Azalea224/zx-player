#include "windowinstance.h"

#include <QDBusConnection>
#include <QSignalSpy>
#include <QTest>

using namespace Qt::StringLiterals;

class TestWindowInstance : public QObject
{
    Q_OBJECT

private slots:
    void theEngineCantMakeOneOfItsOwn()
    {
        // A singleton type that can be made without arguments is made by
        // the QML engine, not by create(): QML would get a second object.
        QVERIFY(!std::is_default_constructible_v<WindowInstance>);
    }

    void packageNamesAreToldFromOtherText()
    {
        QVERIFY(WindowInstance::isPackageName(u"org.fdroid.fdroid"_s));
        QVERIFY(WindowInstance::isPackageName(u"com.miHoYo.GenshinImpact"_s));
        QVERIFY(WindowInstance::isPackageName(u"a_b.c1"_s));
        for (const auto &bad : { u""_s, u"calculator"_s, u".a.b"_s, u"a.b."_s, u"a b.c"_s,
                                 u"a.b;rm"_s, u"--help"_s, u"a/b.c"_s })
            QVERIFY2(!WindowInstance::isPackageName(bad), qPrintable(bad));
    }

    void theWindowsOwnRequestIsAskedForOnce()
    {
        WindowInstance window(nullptr);
        window.request(u"not a package"_s);
        QCOMPARE(window.takePending(), QString());
        window.request(u"org.fdroid.fdroid"_s);
        QCOMPARE(window.takePending(), u"org.fdroid.fdroid"_s);
        QCOMPARE(window.takePending(), QString());
    }

    void aSecondWindowHandsItsRequestToTheFirst()
    {
        // Two connections to the test's private bus: two processes' worth.
        QDBusConnection first = QDBusConnection::connectToBus(QDBusConnection::SessionBus, u"1"_s);
        QDBusConnection second = QDBusConnection::connectToBus(QDBusConnection::SessionBus, u"2"_s);
        QVERIFY(first.isConnected() && second.isConnected());

        // Nobody has the name yet: nothing to hand over to.
        QVERIFY(!WindowInstance::handOver(second, u"org.fdroid.fdroid"_s));

        WindowInstance window(nullptr);
        QVERIFY(window.claim(first));
        WindowInstance late(nullptr);
        QVERIFY(!late.claim(second));

        QSignalSpy launched(&window, &WindowInstance::launchRequested);
        QSignalSpy activated(&window, &WindowInstance::activateRequested);
        // handOver() blocks for the reply, which the first window sends
        // from this thread's event loop: call it from another thread.
        const auto fromAnother = [&](const QString &package) {
            bool ok = false;
            QThread *thread =
                    QThread::create([&] { ok = WindowInstance::handOver(second, package); });
            thread->start();
            while (!thread->wait(10))
                QCoreApplication::processEvents();
            delete thread;
            return ok;
        };
        QVERIFY(fromAnother(u"org.fdroid.fdroid"_s));
        QCOMPARE(launched.count(), 1);
        QCOMPARE(launched.at(0).at(0).toString(), u"org.fdroid.fdroid"_s);
        QCOMPARE(activated.count(), 1);

        // Without an app, or with junk for one: only shown.
        QVERIFY(fromAnother(QString()));
        QVERIFY(fromAnother(u"; rm -rf"_s));
        QCOMPARE(launched.count(), 1);
        QCOMPARE(activated.count(), 3);

        QDBusConnection::disconnectFromBus(u"1"_s);
        QDBusConnection::disconnectFromBus(u"2"_s);
    }
};

QTEST_GUILESS_MAIN(TestWindowInstance)
#include "tst_windowinstance.moc"
