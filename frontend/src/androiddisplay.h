#pragma once

#include <QObject>
#include <QSize>
#include <QString>
#include <QWaylandCompositor>
#include <QWaylandOutput>
#include <QWaylandSeat>
#include <QtQml/qqmlregistration.h>

/// The window as Android's display (docs/frontend.md, F7): what its Wayland
/// compositor needs that QML can't set up.
class AndroidDisplay : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    QML_SINGLETON

    /// The compositor's socket in XDG_RUNTIME_DIR, this process's own, which
    /// Android's session is started on (StartOn).
    Q_PROPERTY(QString socketName READ socketName CONSTANT)
    /// Android's screen: the size of its windows' first configure, which
    /// fixes it for the whole boot (integration doc §6.16).
    Q_PROPERTY(QSize screenSize READ screenSize CONSTANT)
    /// The compositor's seat, which Android's input goes through, once set up.
    Q_PROPERTY(QWaylandSeat *seat READ seat NOTIFY seatChanged)

public:
    explicit AndroidDisplay(QObject *parent = nullptr);

    QString socketName() const { return m_socketName; }
    QSize screenSize() const { return { 1280, 720 }; }
    QWaylandSeat *seat() const { return m_seat; }

    /// Once the compositor exists, before Android connects: the viewporter,
    /// through which Android crops and scales its layers (no QML type), and
    /// the output at Android's screen size rather than the window's.
    Q_INVOKABLE void setUp(QWaylandCompositor *compositor, QWaylandOutput *output);

signals:
    void seatChanged();

private:
    QString m_socketName;
    QWaylandSeat *m_seat = nullptr;
    bool m_setUp = false;
};
