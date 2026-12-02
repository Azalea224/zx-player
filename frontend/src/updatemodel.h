#pragma once

#include <QObject>
#include <QPointer>
#include <QString>
#include <QVariantMap>
#include <QtQml/qqmlregistration.h>

class DaemonClient;

/// Whether a newer zx-player is out, for the Settings tab: the daemon asks
/// GitHub for the newest release, and says how this zx-player was installed,
/// which is how it is updated (`CheckUpdate`, docs/api.md). Only when asked
/// (check()), never by itself.
class UpdateModel : public QObject
{
    Q_OBJECT
    QML_ELEMENT

    Q_PROPERTY(DaemonClient *client READ client WRITE setClient NOTIFY clientChanged)
    /// The daemon can check for updates (capability `update`).
    Q_PROPERTY(bool available READ available NOTIFY availableChanged)
    /// `CheckUpdate` is underway.
    Q_PROPERTY(bool checking READ checking NOTIFY changed)
    /// It has answered, and the rest is what it said.
    Q_PROPERTY(bool checked READ checked NOTIFY changed)
    /// The installed zx-player's version, and the newest release's.
    Q_PROPERTY(QString current READ current NOTIFY changed)
    Q_PROPERTY(QString latest READ latest NOTIFY changed)
    /// The newest release is newer than the installed one.
    Q_PROPERTY(bool newer READ newer NOTIFY changed)
    /// The release's web page.
    Q_PROPERTY(QString url READ url NOTIFY changed)
    /// How this zx-player was installed: `pacman`, `appimage` or `source`.
    Q_PROPERTY(QString install READ install NOTIFY changed)
    /// The pacman package that owns it, or empty.
    Q_PROPERTY(QString package READ package NOTIFY changed)
    /// Why the last check failed, or empty.
    Q_PROPERTY(QString error READ error NOTIFY changed)

public:
    explicit UpdateModel(QObject *parent = nullptr);

    DaemonClient *client() const { return m_client; }
    void setClient(DaemonClient *client);
    bool available() const;

    bool checking() const { return m_checking; }
    bool checked() const { return m_checked; }
    QString current() const { return m_update.value(QStringLiteral("current")).toString(); }
    QString latest() const { return m_update.value(QStringLiteral("latest")).toString(); }
    bool newer() const { return m_update.value(QStringLiteral("newer")).toBool(); }
    QString url() const { return m_update.value(QStringLiteral("url")).toString(); }
    QString install() const { return m_update.value(QStringLiteral("install")).toString(); }
    QString package() const { return m_update.value(QStringLiteral("package")).toString(); }
    QString error() const { return m_error; }

    /// Ask for the newest release, unless a check is underway. It can take
    /// half a minute.
    Q_INVOKABLE void check();

signals:
    void clientChanged();
    void availableChanged();
    void changed();

private:
    void onClientState();

    QPointer<DaemonClient> m_client;
    bool m_wasAvailable = false;
    bool m_checking = false;
    bool m_checked = false;
    QVariantMap m_update;
    QString m_error;
};
