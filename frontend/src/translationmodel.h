#pragma once

#include <QObject>
#include <QPointer>
#include <QString>
#include <QTimer>
#include <QVariantList>
#include <QVariantMap>
#include <QtQml/qqmlregistration.h>

class DaemonClient;

/// ARM translation for the Settings tab (docs/frontend.md): which layer
/// lets Android run ARM apps on this x86 machine (`GetTranslation`), and
/// installing or removing one (`SetTranslation`, which stops Android,
/// downloads the layer and asks for the user's password; docs/api.md).
class TranslationModel : public QObject
{
    Q_OBJECT
    QML_ELEMENT

    Q_PROPERTY(DaemonClient *client READ client WRITE setClient NOTIFY clientChanged)
    /// The daemon knows about ARM translation (capability `translation`).
    Q_PROPERTY(bool available READ available NOTIFY availableChanged)
    /// `GetTranslation` has answered.
    Q_PROPERTY(bool loaded READ loaded NOTIFY changed)
    /// A layer can be installed on this machine; if not, `reason` says why.
    Q_PROPERTY(bool supported READ supported NOTIFY changed)
    Q_PROPERTY(QString reason READ reason NOTIFY changed)
    /// The installed layer's id, empty when there is none.
    Q_PROPERTY(QString installed READ installed NOTIFY changed)
    /// The layer that suits this machine's processor.
    Q_PROPERTY(QString recommended READ recommended NOTIFY changed)
    /// The layers on offer: maps with `id`, `name`, `source` (where it is
    /// downloaded from) and `size` (bytes).
    Q_PROPERTY(QVariantList layers READ layers NOTIFY changed)
    /// A change is underway: ours, or one another client started.
    Q_PROPERTY(bool busy READ busy NOTIFY changed)
    /// Its step: `stopping`, `downloading`, `unpacking` or `installing`
    /// (the password dialog, then the copy); empty before the daemon says.
    Q_PROPERTY(QString job READ job NOTIFY changed)
    /// The download's bytes so far and in all, 0 otherwise.
    Q_PROPERTY(double done READ done NOTIFY changed)
    Q_PROPERTY(double total READ total NOTIFY changed)
    /// Why the last change failed; empty when it didn't, or was cancelled.
    Q_PROPERTY(QString error READ error NOTIFY changed)

public:
    explicit TranslationModel(QObject *parent = nullptr);

    DaemonClient *client() const { return m_client; }
    void setClient(DaemonClient *client);
    bool available() const;

    bool loaded() const { return m_loaded; }
    bool supported() const { return m_state.value(QStringLiteral("supported")).toBool(); }
    QString reason() const { return m_state.value(QStringLiteral("reason")).toString(); }
    QString installed() const { return m_state.value(QStringLiteral("installed")).toString(); }
    QString recommended() const { return m_state.value(QStringLiteral("recommended")).toString(); }
    QVariantList layers() const { return m_layers; }
    QString job() const { return m_state.value(QStringLiteral("job")).toString(); }
    bool busy() const { return m_busy || !job().isEmpty(); }
    double done() const { return m_state.value(QStringLiteral("done")).toDouble(); }
    double total() const { return m_state.value(QStringLiteral("total")).toDouble(); }
    QString error() const { return m_error; }

    /// Read the state again.
    Q_INVOKABLE void refresh();
    /// Install `layer` in place of any other, or remove the installed one
    /// with an empty `layer`.
    Q_INVOKABLE void set(const QString &layer);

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
    QVariantMap m_state;
    QVariantList m_layers;
    bool m_busy = false;
    QString m_error;
    /// Reads the change's step and progress while one runs.
    QTimer m_poll;
};
