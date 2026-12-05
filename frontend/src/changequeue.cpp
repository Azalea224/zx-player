#include "changequeue.h"

#include <QDBusMessage>
#include <QFileInfo>

#include <algorithm>
#include <utility>

using namespace Qt::StringLiterals;

ChangeQueue::ChangeQueue(QObject *parent)
    : QAbstractListModel(parent)
{
}

int ChangeQueue::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : count();
}

QVariant ChangeQueue::data(const QModelIndex &index, int role) const
{
    if (!checkIndex(index, CheckIndexOption::IndexIsValid | CheckIndexOption::ParentIsInvalid))
        return { };
    const Change &change = m_changes.at(index.row());
    switch (role) {
    case KindRole:
        return change.kind;
    case TargetRole:
        return change.target;
    case Qt::DisplayRole:
    case LabelRole:
        return change.label;
    case StateRole:
        return change.state;
    case MessageRole:
        return change.message;
    case ResultRole:
        return change.result;
    }
    return { };
}

QHash<int, QByteArray> ChangeQueue::roleNames() const
{
    return {
        { KindRole, "kind" },    { TargetRole, "target" },   { LabelRole, "label" },
        { StateRole, "status" }, { MessageRole, "message" }, { ResultRole, "result" },
    };
}

void ChangeQueue::setClient(DaemonClient *client)
{
    if (m_client == client)
        return;
    m_client = client;
    emit clientChanged();
    next();
}

bool ChangeQueue::active() const
{
    return std::any_of(m_changes.cbegin(), m_changes.cend(), [](const Change &change) {
        return change.state == "waiting"_L1 || change.state == "running"_L1;
    });
}

namespace {

// What InstallApk takes, by the file's name (api.md).
constexpr QLatin1StringView kInstallable[] = { "apk"_L1, "xapk"_L1, "apks"_L1, "apkm"_L1 };

} // namespace

bool ChangeQueue::installable(const QUrl &file)
{
    if (!file.isLocalFile())
        return false;
    const QString suffix = QFileInfo(file.toLocalFile()).suffix();
    return std::any_of(std::begin(kInstallable), std::end(kInstallable),
                       [&suffix](QLatin1StringView known) {
                           return suffix.compare(known, Qt::CaseInsensitive) == 0;
                       });
}

QStringList ChangeQueue::installablePatterns()
{
    QStringList patterns;
    for (const QLatin1StringView suffix : kInstallable)
        patterns << "*."_L1 + suffix;
    return patterns;
}

bool ChangeQueue::install(const QUrl &file)
{
    if (!file.isLocalFile())
        return false;
    // The daemon needs an absolute path (api.md).
    const QFileInfo info(file.toLocalFile());
    add({ .kind = u"install"_s, .target = info.absoluteFilePath(), .label = info.fileName() });
    return true;
}

QStringList ChangeQueue::pendingStores() const
{
    QStringList ids;
    for (const Change &change : m_changes) {
        if (change.kind == "store"_L1
            && (change.state == "waiting"_L1 || change.state == "running"_L1))
            ids << change.target;
    }
    return ids;
}

void ChangeQueue::installStore(const QString &id, const QString &name)
{
    if (id.isEmpty() || pendingStores().contains(id))
        return;
    add({ .kind = u"store"_s, .target = id, .label = name.isEmpty() ? id : name });
    emit pendingStoresChanged();
}

void ChangeQueue::remove(const QString &package, const QString &label)
{
    add({ .kind = u"remove"_s, .target = package, .label = label.isEmpty() ? package : label });
}

void ChangeQueue::dismiss(int row)
{
    if (row < 0 || row >= count())
        return;
    const QString state = m_changes.at(row).state;
    if (state == "waiting"_L1 || state == "running"_L1)
        return;
    beginRemoveRows({ }, row, row);
    m_changes.removeAt(row);
    endRemoveRows();
    emit countChanged();
}

void ChangeQueue::add(Change change)
{
    change.id = m_nextId++;
    change.state = u"waiting"_s;
    beginInsertRows({ }, count(), count());
    m_changes << change;
    endInsertRows();
    emit countChanged();
    if (!std::exchange(m_wasActive, true))
        emit activeChanged();
    next();
}

void ChangeQueue::next()
{
    if (!m_client)
        return;
    const auto running = [](const Change &change) { return change.state == "running"_L1; };
    if (std::any_of(m_changes.cbegin(), m_changes.cend(), running))
        return;
    const auto waiting = std::find_if(m_changes.begin(), m_changes.end(), [](const Change &change) {
        return change.state == "waiting"_L1;
    });
    if (waiting == m_changes.end()) {
        if (std::exchange(m_wasActive, false))
            emit activeChanged();
        return;
    }
    waiting->state = u"running"_s;
    const int row = int(waiting - m_changes.begin());
    emit dataChanged(index(row), index(row), { StateRole });

    const Change change = *waiting;
    // Both installs answer with the installed package.
    const bool install = change.kind != "remove"_L1;
    const QString method = change.kind == "install"_L1 ? u"InstallApk"_s
            : change.kind == "store"_L1                ? u"InstallStore"_s
                                                       : u"RemoveApp"_s;
    const QPointer<ChangeQueue> self(this);
    m_client->call(
            method, { change.target },
            [self, change, install](const QDBusMessage &reply) {
                if (!self)
                    return;
                const QString package =
                        install ? reply.arguments().value(0).toString() : change.target;
                self->finish(change.id, u"done"_s, { }, install ? package : QString());
                if (install)
                    emit self->installed(package);
                else
                    emit self->removed(package);
                self->next();
            },
            [self, change](const DaemonClient::Failure &failure) {
                if (!self)
                    return;
                // Cancel in Android's own dialog is an answer, not a failure.
                if (change.kind == "remove"_L1 && failure.name == "Cancelled"_L1)
                    self->finish(change.id, u"cancelled"_s);
                else
                    // In the daemon's words, which say what happened: one
                    // Timeout may mean that Android may still finish the
                    // change, another that it never began (api.md).
                    self->finish(change.id, u"failed"_s, failure.message);
                self->next();
            });
}

void ChangeQueue::finish(quint64 id, const QString &state, const QString &message,
                         const QString &result)
{
    const int row = rowOf(id);
    if (row < 0)
        return;
    Change &change = m_changes[row];
    change.state = state;
    change.message = message;
    change.result = result;
    emit dataChanged(index(row), index(row));
    if (change.kind == "store"_L1)
        emit pendingStoresChanged();
}

int ChangeQueue::rowOf(quint64 id) const
{
    for (qsizetype i = 0; i < m_changes.size(); ++i) {
        if (m_changes.at(i).id == id)
            return int(i);
    }
    return -1;
}
