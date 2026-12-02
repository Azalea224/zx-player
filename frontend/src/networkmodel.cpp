#include "networkmodel.h"

#include "daemonclient.h"
#include "dbusvalue.h"

#include <QDBusArgument>
#include <QDBusMessage>
#include <QLoggingCategory>

using namespace Qt::StringLiterals;

namespace {

Q_LOGGING_CATEGORY(lc, "zxplayer.network")

/// An `a{sv}` from a reply, marshalled or not.
QVariantMap mapFrom(const QVariant &raw)
{
    const QVariant value = dbusvalue::unwrap(raw);
    if (value.canConvert<QDBusArgument>())
        return qdbus_cast<QVariantMap>(value.value<QDBusArgument>());
    return value.toMap();
}

} // namespace

NetworkModel::NetworkModel(QObject *parent)
    : QObject(parent)
{
}

void NetworkModel::setClient(DaemonClient *client)
{
    if (m_client == client)
        return;
    if (m_client)
        m_client->disconnect(this);
    m_client = client;
    if (m_client) {
        connect(m_client, &DaemonClient::availableChanged, this, &NetworkModel::onClientState);
        connect(m_client, &DaemonClient::capabilitiesChanged, this, &NetworkModel::onClientState);
    }
    emit clientChanged();
    onClientState();
}

bool NetworkModel::available() const
{
    return m_client && m_client->available() && m_client->capabilities().contains(u"network"_s);
}

void NetworkModel::onClientState()
{
    const bool now = available();
    if (now == m_wasAvailable)
        return;
    m_wasAvailable = now;
    emit availableChanged();
    if (now)
        refresh();
}

void NetworkModel::refresh()
{
    if (!available())
        return;
    const QPointer<NetworkModel> self(this);
    m_client->call(
            u"GetNetwork"_s, { },
            [self](const QDBusMessage &reply) {
                if (!self)
                    return;
                self->m_network = mapFrom(reply.arguments().value(0));
                self->m_loaded = true;
                emit self->changed();
            },
            [self](const DaemonClient::Failure &failure) {
                if (self)
                    qCWarning(lc) << "reading Android's network options:" << failure.message;
            });
}

void NetworkModel::setQuicBlocked(bool blocked)
{
    if (!available() || busy())
        return;
    m_busy = true;
    m_error.clear();
    emit changed();
    const QPointer<NetworkModel> self(this);
    m_client->call(
            u"SetQuicBlocked"_s, { blocked },
            [self, blocked](const QDBusMessage &) {
                if (!self)
                    return;
                // As the daemon has it now; the read below confirms it.
                self->m_network[u"quic_blocked"_s] = blocked;
                self->m_busy = false;
                emit self->changed();
                emit self->finished(u"changed"_s);
                self->refresh();
            },
            [self](const DaemonClient::Failure &failure) {
                if (!self)
                    return;
                const bool cancelled = failure.name == "Cancelled"_L1;
                if (!cancelled) {
                    qCWarning(lc) << "changing QUIC's block:" << failure.message;
                    self->m_error = failure.message;
                }
                self->m_busy = false;
                emit self->changed();
                emit self->finished(cancelled ? u"cancelled"_s : u"failed"_s);
                self->refresh();
            });
}
