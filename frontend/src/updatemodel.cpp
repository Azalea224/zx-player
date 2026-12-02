#include "updatemodel.h"

#include "daemonclient.h"
#include "dbusvalue.h"

#include <QDBusArgument>
#include <QDBusMessage>
#include <QLoggingCategory>

using namespace Qt::StringLiterals;

namespace {

Q_LOGGING_CATEGORY(lc, "zxplayer.update")

/// An `a{sv}` from a reply, marshalled or not.
QVariantMap mapFrom(const QVariant &raw)
{
    const QVariant value = dbusvalue::unwrap(raw);
    if (value.canConvert<QDBusArgument>())
        return qdbus_cast<QVariantMap>(value.value<QDBusArgument>());
    return value.toMap();
}

} // namespace

UpdateModel::UpdateModel(QObject *parent)
    : QObject(parent)
{
}

void UpdateModel::setClient(DaemonClient *client)
{
    if (m_client == client)
        return;
    if (m_client)
        m_client->disconnect(this);
    m_client = client;
    if (m_client) {
        connect(m_client, &DaemonClient::availableChanged, this, &UpdateModel::onClientState);
        connect(m_client, &DaemonClient::capabilitiesChanged, this, &UpdateModel::onClientState);
    }
    emit clientChanged();
    onClientState();
}

bool UpdateModel::available() const
{
    return m_client && m_client->available() && m_client->capabilities().contains(u"update"_s);
}

void UpdateModel::onClientState()
{
    const bool now = available();
    if (now == m_wasAvailable)
        return;
    m_wasAvailable = now;
    emit availableChanged();
}

void UpdateModel::check()
{
    if (!available() || m_checking)
        return;
    m_checking = true;
    m_error.clear();
    emit changed();
    const QPointer<UpdateModel> self(this);
    m_client->call(
            u"CheckUpdate"_s, { },
            [self](const QDBusMessage &reply) {
                if (!self)
                    return;
                self->m_update = mapFrom(reply.arguments().value(0));
                self->m_checked = true;
                self->m_checking = false;
                emit self->changed();
            },
            [self](const DaemonClient::Failure &failure) {
                if (!self)
                    return;
                qCWarning(lc) << "checking for a newer zx-player:" << failure.message;
                self->m_error = failure.message;
                self->m_checking = false;
                emit self->changed();
            });
}
