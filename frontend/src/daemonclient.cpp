#include "daemonclient.h"

#include "api.h"
#include "dbusvalue.h"

#include <QDBusArgument>
#include <QDBusError>
#include <QDBusPendingCallWatcher>
#include <QDBusServiceWatcher>
#include <QHash>
#include <QLoggingCategory>
#include <QPointer>
#include <QTimer>
#include <QVersionNumber>

#include <chrono>
#include <utility>

using namespace Qt::StringLiterals;

namespace {

Q_LOGGING_CATEGORY(lc, "zxplayer.client")

const QString kProperties = u"org.freedesktop.DBus.Properties"_s;
// The daemon's user unit (daemon/data/zx-playerd.service).
const QString kUnit = u"zx-playerd.service"_s;
// How long a restarted daemon may take to be back on the bus.
constexpr int kRestartMs = 8000;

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
    if (!m_bus.connect(api::service(), api::objectPath(), api::interfaceName(), u"ImagesProgress"_s,
                       this, SLOT(onImagesProgress(QString, QString, qulonglong, qulonglong))))
        qCWarning(lc) << "cannot follow ImagesProgress:" << m_bus.lastError().message();
    if (!m_bus.connect(api::service(), api::objectPath(), api::interfaceName(), u"ImagesFinished"_s,
                       this, SLOT(onImagesFinished(QString, QString))))
        qCWarning(lc) << "cannot follow ImagesFinished:" << m_bus.lastError().message();
    // This also D-Bus-activates the daemon if it isn't running yet.
    refresh();
}

void DaemonClient::start()
{
    if (!m_ownDisplay.isEmpty() && m_capabilities.contains(u"display"_s))
        startOn(m_ownDisplay);
    else
        act(u"Start"_s);
}

void DaemonClient::startOn(const QString &display)
{
    act(u"StartOn"_s, { display });
}

void DaemonClient::stop()
{
    act(u"Stop"_s);
}

void DaemonClient::setNavigationBar(bool shown)
{
    call(
            u"SetNavigationBar"_s, { shown }, [](const QDBusMessage &) { },
            [](const Failure &failure) {
                qCWarning(lc) << "setting Android's navigation bar:" << failure.message;
            });
}

void DaemonClient::setDensity(int dpi)
{
    if (dpi < 0)
        return;
    const QPointer<DaemonClient> self(this);
    const auto ended = [self](const QString &error) {
        if (!self || self->m_densityError == error)
            return;
        self->m_densityError = error;
        emit self->densityErrorChanged();
    };
    call(
            u"SetDensity"_s, { QVariant::fromValue(uint(dpi)) },
            [ended](const QDBusMessage &) { ended({ }); },
            [ended](const Failure &failure) {
                qCWarning(lc) << "setting Android's density:" << failure.message;
                // Android stopped meanwhile: asked again when it is up.
                ended(failure.name == "NotRunning"_L1 ? QString() : failure.message);
            });
}

QString DaemonClient::ownVersion()
{
    return QStringLiteral(ZX_PLAYER_VERSION);
}

QString DaemonClient::compareVersions(const QString &daemon, const QString &own)
{
    if (daemon == own)
        return { };
    if (daemon.isEmpty())
        return u"older"_s;
    const int order = QVersionNumber::compare(QVersionNumber::fromString(daemon),
                                              QVersionNumber::fromString(own));
    // The same numbers with another suffix: another build, to be replaced.
    return order > 0 ? u"newer"_s : u"older"_s;
}

QString DaemonClient::versionState() const
{
    return m_available ? compareVersions(m_version, ownVersion()) : QString();
}

void DaemonClient::restartService()
{
    // try-restart: a daemon started by hand isn't the unit's, and is left.
    auto message = QDBusMessage::createMethodCall(
            u"org.freedesktop.systemd1"_s, u"/org/freedesktop/systemd1"_s,
            u"org.freedesktop.systemd1.Manager"_s, u"TryRestartUnit"_s);
    message << kUnit << u"replace"_s;
    auto *watcher = new QDBusPendingCallWatcher(m_bus.asyncCall(message, 30000), this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this,
            [this](QDBusPendingCallWatcher *call) {
                call->deleteLater();
                if (call->isError()) {
                    qCWarning(lc) << "restarting" << kUnit << call->error().message();
                    emit failed(u"RestartService"_s, u"Failed"_s, call->error().message());
                    return;
                }
                QTimer::singleShot(kRestartMs, this, [this] {
                    if (versionState() == "older"_L1)
                        emit failed(u"RestartService"_s, u"Failed"_s,
                                    tr("it is still the old one"));
                });
            });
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
                // A daemon from before `Version` must not keep the last one's.
                if (!props.contains(u"Version"_s))
                    apply(u"Version"_s, QString());
                // Nor a level a daemon that is gone had.
                if (!props.contains(u"Background"_s))
                    apply(u"Background"_s, QString());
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
    // 25 s would cut most of these calls off. SetQuicBlocked waits for the
    // password dialog, which the daemon gives 5 min. CheckUpdate asks GitHub,
    // for up to 25 s. SetTranslation stops Android, downloads for up to
    // 30 min and then waits for the password dialog for up to 10. SetTuning
    // stops Android and waits for that dialog too. InstallStore downloads
    // for up to 10 min, then installs as InstallApk does. InstallApk with
    // an app in several files unpacks it, installs it over adb for up to
    // 10 min and copies each of its data files for up to 20. SetDensity
    // waits up to 15 s for the adb channel, then makes three calls, and
    // SetBackground unfreezes within 10 s before it does the same.
    using namespace std::chrono_literals;
    static const QHash<QString, std::chrono::milliseconds> timeouts = {
        { u"Start"_s, 2min },         { u"StartOn"_s, 2min },         { u"Stop"_s, 2min },
        { u"ListApps"_s, 2min },      { u"LaunchApp"_s, 2min },       { u"InstallApk"_s, 90min },
        { u"RemoveApp"_s, 15min },    { u"CheckImages"_s, 3min },     { u"SetQuicBlocked"_s, 6min },
        { u"CheckUpdate"_s, 40s },    { u"SetTranslation"_s, 45min }, { u"SetTuning"_s, 13min },
        { u"InstallStore"_s, 21min }, { u"SetDensity"_s, 80s },       { u"SetBackground"_s, 90s },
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

void DaemonClient::onImagesProgress(const QString &step, const QString &message, qulonglong done,
                                    qulonglong total)
{
    emit imagesProgress(step, message, done, total);
}

void DaemonClient::onImagesFinished(const QString &result, const QString &message)
{
    emit imagesFinished(result, message);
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
    const QVariant value = dbusvalue::unwrap(raw);
    if (name == "Backend"_L1)
        update(m_backend, value.toString(), &DaemonClient::backendChanged);
    else if (name == "State"_L1)
        update(m_state, value.toString(), &DaemonClient::stateChanged);
    else if (name == "Ready"_L1)
        update(m_ready, value.toBool(), &DaemonClient::readyChanged);
    else if (name == "Capabilities"_L1)
        update(m_capabilities, dbusvalue::toStringList(value), &DaemonClient::capabilitiesChanged);
    else if (name == "LastError"_L1)
        update(m_lastError, value.toString(), &DaemonClient::lastErrorChanged);
    else if (name == "Gpu"_L1)
        update(m_gpu, value.toString(), &DaemonClient::gpuChanged);
    else if (name == "Display"_L1)
        update(m_display, value.toString(), &DaemonClient::displayChanged);
    else if (name == "Background"_L1)
        update(m_background, value.toString(), &DaemonClient::backgroundChanged);
    else if (name == "Version"_L1) {
        const QString before = versionState();
        update(m_version, value.toString(), &DaemonClient::versionChanged);
        if (versionState() != before)
            emit versionStateChanged();
    }
}

void DaemonClient::act(const QString &method, const QVariantList &args)
{
    setBusy(m_busy + 1);
    call(
            method, args, [this](const QDBusMessage &) { setBusy(m_busy - 1); },
            [this, method](const Failure &failure) {
                setBusy(m_busy - 1);
                emit failed(method, failure.name, failure.message);
            });
}

void DaemonClient::setOwnDisplay(const QString &display)
{
    update(m_ownDisplay, display, &DaemonClient::ownDisplayChanged);
}

void DaemonClient::setAvailable(bool available)
{
    const QString before = versionState();
    // A daemon that is gone holds no level: the next one undoes what it
    // left (docs/api.md, `SetBackground`).
    if (!available)
        update(m_background, QString(), &DaemonClient::backgroundChanged);
    update(m_available, available, &DaemonClient::availableChanged);
    if (versionState() != before)
        emit versionStateChanged();
}

void DaemonClient::setBusy(int busy)
{
    const bool before = this->busy();
    m_busy = busy;
    if (this->busy() != before)
        emit busyChanged();
}
