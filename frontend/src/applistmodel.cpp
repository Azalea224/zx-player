#include "applistmodel.h"

#include "dbusvalue.h"

#include <QDBusArgument>
#include <QDateTime>
#include <QFileInfo>
#include <QLoggingCategory>
#include <QUrlQuery>

#include <algorithm>
#include <utility>

using namespace Qt::StringLiterals;

namespace {
Q_LOGGING_CATEGORY(lc, "zxplayer.apps")
}

AppListModel::AppListModel(QObject *parent)
    : QAbstractListModel(parent)
{
    m_collator.setNumericMode(true);
    m_collator.setCaseSensitivity(Qt::CaseInsensitive);
    // The first boot after `waydroid init` takes about a minute, and
    // LaunchApp waits only 60 s for Ready: the wait for Android is ours.
    using namespace std::chrono_literals;
    m_waitTimer.setInterval(3min);
    m_waitTimer.setSingleShot(true);
    connect(&m_waitTimer, &QTimer::timeout, this,
            [this] { stopWaiting(u"Timeout"_s, tr("Android didn't start within 3 minutes.")); });
}

int AppListModel::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : count();
}

QVariant AppListModel::data(const QModelIndex &index, int role) const
{
    if (!checkIndex(index, CheckIndexOption::IndexIsValid | CheckIndexOption::ParentIsInvalid))
        return { };
    const App &app = m_rows.at(index.row());
    switch (role) {
    case PackageRole:
        return app.package;
    case Qt::DisplayRole:
    case NameRole:
        return app.name;
    case IconRole:
        return app.icon;
    case LaunchableRole:
        return app.launchable;
    case CategoriesRole:
        return app.categories;
    case BusyRole:
        return m_busy.value(app.package);
    }
    return { };
}

QHash<int, QByteArray> AppListModel::roleNames() const
{
    return {
        { PackageRole, "packageName" },   { NameRole, "name" },
        { IconRole, "iconUrl" },          { LaunchableRole, "launchable" },
        { CategoriesRole, "categories" }, { BusyRole, "busy" },
    };
}

void AppListModel::setClient(DaemonClient *client)
{
    if (m_client == client)
        return;
    if (m_client)
        m_client->disconnect(this);
    stopWaiting();
    m_client = client;
    m_method.clear();
    if (m_client) {
        connect(m_client, &DaemonClient::availableChanged, this, &AppListModel::onWaitState);
        connect(m_client, &DaemonClient::stateChanged, this, &AppListModel::onWaitState);
        connect(m_client, &DaemonClient::readyChanged, this, &AppListModel::onWaitState);
        connect(m_client, &DaemonClient::busyChanged, this, &AppListModel::onWaitState);
        // A failed Start says why in a banner of its own (Main.qml).
        connect(m_client, &DaemonClient::failed, this, [this](const QString &method) {
            if (method == "Start"_L1)
                stopWaiting();
        });
        connect(m_client, &DaemonClient::availableChanged, this, &AppListModel::onClientState);
        connect(m_client, &DaemonClient::stateChanged, this, &AppListModel::onClientState);
        connect(m_client, &DaemonClient::readyChanged, this, &AppListModel::onClientState);
        connect(m_client, &DaemonClient::capabilitiesChanged, this, &AppListModel::onClientState);
        connect(m_client, &DaemonClient::appsChanged, this, [this] {
            if (canList())
                refresh();
        });
        onClientState();
    }
    emit clientChanged();
}

void AppListModel::setShowAll(bool showAll)
{
    if (m_showAll == showAll)
        return;
    m_showAll = showAll;
    show();
    emit showAllChanged();
    // With the launcher entries, the switch changes where the list comes from.
    onClientState();
}

void AppListModel::refresh()
{
    const QString method = listMethod();
    if (method.isEmpty())
        return;
    if (m_listing) {
        m_listAgain = true;
        return;
    }
    setListing(true);
    const QPointer<AppListModel> self(this);
    m_client->call(
            method, { },
            [self](const QDBusMessage &reply) {
                if (!self)
                    return;
                const auto dicts = qdbus_cast<QList<QVariantMap>>(reply.arguments().value(0));
                QList<App> apps;
                apps.reserve(dicts.size());
                for (const QVariantMap &dict : dicts)
                    apps << fromDict(dict);
                self->setListError({ });
                self->onListed(apps);
                self->listDone();
            },
            [self, method](const DaemonClient::Failure &failure) {
                if (!self)
                    return;
                // NotRunning when Android went down meanwhile: the list stays.
                if (failure.name != "NotRunning"_L1) {
                    qCWarning(lc) << "listing the apps:" << failure.message;
                    self->setListError(failure.message);
                    emit self->failed(method, QString(), failure.name, failure.message);
                }
                self->listDone();
            });
}

void AppListModel::launch(const QString &package)
{
    if (!m_client || !m_client->available() || !m_busy.value(package).isEmpty()) {
        qCDebug(lc) << "not launching" << package
                    << "available:" << (m_client && m_client->available())
                    << "busy:" << m_busy.value(package);
        return;
    }
    const QString state = m_client->state();
    qCDebug(lc) << "launching" << package << "with Android" << state;
    if (state == "frozen"_L1 || (state == "running"_L1 && m_client->ready())) {
        launchNow(package);
        return;
    }
    // Android is off or coming up: the app waits for it (F6).
    if (state != "stopped"_L1 && state != "starting"_L1 && state != "running"_L1)
        return;
    setBusy(package, u"starting"_s);
    m_waiting << package;
    if (!m_waitTimer.isActive())
        m_waitTimer.start();
    if (state != "stopped"_L1)
        return;
    // A call is underway, such as a Stop whose answer comes after the
    // state: Start once it is back, unless Android is coming up by then.
    if (m_client->busy())
        m_startOwed = true;
    else
        m_client->start();
}

void AppListModel::onWaitState()
{
    if (m_waiting.isEmpty())
        return;
    if (!m_client || !m_client->available()) {
        stopWaiting();
        return;
    }
    const QString state = m_client->state();
    if (state == "frozen"_L1 || (state == "running"_L1 && m_client->ready())) {
        m_waitTimer.stop();
        const QStringList waiting = std::exchange(m_waiting, { });
        for (const QString &package : waiting) {
            setBusy(package, { });
            launchNow(package);
        }
    } else if (state == "stopped"_L1 && m_startOwed && !m_client->busy()) {
        m_startOwed = false;
        m_client->start();
    } else if (state == "stopping"_L1 || state == "unavailable"_L1 || state == "uninitialized"_L1) {
        // Stopped by someone, or Waydroid went: no more reason to wait.
        stopWaiting();
    }
}

void AppListModel::stopWaiting(const QString &error, const QString &message)
{
    m_waitTimer.stop();
    m_startOwed = false;
    const QStringList waiting = std::exchange(m_waiting, { });
    for (const QString &package : waiting) {
        setBusy(package, { });
        if (!error.isEmpty())
            emit failed(u"LaunchApp"_s, package, error, message);
    }
}

void AppListModel::launchNow(const QString &package)
{
    setBusy(package, u"opening"_s);
    const QPointer<AppListModel> self(this);
    m_client->call(
            u"LaunchApp"_s, { package },
            [self, package](const QDBusMessage &) {
                if (self)
                    self->setBusy(package, { });
            },
            [self, package](const DaemonClient::Failure &failure) {
                if (!self)
                    return;
                self->setBusy(package, { });
                emit self->failed(u"LaunchApp"_s, package, failure.name, failure.message);
            });
}

QString AppListModel::nameOf(const QString &package) const
{
    const auto it = std::find_if(m_all.cbegin(), m_all.cend(),
                                 [&](const App &app) { return app.package == package; });
    return it != m_all.cend() ? it->name : package;
}

QUrl AppListModel::iconUrlOf(const QString &package) const
{
    const auto it = std::find_if(m_all.cbegin(), m_all.cend(),
                                 [&](const App &app) { return app.package == package; });
    return it != m_all.cend() ? it->icon : QUrl();
}

void AppListModel::setFilterText(const QString &text)
{
    if (m_filterText == text)
        return;
    m_filterText = text;
    show();
    emit filterTextChanged();
}

int AppListModel::rowOf(const QString &package) const
{
    for (qsizetype i = 0; i < m_rows.size(); ++i) {
        if (m_rows.at(i).package == package)
            return int(i);
    }
    return -1;
}

AppListModel::App AppListModel::fromDict(const QVariantMap &dict)
{
    App app;
    app.package = dbusvalue::unwrap(dict.value(u"package"_s)).toString();
    app.name = dbusvalue::unwrap(dict.value(u"name"_s)).toString();
    if (app.name.isEmpty())
        app.name = app.package;
    app.launchable = dbusvalue::unwrap(dict.value(u"launchable"_s)).toBool();
    app.categories = dbusvalue::toStringList(dict.value(u"categories"_s));
    const QString icon = dbusvalue::unwrap(dict.value(u"icon"_s)).toString();
    if (!icon.isEmpty()) {
        app.icon = QUrl::fromLocalFile(icon);
        const QFileInfo file(icon);
        if (file.exists()) {
            QUrlQuery query;
            query.addQueryItem(u"v"_s, QString::number(file.lastModified().toMSecsSinceEpoch()));
            app.icon.setQuery(query);
        }
    }
    return app;
}

QString AppListModel::listMethod() const
{
    if (!m_client || !m_client->available())
        return { };
    const QString state = m_client->state();
    // The launcher apps from their entries, in every state with apps, never
    // waking Android (docs/frontend.md, "F6").
    if (!m_showAll && m_client->capabilities().contains(u"cached-list"_s)) {
        if (state == "unavailable"_L1 || state == "uninitialized"_L1)
            return { };
        return u"ListCachedApps"_s;
    }
    // Every package, or an older daemon: from Android, once it can answer.
    if (state == "frozen"_L1 || (state == "running"_L1 && m_client->ready()))
        return u"ListApps"_s;
    return { };
}

void AppListModel::onClientState()
{
    // Only when the way to list changes: running ↔ frozen alone lists
    // nothing, and the launcher entries don't change with Android's state.
    const QString method = listMethod();
    if (!method.isEmpty() && method != m_method)
        refresh();
    m_method = method;
}

QStringList AppListModel::packages() const
{
    QStringList packages;
    packages.reserve(m_all.size());
    for (const App &app : m_all)
        packages << app.package;
    return packages;
}

void AppListModel::onListed(const QList<App> &apps)
{
    const QStringList before = packages();
    m_all = apps;
    show();
    if (packages() != before)
        emit packagesChanged();
    if (!std::exchange(m_loaded, true))
        emit loadedChanged();
}

void AppListModel::listDone()
{
    if (std::exchange(m_listAgain, false)) {
        m_listing = false;
        refresh();
        return;
    }
    setListing(false);
}

void AppListModel::show()
{
    QList<App> next;
    const QString needle = m_filterText.trimmed();
    for (const App &app : std::as_const(m_all)) {
        if (!m_showAll && !app.launchable)
            continue;
        if (!needle.isEmpty() && !app.name.contains(needle, Qt::CaseInsensitive)
            && !app.package.contains(needle, Qt::CaseInsensitive))
            continue;
        next << app;
    }
    std::sort(next.begin(), next.end(),
              [this](const App &a, const App &b) { return before(a, b); });
    apply(next);
}

void AppListModel::apply(const QList<App> &next)
{
    const qsizetype oldCount = m_rows.size();
    // Both lists are sorted by before(): walk them together.
    qsizetype i = 0;
    qsizetype j = 0;
    while (i < m_rows.size() || j < next.size()) {
        if (j == next.size() || (i < m_rows.size() && before(m_rows.at(i), next.at(j)))) {
            beginRemoveRows({ }, int(i), int(i));
            m_rows.removeAt(i);
            endRemoveRows();
        } else if (i == m_rows.size() || before(next.at(j), m_rows.at(i))) {
            beginInsertRows({ }, int(i), int(i));
            m_rows.insert(i, next.at(j));
            endInsertRows();
            ++i;
            ++j;
        } else {
            // The same app, under the same name.
            if (m_rows.at(i) != next.at(j)) {
                m_rows[i] = next.at(j);
                emit dataChanged(index(int(i)), index(int(i)));
            }
            ++i;
            ++j;
        }
    }
    if (m_rows.size() != oldCount)
        emit countChanged();
}

bool AppListModel::before(const App &a, const App &b) const
{
    const int byName = m_collator.compare(a.name, b.name);
    return byName != 0 ? byName < 0 : a.package < b.package;
}

void AppListModel::setBusy(const QString &package, const QString &busy)
{
    if (m_busy.value(package) == busy)
        return;
    if (busy.isEmpty())
        m_busy.remove(package);
    else
        m_busy.insert(package, busy);
    for (qsizetype i = 0; i < m_rows.size(); ++i) {
        if (m_rows.at(i).package == package) {
            emit dataChanged(index(int(i)), index(int(i)), { BusyRole });
            break;
        }
    }
}

void AppListModel::setListing(bool listing)
{
    if (m_listing == listing)
        return;
    m_listing = listing;
    emit loadingChanged();
}

void AppListModel::setListError(const QString &error)
{
    if (m_listError == error)
        return;
    m_listError = error;
    emit listErrorChanged();
}
