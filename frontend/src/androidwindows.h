#pragma once

#include <QAbstractListModel>
#include <QList>
#include <QPointer>
#include <QString>
#include <QtQml/qqmlregistration.h>

/// Android's windows in the window's compositor, one per open app, which
/// the window shows as tabs (docs/frontend.md, F7). Each is an xdg toplevel
/// of Waydroid's hwcomposer, with the app id `waydroid.<package>` and the
/// app's label as its title (integration doc §6.15, §6.16).
///
/// Rows are added for each new toplevel and go when it is destroyed: the
/// hwcomposer destroys an app's window when its task ends, and every window
/// when Android's launcher comes on top. The model only reads the
/// toplevel's `appId` and `title` properties and their change signals, so
/// tests can feed it plain objects.
class AndroidWindows : public QAbstractListModel
{
    Q_OBJECT
    QML_ELEMENT

    Q_PROPERTY(int count READ count NOTIFY countChanged)

public:
    enum Role {
        /// The xdg toplevel (`QWaylandXdgToplevel`).
        ToplevelRole = Qt::UserRole + 1,
        /// Its xdg surface (`QWaylandXdgSurface`), for the view.
        ShellSurfaceRole,
        /// From the app id, empty when it isn't `waydroid.<package>`.
        PackageNameRole,
        TitleRole,
    };
    Q_ENUM(Role)

    explicit AndroidWindows(QObject *parent = nullptr);

    int count() const { return int(m_windows.size()); }
    int rowCount(const QModelIndex &parent = { }) const override;
    QVariant data(const QModelIndex &index, int role = Qt::DisplayRole) const override;
    QHash<int, QByteArray> roleNames() const override;

    /// A new toplevel and its xdg surface: a row at the end.
    Q_INVOKABLE void add(QObject *toplevel, QObject *shellSurface);
    /// The first row with the package's window, or -1.
    Q_INVOKABLE int rowOf(const QString &packageName) const;
    Q_INVOKABLE QObject *toplevelAt(int row) const;

    /// `org.example.app` for `waydroid.org.example.app`, otherwise empty.
    static QString packageFromAppId(const QString &appId);
    /// An Android window that is no app's task, such as the Google app's
    /// `waydroid.GoogleDiscoverWindow#100` beside the launcher: it gets no
    /// row. A package name has no `#`.
    static bool isOverlay(const QString &appId);

signals:
    void countChanged();
    /// A window was added at `row`: Android shows it now.
    void windowAdded(int row);

private slots:
    void onToplevelChanged();

private:
    struct Window
    {
        /// The toplevel's address, its identity also once it is destroyed,
        /// when `toplevel` is already null. Never dereferenced.
        const QObject *key;
        QPointer<QObject> toplevel;
        QPointer<QObject> shellSurface;
    };

    void remove(const QObject *key);
    int rowOfKey(const QObject *key) const;

    QList<Window> m_windows;
};
