#pragma once

#include <QDBusContext>
#include <QHash>
#include <QList>
#include <QObject>
#include <QStringList>
#include <QVariantList>
#include <QVariantMap>

/// A scripted zx-playerd for tests: it serves Manager1 (docs/api.md) on a
/// connection of its own to the test's private session bus.
class MockDaemon : public QObject, protected QDBusContext
{
    Q_OBJECT
    Q_CLASSINFO("D-Bus Interface", "io.github.Azalea224.ZxPlayer.Manager1")
    Q_PROPERTY(QString Backend READ backend)
    Q_PROPERTY(QString State READ state)
    Q_PROPERTY(bool Ready READ ready)
    Q_PROPERTY(QStringList Capabilities READ capabilities)
    Q_PROPERTY(QString LastError READ lastError)
    Q_PROPERTY(QString Gpu READ gpu)
    Q_PROPERTY(QString Display READ display)
    Q_PROPERTY(QString Version READ version)
    Q_PROPERTY(QString Background READ background)

public:
    /// How a method answers: after a delay, maybe with an error.
    struct Reply
    {
        int delayMs = 0;
        QString error;
        QString message;
    };

    explicit MockDaemon(QObject *parent = nullptr);
    ~MockDaemon() override;

    /// Take the bus name and serve the object. False if that failed.
    bool up();
    /// Leave the bus, as when the daemon exits.
    void down();

    /// Change properties. While up, emit PropertiesChanged with their new
    /// values or, with `invalidate`, list them as invalidated.
    void set(const QVariantMap &props, bool invalidate = false);
    void emitAppsChanged();
    /// How the method answers from now on.
    void script(const QString &method, const Reply &reply);
    /// The methods called so far, in order.
    QStringList calls() const { return m_calls; }
    /// How many times a method was called.
    qsizetype callsOf(const QString &method) const { return m_calls.count(method); }
    /// What ListApps answers: one dict per app (docs/api.md).
    void setApps(const QList<QVariantMap> &apps) { m_apps = apps; }
    /// What ListCachedApps answers. Only daemons with `cached-list` in
    /// their Capabilities are asked.
    void setCachedApps(const QList<QVariantMap> &apps) { m_cachedApps = apps; }
    /// The displays StartOn was called with, in order.
    QStringList startedOn() const { return m_startedOn; }
    /// The packages LaunchApp was called with, in order.
    QStringList launched() const { return m_launched; }
    /// The paths InstallApk was called with, in order. It answers with the
    /// file's base name as the package.
    QStringList installed() const { return m_installed; }
    /// The packages RemoveApp was called with, in order.
    QStringList removed() const { return m_removed; }
    /// What GetImages answers, and CheckImages (docs/api.md).
    void setImages(const QVariantMap &images) { m_images = images; }
    void setOffer(const QVariantMap &offer) { m_offer = offer; }
    /// The options ChangeImages was called with, in order.
    QList<QVariantMap> imageChanges() const { return m_imageChanges; }
    void emitImagesProgress(const QString &step, const QString &message, qulonglong done,
                            qulonglong total);
    void emitImagesFinished(const QString &result, const QString &message);
    /// What GetNetwork answers (docs/api.md). SetQuicBlocked changes its
    /// `quic_blocked` unless scripted to fail.
    void setNetwork(const QVariantMap &network) { m_network = network; }
    /// The values SetQuicBlocked was called with, in order.
    QList<bool> quicChanges() const { return m_quicChanges; }
    /// What GetTranslation answers (docs/api.md). SetTranslation changes
    /// its `installed` unless scripted to fail.
    void setTranslation(const QVariantMap &translation) { m_translation = translation; }
    /// The layers SetTranslation was called with, in order.
    QStringList translationChanges() const { return m_translationChanges; }
    /// What ListStores answers (docs/api.md). InstallStore marks the store
    /// installed and answers with its `package`, unless scripted to fail.
    void setStores(const QList<QVariantMap> &stores) { m_stores = stores; }
    /// The ids InstallStore was called with, in order.
    QStringList storeInstalls() const { return m_storeInstalls; }
    /// What GetTuning answers (docs/api.md). SetTuning changes the options
    /// it is given unless scripted to fail.
    void setTuning(const QVariantMap &tuning) { m_tuning = tuning; }
    /// The options SetTuning was called with, in order.
    QList<QVariantMap> tuningChanges() const { return m_tuningChanges; }
    /// What SetNavigationBar was called with, in order.
    QList<bool> navigationBarCalls() const { return m_navigationBarCalls; }
    /// The densities SetDensity was called with, in order.
    QList<uint> densityCalls() const { return m_densityCalls; }
    /// The levels SetBackground was called with, in order. Unless
    /// scripted to fail, each becomes the `Background` property, once
    /// the call is answered.
    QStringList backgroundCalls() const { return m_backgroundCalls; }
    /// What CheckUpdate answers (docs/api.md), unless scripted to fail.
    void setUpdate(const QVariantMap &update) { m_update = update; }

    QString backend() const;
    QString state() const;
    bool ready() const;
    QStringList capabilities() const;
    QString lastError() const;
    QString gpu() const;
    QString version() const;
    QString display() const;
    QString background() const;

public slots:
    void Start();
    void StartOn(const QString &display);
    void Stop();
    QList<QVariantMap> ListApps();
    QList<QVariantMap> ListCachedApps();
    void LaunchApp(const QString &package);
    QString InstallApk(const QString &path);
    void RemoveApp(const QString &package);
    QVariantMap GetImages();
    QVariantMap CheckImages();
    void ChangeImages(const QVariantMap &options);
    void CancelImages();
    QVariantMap GetNetwork();
    void SetQuicBlocked(bool blocked);
    QVariantMap GetTranslation();
    void SetTranslation(const QString &layer);
    QList<QVariantMap> ListStores();
    QString InstallStore(const QString &id);
    QVariantMap GetTuning();
    void SetTuning(const QVariantMap &options);
    void SetNavigationBar(bool shown);
    void SetDensity(uint dpi);
    void SetBackground(const QString &level);
    QVariantMap CheckUpdate();

signals:
    void AppsChanged();
    void ImagesProgress(const QString &step, const QString &message, qulonglong done,
                        qulonglong total);
    void ImagesFinished(const QString &result, const QString &message);

private:
    /// Answer the call, as scripted, with `args` unless with an error.
    void answer(const QString &method, const QVariantList &args = { });

    /// The name of our connection, empty while down.
    QString m_connection;
    QVariantMap m_props;
    QHash<QString, Reply> m_replies;
    QStringList m_calls;
    QList<QVariantMap> m_apps;
    QList<QVariantMap> m_cachedApps;
    QStringList m_startedOn;
    QStringList m_launched;
    QStringList m_installed;
    QStringList m_removed;
    QVariantMap m_images;
    QVariantMap m_offer;
    QList<QVariantMap> m_imageChanges;
    QVariantMap m_network;
    QList<bool> m_quicChanges;
    QVariantMap m_translation;
    QStringList m_translationChanges;
    QList<QVariantMap> m_stores;
    QStringList m_storeInstalls;
    QVariantMap m_tuning;
    QList<QVariantMap> m_tuningChanges;
    QList<bool> m_navigationBarCalls;
    QList<uint> m_densityCalls;
    QStringList m_backgroundCalls;
    QVariantMap m_update;
};
