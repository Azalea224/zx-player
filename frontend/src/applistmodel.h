#pragma once

#include <QAbstractListModel>
#include <QCollator>
#include <QHash>
#include <QList>
#include <QPointer>
#include <QStringList>
#include <QUrl>
#include <QtQml/qqmlregistration.h>

#include "daemonclient.h"

/// The installed apps (docs/frontend.md, "AppListModel").
///
/// The launcher apps come from ListCachedApps when the daemon has it
/// (`cached-list`): in every state with apps, never waking Android ("F6").
/// Every package, and every app with an older daemon, comes from ListApps
/// once Android can answer. It lists when the way to list changes (the
/// daemon comes back, `Ready` for ListApps, the switch), on `AppsChanged`,
/// and on demand. Never on `running ↔ frozen` alone: ListApps thaws a
/// frozen Android. The rows are sorted by name and updated in place, never
/// reset. While nothing can list, they stay as they were.
class AppListModel : public QAbstractListModel
{
    Q_OBJECT
    QML_ELEMENT

    Q_PROPERTY(DaemonClient *client READ client WRITE setClient NOTIFY clientChanged)
    /// Also show packages without a launcher entry.
    Q_PROPERTY(bool showAll READ showAll WRITE setShowAll NOTIFY showAllChanged)
    /// A ListApps call is running.
    Q_PROPERTY(bool loading READ loading NOTIFY loadingChanged)
    /// The apps have been listed at least once.
    Q_PROPERTY(bool loaded READ loaded NOTIFY loadedChanged)
    /// Why the last ListApps failed, in the daemon's words. Empty once one
    /// succeeds. NotRunning, when Android went down meanwhile, isn't a
    /// failure: the list just stays.
    Q_PROPERTY(QString listError READ listError NOTIFY listErrorChanged)
    Q_PROPERTY(int count READ count NOTIFY countChanged)

public:
    enum Role {
        PackageRole = Qt::UserRole + 1,
        NameRole,
        IconRole,
        LaunchableRole,
        CategoriesRole,
        /// What is being done to the app: "" or "opening". Removals show in
        /// the change queue instead.
        BusyRole,
    };
    Q_ENUM(Role)

    struct App
    {
        QString package;
        QString name;
        /// The icon file, with a query that changes when the file does, so
        /// that `Image`'s cache doesn't keep an old icon.
        QUrl icon;
        bool launchable = false;
        QStringList categories;

        bool operator==(const App &) const = default;
    };

    explicit AppListModel(QObject *parent = nullptr);

    int rowCount(const QModelIndex &parent = { }) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

    DaemonClient *client() const { return m_client; }
    void setClient(DaemonClient *client);
    bool showAll() const { return m_showAll; }
    void setShowAll(bool showAll);
    bool loading() const { return m_listing; }
    bool loaded() const { return m_loaded; }
    QString listError() const { return m_listError; }
    int count() const { return int(m_rows.size()); }

    /// List the apps again.
    Q_INVOKABLE void refresh();
    /// LaunchApp. The app is "opening" until the daemon answered.
    Q_INVOKABLE void launch(const QString &package);
    /// The app's name, or the package if it isn't listed.
    Q_INVOKABLE QString nameOf(const QString &package) const;
    /// The app's row, or -1 if it isn't shown.
    Q_INVOKABLE int rowOf(const QString &package) const;

    /// One app from a dict of ListApps.
    static App fromDict(const QVariantMap &dict);

signals:
    void clientChanged();
    void showAllChanged();
    void loadingChanged();
    void loadedChanged();
    void listErrorChanged();
    void countChanged();
    /// A call failed: LaunchApp for `package`, or ListApps or ListCachedApps,
    /// with no package. `error` is `DaemonClient::Failure::name`.
    void failed(const QString &method, const QString &package, const QString &error,
                const QString &message);

private:
    /// The method that lists the apps now, or empty while none can.
    QString listMethod() const;
    bool canList() const { return !listMethod().isEmpty(); }
    void onClientState();
    void onListed(const QList<App> &apps);
    void listDone();
    /// The rows for `m_all`, filtered and sorted.
    void show();
    /// Turn the rows into `next` with inserts, removals and changes.
    void apply(const QList<App> &next);
    bool before(const App &a, const App &b) const;
    void setBusy(const QString &package, const QString &busy);
    void setListing(bool listing);
    void setListError(const QString &error);

    QPointer<DaemonClient> m_client;
    /// As listed.
    QList<App> m_all;
    /// As shown.
    QList<App> m_rows;
    /// Package to what is being done to it.
    QHash<QString, QString> m_busy;
    QCollator m_collator;
    bool m_showAll = false;
    /// listMethod() when last looked at.
    QString m_method;
    bool m_listing = false;
    bool m_listAgain = false;
    bool m_loaded = false;
    QString m_listError;
};
