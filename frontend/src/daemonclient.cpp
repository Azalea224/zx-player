#include "daemonclient.h"

#include "api.h"

#include <QDBusArgument>
#include <QDBusError>
#include <QDBusPendingCallWatcher>
#include <QDBusServiceWatcher>
#include <QDBusVariant>
#include <QHash>
#include <QLoggingCategory>

#include <chrono>
#include <utility>

using namespace Qt::StringLiterals;

namespace {

Q_LOGGING_CATEGORY(lc, "zxplayer.client")

const QString kProperties = u"org.freedesktop.DBus.Properties"_s;

/// A property's value as QtDBus hands it over, maybe still in its variant.
QVariant unwrap(const QVariant &value)
{
    if (value.metaType() == QMetaType::fromType<QDBusVariant>())
        return unwrap(value.value<QDBusVariant>().variant());
    return value;
}

QStringList toStringList(const QVariant &value)
{
    if (value.metaType() == QMetaType::fromType<QDBusArgument>())
        return qdbus_cast<QStringList>(value);
    return value.toStringList();
}

} // namespace

DaemonClient::DaemonClient(QObject *parent)
    : DaemonClient(QDBusConnection::sessionBus(), parent)
{
}

DaemonClient::DaemonClient(const QDBusConnection &bus, QObject *parent)
    : QObject(parent)
    , m_bus(bus)
    , m_watcher(new QDBusServiceWatcher(api::service(), m_bus,
                                        QDBusServiceWatcher::WatchForRegistration
                                                | QDBusServiceWatcher::WatchForUnregistration,
                                        this))
{
    // The daemon started, restarted or was reinstalled: everything may be new.
    connect(m_watcher, &QDBusServiceWatcher::serviceRegistered, this, &DaemonClient::refresh);
    connect(m_watcher, &QDBusServiceWatcher::serviceUnregistered, this,
            [this] { setAvailable(false); });
    if (!m_bus.connect(api::service(), api::objectPath(), kProperties, u"PropertiesChanged"_s, this,
                       SLOT(onPropertiesChanged(QString, QVariantMap, QStringList))))
        qCWarning(lc) << "cannot follow PropertiesChanged:" << m_bus.lastError().message();
    if (!m_bus.connect(api::service(), api::objectPath(), api::interfaceName(), u"AppsChanged"_s,
                       this, SLOT(onAppsChanged())))
        qCWarning(lc) << "cannot follow AppsChanged:" << m_bus.lastError().message();
    // This also D-Bus-activates the daemon if it isn't running yet.
    refresh();
}

void DaemonClient::start()
{
    act(u"Start"_s);
}

void DaemonClient::stop()
{
    act(u"Stop"_s);
}

void DaemonClient::refresh()
{
    if (m_fetching) {
        m_fetchAgain = true;
        return;
    }
    m_fetching = true;
    auto message = QDBusMessage::createMethodCall(api::service(), api::objectPath(), kProperties,
                                                  u"GetAll"_s);
    message << api::interfaceName();
    const auto done = [this] {
        m_fetching = false;
        if (std::exchange(m_fetchAgain, false))
            refresh();
    };
    send(
            message, timeoutFor(u"GetAll"_s),
            [this, done](const QDBusMessage &reply) {
                const auto props = qdbus_cast<QVariantMap>(reply.arguments().value(0));
                for (auto it = props.cbegin(); it != props.cend(); ++it)
                    apply(it.key(), it.value());
                setAvailable(true);
                done();
            },
            [this, done](const Failure &failure) {
                if (failure.name != "NoService"_L1)
                    qCWarning(lc) << "reading the daemon's properties:" << failure.message;
                setAvailable(false);
                done();
            });
}

void DaemonClient::call(const QString &method, const QVariantList &args, OnReply onReply,
                        OnFailure onFailure)
{
    call(method, args, timeoutFor(method), std::move(onReply), std::move(onFailure));
}

void DaemonClient::call(const QString &method, const QVariantList &args, int timeoutMs,
                        OnReply onReply, OnFailure onFailure)
{
    auto message = QDBusMessage::createMethodCall(api::service(), api::objectPath(),
                                                  api::interfaceName(), method);
    message.setArguments(args);
    send(message, timeoutMs, std::move(onReply), std::move(onFailure));
}

int DaemonClient::timeoutFor(const QString &method)
{
    // The daemon's own limits are in docs/frontend.md. libdbus's default of
    // 25 s would cut most of these calls off.
    using namespace std::chrono_literals;
    static const QHash<QString, std::chrono::milliseconds> timeouts = {
        { u"Start"_s, 2min },     { u"Stop"_s, 2min },        { u"ListApps"_s, 2min },
        { u"LaunchApp"_s, 2min }, { u"InstallApk"_s, 10min }, { u"RemoveApp"_s, 15min },
    };
    return int(timeouts.value(method, 30s).count());
}

DaemonClient::Failure DaemonClient::failureFrom(const QDBusError &error)
{
    const QString name = error.name();
    const QString ours = api::errorPrefix();
    if (name.startsWith(ours))
        return { name.sliced(ours.size()), error.message() };
    if (name == "org.freedesktop.DBus.Error.ServiceUnknown"_L1
        || name == "org.freedesktop.DBus.Error.NameHasNoOwner"_L1
        || name.startsWith("org.freedesktop.DBus.Error.Spawn."_L1))
        return { u"NoService"_s, tr("The zx-player service isn't available.") };
    if (name == "org.freedesktop.DBus.Error.NoReply"_L1
        || name == "org.freedesktop.DBus.Error.Timeout"_L1
        || name == "org.freedesktop.DBus.Error.TimedOut"_L1
        || name == "org.freedesktop.DBus.Error.Disconnected"_L1)
        return { u"NoReply"_s, tr("The zx-player service didn't answer.") };
    return { u"Failed"_s, error.message().isEmpty() ? name : error.message() };
}

void DaemonClient::onPropertiesChanged(const QString &interface, const QVariantMap &changed,
                                       const QStringList &invalidated)
{
    if (interface != api::interfaceName())
        return;
    for (auto it = changed.cbegin(); it != changed.cend(); ++it)
        apply(it.key(), it.value());
    for (const QString &name : invalidated)
        fetch(name);
}

void DaemonClient::onAppsChanged()
{
    emit appsChanged();
}

void DaemonClient::send(const QDBusMessage &message, int timeoutMs, OnReply onReply,
                        OnFailure onFailure)
{
    auto *watcher = new QDBusPendingCallWatcher(m_bus.asyncCall(message, timeoutMs), this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this,
            [onReply = std::move(onReply),
             onFailure = std::move(onFailure)](QDBusPendingCallWatcher *call) {
                call->deleteLater();
                if (call->isError()) {
                    if (onFailure)
                        onFailure(failureFrom(call->error()));
                } else if (onReply) {
                    onReply(call->reply());
                }
            });
}

void DaemonClient::fetch(const QString &property)
{
    auto message = QDBusMessage::createMethodCall(api::service(), api::objectPath(), kProperties,
                                                  u"Get"_s);
    message << api::interfaceName() << property;
    send(
            message, timeoutFor(u"Get"_s),
            [this, property](const QDBusMessage &reply) {
                apply(property, reply.arguments().value(0));
            },
            [property](const Failure &failure) {
                qCWarning(lc) << "reading" << property << failure.message;
            });
}

void DaemonClient::apply(const QString &name, const QVariant &raw)
{
    const QVariant value = unwrap(raw);
    if (name == "Backend"_L1)
        update(m_backend, value.toString(), &DaemonClient::backendChanged);
    else if (name == "State"_L1)
        update(m_state, value.toString(), &DaemonClient::stateChanged);
    else if (name == "Ready"_L1)
        update(m_ready, value.toBool(), &DaemonClient::readyChanged);
    else if (name == "Capabilities"_L1)
        update(m_capabilities, toStringList(value), &DaemonClient::capabilitiesChanged);
    else if (name == "LastError"_L1)
        update(m_lastError, value.toString(), &DaemonClient::lastErrorChanged);
}

void DaemonClient::act(const QString &method)
{
    setBusy(m_busy + 1);
    call(
            method, { }, [this](const QDBusMessage &) { setBusy(m_busy - 1); },
            [this, method](const Failure &failure) {
                setBusy(m_busy - 1);
                emit failed(method, failure.name, failure.message);
            });
}

void DaemonClient::setAvailable(bool available)
{
    update(m_available, available, &DaemonClient::availableChanged);
}

void DaemonClient::setBusy(int busy)
{
    const bool before = this->busy();
    m_busy = busy;
    if (this->busy() != before)
        emit busyChanged();
}
