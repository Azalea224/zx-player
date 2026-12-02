#include "androidwindows.h"

#include <QMetaMethod>

using namespace Qt::StringLiterals;

AndroidWindows::AndroidWindows(QObject *parent)
    : QAbstractListModel(parent)
{
}

int AndroidWindows::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : count();
}

QVariant AndroidWindows::data(const QModelIndex &index, int role) const
{
    if (!checkIndex(index, CheckIndexOption::IndexIsValid | CheckIndexOption::ParentIsInvalid))
        return { };
    const Window &window = m_windows.at(index.row());
    switch (role) {
    case ToplevelRole:
        return QVariant::fromValue(window.toplevel.data());
    case ShellSurfaceRole:
        return QVariant::fromValue(window.shellSurface.data());
    case PackageNameRole:
        return window.toplevel ? packageFromAppId(window.toplevel->property("appId").toString())
                               : QString();
    case TitleRole:
    case Qt::DisplayRole:
        return window.toplevel ? window.toplevel->property("title").toString() : QString();
    default:
        return { };
    }
}

QHash<int, QByteArray> AndroidWindows::roleNames() const
{
    return {
        { ToplevelRole, "toplevel" },
        { ShellSurfaceRole, "shellSurface" },
        { PackageNameRole, "packageName" },
        { TitleRole, "title" },
    };
}

void AndroidWindows::add(QObject *toplevel, QObject *shellSurface)
{
    if (!toplevel || rowOfKey(toplevel) >= 0 || isOverlay(toplevel->property("appId").toString()))
        return;
    const int row = count();
    beginInsertRows({ }, row, row);
    m_windows.append({ toplevel, toplevel, shellSurface });
    endInsertRows();

    connect(toplevel, &QObject::destroyed, this, [this, toplevel] { remove(toplevel); });
    // QWaylandXdgToplevel's appIdChanged and titleChanged, or a test's.
    const QMetaObject *meta = toplevel->metaObject();
    const QMetaMethod onChange =
            metaObject()->method(metaObject()->indexOfSlot("onToplevelChanged()"));
    for (const char *signal : { "appIdChanged()", "titleChanged()" }) {
        const int index = meta->indexOfSignal(signal);
        if (index >= 0)
            connect(toplevel, meta->method(index), this, onChange);
    }
    emit countChanged();
    emit windowAdded(row);
}

int AndroidWindows::rowOf(const QString &packageName) const
{
    if (packageName.isEmpty())
        return -1;
    for (int row = 0; row < count(); ++row) {
        if (data(index(row), PackageNameRole).toString() == packageName)
            return row;
    }
    return -1;
}

QObject *AndroidWindows::toplevelAt(int row) const
{
    return row >= 0 && row < count() ? m_windows.at(row).toplevel.data() : nullptr;
}

QString AndroidWindows::packageFromAppId(const QString &appId)
{
    const auto prefix = "waydroid."_L1;
    return appId.startsWith(prefix) && appId.size() > prefix.size() ? appId.sliced(prefix.size())
                                                                    : QString();
}

bool AndroidWindows::isOverlay(const QString &appId)
{
    return appId.startsWith("waydroid."_L1) && appId.contains(u'#');
}

void AndroidWindows::onToplevelChanged()
{
    const int row = rowOfKey(sender());
    // Its app id comes after the window: only now is it known for an overlay.
    if (row >= 0 && isOverlay(sender()->property("appId").toString())) {
        remove(sender());
        return;
    }
    if (row >= 0)
        emit dataChanged(index(row), index(row), { PackageNameRole, TitleRole, Qt::DisplayRole });
}

void AndroidWindows::remove(const QObject *key)
{
    const int row = rowOfKey(key);
    if (row < 0)
        return;
    beginRemoveRows({ }, row, row);
    m_windows.removeAt(row);
    endRemoveRows();
    emit countChanged();
}

int AndroidWindows::rowOfKey(const QObject *key) const
{
    for (int row = 0; row < count(); ++row) {
        if (m_windows.at(row).key == key)
            return row;
    }
    return -1;
}
