#pragma once

#include <QObject>
#include <QPointer>
#include <QString>
#include <QVariantMap>
#include <QtQml/qqmlregistration.h>

class DaemonClient;

/// Android's network options for the Settings tab (docs/frontend.md, F9):
/// whether QUIC is blocked for Android, so its apps download over TCP
/// (`GetNetwork`), and changing that (`SetQuicBlocked`, which asks for the
/// user's password; docs/api.md).
class NetworkModel : public QObject
{
    Q_OBJECT
    QML_ELEMENT

    Q_PROPERTY(DaemonClient *client READ client WRITE setClient NOTIFY clientChanged)
    /// The daemon has network options (capability `network`).
    Q_PROPERTY(bool available READ available NOTIFY availableChanged)
    /// `GetNetwork` has answered.
    Q_PROPERTY(bool loaded READ loaded NOTIFY changed)
    /// QUIC can be blocked on this machine; if not, `reason` says why.
    Q_PROPERTY(bool supported READ supported NOTIFY changed)
    Q_PROPERTY(QString reason READ reason NOTIFY changed)
    /// QUIC is blocked for Android, so its apps download over TCP.
    Q_PROPERTY(bool quicBlocked READ quicBlocked NOTIFY changed)
    /// A change is underway: the password dialog, then the change.
    Q_PROPERTY(bool busy READ busy NOTIFY changed)
    /// Why the last change failed; empty when it didn't, or was cancelled.
    Q_PROPERTY(QString error READ error NOTIFY changed)

public:
    explicit NetworkModel(QObject *parent = nullptr);

    DaemonClient *client() const { return m_client; }
    void setClient(DaemonClient *client);
    bool available() const;

    bool loaded() const { return m_loaded; }
    bool supported() const { return m_network.value(QStringLiteral("supported")).toBool(); }
    QString reason() const { return m_network.value(QStringLiteral("reason")).toString(); }
    bool quicBlocked() const { return m_network.value(QStringLiteral("quic_blocked")).toBool(); }
    /// Ours underway, or one another client started.
    bool busy() const { return m_busy || m_network.value(QStringLiteral("busy")).toBool(); }
    QString error() const { return m_error; }

    /// Read the options again.
    Q_INVOKABLE void refresh();
    /// Block QUIC for Android, or stop blocking it.
    Q_INVOKABLE void setQuicBlocked(bool blocked);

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
    QVariantMap m_network;
    bool m_busy = false;
    QString m_error;
};
