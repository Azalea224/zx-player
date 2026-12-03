#include "framecounter.h"

#include <QtWaylandCompositor/private/qwaylandsurface_p.h>

FrameCounter::FrameCounter(QObject *parent)
    : QObject(parent)
{
    m_period.setInterval(1000);
    connect(&m_period, &QTimer::timeout, this, [this] { tick(m_clock.restart()); });
}

int FrameCounter::rate(int frames, qint64 elapsedMs)
{
    return elapsedMs > 0 ? qRound(frames * 1000.0 / elapsedMs) : 0;
}

void FrameCounter::setSurface(QWaylandSurface *surface)
{
    if (m_surface == surface)
        return;
    m_surface = surface;
    connectSurface();
    emit surfaceChanged();
}

void FrameCounter::setRunning(bool running)
{
    if (m_running == running)
        return;
    m_running = running;
    connectSurface();
    emit runningChanged();
}

void FrameCounter::connectSurface()
{
    delete std::exchange(m_watching, nullptr);
    m_frames.clear();
    if (m_fps != 0) {
        m_fps = 0;
        emit fpsChanged();
    }
    if (!m_running || !m_surface) {
        m_period.stop();
        return;
    }
    m_watching = new QObject(this);
    watch(m_surface);
    m_clock.start();
    m_period.start();
}

void FrameCounter::watch(QWaylandSurface *surface)
{
    if (!surface || m_frames.contains(surface))
        return;
    m_frames.insert(surface, 0);
    // Every commit asks for a redraw.
    connect(surface, &QWaylandSurface::redraw, m_watching, [this, surface] { frame(surface); });
    connect(surface, &QWaylandSurface::childAdded, m_watching,
            [this](QWaylandSurface *child) { watch(child); });
    connect(surface, &QObject::destroyed, m_watching,
            [this, surface] { m_frames.remove(surface); });
    // The layers that are there already: Qt has no public list of them.
    for (const QPointer<QWaylandSurface> &child :
         std::as_const(QWaylandSurfacePrivate::get(surface)->subsurfaceChildren))
        watch(child);
}

void FrameCounter::frame(QObject *layer)
{
    ++m_frames[layer];
}

void FrameCounter::tick(qint64 elapsedMs)
{
    int most = 0;
    for (int &frames : m_frames)
        most = qMax(most, std::exchange(frames, 0));
    const int fps = rate(most, elapsedMs);
    if (fps == m_fps)
        return;
    m_fps = fps;
    emit fpsChanged();
}
