#pragma once

#include <QObject>
#include <QString>
#include <QtQml/qqmlregistration.h>

/// How to install Waydroid on this system, for the notice that says it is
/// missing (docs/frontend.md): one table of texts by the system's base,
/// read from `/etc/os-release`. Text only, and the one place where
/// zx-player tells distributions apart (docs/ROADMAP.md, "Support tiers").
class InstallHints : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    QML_SINGLETON

    /// The command that installs Waydroid here, or empty where none is
    /// known.
    Q_PROPERTY(QString waydroidCommand READ waydroidCommand CONSTANT)
    /// A sentence to go with it, or empty.
    Q_PROPERTY(QString waydroidNote READ waydroidNote CONSTANT)

public:
    /// What the notice says.
    struct Hint
    {
        QString command;
        QString note;
    };

    explicit InstallHints(QObject *parent = nullptr);

    QString waydroidCommand() const { return m_waydroid.command; }
    QString waydroidNote() const { return m_waydroid.note; }

    /// For a system with these `/etc/os-release` contents; `ostree` says
    /// its root is an image (`/run/ostree-booted` is there), where
    /// packages are layered instead of installed.
    static Hint waydroid(const QString &osRelease, bool ostree);
    /// One value of an os-release file, without its quotes; empty when
    /// the key isn't there.
    static QString osReleaseValue(const QString &osRelease, const QString &key);

private:
    Hint m_waydroid;
};
