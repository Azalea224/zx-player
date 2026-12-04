#include "storesmodel.h"

#include "daemonclient.h"
#include "dbusvalue.h"

#include <QDBusArgument>
#include <QDBusMessage>
#include <QLoggingCategory>

#include <algorithm>

using namespace Qt::StringLiterals;

namespace {

Q_LOGGING_CATEGORY(lc, "zxplayer.stores")

/// One of `ListStores`' dicts, with plain values.
QVariantMap storeFrom(const QVariantMap &dict)
{
    const auto text = [&dict](const QString &key) {
        return dbusvalue::unwrap(dict.value(key)).toString();
    };
    return {
        { u"id"_s, text(u"id"_s) },
        { u"name"_s, text(u"name"_s) },
        { u"package"_s, text(u"package"_s) },
        { u"summary"_s, text(u"summary"_s) },
        { u"source"_s, text(u"source"_s) },
        { u"installed"_s, dbusvalue::unwrap(dict.value(u"installed"_s)).toBool() },
        { u"reason"_s, text(u"reason"_s) },
        { u"job"_s, text(u"job"_s) },
    };
}

} // namespace

StoresModel::StoresModel(QObject *parent)
    : QObject(parent)
{
}

void StoresModel::setClient(DaemonClient *client)
{
    if (m_client == client)
        return;
    if (m_client)
        m_client->disconnect(this);
    m_client = client;
    if (m_client) {
        connect(m_client, &DaemonClient::availableChanged, this, &StoresModel::onClientState);
        connect(m_client, &DaemonClient::capabilitiesChanged, this, &StoresModel::onClientState);
        // A store installed or removed, here or inside Android.
        connect(m_client, &DaemonClient::appsChanged, this, &StoresModel::refresh);
    }
    emit clientChanged();
    onClientState();
}

bool StoresModel::available() const
{
    return m_client && m_client->available() && m_client->capabilities().contains(u"stores"_s);
}

bool StoresModel::anyInstalled() const
{
    return std::any_of(m_stores.cbegin(), m_stores.cend(), [](const QVariant &store) {
        return store.toMap().value(u"installed"_s).toBool();
    });
}

void StoresModel::onClientState()
{
    const bool now = available();
    if (now == m_wasAvailable)
        return;
    m_wasAvailable = now;
    if (!now) {
        // Another daemon may have other stores.
        m_loaded = false;
        m_stores.clear();
    }
    emit availableChanged();
    emit changed();
    if (now)
        refresh();
}

void StoresModel::refresh()
{
    if (!available())
        return;
    const QPointer<StoresModel> self(this);
    m_client->call(
            u"ListStores"_s, { },
            [self](const QDBusMessage &reply) {
                if (!self)
                    return;
                const auto dicts = qdbus_cast<QList<QVariantMap>>(reply.arguments().value(0));
                QVariantList stores;
                for (const QVariantMap &dict : dicts)
                    stores << storeFrom(dict);
                self->m_stores = stores;
                self->m_loaded = true;
                emit self->changed();
            },
            [self](const DaemonClient::Failure &failure) {
                if (self)
                    qCWarning(lc) << "listing the stores:" << failure.message;
            });
}
