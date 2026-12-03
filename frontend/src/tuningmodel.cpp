#include "tuningmodel.h"

#include "daemonclient.h"
#include "dbusvalue.h"

#include <QDBusArgument>
#include <QDBusMessage>
#include <QLoggingCategory>

using namespace Qt::StringLiterals;

namespace {

Q_LOGGING_CATEGORY(lc, "zxplayer.tuning")

/// An `a{sv}` from a reply, marshalled or not.
QVariantMap mapFrom(const QVariant &raw)
{
    const QVariant value = dbusvalue::unwrap(raw);
    if (value.canConvert<QDBusArgument>())
        return qdbus_cast<QVariantMap>(value.value<QDBusArgument>());
    return value.toMap();
}

} // namespace

TuningModel::TuningModel(QObject *parent)
    : QObject(parent)
{
}

void TuningModel::setClient(DaemonClient *client)
{
    if (m_client == client)
        return;
    if (m_client)
        m_client->disconnect(this);
    m_client = client;
    if (m_client) {
        connect(m_client, &DaemonClient::availableChanged, this, &TuningModel::onClientState);
        connect(m_client, &DaemonClient::capabilitiesChanged, this, &TuningModel::onClientState);
    }
    emit clientChanged();
    onClientState();
}

bool TuningModel::available() const
{
    return m_client && m_client->available() && m_client->capabilities().contains(u"tuning"_s);
}

void TuningModel::onClientState()
{
    const bool now = available();
    if (now == m_wasAvailable)
        return;
    m_wasAvailable = now;
    emit availableChanged();
    if (now)
        refresh();
}

QVariantMap TuningModel::typed(const QVariantMap &options)
{
    QVariantMap out;
    if (options.contains(u"density"_s))
        out[u"density"_s] = QVariant::fromValue(options.value(u"density"_s).toUInt());
    if (options.contains(u"device"_s))
        out[u"device"_s] = options.value(u"device"_s).toString();
    if (options.contains(u"reconnect"_s))
        out[u"reconnect"_s] = options.value(u"reconnect"_s).toBool();
    if (options.contains(u"navbar"_s))
        out[u"navbar"_s] = options.value(u"navbar"_s).toBool();
    return out;
}

void TuningModel::refresh()
{
    if (!available())
        return;
    const QPointer<TuningModel> self(this);
    m_client->call(
            u"GetTuning"_s, { },
            [self](const QDBusMessage &reply) {
                if (!self)
                    return;
                self->m_tuning = mapFrom(reply.arguments().value(0));
                self->m_loaded = true;
                emit self->changed();
            },
            [self](const DaemonClient::Failure &failure) {
                if (self)
                    qCWarning(lc) << "reading Android's properties:" << failure.message;
            });
}

void TuningModel::set(const QVariantMap &options)
{
    const QVariantMap change = typed(options);
    if (!available() || busy() || change.isEmpty())
        return;
    m_busy = true;
    m_error.clear();
    emit changed();
    const QPointer<TuningModel> self(this);
    const auto done = [self](const QString &result) {
        self->m_busy = false;
        emit self->changed();
        emit self->finished(result);
        // The daemon's word on what holds now.
        self->refresh();
    };
    m_client->call(
            u"SetTuning"_s, { change },
            [self, done](const QDBusMessage &) {
                if (self)
                    done(u"changed"_s);
            },
            [self, done](const DaemonClient::Failure &failure) {
                if (!self)
                    return;
                const bool cancelled = failure.name == "Cancelled"_L1;
                if (!cancelled) {
                    qCWarning(lc) << "changing Android's properties:" << failure.message;
                    self->m_error = failure.message;
                }
                done(cancelled ? u"cancelled"_s : u"failed"_s);
            });
}
