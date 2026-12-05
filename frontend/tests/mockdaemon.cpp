#include "mockdaemon.h"

#include "api.h"

#include <QDBusConnection>
#include <QDBusMessage>
#include <QDBusMetaType>
#include <QFileInfo>
#include <QTimer>

using namespace Qt::StringLiterals;

namespace {
int connections = 0;
}

MockDaemon::MockDaemon(QObject *parent)
    : QObject(parent)
    , m_props {
        { u"Backend"_s, u"waydroid"_s },
        { u"State"_s, u"stopped"_s },
        { u"Ready"_s, false },
        { u"Capabilities"_s, QStringList { u"launch"_s, u"install"_s, u"remove"_s } },
        { u"LastError"_s, QString() },
        { u"Gpu"_s, QString() },
        { u"Display"_s, QString() },
        { u"Background"_s, QString() },
        // The client's own, as an installed pair has.
        { u"Version"_s, QStringLiteral(ZX_PLAYER_VERSION) },
    }
{
    // ListApps answers aa{sv}.
    qDBusRegisterMetaType<QList<QVariantMap>>();
}

MockDaemon::~MockDaemon()
{
    down();
}

bool MockDaemon::up()
{
    m_connection = u"zx-mock-%1"_s.arg(++connections);
    auto bus = QDBusConnection::connectToBus(QDBusConnection::SessionBus, m_connection);
    return bus.isConnected()
            && bus.registerObject(api::objectPath(), this,
                                  QDBusConnection::ExportAllSlots
                                          | QDBusConnection::ExportAllSignals
                                          | QDBusConnection::ExportAllProperties)
            && bus.registerService(api::service());
}

void MockDaemon::down()
{
    if (m_connection.isEmpty())
        return;
    QDBusConnection::disconnectFromBus(m_connection);
    m_connection.clear();
}

void MockDaemon::set(const QVariantMap &props, bool invalidate)
{
    for (auto it = props.cbegin(); it != props.cend(); ++it)
        m_props.insert(it.key(), it.value());
    if (m_connection.isEmpty())
        return;
    auto signal = QDBusMessage::createSignal(
            api::objectPath(), u"org.freedesktop.DBus.Properties"_s, u"PropertiesChanged"_s);
    signal << api::interfaceName() << (invalidate ? QVariantMap() : props)
           << (invalidate ? props.keys() : QStringList());
    QDBusConnection(m_connection).send(signal);
}

void MockDaemon::emitAppsChanged()
{
    emit AppsChanged();
}

void MockDaemon::script(const QString &method, const Reply &reply)
{
    m_replies.insert(method, reply);
}

QString MockDaemon::backend() const
{
    return m_props.value(u"Backend"_s).toString();
}

QString MockDaemon::state() const
{
    return m_props.value(u"State"_s).toString();
}

bool MockDaemon::ready() const
{
    return m_props.value(u"Ready"_s).toBool();
}

QStringList MockDaemon::capabilities() const
{
    return m_props.value(u"Capabilities"_s).toStringList();
}

QString MockDaemon::lastError() const
{
    return m_props.value(u"LastError"_s).toString();
}

QString MockDaemon::version() const
{
    return m_props.value(u"Version"_s).toString();
}

QString MockDaemon::gpu() const
{
    return m_props.value(u"Gpu"_s).toString();
}

QString MockDaemon::display() const
{
    return m_props.value(u"Display"_s).toString();
}

QString MockDaemon::background() const
{
    return m_props.value(u"Background"_s).toString();
}

void MockDaemon::Start()
{
    answer(u"Start"_s);
}

void MockDaemon::StartOn(const QString &display)
{
    m_startedOn << display;
    answer(u"StartOn"_s);
}

void MockDaemon::Stop()
{
    answer(u"Stop"_s);
}

QList<QVariantMap> MockDaemon::ListApps()
{
    answer(u"ListApps"_s, { QVariant::fromValue(m_apps) });
    return m_apps;
}

QList<QVariantMap> MockDaemon::ListCachedApps()
{
    answer(u"ListCachedApps"_s, { QVariant::fromValue(m_cachedApps) });
    return m_cachedApps;
}

void MockDaemon::LaunchApp(const QString &package)
{
    m_launched << package;
    answer(u"LaunchApp"_s);
}

QString MockDaemon::InstallApk(const QString &path)
{
    m_installed << path;
    const QString package = QFileInfo(path).completeBaseName();
    answer(u"InstallApk"_s, { package });
    return package;
}

void MockDaemon::RemoveApp(const QString &package)
{
    m_removed << package;
    answer(u"RemoveApp"_s);
}

QVariantMap MockDaemon::GetImages()
{
    answer(u"GetImages"_s, { m_images });
    return m_images;
}

QVariantMap MockDaemon::CheckImages()
{
    answer(u"CheckImages"_s, { m_offer });
    return m_offer;
}

void MockDaemon::ChangeImages(const QVariantMap &options)
{
    m_imageChanges << options;
    answer(u"ChangeImages"_s);
}

void MockDaemon::CancelImages()
{
    answer(u"CancelImages"_s);
}

QVariantMap MockDaemon::GetNetwork()
{
    answer(u"GetNetwork"_s, { m_network });
    return m_network;
}

void MockDaemon::SetQuicBlocked(bool blocked)
{
    m_quicChanges << blocked;
    if (m_replies.value(u"SetQuicBlocked"_s).error.isEmpty())
        m_network[u"quic_blocked"_s] = blocked;
    answer(u"SetQuicBlocked"_s);
}

QVariantMap MockDaemon::GetTranslation()
{
    answer(u"GetTranslation"_s, { m_translation });
    return m_translation;
}

void MockDaemon::SetTranslation(const QString &layer)
{
    m_translationChanges << layer;
    if (m_replies.value(u"SetTranslation"_s).error.isEmpty())
        m_translation[u"installed"_s] = layer;
    answer(u"SetTranslation"_s);
}

QList<QVariantMap> MockDaemon::ListStores()
{
    answer(u"ListStores"_s, { QVariant::fromValue(m_stores) });
    return m_stores;
}

QString MockDaemon::InstallStore(const QString &id)
{
    m_storeInstalls << id;
    QString package;
    if (m_replies.value(u"InstallStore"_s).error.isEmpty()) {
        for (QVariantMap &store : m_stores) {
            if (store.value(u"id"_s).toString() == id) {
                store[u"installed"_s] = true;
                package = store.value(u"package"_s).toString();
            }
        }
    }
    answer(u"InstallStore"_s, { package });
    return package;
}

QVariantMap MockDaemon::GetTuning()
{
    answer(u"GetTuning"_s, { m_tuning });
    return m_tuning;
}

void MockDaemon::SetTuning(const QVariantMap &options)
{
    m_tuningChanges << options;
    if (m_replies.value(u"SetTuning"_s).error.isEmpty())
        m_tuning.insert(options);
    answer(u"SetTuning"_s);
}

void MockDaemon::SetNavigationBar(bool shown)
{
    m_navigationBarCalls << shown;
    answer(u"SetNavigationBar"_s);
}

void MockDaemon::SetDensity(uint dpi)
{
    m_densityCalls << dpi;
    answer(u"SetDensity"_s);
}

void MockDaemon::SetBackground(const QString &level)
{
    m_backgroundCalls << level;
    const Reply reply = m_replies.value(u"SetBackground"_s);
    if (reply.error.isEmpty()) {
        // As the daemon: the level changes by the time the call returns.
        if (reply.delayMs == 0)
            set({ { u"Background"_s, level } });
        else
            QTimer::singleShot(reply.delayMs, this,
                               [this, level] { set({ { u"Background"_s, level } }); });
    }
    answer(u"SetBackground"_s);
}

QVariantMap MockDaemon::CheckUpdate()
{
    answer(u"CheckUpdate"_s, { m_update });
    return m_update;
}

void MockDaemon::emitImagesProgress(const QString &step, const QString &message, qulonglong done,
                                    qulonglong total)
{
    emit ImagesProgress(step, message, done, total);
}

void MockDaemon::emitImagesFinished(const QString &result, const QString &message)
{
    emit ImagesFinished(result, message);
}

void MockDaemon::answer(const QString &method, const QVariantList &args)
{
    m_calls << method;
    const Reply reply = m_replies.value(method);
    if (reply.delayMs == 0 && reply.error.isEmpty())
        return;
    setDelayedReply(true);
    const auto send = [call = message(), connection = m_connection, reply, args] {
        QDBusConnection(connection)
                .send(reply.error.isEmpty() ? call.createReply(args)
                                            : call.createErrorReply(reply.error, reply.message));
    };
    if (reply.delayMs == 0)
        send();
    else
        QTimer::singleShot(reply.delayMs, this, send);
}
