#pragma once

#include <QDateTime>
#include <QObject>
#include <QPointer>
#include <QString>
#include <QVariantList>
#include <QVariantMap>
#include <QtQml/qqmlregistration.h>

class DaemonClient;

/// Android's images for the Settings tab (docs/frontend.md, F9): what is
/// installed (`GetImages`), what the update servers offer (`CheckImages`),
/// and a change underway (`ChangeImages`, followed through `ImagesProgress`
/// and `ImagesFinished`, docs/api.md).
class ImagesModel : public QObject
{
    Q_OBJECT
    QML_ELEMENT

    Q_PROPERTY(DaemonClient *client READ client WRITE setClient NOTIFY clientChanged)
    /// The daemon can change Android's images (capability `images`).
    Q_PROPERTY(bool supported READ supported NOTIFY supportedChanged)

    /// `GetImages` has answered.
    Q_PROPERTY(bool loaded READ loaded NOTIFY imagesChanged)
    Q_PROPERTY(bool initialized READ initialized NOTIFY imagesChanged)
    /// The images come with the system's packages and can't be changed.
    Q_PROPERTY(bool preinstalled READ preinstalled NOTIFY imagesChanged)
    /// Waydroid's own update servers, which need no password.
    Q_PROPERTY(bool official READ official NOTIFY imagesChanged)
    /// `VANILLA`, `FOSS` or `GAPPS`.
    Q_PROPERTY(QString systemType READ systemType NOTIFY imagesChanged)
    Q_PROPERTY(QString systemChannel READ systemChannel NOTIFY imagesChanged)
    Q_PROPERTY(QString vendorChannel READ vendorChannel NOTIFY imagesChanged)
    Q_PROPERTY(QString defaultSystemChannel READ defaultSystemChannel NOTIFY imagesChanged)
    Q_PROPERTY(QString defaultVendorChannel READ defaultVendorChannel NOTIFY imagesChanged)
    /// When the installed system image was built; invalid when unknown.
    Q_PROPERTY(QDateTime systemBuilt READ systemBuilt NOTIFY imagesChanged)
    /// waydroid-nvidia's setup is installed.
    Q_PROPERTY(bool nvidiaSetup READ nvidiaSetup NOTIFY imagesChanged)
    /// Its driver mode, empty with Waydroid's own vendor image.
    Q_PROPERTY(QString nvidiaMode READ nvidiaMode NOTIFY imagesChanged)
    Q_PROPERTY(bool nvidiaNativeGl READ nvidiaNativeGl NOTIFY imagesChanged)

    /// `CheckImages` is underway.
    Q_PROPERTY(bool checking READ checking NOTIFY offerChanged)
    /// What the servers offer is known.
    Q_PROPERTY(bool checked READ checked NOTIFY offerChanged)
    /// Why the last check failed, or empty.
    Q_PROPERTY(QString checkError READ checkError NOTIFY offerChanged)
    /// The newest build of each system type: maps with `type`, `version`
    /// (LineageOS's), `android`, `built` (a date) and `size` (bytes).
    Q_PROPERTY(QVariantList offered READ offered NOTIFY offerChanged)
    /// The installed system build's LineageOS and Android versions, if the
    /// server still lists it.
    Q_PROPERTY(QString installedVersion READ installedVersion NOTIFY offerChanged)
    Q_PROPERTY(QString installedAndroid READ installedAndroid NOTIFY offerChanged)
    /// A newer build of the installed images exists.
    Q_PROPERTY(bool updateAvailable READ updateAvailable NOTIFY offerChanged)

    /// The step of a change underway (`stopping`, `downloading`, …), empty
    /// when none.
    Q_PROPERTY(QString job READ job NOTIFY jobChanged)
    Q_PROPERTY(QString jobMessage READ jobMessage NOTIFY jobChanged)
    /// A download's bytes, 0 otherwise.
    Q_PROPERTY(double jobDone READ jobDone NOTIFY jobChanged)
    Q_PROPERTY(double jobTotal READ jobTotal NOTIFY jobChanged)

public:
    explicit ImagesModel(QObject *parent = nullptr);

    DaemonClient *client() const { return m_client; }
    void setClient(DaemonClient *client);
    bool supported() const;

    bool loaded() const { return m_loaded; }
    bool initialized() const { return m_images.value(QStringLiteral("initialized")).toBool(); }
    bool preinstalled() const { return m_images.value(QStringLiteral("preinstalled")).toBool(); }
    bool official() const { return m_images.value(QStringLiteral("official")).toBool(); }
    QString systemType() const { return text(QStringLiteral("system_type")); }
    QString systemChannel() const { return text(QStringLiteral("system_channel")); }
    QString vendorChannel() const { return text(QStringLiteral("vendor_channel")); }
    QString defaultSystemChannel() const { return text(QStringLiteral("default_system_channel")); }
    QString defaultVendorChannel() const { return text(QStringLiteral("default_vendor_channel")); }
    QDateTime systemBuilt() const;
    bool nvidiaSetup() const { return m_images.value(QStringLiteral("nvidia_setup")).toBool(); }
    QString nvidiaMode() const { return text(QStringLiteral("nvidia_mode")); }
    bool nvidiaNativeGl() const
    {
        return m_images.value(QStringLiteral("nvidia_native_gl")).toBool();
    }

    bool checking() const { return m_checking; }
    bool checked() const { return m_checked; }
    QString checkError() const { return m_checkError; }
    QVariantList offered() const { return m_offered; }
    QString installedVersion() const { return m_installedVersion; }
    QString installedAndroid() const { return m_installedAndroid; }
    bool updateAvailable() const { return m_updateAvailable; }

    QString job() const { return m_job; }
    QString jobMessage() const { return m_jobMessage; }
    double jobDone() const { return m_jobDone; }
    double jobTotal() const { return m_jobTotal; }

    /// Read what is installed again.
    Q_INVOKABLE void refresh();
    /// Ask the update servers what they offer.
    Q_INVOKABLE void check();
    /// Start a change (`ChangeImages`' options): Android stops first.
    Q_INVOKABLE void change(const QVariantMap &options);
    /// Stop the change underway.
    Q_INVOKABLE void cancel();

    /// A build of `CheckImages`' reply as `offered` has it.
    static QVariantMap buildFrom(const QVariantMap &dict);

signals:
    void clientChanged();
    void supportedChanged();
    void imagesChanged();
    void offerChanged();
    void jobChanged();
    /// A change ended: `changed`, `cancelled` or `failed`, with why.
    void finished(const QString &result, const QString &message);
    /// A call failed: `GetImages`, `ChangeImages` or `CancelImages`.
    void failed(const QString &method, const QString &message);

private:
    QString text(const QString &key) const { return m_images.value(key).toString(); }
    void onClientState();
    void onProgress(const QString &step, const QString &message, qulonglong done, qulonglong total);
    void onFinished(const QString &result, const QString &message);
    void setJob(const QString &step, const QString &message, double done, double total);

    QPointer<DaemonClient> m_client;
    bool m_wasSupported = false;
    bool m_loaded = false;
    QVariantMap m_images;
    bool m_checking = false;
    bool m_checked = false;
    QString m_checkError;
    QVariantList m_offered;
    QString m_installedVersion;
    QString m_installedAndroid;
    bool m_updateAvailable = false;
    QString m_job;
    QString m_jobMessage;
    double m_jobDone = 0;
    double m_jobTotal = 0;
};
