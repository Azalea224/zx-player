#pragma once

#include <QAbstractListModel>
#include <QList>
#include <QPointer>
#include <QString>
#include <QUrl>
#include <QtQml/qqmlregistration.h>

#include "daemonclient.h"

/// Installs and removals, one at a time, in the order asked
/// (docs/frontend.md, "ChangeQueue"). The daemon queues them too, but then a
/// call's time in its queue would eat into the call's timeout, and the UI
/// couldn't tell waiting from running. Finished changes stay as rows until
/// dismissed, so the views can say how they ended.
class ChangeQueue : public QAbstractListModel
{
    Q_OBJECT
    QML_ELEMENT

    Q_PROPERTY(DaemonClient *client READ client WRITE setClient NOTIFY clientChanged)
    Q_PROPERTY(int count READ count NOTIFY countChanged)
    /// A change is waiting or running.
    Q_PROPERTY(bool active READ active NOTIFY activeChanged)
    /// The ids of the stores waiting or being installed.
    Q_PROPERTY(QStringList pendingStores READ pendingStores NOTIFY pendingStoresChanged)

public:
    enum Role {
        /// "install", "store" (a store from its project, docs/api.md
        /// `InstallStore`) or "remove".
        KindRole = Qt::UserRole + 1,
        /// The APK's path, the store's id, or the package to remove.
        TargetRole,
        /// What to call it: the APK's file name, or the store's or the
        /// app's name.
        LabelRole,
        /// "waiting", "running", "done", "cancelled" or "failed". `status` in
        /// QML, where `state` is taken on every Item.
        StateRole,
        /// Why it failed.
        MessageRole,
        /// The package an install installed.
        ResultRole,
    };
    Q_ENUM(Role)

    struct Change
    {
        quint64 id = 0;
        QString kind { };
        QString target { };
        QString label { };
        QString state { };
        QString message { };
        QString result { };
    };

    explicit ChangeQueue(QObject *parent = nullptr);

    int rowCount(const QModelIndex &parent = { }) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

    DaemonClient *client() const { return m_client; }
    void setClient(DaemonClient *client);
    int count() const { return int(m_changes.size()); }
    bool active() const;
    QStringList pendingStores() const;

    /// Whether `file` is something InstallApk takes: a local file named as
    /// an APK, or as an archive of one app's APKs (XAPK, APKS, APKM). For
    /// what the window accepts when it is dropped; the daemon reads the
    /// file itself and says what is wrong with it.
    Q_INVOKABLE static bool installable(const QUrl &file);
    /// The file dialog's patterns for those, such as `*.apk`.
    Q_INVOKABLE static QStringList installablePatterns();
    /// Queue InstallApk for a local file. False for anything else.
    Q_INVOKABLE bool install(const QUrl &file);
    /// Queue InstallStore for the store `id`, unless it is queued already.
    /// `name` is the store's.
    Q_INVOKABLE void installStore(const QString &id, const QString &name);
    /// Queue RemoveApp. `label` is the app's name.
    Q_INVOKABLE void remove(const QString &package, const QString &label);
    /// Forget a finished change.
    Q_INVOKABLE void dismiss(int row);

signals:
    void clientChanged();
    void countChanged();
    void activeChanged();
    void pendingStoresChanged();
    /// An install succeeded: the package from the APK's manifest.
    void installed(const QString &package);
    /// A removal succeeded.
    void removed(const QString &package);

private:
    void add(Change change);
    /// Run the first waiting change, unless one is running.
    void next();
    void finish(quint64 id, const QString &state, const QString &message = { },
                const QString &result = { });
    int rowOf(quint64 id) const;

    QPointer<DaemonClient> m_client;
    QList<Change> m_changes;
    quint64 m_nextId = 1;
    bool m_wasActive = false;
};
