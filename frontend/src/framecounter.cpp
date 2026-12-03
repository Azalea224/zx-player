#include "framecounter.h"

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
    disconnect(m_connection);
    m_frames = 0;
    if (m_fps != 0) {
        m_fps = 0;
        emit fpsChanged();
    }
    if (!m_running || !m_surface) {
        m_period.stop();
        return;
    }
    // Every commit asks for a redraw.
    m_connection = connect(m_surface, &QWaylandSurface::redraw, this, &FrameCounter::frame);
    m_clock.start();
    m_period.start();
}

void FrameCounter::frame()
{
    ++m_frames;
}

void FrameCounter::tick(qint64 elapsedMs)
{
    const int fps = rate(m_frames, elapsedMs);
    m_frames = 0;
    if (fps == m_fps)
        return;
    m_fps = fps;
    emit fpsChanged();
}
