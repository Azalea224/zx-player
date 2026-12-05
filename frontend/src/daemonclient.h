#pragma once

#include <QDBusConnection>
#include <QDBusMessage>
#include <QObject>
#include <QString>
#include <QStringList>
#include <QVariantList>
#include <QVariantMap>
#include <QtQml/qqmlregistration.h>

#include <functional>

class QDBusError;
class QDBusServiceWatcher;

/// zx-playerd's D-Bus API, `io.github.Azalea224.ZxPlayer.Manager1` (docs/api.md),
/// for the rest of the frontend: its properties, its signals, and calls to its
/// methods. Every call is asynchronous, with a timeout to match how long the
/// daemon may take (docs/frontend.md).
class DaemonClient : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    QML_SINGLETON

    /// The daemon is on the bus, and its properties are known.
    Q_PROPERTY(bool available READ available NOTIFY availableChanged)
    Q_PROPERTY(QString backend READ backend NOTIFY backendChanged)
    Q_PROPERTY(QString state READ state NOTIFY stateChanged)
    Q_PROPERTY(bool ready READ ready NOTIFY readyChanged)
    Q_PROPERTY(QStringList capabilities READ capabilities NOTIFY capabilitiesChanged)
    Q_PROPERTY(QString lastError READ lastError NOTIFY lastErrorChanged)
    /// How Android renders: `hardware`, `software`, `mixed`, `unknown`, or
    /// empty until known, and with a daemon older than the `Gpu` property.
    Q_PROPERTY(QString gpu READ gpu NOTIFY gpuChanged)
    /// The display Android draws on, the session's Wayland socket (StartOn),
    /// or empty without a session and with a daemon older than `Display`.
    Q_PROPERTY(QString display READ display NOTIFY displayChanged)
    /// The Wayland socket this process serves as Android's display, the
    /// window's compositor (F7), or empty. With it, and `display` in
    /// Capabilities, start() starts Android on it (StartOn).
    Q_PROPERTY(QString ownDisplay READ ownDisplay WRITE setOwnDisplay NOTIFY ownDisplayChanged)
    /// A Start or Stop asked for here has no answer yet.
    Q_PROPERTY(bool busy READ busy NOTIFY busyChanged)
    /// The daemon's version, or empty with one older than `Version`
    /// (0.3.0 and before), and this build's own.
    Q_PROPERTY(QString version READ version NOTIFY versionChanged)
    Q_PROPERTY(QString ownVersion READ ownVersion CONSTANT)
    /// The daemon against this build: `older` (it kept running through an
    /// update of the package, which restarts no user service), `newer`
    /// (this window did), or empty when they match or there is no daemon.
    Q_PROPERTY(QString versionState READ versionState NOTIFY versionStateChanged)
    /// How far Android is put to rest for the background (`Background`):
    /// empty, `muted` or `frozen`. Empty with a daemon older than it.
    Q_PROPERTY(QString background READ background NOTIFY backgroundChanged)
    /// Why Android didn't take the density last asked for with
    /// setDensity(), or empty.
    Q_PROPERTY(QString densityError READ densityError NOTIFY densityErrorChanged)

public:
    /// Why a call failed.
    struct Failure
    {
        /// The daemon's error name without its prefix (`NotRunning`,
        /// `Timeout`, …), `NoService` when there is no daemon, `NoReply` when
        /// it didn't answer in time, or `Failed`.
        QString name;
        /// Human-readable.
        QString message;
    };
    using OnReply = std::function<void(const QDBusMessage &reply)>;
    using OnFailure = std::function<void(const Failure &failure)>;

    /// On the session bus.
    explicit DaemonClient(QObject *parent = nullptr);
    explicit DaemonClient(const QDBusConnection &bus, QObject *parent = nullptr);

    bool available() const { return m_available; }
    QString backend() const { return m_backend; }
    QString state() const { return m_state; }
    bool ready() const { return m_ready; }
    QStringList capabilities() const { return m_capabilities; }
    QString lastError() const { return m_lastError; }
    QString gpu() const { return m_gpu; }
    QString display() const { return m_display; }
    QString background() const { return m_background; }
    QString ownDisplay() const { return m_ownDisplay; }
    void setOwnDisplay(const QString &display);
    bool busy() const { return m_busy > 0; }
    QString version() const { return m_version; }
    static QString ownVersion();
    QString versionState() const;
    /// `daemon` against `own` by their dotted numbers: `older`, `newer` or
    /// empty. No version at all is older than any.
    static QString compareVersions(const QString &daemon, const QString &own);

    /// Start Android, on ownDisplay where it can.
    Q_INVOKABLE void start();
    /// Start with Android drawing on the Wayland socket `display`, a name in
    /// the runtime directory (StartOn, capability `display`). The session is
    /// this connection's: the daemon stops it when the connection closes.
    Q_INVOKABLE void startOn(const QString &display);
    Q_INVOKABLE void stop();
    /// Show or take away Android's own navigation bar (SetNavigationBar,
    /// capability `adb`; Android must be up). A failure is only logged:
    /// the window asks again whenever Android is ready.
    Q_INVOKABLE void setNavigationBar(bool shown);
    /// Set the density Android draws with, at once: `dpi`, or 0 for the
    /// one it booted with (SetDensity, capability `adb`; Android must be
    /// up). Why it failed is `densityError`, except that Android wasn't
    /// up: the window asks again whenever Android is ready.
    Q_INVOKABLE void setDensity(int dpi);
    QString densityError() const { return m_densityError; }
    /// Restart the daemon's systemd user unit, if it runs as one, for the
    /// new binary. Android's session is a unit of its own and stays. If
    /// the daemon is still the old one a while later, `failed` says so.
    Q_INVOKABLE void restartService();
    /// Read every property again.
    Q_INVOKABLE void refresh();

    /// Call a method of Manager1, with that method's timeout.
    void call(const QString &method, const QVariantList &args, OnReply onReply,
              OnFailure onFailure);
    /// The same, with a timeout of its own, in milliseconds.
    void call(const QString &method, const QVariantList &args, int timeoutMs, OnReply onReply,
              OnFailure onFailure);

    /// How long a method may take before the client gives up, in milliseconds.
    static int timeoutFor(const QString &method);
    static Failure failureFrom(const QDBusError &error);

signals:
    void availableChanged();
    void backendChanged();
    void stateChanged();
    void readyChanged();
    void capabilitiesChanged();
    void lastErrorChanged();
    void gpuChanged();
    void displayChanged();
    void backgroundChanged();
    void ownDisplayChanged();
    void busyChanged();
    void versionChanged();
    void versionStateChanged();
    void densityErrorChanged();
    /// The installed apps may have changed (`AppsChanged`).
    void appsChanged();
    /// A change of Android's images goes on (`ImagesProgress`, docs/api.md).
    void imagesProgress(const QString &step, const QString &message, qulonglong done,
                        qulonglong total);
    /// It ended (`ImagesFinished`): `changed`, `cancelled` or `failed`.
    void imagesFinished(const QString &result, const QString &message);
    /// A Start or Stop asked for here failed. `error` is `Failure::name`.
    void failed(const QString &method, const QString &error, const QString &message);

private slots:
    void onPropertiesChanged(const QString &interface, const QVariantMap &changed,
                             const QStringList &invalidated);
    void onAppsChanged();
    void onImagesProgress(const QString &step, const QString &message, qulonglong done,
                          qulonglong total);
    void onImagesFinished(const QString &result, const QString &message);

private:
    void send(const QDBusMessage &message, int timeoutMs, OnReply onReply, OnFailure onFailure);
    void fetch(const QString &property);
    void apply(const QString &name, const QVariant &value);
    void act(const QString &method, const QVariantList &args = { });
    void setAvailable(bool available);
    void setBusy(int busy);

    template<typename T>
    void update(T &field, const T &value, void (DaemonClient::*changed)())
    {
        if (field == value)
            return;
        field = value;
        emit(this->*changed)();
    }

    QDBusConnection m_bus;
    QDBusServiceWatcher *m_watcher;
    bool m_available = false;
    QString m_backend;
    QString m_state;
    bool m_ready = false;
    QStringList m_capabilities;
    QString m_lastError;
    QString m_gpu;
    QString m_display;
    QString m_background;
    QString m_ownDisplay;
    QString m_version;
    QString m_densityError;
    /// Start and Stop calls without an answer yet.
    int m_busy = 0;
    /// A GetAll is running, and another one was asked for meanwhile.
    bool m_fetching = false;
    bool m_fetchAgain = false;
};
