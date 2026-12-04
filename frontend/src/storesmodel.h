#pragma once

#include <QObject>
#include <QPointer>
#include <QString>
#include <QVariantList>
#include <QtQml/qqmlregistration.h>

class DaemonClient;

/// The app stores that can be added to Android (docs/frontend.md,
/// "Stores"): F-Droid and the like, for images without the Play Store
/// (`ListStores`, docs/api.md). Installing one is the change queue's
/// (`ChangeQueue::installStore`), so it shows and queues with the other
/// installs.
class StoresModel : public QObject
{
    Q_OBJECT
    QML_ELEMENT

    Q_PROPERTY(DaemonClient *client READ client WRITE setClient NOTIFY clientChanged)
    /// The daemon has stores to add (capability `stores`).
    Q_PROPERTY(bool available READ available NOTIFY availableChanged)
    /// `ListStores` has answered.
    Q_PROPERTY(bool loaded READ loaded NOTIFY changed)
    /// The stores: maps with `id`, `name`, `package`, `summary`, `source`
    /// (where its APK comes from), `installed`, `reason` (why it can't be
    /// installed on this machine, or empty) and `job` (the step of its
    /// install in progress, or empty).
    Q_PROPERTY(QVariantList stores READ stores NOTIFY changed)
    /// One of them is installed.
    Q_PROPERTY(bool anyInstalled READ anyInstalled NOTIFY changed)

public:
    explicit StoresModel(QObject *parent = nullptr);

    DaemonClient *client() const { return m_client; }
    void setClient(DaemonClient *client);
    bool available() const;

    bool loaded() const { return m_loaded; }
    QVariantList stores() const { return m_stores; }
    bool anyInstalled() const;

    /// Read the stores again. Also done whenever the apps change.
    Q_INVOKABLE void refresh();

signals:
    void clientChanged();
    void availableChanged();
    void changed();

private:
    void onClientState();

    QPointer<DaemonClient> m_client;
    bool m_wasAvailable = false;
    bool m_loaded = false;
    QVariantList m_stores;
};
