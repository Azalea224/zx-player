#include "androiddisplay.h"

#include "clipboard.h"
#include "viewporter.h"

#include <QCoreApplication>
#include <QDateTime>
#include <QDir>
#include <QImage>
#include <QLoggingCategory>
#include <QScreen>
#include <QStandardPaths>
#include <QWaylandOutputMode>
#include <QWaylandQuickItem>
#include <QWaylandQuickOutput>
#include <QWindow>
#include <QtWaylandCompositor/private/qwaylandoutput_p.h>

using namespace Qt::StringLiterals;

namespace {

Q_LOGGING_CATEGORY(lc, "zxplayer.display")

} // namespace

AndroidDisplay::AndroidDisplay(QObject *parent)
    : QObject(parent)
    , m_socketName(u"zx-player-%1"_s.arg(QCoreApplication::applicationPid()))
    , m_screenshotDir(QDir(QStandardPaths::writableLocation(QStandardPaths::PicturesLocation))
                              .filePath(u"zx-player"_s))
{
}

QByteArray AndroidDisplay::bufferIntegration(const QString &backend, bool openGL,
                                             const QByteArray &hardwareIntegration,
                                             const QByteArray &clientBufferIntegration)
{
    const bool rhi = backend.isEmpty() || backend == "rhi"_L1;
    if (!rhi || !openGL || !hardwareIntegration.isEmpty() || !clientBufferIntegration.isEmpty())
        return { };
    return "linux-dmabuf-v1"_ba;
}

QString AndroidDisplay::sceneGraphBackend(const QStringList &arguments,
                                          const QString &qmlsceneDevice,
                                          const QString &quickBackend)
{
    const auto option = "--device="_L1;
    for (const QString &argument : arguments) {
        if (argument.startsWith(option))
            return argument.sliced(option.size());
    }
    return !qmlsceneDevice.isEmpty() ? qmlsceneDevice : quickBackend;
}

bool AndroidDisplay::qtMatches(const QString &builtWith, const QString &running)
{
    return builtWith == running;
}

int AndroidDisplay::refreshFor(qreal screenHz, int cap)
{
    qreal hz = screenHz >= 1 ? screenHz : 60;
    if (cap > 0)
        hz = qMin(hz, qreal(cap));
    return qRound(hz * 1000);
}

namespace {
// The fixed resolutions on offer, by their height.
const QStringList fixedHeights { u"720"_s, u"900"_s, u"1080"_s, u"1440"_s, u"2160"_s };
} // namespace

QSize AndroidDisplay::renderSize(const QSize &whole, const QString &mode, const QString &shape)
{
    if (whole.isEmpty())
        return whole;
    QSize stage = whole;
    if (shape == "16:9"_L1) {
        // The largest 16:9 in the stage; a fixed height is exactly 16:9.
        stage = QSize(16, 9).scaled(whole, Qt::KeepAspectRatio);
        if (fixedHeights.contains(mode))
            return { mode.toInt() * 16 / 9, mode.toInt() };
    }
    if (mode == "75"_L1 || mode == "50"_L1) {
        const int percent = mode.toInt();
        return { stage.width() * percent / 100, stage.height() * percent / 100 };
    }
    if (fixedHeights.contains(mode)) {
        const int height = mode.toInt();
        return { qRound(qreal(height) * stage.width() / stage.height()), height };
    }
    return stage;
}

void AndroidDisplay::setFpsCap(int cap)
{
    cap = qMax(0, cap);
    if (m_fpsCap == cap)
        return;
    m_fpsCap = cap;
    emit fpsCapChanged();
    pace();
}

void AndroidDisplay::setShareClipboard(bool share)
{
    if (m_shareClipboard == share)
        return;
    m_shareClipboard = share;
    if (m_clipboard)
        m_clipboard->setShared(share);
    emit shareClipboardChanged();
}

void AndroidDisplay::pace()
{
    auto *output = qobject_cast<QWaylandQuickOutput *>(m_output);
    if (!output)
        return;
    const bool limited = m_fpsCap > 0;
    output->setAutomaticFrameCallback(!limited);
    if (!limited) {
        m_pacer.stop();
        return;
    }
    m_pacer.setInterval(std::chrono::nanoseconds(1'000'000'000 / m_fpsCap));
    if (!m_pacer.isActive())
        m_pacer.start();
}

void AndroidDisplay::readRefresh()
{
    const QWindow *window = m_output ? m_output->window() : nullptr;
    const QScreen *screen = window ? window->screen() : nullptr;
    m_refresh = refreshFor(screen ? screen->refreshRate() : 0, m_fpsCap);
}

QString AndroidDisplay::qtBuiltWith() const
{
    return QStringLiteral(QT_VERSION_STR);
}

QString AndroidDisplay::qtRunning() const
{
    return QString::fromLatin1(qVersion());
}

void AndroidDisplay::setScreenshotDir(const QString &dir)
{
    if (m_screenshotDir == dir)
        return;
    m_screenshotDir = dir;
    emit screenshotDirChanged();
}

void AndroidDisplay::setUp(QWaylandCompositor *compositor, QWaylandOutput *output)
{
    if (m_setUp || !compositor || !output)
        return;
    m_setUp = true;
    m_compositor = compositor;
    // A Qt Quick compositor has Qt's viewporter already, which stays with
    // another Qt: ours is only safe with the one it was built with.
    if (qtMismatch()) {
        qCWarning(lc).noquote()
                << "built with Qt" << qtBuiltWith() << "but running with Qt" << qtRunning()
                << "so Qt's own viewporter is used, with which a second app can end Android's"
                << "display: rebuild zx-player";
    } else {
        new Viewporter(compositor);
    }
    // The desktop's clipboard and Android's, as one.
    m_clipboard = new Clipboard(compositor);
    m_clipboard->setShared(m_shareClipboard);
    m_output = output;
    m_pacer.setTimerType(Qt::PreciseTimer);
    connect(&m_pacer, &QChronoTimer::timeout, this, [this] {
        if (m_output)
            m_output->sendFrameCallbacks();
    });
    pace();
    output->setSizeFollowsWindow(false);
    readRefresh();
    setMode({ m_screenSize, m_refresh });
    m_seat = compositor->defaultSeat();
    emit seatChanged();
}

void AndroidDisplay::fixScreenSize(const QSize &size)
{
    if (m_screenFixed)
        return;
    m_screenFixed = true;
    m_screenSize = { };
    // Android reads the rate with the size, as it starts.
    readRefresh();
    setScreenSize(size);
}

namespace {
// Qt's list of an output's modes is a private member with nothing to take
// a mode out again. An explicit template instantiation may name a private
// member, which gives the pointer to it without touching Qt's headers.
struct OutputModes
{
    using Member = QList<QWaylandOutputMode> QWaylandOutputPrivate::*;
    friend Member get(OutputModes);
};
template<typename Tag, typename Tag::Member member>
struct Access
{
    friend typename Tag::Member get(Tag) { return member; }
};
template struct Access<OutputModes, &QWaylandOutputPrivate::modes>;
} // namespace

void AndroidDisplay::setMode(const QWaylandOutputMode &mode)
{
    // Ours is the only mode Android may hear of. Qt adds one of the
    // window's first size at the monitor's rate, and the modes of before
    // would stay listed; Android's hwcomposer took its rate from Qt's, so
    // no limit held (seen 2026-12-03: 165 Hz in Android for a 60 Hz mode).
    // The list is Qt's private, so only with the Qt this was built with.
    if (!qtMismatch())
        (QWaylandOutputPrivate::get(m_output)->*get(OutputModes())).clear();
    m_output->addMode(mode, true);
    m_output->setCurrentMode(mode);
}

bool AndroidDisplay::resizeScreen(const QSize &size)
{
    return m_screenFixed && setScreenSize(size);
}

bool AndroidDisplay::setScreenSize(const QSize &size)
{
    const QSize even(qMax(640, size.width() & ~1), qMax(360, size.height() & ~1));
    if (even == m_screenSize)
        return false;
    m_screenSize = even;
    if (m_output) {
        setMode({ even, m_refresh });
    }
    emit screenSizeChanged();
    return true;
}

void AndroidDisplay::releaseScreenSize()
{
    if (!m_screenFixed)
        return;
    m_screenFixed = false;
    emit screenSizeChanged();
}

void AndroidDisplay::focus(QWaylandSurface *surface)
{
    if (!m_seat || !surface)
        return;
    m_seat->setKeyboardFocus(nullptr);
    m_seat->setKeyboardFocus(surface);
    flush();
}

void AndroidDisplay::pressKey(int code, QWaylandSurface *surface)
{
    if (!m_seat || !surface || code <= 0)
        return;
    // Into the window that has the keyboard, which Android focused when it
    // entered (focus()): entering again here would have Android focus the
    // window anew, and drop keys meanwhile.
    if (m_seat->keyboardFocus() != surface)
        m_seat->setKeyboardFocus(surface);
    qCDebug(lc) << "key" << code << "to" << surface;
    // The seat takes xkb key codes: Linux's plus 8.
    m_seat->sendKeyPressEvent(uint(code + 8));
    m_seat->sendKeyReleaseEvent(uint(code + 8));
    flush();
}

void AndroidDisplay::pointAt(QObject *item, const QPointF &point)
{
    auto *surfaceItem = qobject_cast<QWaylandQuickItem *>(item);
    if (!m_seat || !surfaceItem || !surfaceItem->surface())
        return;
    m_seat->sendMouseMoveEvent(surfaceItem->view(), surfaceItem->mapToSurface(point),
                               surfaceItem->mapToScene(point));
}

void AndroidDisplay::flush()
{
    // Also dispatches what clients sent, as Qt does before waiting.
    if (m_compositor)
        m_compositor->processWaylandEvents();
}

void AndroidDisplay::saveScreenshot(QObject *grab, const QString &name)
{
    const QImage image = grab ? grab->property("image").value<QImage>() : QImage();
    if (image.isNull()) {
        emit screenshotFailed(tr("Android's screen couldn't be captured."));
        return;
    }
    const QDir dir(m_screenshotDir);
    if (!dir.mkpath(u"."_s)) {
        emit screenshotFailed(tr("%1 couldn't be created.").arg(m_screenshotDir));
        return;
    }
    const QString stamp = QDateTime::currentDateTime().toString(u"yyyy-MM-dd-HHmmss"_s);
    const QString path = dir.filePath(u"%1-%2.png"_s.arg(fileNameOf(name), stamp));
    if (!image.save(path)) {
        emit screenshotFailed(tr("%1 couldn't be written.").arg(path));
        return;
    }
    emit screenshotSaved(path);
}

QString AndroidDisplay::fileNameOf(const QString &name)
{
    QString out;
    for (const QChar c : name) {
        if (c.isLetterOrNumber() || c == u'-' || c == u'_')
            out += c;
        else if (c.isSpace() && !out.isEmpty() && !out.endsWith(u'-'))
            out += u'-';
    }
    while (out.endsWith(u'-'))
        out.chop(1);
    return out.isEmpty() ? u"android"_s : out;
}
