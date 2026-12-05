#pragma once

#include <QDBusConnection>
#include <QObject>
#include <QtQml/qqmlregistration.h>

class QDBusServiceWatcher;

/// Feral's GameMode for the time an Android app is open
/// (docs/frontend.md): the window registers itself as a game with
/// `com.feralinteractive.GameMode` on the session bus, and GameMode then
/// holds the machine in its performance settings (the CPU governor and
/// what its configuration adds) until the window unregisters or exits.
/// No root: GameMode's own daemon does the privileged part. Android's
/// processes aren't the window's, so only what GameMode does for the
/// whole machine reaches them.
class GameMode : public QObject
{
    Q_OBJECT
    QML_ELEMENT

    /// GameMode is installed: its service is on the bus or can be started.
    Q_PROPERTY(bool available READ available NOTIFY availableChanged)
    /// It should be on now.
    Q_PROPERTY(bool wanted READ wanted WRITE setWanted NOTIFY wantedChanged)
    /// The window is registered with it.
    Q_PROPERTY(bool active READ active NOTIFY activeChanged)
    /// This system has a group "gamemode" and the user isn't in it.
    /// GameMode's own polkit rule lets only that group's members change
    /// the CPU governor without a password, and its helpers never ask
    /// for one: registering still works, and the governor stays as it
    /// is (seen with gamemode 1.8.2, docs/frontend.md).
    Q_PROPERTY(bool lacksGroup READ lacksGroup CONSTANT)

public:
    /// On the session bus.
    explicit GameMode(QObject *parent = nullptr);
    explicit GameMode(const QDBusConnection &bus, QObject *parent = nullptr);
    ~GameMode() override;

    bool available() const { return m_available; }
    bool wanted() const { return m_wanted; }
    void setWanted(bool wanted);
    bool active() const { return m_active; }
    bool lacksGroup() const { return m_lacksGroup; }
    /// Whether the group `group` exists here without the user in it.
    static bool userLacksGroup(const QByteArray &group);

signals:
    void availableChanged();
    void wantedChanged();
    void activeChanged();

private:
    void readAvailable();
    /// Register or unregister to match `wanted`, one call at a time.
    void apply();

    QDBusConnection m_bus;
    QDBusServiceWatcher *m_watcher = nullptr;
    bool m_available = false;
    bool m_wanted = false;
    bool m_active = false;
    bool m_calling = false;
    bool m_lacksGroup = false;
};
