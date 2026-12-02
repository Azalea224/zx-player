#pragma once

#include <QByteArray>
#include <QObject>
#include <QSize>
#include <QString>
#include <QStringList>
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
    /// Android's screen: the size of its windows' configure (integration
    /// doc §6.16). It matches the window when Android starts
    /// (fixScreenSize) and after the window was resized (resizeScreen),
    /// and is 1280×720 until then.
    Q_PROPERTY(QSize screenSize READ screenSize NOTIFY screenSizeChanged)
    /// Android runs with a screen size from the window.
    Q_PROPERTY(bool screenFixed READ screenFixed NOTIFY screenSizeChanged)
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

    QString socketName() const { return m_socketName; }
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
    void seatChanged();
    void screenshotDirChanged();
    void screenshotSaved(const QString &path);
    void screenshotFailed(const QString &reason);

private:
    bool setScreenSize(const QSize &size);

    QString m_socketName;
    QSize m_screenSize { 1280, 720 };
    bool m_screenFixed = false;
    QWaylandCompositor *m_compositor = nullptr;
    QWaylandSeat *m_seat = nullptr;
    QWaylandOutput *m_output = nullptr;
    QString m_screenshotDir;
    bool m_setUp = false;
};
