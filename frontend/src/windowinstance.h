#pragma once

#include <QDBusConnection>
#include <QObject>
#include <QString>
#include <QtQml/qqmlregistration.h>

class QJSEngine;
class QQmlEngine;

/// One window at a time. The first zx-player takes a name on the session
/// bus; a later one, such as an app's desktop shortcut running
/// `zx-player --launch <package>`, hands its request to the first over
/// that name and exits. Two windows would be two displays for one
/// Android, each stopping the other's session (docs/frontend.md, "One
/// window").
class WindowInstance : public QObject
{
    Q_OBJECT
    Q_CLASSINFO("D-Bus Interface", "io.github.Azalea224.ZxPlayer.Window1")
    QML_ELEMENT
    QML_SINGLETON

public:
    static constexpr auto Service = "io.github.Azalea224.ZxPlayer.Window";
    static constexpr auto Path = "/io/github/Azalea224/ZxPlayer/Window";
    static constexpr auto Interface = "io.github.Azalea224.ZxPlayer.Window1";

    /// With an argument that must be given: a type that can be made
    /// without one is made by the QML engine itself, which never asks
    /// create(), and QML then talks to a second object that no request
    /// reaches (seen on hardware, 2026-12-03).
    explicit WindowInstance(QObject *parent);
    ~WindowInstance() override;

    /// The one main() made, for QML; a new one where there is none (tests).
    static WindowInstance *create(QQmlEngine *, QJSEngine *);

    /// Takes the name on `bus`. False when another window has it, or
    /// there is no bus.
    bool claim(const QDBusConnection &bus);
    /// Asks the window that has the name on `bus` to show itself and, with
    /// a `package`, to open that app. False when none answered.
    static bool handOver(const QDBusConnection &bus, const QString &package);

    /// This window's own request, from its command line: kept until the
    /// window asks for it with takePending(). Anything that isn't a
    /// package name is dropped.
    void request(const QString &package);
    /// The app to open once the window is up, or empty; asked once.
    Q_INVOKABLE QString takePending();

    /// Whether `package` can be an Android package's name: letters,
    /// digits, `_` and `.`, with a dot inside.
    static bool isPackageName(const QString &package);

public slots:
    /// From another zx-player: show the window and open `package`.
    Q_SCRIPTABLE void Launch(const QString &package);
    /// From another zx-player: show the window.
    Q_SCRIPTABLE void Activate();

signals:
    void launchRequested(const QString &package);
    void activateRequested();

private:
    QString m_pending;
};
