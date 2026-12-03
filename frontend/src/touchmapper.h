#pragma once

#include "controls.h"

#include <QElapsedTimer>
#include <QObject>
#include <QPointF>
#include <QPointer>
#include <QSet>
#include <QSize>
#include <QTimer>
#include <QtQml/qqmlregistration.h>

#include <functional>

/// Turns keys into touches with an app's controls (docs/frontend.md, F8):
/// while a control's key is held, a finger of its own touches Android's
/// screen. The controls' fingers are 3 to 9: the mouse is 0, and Ctrl and
/// the wheel pinch with 1 and 2, so together they stay within Android's 10.
///
/// Each touch point goes out as `touch()` followed by `frame()`, which the
/// view sends to Android as they come.
class TouchMapper : public QObject
{
    Q_OBJECT
    QML_ELEMENT

    Q_PROPERTY(ControlsModel *controls READ controls WRITE setControls NOTIFY controlsChanged)
    /// Android's screen in pixels, where the controls' fractions land.
    Q_PROPERTY(QSize screenSize READ screenSize WRITE setScreenSize NOTIFY screenSizeChanged)

public:
    enum Phase { Down, Move, Up };
    Q_ENUM(Phase)

    static constexpr int FirstFinger = 3;
    static constexpr int LastFinger = 9;

    explicit TouchMapper(QObject *parent = nullptr);

    ControlsModel *controls() const { return m_model; }
    void setControls(ControlsModel *controls);
    QSize screenSize() const { return m_screenSize; }
    void setScreenSize(const QSize &size);

    /// A key went down, not repeating: true if some control uses it, and
    /// then it shouldn't reach Android as a key.
    Q_INVOKABLE bool press(int key);
    /// A key went up: true if some control uses it.
    Q_INVOKABLE bool release(int key);
    /// Lifts every finger, e.g. as the view loses the keyboard.
    Q_INVOKABLE void releaseAll();

    /// The fingers down now.
    int fingersDown() const;

    /// For tests: the time in ms, instead of a steady clock, and a tick
    /// instead of the timer.
    void setClock(std::function<qint64()> clock) { m_clock = std::move(clock); }
    void tick();

signals:
    void controlsChanged();
    void screenSizeChanged();
    /// Finger `id` goes down, moves or goes up (Phase) at `point`, in
    /// Android's pixels.
    void touch(int id, int phase, const QPointF &point);
    /// Ends a group of touch points.
    void frame();

private:
    /// What a control's finger does now.
    struct State
    {
        int finger = -1;
        QPointF point;
        /// The key is held (Tap, Repeat), or the swipe runs.
        bool active = false;
        /// D-pad: the held keys, as bits of their slots.
        int held = 0;
        /// D-pad: where its finger is gliding to.
        QPointF target;
        /// Swipe: when it started. Repeat: when the next tap goes down or
        /// up. D-pad: when its finger last moved.
        qint64 since = 0;
    };

    void reload();
    qint64 now() const;
    QPointF pixels(const QPointF &fraction) const;
    int takeFinger();
    void send(int id, Phase phase, const QPointF &point);
    void down(State &state, const QPointF &point);
    void move(State &state, const QPointF &point);
    void up(State &state);
    void updateDPad(const Control &control, State &state);
    void glide(const Control &control, State &state, qint64 at);
    void updateTimer();

    QPointer<ControlsModel> m_model;
    QList<Control> m_controls;
    QList<State> m_states;
    QSet<int> m_fingers;
    QSize m_screenSize { 1280, 720 };
    QTimer m_timer;
    QElapsedTimer m_elapsed;
    std::function<qint64()> m_clock;
};
