#include "gamemode.h"

#include <QCoreApplication>
#include <QDBusConnection>
#include <QDBusConnectionInterface>
#include <QSignalSpy>
#include <QTest>

#include <grp.h>
#include <unistd.h>

using namespace Qt::StringLiterals;

namespace {

/// Stands in for gamemoded on the test's private bus.
class FakeGameMode : public QObject
{
    Q_OBJECT
    Q_CLASSINFO("D-Bus Interface", "com.feralinteractive.GameMode")

public:
    FakeGameMode()
        : m_bus(QDBusConnection::connectToBus(QDBusConnection::SessionBus, u"fake-gamemode"_s))
    {
    }
    ~FakeGameMode() override
    {
        down();
        QDBusConnection::disconnectFromBus(u"fake-gamemode"_s);
    }

    bool up()
    {
        return m_bus.registerObject(u"/com/feralinteractive/GameMode"_s, this,
                                    QDBusConnection::ExportAllSlots)
                && m_bus.registerService(u"com.feralinteractive.GameMode"_s);
    }
    void down()
    {
        m_bus.unregisterService(u"com.feralinteractive.GameMode"_s);
        m_bus.unregisterObject(u"/com/feralinteractive/GameMode"_s);
    }

    QList<int> registered;
    QList<int> unregistered;
    /// What RegisterGame answers.
    int answer = 0;

public slots:
    int RegisterGame(int pid)
    {
        registered << pid;
        return answer;
    }
    int UnregisterGame(int pid)
    {
        unregistered << pid;
        return 0;
    }

private:
    QDBusConnection m_bus;
};

} // namespace

class TestGameMode : public QObject
{
    Q_OBJECT

private slots:
    void initTestCase()
    {
        // Never against the real GameMode: only on the tests' private bus.
        auto *bus = QDBusConnection::sessionBus().interface();
        QVERIFY2(bus, "no session bus");
        QVERIFY2(
                !bus->activatableServiceNames().value().contains(u"com.feralinteractive.GameMode"_s)
                        && !bus->isServiceRegistered(u"com.feralinteractive.GameMode"_s).value(),
                "not on a private bus: run the tests through ctest");
    }

    void withoutGameModeNothingHappens()
    {
        GameMode mode;
        QVERIFY(!mode.available());
        mode.setWanted(true);
        QTest::qWait(50);
        QVERIFY(mode.wanted());
        QVERIFY(!mode.active());
    }

    void registersWhileWantedAndUnregistersAfter()
    {
        FakeGameMode fake;
        QVERIFY(fake.up());
        GameMode mode;
        QVERIFY(mode.available());
        QVERIFY(!mode.active());
        mode.setWanted(true);
        QTRY_VERIFY(mode.active());
        const int pid = int(QCoreApplication::applicationPid());
        QCOMPARE(fake.registered, QList<int> { pid });
        // The same wish again asks nothing.
        mode.setWanted(true);
        QTest::qWait(30);
        QCOMPARE(fake.registered.size(), 1);

        mode.setWanted(false);
        QTRY_VERIFY(!mode.active());
        QCOMPARE(fake.unregistered, QList<int> { pid });
    }

    void aWishThatChangesMidCallEndsWhereItShould()
    {
        FakeGameMode fake;
        QVERIFY(fake.up());
        GameMode mode;
        mode.setWanted(true);
        mode.setWanted(false);
        QTRY_COMPARE(fake.unregistered.size(), 1);
        QTRY_VERIFY(!mode.active());
        QCOMPARE(fake.registered.size(), 1);
    }

    void aRefusalLeavesItOff()
    {
        FakeGameMode fake;
        fake.answer = -2;
        QVERIFY(fake.up());
        GameMode mode;
        QTest::ignoreMessage(QtWarningMsg, QRegularExpression(u"GameMode failed"_s));
        mode.setWanted(true);
        QTRY_COMPARE(fake.registered.size(), 1);
        QTest::qWait(30);
        QVERIFY(!mode.active());
        // Not asked over and over.
        QCOMPARE(fake.registered.size(), 1);
    }

    void gameModeComingAndGoingIsFollowed()
    {
        GameMode mode;
        mode.setWanted(true);
        QVERIFY(!mode.available());
        {
            FakeGameMode fake;
            QVERIFY(fake.up());
            QTRY_VERIFY(mode.available());
            // Wanted all along: registered as it appears.
            QTRY_VERIFY(mode.active());
        }
        QTRY_VERIFY(!mode.available());
        QVERIFY(!mode.active());
    }

    void theGroupIsOnlyMissedWhereItExists()
    {
        // No such group: nothing to be in.
        QVERIFY(!GameMode::userLacksGroup("zx-player-no-such-group"));
        // Root's group exists everywhere, and the tests don't run as root.
        if (getuid() != 0 && getgid() != 0)
            QVERIFY(GameMode::userLacksGroup("root"));
        // The user's own group.
        const struct group *own = getgrgid(getgid());
        QVERIFY(own);
        QVERIFY(!GameMode::userLacksGroup(own->gr_name));
    }

    void leavingUnregisters()
    {
        FakeGameMode fake;
        QVERIFY(fake.up());
        {
            GameMode mode;
            mode.setWanted(true);
            QTRY_VERIFY(mode.active());
        }
        QTRY_COMPARE(fake.unregistered.size(), 1);
    }
};

QTEST_GUILESS_MAIN(TestGameMode)
#include "tst_gamemode.moc"
