#include "translationmodel.h"

#include "daemonclient.h"
#include "dbusvalue.h"

#include <QDBusArgument>
#include <QDBusMessage>
#include <QLoggingCategory>

using namespace Qt::StringLiterals;

namespace {

Q_LOGGING_CATEGORY(lc, "zxplayer.translation")

/// An `a{sv}` from a reply, marshalled or not.
QVariantMap mapFrom(const QVariant &raw)
{
    const QVariant value = dbusvalue::unwrap(raw);
    if (value.canConvert<QDBusArgument>())
        return qdbus_cast<QVariantMap>(value.value<QDBusArgument>());
    return value.toMap();
}

/// An array of numbers (`at`) in a reply's dict, marshalled or not.
QVariantList numbersFrom(const QVariant &raw)
{
    const QVariant value = dbusvalue::unwrap(raw);
    if (value.metaType() != QMetaType::fromType<QDBusArgument>())
        return value.toList();
    QVariantList list;
    const auto arg = value.value<QDBusArgument>();
    arg.beginArray();
    while (!arg.atEnd())
        list << dbusvalue::unwrap(arg.asVariant());
    arg.endArray();
    return list;
}

/// The four lists of `GetTranslation` (ids, names, sources, sizes) as one
/// list of maps.
QVariantList layersFrom(const QVariantMap &state)
{
    const QStringList ids = dbusvalue::toStringList(state.value(u"layers"_s));
    const QStringList names = dbusvalue::toStringList(state.value(u"names"_s));
    const QStringList sources = dbusvalue::toStringList(state.value(u"sources"_s));
    const QVariantList sizes = numbersFrom(state.value(u"sizes"_s));
    QVariantList layers;
    for (qsizetype i = 0; i < ids.size(); ++i) {
        layers << QVariantMap {
            { u"id"_s, ids.at(i) },
            { u"name"_s, names.value(i) },
            { u"source"_s, sources.value(i) },
            { u"size"_s, sizes.value(i).toDouble() },
        };
    }
    return layers;
}

} // namespace

TranslationModel::TranslationModel(QObject *parent)
    : QObject(parent)
{
    m_poll.setInterval(1000);
    connect(&m_poll, &QTimer::timeout, this, &TranslationModel::refresh);
}

void TranslationModel::setClient(DaemonClient *client)
{
    if (m_client == client)
        return;
    if (m_client)
        m_client->disconnect(this);
    m_client = client;
    if (m_client) {
        connect(m_client, &DaemonClient::availableChanged, this, &TranslationModel::onClientState);
        connect(m_client, &DaemonClient::capabilitiesChanged, this,
                &TranslationModel::onClientState);
    }
    emit clientChanged();
    onClientState();
}

bool TranslationModel::available() const
{
    return m_client && m_client->available() && m_client->capabilities().contains(u"translation"_s);
}

void TranslationModel::onClientState()
{
    const bool now = available();
    if (now == m_wasAvailable)
        return;
    m_wasAvailable = now;
    if (!now) {
        // The daemon went away, and its change with it as far as we know.
        m_busy = false;
        m_poll.stop();
    }
    emit availableChanged();
    emit changed();
    if (now)
        refresh();
}

void TranslationModel::refresh()
{
    if (!available())
        return;
    const QPointer<TranslationModel> self(this);
    m_client->call(
            u"GetTranslation"_s, { },
            [self](const QDBusMessage &reply) {
                if (!self)
                    return;
                self->m_state = mapFrom(reply.arguments().value(0));
                self->m_layers = layersFrom(self->m_state);
                self->m_loaded = true;
                // Another client's change is followed to its end too.
                if (self->busy() != self->m_poll.isActive()) {
                    if (self->busy())
                        self->m_poll.start();
                    else
                        self->m_poll.stop();
                }
                emit self->changed();
            },
            [self](const DaemonClient::Failure &failure) {
                if (self)
                    qCWarning(lc) << "reading ARM translation's state:" << failure.message;
            });
}

void TranslationModel::set(const QString &layer)
{
    if (!available() || busy())
        return;
    m_busy = true;
    m_error.clear();
    m_poll.start();
    emit changed();
    const QPointer<TranslationModel> self(this);
    const auto end = [self](const QString &result) {
        self->m_busy = false;
        // Until the read below answers, so `busy` ends with the call.
        self->m_state.remove(u"job"_s);
        self->m_poll.stop();
        emit self->changed();
        emit self->finished(result);
        self->refresh();
    };
    m_client->call(
            u"SetTranslation"_s, { layer },
            [self, layer, end](const QDBusMessage &) {
                if (!self)
                    return;
                // As the daemon has it now; the read after confirms it.
                self->m_state[u"installed"_s] = layer;
                end(u"changed"_s);
            },
            [self, end](const DaemonClient::Failure &failure) {
                if (!self)
                    return;
                const bool cancelled = failure.name == "Cancelled"_L1;
                if (!cancelled) {
                    qCWarning(lc) << "changing ARM translation:" << failure.message;
                    self->m_error = failure.message;
                }
                end(cancelled ? u"cancelled"_s : u"failed"_s);
            });
}
