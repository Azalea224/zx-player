#pragma once

#include <QElapsedTimer>
#include <QObject>
#include <QPointer>
#include <QString>
#include <QTimer>
#include <QtQml/qqmlregistration.h>

#include "daemonclient.h"

/// The background mode (docs/frontend.md): while the window isn't in use
/// and an Android app is open in it, Android is first muted and, a longer
/// while later, frozen; using the window again undoes both. The daemon
/// does the muting and the freezing (`SetBackground`, docs/api.md) and
/// refuses to freeze while something needs Android awake; this decides
/// when to ask, from what the window tells it.
class BackgroundMode : public QObject
{
    Q_OBJECT
    QML_ELEMENT

    Q_PROPERTY(DaemonClient *client READ client WRITE setClient NOTIFY clientChanged)
    /// The setting: off, nothing is ever asked for, and what was is undone.
    Q_PROPERTY(bool enabled READ enabled WRITE setEnabled NOTIFY enabledChanged)
    /// The window is in use: one of zx-player's windows is the active one.
    Q_PROPERTY(bool used READ used WRITE setUsed NOTIFY usedChanged)
    /// There is something to rest: Android runs in this window, with an
    /// app open.
    Q_PROPERTY(bool eligible READ eligible WRITE setEligible NOTIFY eligibleChanged)
    /// The window is installing or removing something: not frozen meanwhile.
    Q_PROPERTY(bool busy READ busy WRITE setBusy NOTIFY busyChanged)
    /// How long the window goes unused before Android is muted, and
    /// before it is frozen, in milliseconds.
    Q_PROPERTY(int muteAfter READ muteAfter WRITE setMuteAfter NOTIFY muteAfterChanged)
    Q_PROPERTY(int freezeAfter READ freezeAfter WRITE setFreezeAfter NOTIFY freezeAfterChanged)
    /// How long after a refusal the daemon is asked again.
    Q_PROPERTY(int retryAfter READ retryAfter WRITE setRetryAfter NOTIFY retryAfterChanged)
    /// The daemon can do it (capability `background`).
    Q_PROPERTY(bool available READ available NOTIFY availableChanged)
    /// And can mute Android, which needs adb (capability `adb`). Without
    /// it Android is only frozen.
    Q_PROPERTY(bool canMute READ canMute NOTIFY availableChanged)
    /// Where Android is now: empty, `muted` or `frozen`.
    Q_PROPERTY(QString level READ level NOTIFY levelChanged)

public:
    explicit BackgroundMode(QObject *parent = nullptr);

    DaemonClient *client() const { return m_client; }
    void setClient(DaemonClient *client);
    bool enabled() const { return m_enabled; }
    void setEnabled(bool enabled);
    bool used() const { return m_used; }
    void setUsed(bool used);
    bool eligible() const { return m_eligible; }
    void setEligible(bool eligible);
    bool busy() const { return m_busy; }
    void setBusy(bool busy);
    int muteAfter() const { return m_muteAfter; }
    void setMuteAfter(int ms);
    int freezeAfter() const { return m_freezeAfter; }
    void setFreezeAfter(int ms);
    int retryAfter() const { return m_retryAfter; }
    void setRetryAfter(int ms);
    bool available() const;
    bool canMute() const;
    QString level() const { return m_level; }

signals:
    void clientChanged();
    void enabledChanged();
    void usedChanged();
    void eligibleChanged();
    void busyChanged();
    void muteAfterChanged();
    void freezeAfterChanged();
    void retryAfterChanged();
    void availableChanged();
    void levelChanged();

private:
    /// The window is in the background, with something to rest.
    bool idle() const;
    /// Whether that changed, and the clock with it.
    void follow();
    /// The level Android should have now.
    QString target() const;
    /// Ask the daemon for it, one call at a time, or wait for the next step.
    void apply();
    void ask(const QString &level);
    void arm();
    void setLevel(const QString &level);
    void onDaemonLevel();

    QPointer<DaemonClient> m_client;
    bool m_enabled = false;
    bool m_used = true;
    bool m_eligible = false;
    bool m_busy = false;
    int m_muteAfter = 60 * 1000;
    int m_freezeAfter = 5 * 60 * 1000;
    int m_retryAfter = 30 * 1000;
    bool m_wasAvailable = false;
    bool m_wasCanMute = false;
    /// Since when the window is in the background; invalid while it isn't.
    QElapsedTimer m_since;
    QTimer m_timer;
    QString m_level;
    bool m_calling = false;
    /// A level was asked for here and isn't known to be undone yet: only
    /// then is anything undone, so a level set by hand (`zxctl
    /// background`) stays.
    bool m_asked = false;
};
