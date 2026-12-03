#pragma once

#include <QElapsedTimer>
#include <QHash>
#include <QObject>
#include <QPointer>
#include <QTimer>
#include <QWaylandSurface>
#include <QtQml/qqmlregistration.h>

/// How many frames a second an Android window draws (docs/frontend.md):
/// the commits of its surface and of the surfaces under it, counted over
/// about a second at a time. Android's hwcomposer puts each of an app's
/// layers on a surface of its own under the window's, which itself is
/// committed once (seen 2026-12-03: 0 for a page drawing 60), so the
/// rate is that of the layer drawn most often. What Android hands over,
/// which is the game's frame rate; the desktop may show fewer.
class FrameCounter : public QObject
{
    Q_OBJECT
    QML_ELEMENT

    /// The window's surface.
    Q_PROPERTY(QWaylandSurface *surface READ surface WRITE setSurface NOTIFY surfaceChanged)
    /// Counting: off, nothing is connected and `fps` is 0.
    Q_PROPERTY(bool running READ running WRITE setRunning NOTIFY runningChanged)
    /// Frames in the last second, 0 until one has passed.
    Q_PROPERTY(int fps READ fps NOTIFY fpsChanged)

public:
    explicit FrameCounter(QObject *parent = nullptr);

    QWaylandSurface *surface() const { return m_surface; }
    void setSurface(QWaylandSurface *surface);
    bool running() const { return m_running; }
    void setRunning(bool running);
    int fps() const { return m_fps; }

    /// `frames` in `elapsedMs` as frames a second, rounded.
    static int rate(int frames, qint64 elapsedMs);

public slots:
    /// A layer drew a frame; the window's own surface without one named.
    void frame(QObject *layer = nullptr);
    /// A period of `elapsedMs` ended: `fps` is its rate, and the count
    /// starts over.
    void tick(qint64 elapsedMs);

signals:
    void surfaceChanged();
    void runningChanged();
    void fpsChanged();

private:
    void connectSurface();
    void watch(QWaylandSurface *surface);

    QPointer<QWaylandSurface> m_surface;
    /// Owns every connection to the surfaces watched.
    QObject *m_watching = nullptr;
    bool m_running = false;
    QHash<QObject *, int> m_frames;
    int m_fps = 0;
    QTimer m_period;
    QElapsedTimer m_clock;
};
