#include "backgroundmode.h"

#include <QLoggingCategory>

#include <algorithm>

using namespace Qt::StringLiterals;

namespace {

Q_LOGGING_CATEGORY(lc, "zxplayer.background")

// How soon undoing is tried again after it failed.
constexpr int WakeRetryMs = 2000;

} // namespace

BackgroundMode::BackgroundMode(QObject *parent)
    : QObject(parent)
{
    m_timer.setSingleShot(true);
    connect(&m_timer, &QTimer::timeout, this, &BackgroundMode::apply);
}

void BackgroundMode::setClient(DaemonClient *client)
{
    if (m_client == client)
        return;
    if (m_client)
        disconnect(m_client, nullptr, this, nullptr);
    m_client = client;
    if (m_client) {
        connect(m_client, &DaemonClient::backgroundChanged, this, &BackgroundMode::onDaemonLevel);
        const auto changed = [this] {
            if (available() != m_wasAvailable || canMute() != m_wasCanMute) {
                m_wasAvailable = available();
                m_wasCanMute = canMute();
                emit availableChanged();
            }
            follow();
        };
        connect(m_client, &DaemonClient::availableChanged, this, changed);
        connect(m_client, &DaemonClient::capabilitiesChanged, this, changed);
    }
    emit clientChanged();
    m_wasAvailable = available();
    m_wasCanMute = canMute();
    emit availableChanged();
    onDaemonLevel();
}

bool BackgroundMode::available() const
{
    return m_client && m_client->available() && m_client->capabilities().contains(u"background"_s);
}

bool BackgroundMode::canMute() const
{
    return available() && m_client->capabilities().contains(u"adb"_s);
}

void BackgroundMode::setEnabled(bool enabled)
{
    if (m_enabled == enabled)
        return;
    m_enabled = enabled;
    emit enabledChanged();
    follow();
}

void BackgroundMode::setUsed(bool used)
{
    if (m_used == used)
        return;
    m_used = used;
    emit usedChanged();
    follow();
}

void BackgroundMode::setEligible(bool eligible)
{
    if (m_eligible == eligible)
        return;
    m_eligible = eligible;
    emit eligibleChanged();
    follow();
}

void BackgroundMode::setBusy(bool busy)
{
    if (m_busy == busy)
        return;
    m_busy = busy;
    emit busyChanged();
    apply();
}

void BackgroundMode::setMuteAfter(int ms)
{
    if (m_muteAfter == ms)
        return;
    m_muteAfter = ms;
    emit muteAfterChanged();
    apply();
}

void BackgroundMode::setFreezeAfter(int ms)
{
    if (m_freezeAfter == ms)
        return;
    m_freezeAfter = ms;
    emit freezeAfterChanged();
    apply();
}

void BackgroundMode::setRetryAfter(int ms)
{
    if (m_retryAfter == ms)
        return;
    m_retryAfter = ms;
    emit retryAfterChanged();
}

bool BackgroundMode::idle() const
{
    return m_enabled && !m_used && m_eligible && available();
}

void BackgroundMode::follow()
{
    if (idle()) {
        if (!m_since.isValid())
            m_since.start();
    } else {
        m_since.invalidate();
    }
    apply();
}

QString BackgroundMode::target() const
{
    if (!idle() || !m_since.isValid())
        return { };
    const qint64 unused = m_since.elapsed();
    // An install of the window's own keeps Android awake; the daemon
    // refuses too, for what it knows of.
    if (unused >= m_freezeAfter && !m_busy)
        return u"frozen"_s;
    if (canMute() && unused >= std::min(m_muteAfter, m_freezeAfter))
        return u"muted"_s;
    return { };
}

void BackgroundMode::apply()
{
    if (!m_client || m_calling)
        return;
    const QString wanted = target();
    if (wanted == m_level) {
        if (m_level.isEmpty())
            m_asked = false;
        arm();
        return;
    }
    // Nothing of this window's to undo.
    if (wanted.isEmpty() && !m_asked) {
        arm();
        return;
    }
    ask(wanted);
}

void BackgroundMode::arm()
{
    m_timer.stop();
    if (!idle() || !m_since.isValid())
        return;
    const qint64 unused = m_since.elapsed();
    qint64 next = -1;
    if (canMute() && unused < m_muteAfter && m_muteAfter < m_freezeAfter)
        next = m_muteAfter - unused;
    else if (unused < m_freezeAfter)
        next = m_freezeAfter - unused;
    else if (m_level != "frozen"_L1)
        // Kept awake by an install: looked at again.
        next = m_retryAfter;
    if (next >= 0)
        m_timer.start(int(std::max<qint64>(next, 1)));
}

void BackgroundMode::ask(const QString &level)
{
    m_calling = true;
    m_timer.stop();
    if (!level.isEmpty())
        m_asked = true;
    const QPointer<BackgroundMode> self(this);
    m_client->call(
            u"SetBackground"_s, { level },
            [self, level](const QDBusMessage &) {
                if (!self)
                    return;
                self->m_calling = false;
                self->setLevel(level);
                // What is wanted may have changed meanwhile.
                self->apply();
            },
            [self, level](const DaemonClient::Failure &failure) {
                if (!self)
                    return;
                self->m_calling = false;
                // Busy is the daemon keeping Android awake for an install
                // or a start: expected, and asked again later.
                if (failure.name == "Busy"_L1)
                    qCDebug(lc).noquote() << "not" << level << "yet:" << failure.message;
                else
                    qCWarning(lc).noquote()
                            << (level.isEmpty()
                                        ? u"ending the background mode failed:"_s
                                        : u"the background mode's \"%1\" failed:"_s.arg(level))
                            << failure.message;
                // Undoing is tried again soon, a step into it later; and
                // not at all once it is no longer what is wanted.
                self->m_timer.start(level.isEmpty() ? WakeRetryMs : self->m_retryAfter);
            });
}

void BackgroundMode::setLevel(const QString &level)
{
    if (m_level == level)
        return;
    m_level = level;
    emit levelChanged();
}

void BackgroundMode::onDaemonLevel()
{
    const QString level = m_client ? m_client->background() : QString();
    // The daemon ended it by itself (an app was opened, Android stopped,
    // the daemon started anew): the wait starts over.
    if (level.isEmpty() && !m_level.isEmpty() && !m_calling && m_since.isValid())
        m_since.restart();
    setLevel(level);
    apply();
}
