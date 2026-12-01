#include "touchmapper.h"

#include <algorithm>
#include <cmath>

namespace {

/// How long a Repeat's finger stays down for each tap, at most.
constexpr qint64 RepeatHoldMs = 40;

} // namespace

TouchMapper::TouchMapper(QObject *parent)
    : QObject(parent)
{
    m_elapsed.start();
    m_timer.setInterval(16);
    m_timer.setTimerType(Qt::PreciseTimer);
    connect(&m_timer, &QTimer::timeout, this, &TouchMapper::tick);
}

void TouchMapper::setControls(ControlsModel *controls)
{
    if (m_model == controls)
        return;
    if (m_model)
        disconnect(m_model, nullptr, this, nullptr);
    m_model = controls;
    if (m_model)
        connect(m_model, &ControlsModel::controlsChanged, this, &TouchMapper::reload);
    reload();
    emit controlsChanged();
}

void TouchMapper::setScreenSize(const QSize &size)
{
    if (m_screenSize == size)
        return;
    releaseAll();
    m_screenSize = size;
    emit screenSizeChanged();
}

bool TouchMapper::press(int key)
{
    bool used = false;
    for (qsizetype i = 0; i < m_controls.size(); ++i) {
        const Control &control = m_controls.at(i);
        const qsizetype slot = control.keys.indexOf(key);
        if (key == 0 || slot < 0)
            continue;
        used = true;
        State &state = m_states[i];
        switch (control.type) {
        case Control::Type::Tap:
            if (!state.active) {
                state.active = true;
                down(state, pixels(control.at));
            }
            break;
        case Control::Type::Repeat:
            if (!state.active) {
                state.active = true;
                state.since = now();
                down(state, pixels(control.at));
            }
            break;
        case Control::Type::Swipe:
            if (!state.active) {
                state.active = true;
                state.since = now();
                down(state, pixels(control.at));
            }
            break;
        case Control::Type::DPad:
            state.held |= 1 << slot;
            updateDPad(control, state);
            break;
        }
    }
    updateTimer();
    return used;
}

bool TouchMapper::release(int key)
{
    bool used = false;
    for (qsizetype i = 0; i < m_controls.size(); ++i) {
        const Control &control = m_controls.at(i);
        const qsizetype slot = control.keys.indexOf(key);
        if (key == 0 || slot < 0)
            continue;
        used = true;
        State &state = m_states[i];
        switch (control.type) {
        case Control::Type::Tap:
        case Control::Type::Repeat:
            state.active = false;
            up(state);
            break;
        case Control::Type::Swipe:
            // A swipe runs to its end.
            break;
        case Control::Type::DPad:
            state.held &= ~(1 << slot);
            updateDPad(control, state);
            break;
        }
    }
    updateTimer();
    return used;
}

void TouchMapper::releaseAll()
{
    for (State &state : m_states) {
        up(state);
        state = State();
    }
    updateTimer();
}

int TouchMapper::fingersDown() const
{
    return int(m_fingers.size());
}

void TouchMapper::tick()
{
    const qint64 at = now();
    for (qsizetype i = 0; i < m_controls.size(); ++i) {
        const Control &control = m_controls.at(i);
        State &state = m_states[i];
        if (!state.active)
            continue;
        if (control.type == Control::Type::Swipe) {
            const qreal done =
                    std::min(1.0, qreal(at - state.since) / std::max(1, control.duration));
            const QPointF from = pixels(control.at);
            move(state, from + (pixels(control.to) - from) * done);
            if (done >= 1.0) {
                up(state);
                state.active = false;
            }
        } else if (control.type == Control::Type::Repeat) {
            // A tap: down for a moment, then up until the next one.
            const qint64 period = std::max(1, 1000 / std::max(1, control.rate));
            const qint64 hold = std::min(RepeatHoldMs, period / 2);
            const qint64 into = (at - state.since) % period;
            if (into < hold && state.finger < 0)
                down(state, pixels(control.at));
            else if (into >= hold && state.finger >= 0)
                up(state);
        }
    }
    updateTimer();
}

void TouchMapper::reload()
{
    releaseAll();
    m_controls = m_model ? m_model->controls() : QList<Control>();
    m_states = QList<State>(m_controls.size());
}

qint64 TouchMapper::now() const
{
    return m_clock ? m_clock() : m_elapsed.elapsed();
}

QPointF TouchMapper::pixels(const QPointF &fraction) const
{
    const qreal width = std::max(1, m_screenSize.width());
    const qreal height = std::max(1, m_screenSize.height());
    return { std::clamp(fraction.x() * width, 0.0, width - 1),
             std::clamp(fraction.y() * height, 0.0, height - 1) };
}

int TouchMapper::takeFinger()
{
    for (int id = FirstFinger; id <= LastFinger; ++id) {
        if (!m_fingers.contains(id)) {
            m_fingers.insert(id);
            return id;
        }
    }
    return -1;
}

void TouchMapper::send(int id, Phase phase, const QPointF &point)
{
    emit touch(id, phase, point);
    emit frame();
}

void TouchMapper::down(State &state, const QPointF &point)
{
    if (state.finger >= 0)
        return;
    // With every finger down already, this control waits for its next turn.
    state.finger = takeFinger();
    if (state.finger < 0)
        return;
    state.point = point;
    send(state.finger, Down, point);
}

void TouchMapper::move(State &state, const QPointF &point)
{
    if (state.finger < 0 || state.point == point)
        return;
    state.point = point;
    send(state.finger, Move, point);
}

void TouchMapper::up(State &state)
{
    if (state.finger < 0)
        return;
    send(state.finger, Up, state.point);
    m_fingers.remove(state.finger);
    state.finger = -1;
}

void TouchMapper::updateDPad(const Control &control, State &state)
{
    // Up, left, down, right: the slots of the D-pad's keys.
    const int x = ((state.held >> 3) & 1) - ((state.held >> 1) & 1);
    const int y = ((state.held >> 2) & 1) - (state.held & 1);
    if (x == 0 && y == 0) {
        up(state);
        return;
    }
    const QPointF center = pixels(control.at);
    const qreal reach = control.radius * std::max(1, m_screenSize.height());
    const qreal length = std::hypot(qreal(x), qreal(y));
    const QPointF target =
            pixels({ (center.x() + x * reach / length) / std::max(1, m_screenSize.width()),
                     (center.y() + y * reach / length) / std::max(1, m_screenSize.height()) });
    // A thumb lands on the pad's center, then slides.
    down(state, center);
    move(state, target);
}

void TouchMapper::updateTimer()
{
    const bool running = std::any_of(m_states.cbegin(), m_states.cend(), [this](const State &s) {
        const qsizetype i = &s - m_states.constData();
        const Control::Type type = m_controls.at(i).type;
        return s.active && (type == Control::Type::Swipe || type == Control::Type::Repeat);
    });
    if (running && !m_timer.isActive())
        m_timer.start();
    else if (!running)
        m_timer.stop();
}
