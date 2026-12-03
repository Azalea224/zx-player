#pragma once

#include <QObject>
#include <QPointer>
#include <QString>
#include <QStringList>
#include <QVariantMap>
#include <QtQml/qqmlregistration.h>

class DaemonClient;

/// Android's properties that zx-player sets for the user, for the
/// Settings tab (docs/frontend.md): the screen's density, the device
/// profile and the hwcomposer's reconnect (`GetTuning`), and changing them
/// (`SetTuning`, which stops Android and asks for the user's password;
/// docs/api.md).
class TuningModel : public QObject
{
    Q_OBJECT
    QML_ELEMENT

    Q_PROPERTY(DaemonClient *client READ client WRITE setClient NOTIFY clientChanged)
    /// The daemon has these properties (capability `tuning`).
    Q_PROPERTY(bool available READ available NOTIFY availableChanged)
    /// `GetTuning` has answered.
    Q_PROPERTY(bool loaded READ loaded NOTIFY changed)
    /// They can be changed on this machine; if not, `reason` says why.
    Q_PROPERTY(bool supported READ supported NOTIFY changed)
    Q_PROPERTY(QString reason READ reason NOTIFY changed)
    /// The screen's density in dpi, 0 for the image's own.
    Q_PROPERTY(int density READ density NOTIFY changed)
    /// The device profile's id: empty for the image's own, `custom` for
    /// values someone set by hand.
    Q_PROPERTY(QString device READ device NOTIFY changed)
    /// The profiles on offer, ids and names in the same order.
    Q_PROPERTY(QStringList devices READ devices NOTIFY changed)
    Q_PROPERTY(QStringList deviceNames READ deviceNames NOTIFY changed)
    /// The hwcomposer re-plugs its display when the window's size changes,
    /// and whether this one reads that property at all.
    Q_PROPERTY(bool reconnect READ reconnect NOTIFY changed)
    Q_PROPERTY(bool reconnectKnown READ reconnectKnown NOTIFY changed)
    /// Android draws its own navigation bar. True too for a daemon that
    /// doesn't say.
    Q_PROPERTY(bool navbar READ navbar NOTIFY changed)
    /// A change is underway: Android stopping, the password dialog, the
    /// change; ours, or one another client started.
    Q_PROPERTY(bool busy READ busy NOTIFY changed)
    /// Why the last change failed; empty when it didn't, or was cancelled.
    Q_PROPERTY(QString error READ error NOTIFY changed)

public:
    explicit TuningModel(QObject *parent = nullptr);

    DaemonClient *client() const { return m_client; }
    void setClient(DaemonClient *client);
    bool available() const;

    bool loaded() const { return m_loaded; }
    bool supported() const { return m_tuning.value(QStringLiteral("supported")).toBool(); }
    QString reason() const { return m_tuning.value(QStringLiteral("reason")).toString(); }
    int density() const { return m_tuning.value(QStringLiteral("density")).toInt(); }
    QString device() const { return m_tuning.value(QStringLiteral("device")).toString(); }
    QStringList devices() const { return m_tuning.value(QStringLiteral("devices")).toStringList(); }
    QStringList deviceNames() const
    {
        return m_tuning.value(QStringLiteral("device_names")).toStringList();
    }
    bool reconnect() const { return m_tuning.value(QStringLiteral("reconnect")).toBool(); }
    bool navbar() const { return m_tuning.value(QStringLiteral("navbar"), true).toBool(); }
    bool reconnectKnown() const
    {
        return m_tuning.value(QStringLiteral("reconnect_known")).toBool();
    }
    bool busy() const { return m_busy || m_tuning.value(QStringLiteral("busy")).toBool(); }
    QString error() const { return m_error; }

    /// `options` as `SetTuning` takes them: `density` as a `u`, `device`
    /// as a string, `reconnect` as a boolean, and nothing else. QML's
    /// numbers are doubles, which the daemon would refuse.
    static QVariantMap typed(const QVariantMap &options);

    /// Read the properties again.
    Q_INVOKABLE void refresh();
    /// Change the ones in `options`: `density` (0, or 72 to 640), `device`
    /// (a profile's id, or empty), `reconnect`.
    Q_INVOKABLE void set(const QVariantMap &options);

signals:
    void clientChanged();
    void availableChanged();
    void changed();
    /// A change ended: `changed`, `cancelled` (the password dialog was
    /// dismissed) or `failed` (`error` says why).
    void finished(const QString &result);

private:
    void onClientState();

    QPointer<DaemonClient> m_client;
    bool m_wasAvailable = false;
    bool m_loaded = false;
    QVariantMap m_tuning;
    bool m_busy = false;
    QString m_error;
};
