#include "androiddisplay.h"

#include "viewporter.h"

#include <QCoreApplication>
#include <QDateTime>
#include <QDir>
#include <QImage>
#include <QLoggingCategory>
#include <QScreen>
#include <QStandardPaths>
#include <QWaylandOutputMode>
#include <QWindow>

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

QSize AndroidDisplay::renderSize(const QSize &stage, const QString &mode)
{
    if (stage.isEmpty())
        return stage;
    if (mode == "75"_L1 || mode == "50"_L1) {
        const int percent = mode.toInt();
        return { stage.width() * percent / 100, stage.height() * percent / 100 };
    }
    if (mode == "720"_L1 || mode == "1080"_L1 || mode == "1440"_L1) {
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
    m_output = output;
    output->setSizeFollowsWindow(false);
    readRefresh();
    const QWaylandOutputMode mode(m_screenSize, m_refresh);
    output->addMode(mode, true);
    output->setCurrentMode(mode);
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
        const QWaylandOutputMode mode(even, m_refresh);
        m_output->addMode(mode, true);
        m_output->setCurrentMode(mode);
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
