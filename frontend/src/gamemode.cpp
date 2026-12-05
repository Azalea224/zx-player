#include "gamemode.h"

#include <QCoreApplication>
#include <QDBusConnectionInterface>
#include <QDBusMessage>
#include <QDBusPendingCallWatcher>
#include <QDBusPendingReply>
#include <QDBusServiceWatcher>
#include <QLoggingCategory>

#include <algorithm>
#include <vector>

#include <grp.h>
#include <pwd.h>
#include <unistd.h>

using namespace Qt::StringLiterals;

namespace {

Q_LOGGING_CATEGORY(lc, "zxplayer.gamemode")

const auto Service = "com.feralinteractive.GameMode"_L1;
const auto Path = "/com/feralinteractive/GameMode"_L1;
constexpr int TimeoutMs = 5000;

QDBusMessage method(const QString &name)
{
    QDBusMessage call = QDBusMessage::createMethodCall(Service, Path, Service, name);
    call << int(QCoreApplication::applicationPid());
    return call;
}

} // namespace

GameMode::GameMode(QObject *parent)
    : GameMode(QDBusConnection::sessionBus(), parent)
{
}

GameMode::GameMode(const QDBusConnection &bus, QObject *parent)
    : QObject(parent)
    , m_bus(bus)
    , m_watcher(
              new QDBusServiceWatcher(Service, bus, QDBusServiceWatcher::WatchForOwnerChange, this))
    , m_lacksGroup(userLacksGroup("gamemode"))
{
    connect(m_watcher, &QDBusServiceWatcher::serviceOwnerChanged, this,
            [this](const QString &, const QString &, const QString &owner) {
                // GameMode's daemon went: it has forgotten the window.
                if (owner.isEmpty() && m_active) {
                    m_active = false;
                    emit activeChanged();
                }
                readAvailable();
                apply();
            });
    readAvailable();
}

GameMode::~GameMode()
{
    // GameMode also forgets a client that leaves; this is the tidy way.
    if (m_active)
        m_bus.send(method(u"UnregisterGame"_s));
}

bool GameMode::userLacksGroup(const QByteArray &group)
{
    const struct group *wanted = getgrnam(group.constData());
    if (!wanted)
        return false;
    const gid_t gid = wanted->gr_gid;
    const struct passwd *user = getpwuid(getuid());
    if (!user)
        return false;
    int count = 64;
    std::vector<gid_t> groups(size_t(count), 0);
    if (getgrouplist(user->pw_name, user->pw_gid, groups.data(), &count) < 0) {
        groups.resize(size_t(count));
        if (getgrouplist(user->pw_name, user->pw_gid, groups.data(), &count) < 0)
            return false;
    }
    groups.resize(size_t(count));
    return std::find(groups.cbegin(), groups.cend(), gid) == groups.cend();
}

void GameMode::readAvailable()
{
    auto *interface = m_bus.interface();
    const bool now = interface
            && (interface->isServiceRegistered(Service).value()
                || interface->activatableServiceNames().value().contains(Service));
    if (now == m_available)
        return;
    m_available = now;
    emit availableChanged();
}

void GameMode::setWanted(bool wanted)
{
    if (m_wanted == wanted)
        return;
    m_wanted = wanted;
    emit wantedChanged();
    apply();
}

void GameMode::apply()
{
    const bool target = m_wanted && m_available;
    if (m_calling || target == m_active)
        return;
    m_calling = true;
    const bool registering = target;
    auto *watcher = new QDBusPendingCallWatcher(
            m_bus.asyncCall(method(registering ? u"RegisterGame"_s : u"UnregisterGame"_s),
                            TimeoutMs),
            this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this,
            [this, registering](QDBusPendingCallWatcher *call) {
                call->deleteLater();
                m_calling = false;
                const QDBusPendingReply<int> reply = *call;
                // 0 is done; anything else is GameMode refusing.
                if (reply.isError() || reply.value() != 0) {
                    qCWarning(lc).noquote()
                            << (registering ? "registering with" : "unregistering from")
                            << "GameMode failed:"
                            << (reply.isError() ? reply.error().message()
                                                : u"it answered %1"_s.arg(reply.value()));
                    // Unregistering failed: it no longer knows the window
                    // either way. Registering failed: not tried again
                    // until something changes.
                    if (!registering && m_active) {
                        m_active = false;
                        emit activeChanged();
                    }
                    return;
                }
                m_active = registering;
                emit activeChanged();
                // What is wanted may have changed meanwhile.
                apply();
            });
}
