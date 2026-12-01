#include "androiddisplay.h"

#include <QCoreApplication>
#include <QWaylandOutputMode>
#include <QWaylandViewporter>

AndroidDisplay::AndroidDisplay(QObject *parent)
    : QObject(parent)
    , m_socketName(QStringLiteral("zx-player-%1").arg(QCoreApplication::applicationPid()))
{
}

void AndroidDisplay::setUp(QWaylandCompositor *compositor, QWaylandOutput *output)
{
    if (m_setUp || !compositor || !output)
        return;
    m_setUp = true;
    auto *viewporter = new QWaylandViewporter(compositor);
    viewporter->initialize();
    const QWaylandOutputMode mode(screenSize(), 60'000);
    output->setSizeFollowsWindow(false);
    output->addMode(mode, true);
    output->setCurrentMode(mode);
    m_seat = compositor->defaultSeat();
    emit seatChanged();
}
