#include "imagesmodel.h"

#include "daemonclient.h"
#include "dbusvalue.h"

#include <QDBusArgument>
#include <QDBusMessage>
#include <QLoggingCategory>
#include <QTimeZone>

using namespace Qt::StringLiterals;

namespace {

Q_LOGGING_CATEGORY(lc, "zxplayer.images")

/// An `a{sv}` from a reply or inside a variant, marshalled or not.
QVariantMap mapFrom(const QVariant &raw)
{
    const QVariant value = dbusvalue::unwrap(raw);
    if (value.canConvert<QDBusArgument>())
        return qdbus_cast<QVariantMap>(value.value<QDBusArgument>());
    return value.toMap();
}

/// An `aa{sv}`, the same way.
QList<QVariantMap> mapsFrom(const QVariant &raw)
{
    const QVariant value = dbusvalue::unwrap(raw);
    if (value.canConvert<QDBusArgument>())
        return qdbus_cast<QList<QVariantMap>>(value.value<QDBusArgument>());
    QList<QVariantMap> out;
    for (const QVariant &item : value.toList())
        out << mapFrom(item);
    return out;
}

QDateTime dateFrom(const QVariant &seconds)
{
    const qint64 secs = seconds.toLongLong();
    return secs > 0 ? QDateTime::fromSecsSinceEpoch(secs, QTimeZone::UTC) : QDateTime();
}

} // namespace

ImagesModel::ImagesModel(QObject *parent)
    : QObject(parent)
{
}

void ImagesModel::setClient(DaemonClient *client)
{
    if (m_client == client)
        return;
    if (m_client)
        m_client->disconnect(this);
    m_client = client;
    if (m_client) {
        connect(m_client, &DaemonClient::availableChanged, this, &ImagesModel::onClientState);
        connect(m_client, &DaemonClient::capabilitiesChanged, this, &ImagesModel::onClientState);
        connect(m_client, &DaemonClient::imagesProgress, this, &ImagesModel::onProgress);
        connect(m_client, &DaemonClient::imagesFinished, this, &ImagesModel::onFinished);
    }
    emit clientChanged();
    onClientState();
}

bool ImagesModel::supported() const
{
    return m_client && m_client->available() && m_client->capabilities().contains(u"images"_s);
}

QDateTime ImagesModel::systemBuilt() const
{
    return dateFrom(m_images.value(u"system_datetime"_s));
}

void ImagesModel::onClientState()
{
    const bool now = supported();
    if (now == m_wasSupported)
        return;
    m_wasSupported = now;
    emit supportedChanged();
    if (now)
        refresh();
}

void ImagesModel::refresh()
{
    if (!supported())
        return;
    const QPointer<ImagesModel> self(this);
    m_client->call(
            u"GetImages"_s, { },
            [self](const QDBusMessage &reply) {
                if (!self)
                    return;
                self->m_images = mapFrom(reply.arguments().value(0));
                self->m_loaded = true;
                emit self->imagesChanged();
                // A change started elsewhere, or before this window.
                const QString job = self->text(u"job"_s);
                if (job != self->m_job)
                    self->setJob(job, job.isEmpty() ? QString() : self->m_jobMessage, 0, 0);
            },
            [self](const DaemonClient::Failure &failure) {
                if (!self)
                    return;
                qCWarning(lc) << "reading Android's images:" << failure.message;
                emit self->failed(u"GetImages"_s, failure.message);
            });
}

QVariantMap ImagesModel::buildFrom(const QVariantMap &dict)
{
    return {
        { u"type"_s, dict.value(u"type"_s).toString() },
        { u"version"_s, dict.value(u"version"_s).toString() },
        { u"android"_s, dict.value(u"android"_s).toString() },
        { u"built"_s, dateFrom(dict.value(u"datetime"_s)) },
        { u"size"_s, double(dict.value(u"size"_s).toULongLong()) },
    };
}

void ImagesModel::check()
{
    if (!supported() || m_checking)
        return;
    m_checking = true;
    emit offerChanged();
    const QPointer<ImagesModel> self(this);
    m_client->call(
            u"CheckImages"_s, { },
            [self](const QDBusMessage &reply) {
                if (!self)
                    return;
                const QVariantMap offer = mapFrom(reply.arguments().value(0));
                self->m_offered.clear();
                for (const QVariantMap &build : mapsFrom(offer.value(u"system"_s)))
                    self->m_offered << buildFrom(build);
                const QVariantMap installed = mapFrom(offer.value(u"installed"_s));
                self->m_installedVersion = installed.value(u"version"_s).toString();
                self->m_installedAndroid = installed.value(u"android"_s).toString();
                self->m_updateAvailable = offer.value(u"update"_s).toBool();
                self->m_checkError.clear();
                self->m_checked = true;
                self->m_checking = false;
                emit self->offerChanged();
            },
            [self](const DaemonClient::Failure &failure) {
                if (!self)
                    return;
                qCWarning(lc) << "asking the update servers:" << failure.message;
                self->m_checkError = failure.message;
                self->m_checking = false;
                emit self->offerChanged();
            });
}

void ImagesModel::change(const QVariantMap &options)
{
    if (!supported() || !m_job.isEmpty())
        return;
    setJob(u"stopping"_s, tr("Stopping Android"), 0, 0);
    const QPointer<ImagesModel> self(this);
    m_client->call(
            u"ChangeImages"_s, { options }, [](const QDBusMessage &) { },
            [self](const DaemonClient::Failure &failure) {
                if (!self)
                    return;
                self->setJob({ }, { }, 0, 0);
                emit self->failed(u"ChangeImages"_s, failure.message);
            });
}

void ImagesModel::cancel()
{
    if (!supported() || m_job.isEmpty())
        return;
    const QPointer<ImagesModel> self(this);
    m_client->call(
            u"CancelImages"_s, { }, [](const QDBusMessage &) { },
            [self](const DaemonClient::Failure &failure) {
                if (self)
                    emit self->failed(u"CancelImages"_s, failure.message);
            });
}

void ImagesModel::onProgress(const QString &step, const QString &message, qulonglong done,
                             qulonglong total)
{
    setJob(step, message, double(done), double(total));
}

void ImagesModel::onFinished(const QString &result, const QString &message)
{
    setJob({ }, { }, 0, 0);
    emit finished(result, message);
    refresh();
    if (result == "changed"_L1)
        check();
}

void ImagesModel::setJob(const QString &step, const QString &message, double done, double total)
{
    if (m_job == step && m_jobMessage == message && m_jobDone == done && m_jobTotal == total)
        return;
    m_job = step;
    m_jobMessage = message;
    m_jobDone = done;
    m_jobTotal = total;
    emit jobChanged();
}
