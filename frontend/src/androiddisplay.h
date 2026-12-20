#pragma once

#include <QByteArray>
#include <QChronoTimer>
#include <QObject>
#include <QSize>
#include <QString>
#include <QStringList>
#include <QWaylandCompositor>
#include <QWaylandOutput>
#include <QWaylandSeat>
#include <QtQml/qqmlregistration.h>

class Clipboard;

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
    /// Android's screen: the size of its windows' configure (integration
    /// doc §6.16). It matches the window when Android starts
    /// (fixScreenSize) and after the window was resized (resizeScreen),
    /// and is 1280×720 until then.
    Q_PROPERTY(QSize screenSize READ screenSize NOTIFY screenSizeChanged)
    /// Android runs with a screen size from the window.
    Q_PROPERTY(bool screenFixed READ screenFixed NOTIFY screenSizeChanged)
    /// The most frames a second Android is told its screen shows, or 0 for
    /// the monitor's own rate (refreshFor). Android reads it as it starts.
    Q_PROPERTY(int fpsCap READ fpsCap WRITE setFpsCap NOTIFY fpsCapChanged)
    /// Text copied on the desktop can be pasted in Android, and the other
    /// way (clipboard.h). The setting `shareClipboard`.
    Q_PROPERTY(bool shareClipboard READ shareClipboard WRITE setShareClipboard NOTIFY
                       shareClipboardChanged)
    /// The rate Android's screen was last given, in frames a second.
    Q_PROPERTY(qreal refreshRate READ refreshRate NOTIFY screenSizeChanged)
    /// The compositor's seat, which Android's input goes through, once set up.
    Q_PROPERTY(QWaylandSeat *seat READ seat NOTIFY seatChanged)
    /// The control rail beside Android's screen, in the window's units: the
    /// screen's size leaves it out.
    Q_PROPERTY(int railWidth READ railWidth CONSTANT)
    /// Where screenshots go: Pictures/zx-player.
    Q_PROPERTY(QString screenshotDir READ screenshotDir WRITE setScreenshotDir NOTIFY
                       screenshotDirChanged)
    /// This Qt is not the one zx-player was built with, so Android's
    /// surfaces get Qt's own viewporter (setUp), and the window says so.
    Q_PROPERTY(bool qtMismatch READ qtMismatch CONSTANT)
    /// Qt's version at build time, and the one running.
    Q_PROPERTY(QString qtBuiltWith READ qtBuiltWith CONSTANT)
    Q_PROPERTY(QString qtRunning READ qtRunning CONSTANT)

public:
    explicit AndroidDisplay(QObject *parent = nullptr);

    /// Which of Qt's client buffer integrations the compositor loads, as
    /// QT_WAYLAND_HARDWARE_INTEGRATION (docs/frontend.md, "GPU buffers"):
    /// "linux-dmabuf-v1" when the window draws with OpenGL, which imports
    /// Android's GPU buffers (dmabufs). `backend` is the scene graph backend
    /// asked for (sceneGraphBackend()), empty or "rhi" for a 3D API, and
    /// `openGL` says that API is OpenGL. Empty, Qt's own choice, for any
    /// other backend or API, or when `hardwareIntegration` or
    /// `clientBufferIntegration` (QT_WAYLAND_CLIENT_BUFFER_INTEGRATION) is
    /// set already. Never the latter: the window's own Wayland client reads
    /// it too.
    static QByteArray bufferIntegration(const QString &backend, bool openGL,
                                        const QByteArray &hardwareIntegration,
                                        const QByteArray &clientBufferIntegration);
    /// The scene graph backend asked for, which Qt Quick reads only as its
    /// scene graph starts (qsgcontextplugin.cpp): `--device=` among
    /// `arguments`, else `qmlsceneDevice` (QMLSCENE_DEVICE), else
    /// `quickBackend` (QT_QUICK_BACKEND). Empty for the default.
    static QString sceneGraphBackend(const QStringList &arguments, const QString &qmlsceneDevice,
                                     const QString &quickBackend);

    /// Whether the Qt `running` is the one built with, `builtWith`: only the
    /// very same version, as Qt's private API (src/viewporter.h) may differ
    /// between any two.
    static bool qtMatches(const QString &builtWith, const QString &running);

    /// The refresh rate for Android's screen in mHz, as a Wayland output
    /// mode has it: the monitor's (`screenHz`), no more than `cap` frames a
    /// second where `cap` is over 0, and 60 where the monitor tells none.
    static int refreshFor(qreal screenHz, int cap);
    /// Android's screen for a stage of `stage` pixels and the setting
    /// `mode`: the stage itself ("" or anything unknown), a share of it
    /// ("75", "50": percent of each side), or a fixed height with the
    /// stage's shape ("720", "900", "1080", "1440", "2160"). Fewer pixels are less work
    /// for the graphics card; the window scales the picture to fit.
    /// `shape` is the screen's: "16:9", whatever the stage's (the largest
    /// that fits in it, shares of that, or 1280×720, 1600×900,
    /// 1920×1080, 2560×1440 and 3840×2160 exactly, which no resize of the
    /// window changes), or anything else for the stage's own. A game
    /// lays its buttons out by the screen's shape, and an app's controls
    /// are placed on them: with one shape they hold whatever the window
    /// does.
    Q_INVOKABLE static QSize renderSize(const QSize &stage, const QString &mode,
                                        const QString &shape = { });

    QString socketName() const { return m_socketName; }
    int fpsCap() const { return m_fpsCap; }
    bool shareClipboard() const { return m_shareClipboard; }
    void setShareClipboard(bool share);
    void setFpsCap(int cap);
    qreal refreshRate() const { return m_refresh / 1000.0; }
    QSize screenSize() const { return m_screenSize; }
    bool screenFixed() const { return m_screenFixed; }
    QWaylandSeat *seat() const { return m_seat; }
    int railWidth() const { return 48; }
    QString screenshotDir() const { return m_screenshotDir; }
    void setScreenshotDir(const QString &dir);
    bool qtMismatch() const { return !qtMatches(qtBuiltWith(), qtRunning()); }
    QString qtBuiltWith() const;
    QString qtRunning() const;

    /// Once the compositor exists, before Android connects: the viewporter,
    /// through which Android crops and scales its layers (no QML type), and
    /// the output at Android's screen size rather than the window's. With
    /// another Qt than the one built with (qtMismatch) Qt's own viewporter
    /// stays instead: ours writes into Qt's private surface state, whose
    /// layout may differ there.
    Q_INVOKABLE void setUp(QWaylandCompositor *compositor, QWaylandOutput *output);
    /// Fix Android's screen for this boot at `size` in pixels, kept even and
    /// at least 640×360, unless it is fixed already.
    Q_INVOKABLE void fixScreenSize(const QSize &size);
    /// Another size for the running Android's screen, as the window was
    /// resized: true if it changed, and Android's windows then need a
    /// configure with it, which re-plugs Android's display (integration
    /// doc §6.16, Size). Nothing while no size is fixed.
    Q_INVOKABLE bool resizeScreen(const QSize &size);
    /// Android stopped: the next boot gets a size of its own.
    Q_INVOKABLE void releaseScreenSize();
    /// The keyboard leaves and enters `surface` again. The hwcomposer
    /// focuses an Android task as the keyboard enters its window, and while
    /// Android has no focused window it drops keys; entering as the window
    /// appears comes too early for Android.
    Q_INVOKABLE void focus(QWaylandSurface *surface);
    /// A key press and release with the Linux key code `code` to `surface`:
    /// Android's keys such as Back (158), Home (172) and the volume (114,
    /// 115). The hwcomposer drops codes from 239 up.
    Q_INVOKABLE void pressKey(int code, QWaylandSurface *surface);
    /// The mouse pointer enters Android's window in `item` (a
    /// WaylandQuickItem) at `point`, in the item's own coordinates. While
    /// the mouse is a finger its movement stays here (AndroidView), so a
    /// wheel, which Android takes from the pointer, needs this first.
    Q_INVOKABLE void pointAt(QObject *item, const QPointF &point);
    /// Send Android now what the compositor has queued for it. Qt sends it
    /// only as its event loop is about to wait, which a test's waits never
    /// do: there, a tap reached Android only with the next one.
    Q_INVOKABLE void flush();
    /// Save a grab of Android's screen (a QQuickItemGrabResult, read through
    /// its `image` property) as `<screenshotDir>/<name>-<time>.png`.
    Q_INVOKABLE void saveScreenshot(QObject *grab, const QString &name);

    /// `name` made fit for a file name.
    static QString fileNameOf(const QString &name);

signals:
    void screenSizeChanged();
    void fpsCapChanged();
    void shareClipboardChanged();
    void seatChanged();
    void screenshotDirChanged();
    void screenshotSaved(const QString &path);
    void screenshotFailed(const QString &reason);

private:
    bool setScreenSize(const QSize &size);
    /// The monitor's rate and the cap, read anew (refreshFor).
    void readRefresh();
    /// Makes `mode` the output's current and only mode.
    void setMode(const QWaylandOutputMode &mode);

    QString m_socketName;
    QSize m_screenSize { 1280, 720 };
    bool m_screenFixed = false;
    int m_fpsCap = 0;
    bool m_shareClipboard = true;
    Clipboard *m_clipboard = nullptr;
    /// In mHz.
    int m_refresh = 60'000;
    QWaylandCompositor *m_compositor = nullptr;
    QWaylandSeat *m_seat = nullptr;
    QWaylandOutput *m_output = nullptr;
    /// With a frame rate limit, Android's "frame shown" answers come from
    /// this timer instead of the window's own frames: Android draws its
    /// next frame only once the last was answered, so it draws no faster.
    QChronoTimer m_pacer;
    void pace();
    QString m_screenshotDir;
    bool m_setUp = false;
};
