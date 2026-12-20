#include "clipboard.h"

#include <QClipboard>
#include <QGuiApplication>
#include <QImage>
#include <QMimeData>
#include <QTest>
#include <QWaylandCompositor>
#include <QWaylandSeat>
#include <QWaylandSurface>

#include <poll.h>
#include <unistd.h>
#include <wayland-client.h>

using namespace Qt::StringLiterals;

namespace {

/// Android's side: a client that keeps a clipboard the way Waydroid's
/// hwcomposer does (integration doc §2.2), on a connection of its own in
/// this process. Nothing of it waits: `pump` moves both ends on.
struct Android
{
    wl_display *display = nullptr;
    wl_seat *seat = nullptr;
    wl_compositor *compositor = nullptr;
    wl_data_device_manager *manager = nullptr;
    wl_data_device *device = nullptr;

    /// The selection it was last told of, and how often it was told.
    wl_data_offer *selection = nullptr;
    QList<QByteArray> selectionTypes;
    int selections = 0;
    /// The types of the offer that is being announced.
    QList<QByteArray> announced;

    /// What it copied, how often it was asked for it, and whether it was
    /// told that something else replaced it.
    QByteArray copied;
    QList<QByteArray> asked;
    bool cancelled = false;

    static const wl_registry_listener registryListener;
    static const wl_data_device_listener deviceListener;
    static const wl_data_offer_listener offerListener;
    static const wl_data_source_listener sourceListener;

    bool connectTo(const QByteArray &socket)
    {
        display = wl_display_connect(socket.constData());
        if (!display)
            return false;
        wl_registry_add_listener(wl_display_get_registry(display), &registryListener, this);
        return true;
    }
    ~Android()
    {
        if (display)
            wl_display_disconnect(display);
    }

    /// Both ends, once: what this sent goes out, Qt's loop turns, and what
    /// came back is handled.
    void pump()
    {
        wl_display_flush(display);
        QCoreApplication::processEvents();
        while (wl_display_prepare_read(display) != 0)
            wl_display_dispatch_pending(display);
        pollfd fd = { wl_display_get_fd(display), POLLIN, 0 };
        if (poll(&fd, 1, 5) > 0)
            wl_display_read_events(display);
        else
            wl_display_cancel_read(display);
        wl_display_dispatch_pending(display);
    }
    template<typename Done>
    bool pumpUntil(Done done)
    {
        for (int i = 0; i < 600 && !done(); ++i)
            pump();
        return done();
    }

    /// An app copies `text`.
    void copy(const QByteArray &text,
              const QList<QByteArray> &types = { "text/plain;charset=utf-8", "UTF8_STRING",
                                                 "text/plain" })
    {
        copied = text;
        cancelled = false;
        wl_data_source *source = wl_data_device_manager_create_data_source(manager);
        wl_data_source_add_listener(source, &sourceListener, this);
        for (const QByteArray &type : types)
            wl_data_source_offer(source, type.constData());
        wl_data_device_set_selection(device, source, 0);
    }

    /// What the selection holds as `type`; null when the pipe never ends.
    QByteArray paste(const char *type)
    {
        int fds[2];
        if (pipe(fds) != 0)
            return { };
        wl_data_offer_receive(selection, type, fds[1]);
        close(fds[1]);
        QByteArray text(""); // not null
        bool ended = false;
        pumpUntil([&] {
            pollfd fd = { fds[0], POLLIN, 0 };
            while (!ended && poll(&fd, 1, 0) > 0) {
                char buffer[4096];
                const ssize_t n = read(fds[0], buffer, sizeof buffer);
                if (n > 0)
                    text.append(buffer, n);
                else
                    ended = true;
            }
            return ended;
        });
        close(fds[0]);
        return ended ? text : QByteArray();
    }
};

const wl_registry_listener Android::registryListener = {
    [](void *data, wl_registry *registry, uint32_t name, const char *interface, uint32_t version) {
        auto *self = static_cast<Android *>(data);
        if (qstrcmp(interface, wl_seat_interface.name) == 0 && !self->seat) {
            self->seat =
                    static_cast<wl_seat *>(wl_registry_bind(registry, name, &wl_seat_interface, 1));
        } else if (qstrcmp(interface, wl_compositor_interface.name) == 0) {
            self->compositor = static_cast<wl_compositor *>(
                    wl_registry_bind(registry, name, &wl_compositor_interface, 1));
        } else if (qstrcmp(interface, wl_data_device_manager_interface.name) == 0) {
            // A second global of the name would be Qt's, shown by mistake.
            QVERIFY(!self->manager);
            self->manager = static_cast<wl_data_device_manager *>(wl_registry_bind(
                    registry, name, &wl_data_device_manager_interface, qMin(version, 3u)));
        }
    },
    [](void *, wl_registry *, uint32_t) { },
};

const wl_data_offer_listener Android::offerListener = {
    [](void *data, wl_data_offer *, const char *type) {
        static_cast<Android *>(data)->announced.append(type);
    },
    [](void *, wl_data_offer *, uint32_t) { },
    [](void *, wl_data_offer *, uint32_t) { },
};

const wl_data_device_listener Android::deviceListener = {
    [](void *data, wl_data_device *, wl_data_offer *offer) {
        auto *self = static_cast<Android *>(data);
        self->announced.clear();
        wl_data_offer_add_listener(offer, &offerListener, self);
    },
    [](void *, wl_data_device *, uint32_t, wl_surface *, wl_fixed_t, wl_fixed_t, wl_data_offer *) {
    },
    [](void *, wl_data_device *) { },
    [](void *, wl_data_device *, uint32_t, wl_fixed_t, wl_fixed_t) { },
    [](void *, wl_data_device *) { },
    [](void *data, wl_data_device *, wl_data_offer *offer) {
        auto *self = static_cast<Android *>(data);
        if (self->selection)
            wl_data_offer_destroy(self->selection);
        self->selection = offer;
        self->selectionTypes = offer ? self->announced : QList<QByteArray>();
        ++self->selections;
    },
};

const wl_data_source_listener Android::sourceListener = {
    [](void *, wl_data_source *, const char *) { },
    [](void *data, wl_data_source *, const char *type, int32_t fd) {
        auto *self = static_cast<Android *>(data);
        self->asked.append(type);
        QVERIFY(write(fd, self->copied.constData(), self->copied.size()) == self->copied.size());
        close(fd);
    },
    [](void *data, wl_data_source *source) {
        static_cast<Android *>(data)->cancelled = true;
        wl_data_source_destroy(source);
    },
    [](void *, wl_data_source *) { },
    [](void *, wl_data_source *) { },
    [](void *, wl_data_source *, uint32_t) { },
};

} // namespace

class TestClipboard : public QObject
{
    Q_OBJECT

    QWaylandCompositor *m_compositor = nullptr;
    Clipboard *m_clipboard = nullptr;
    QByteArray m_socket;

    /// A compositor with the clipboard, the desktop's holding `desktop`.
    void start(const QString &desktop)
    {
        static int n = 0;
        if (desktop.isEmpty())
            QGuiApplication::clipboard()->clear();
        else
            QGuiApplication::clipboard()->setText(desktop);
        m_socket =
                "zx-test-clipboard-" + QByteArray::number(getpid()) + '-' + QByteArray::number(n++);
        m_compositor = new QWaylandCompositor;
        m_compositor->setSocketName(m_socket);
        m_compositor->create();
        m_clipboard = new Clipboard(m_compositor);
    }
    /// Android's window, on the compositor's side.
    QWaylandSurface *m_window = nullptr;

    /// Android, connected, with its clipboard set up and a window that
    /// has the keyboard, so told of the selection once.
    bool boot(Android &android)
    {
        if (!android.connectTo(m_socket) || !android.pumpUntil([&] {
                return android.manager && android.seat && android.compositor;
            }))
            return false;
        android.device = wl_data_device_manager_get_data_device(android.manager, android.seat);
        wl_data_device_add_listener(android.device, &Android::deviceListener, &android);
        m_window = nullptr;
        connect(m_compositor, &QWaylandCompositor::surfaceCreated, this,
                [this](QWaylandSurface *surface) { m_window = surface; });
        wl_compositor_create_surface(android.compositor);
        if (!android.pumpUntil([&] { return m_window != nullptr; }))
            return false;
        // Asking for the data device tells it nothing.
        for (int i = 0; i < 20; ++i)
            android.pump();
        if (android.selections != 0)
            return false;
        m_compositor->defaultSeat()->setKeyboardFocus(m_window);
        return android.pumpUntil([&] { return android.selections == 1; });
    }

private slots:
    void initTestCase()
    {
        if (!qEnvironmentVariableIsSet("XDG_RUNTIME_DIR"))
            QSKIP("no XDG_RUNTIME_DIR for a Wayland socket");
    }

    void cleanup()
    {
        delete m_compositor;
        m_compositor = nullptr;
    }

    void androidStartsWithTheDesktopsText()
    {
        start(u"from the desktop ✓"_s);
        Android android;
        QVERIFY(boot(android));
        QVERIFY(android.selection);
        QVERIFY(android.selectionTypes.contains("text/plain;charset=utf-8"));
        QVERIFY(android.selectionTypes.contains("UTF8_STRING"));
        QCOMPARE(android.paste("text/plain;charset=utf-8"), "from the desktop ✓"_ba);
        // As often as it asks, and as any of the text types.
        QCOMPARE(android.paste("STRING"), "from the desktop ✓"_ba);
    }

    void onlyTheKeyboardsOwnerIsTold()
    {
        start(u"first"_s);
        Android android;
        QVERIFY(boot(android));
        // Without the keyboard it hears of nothing.
        m_compositor->defaultSeat()->setKeyboardFocus(nullptr);
        QGuiApplication::clipboard()->setText(u"while away"_s);
        for (int i = 0; i < 20; ++i)
            android.pump();
        QCOMPARE(android.selections, 1);
        // With it again, it is told what there is now.
        m_compositor->defaultSeat()->setKeyboardFocus(m_window);
        QVERIFY(android.pumpUntil([&] { return android.selections == 2; }));
        QCOMPARE(android.paste("text/plain"), "while away"_ba);
    }

    void anEmptyDesktopIsNoSelection()
    {
        start({ });
        Android android;
        // Told so, so that nothing waits for it.
        QVERIFY(boot(android));
        QVERIFY(!android.selection);
    }

    void whatTheDesktopCopiesReachesAndroid()
    {
        start({ });
        Android android;
        QVERIFY(boot(android));
        QGuiApplication::clipboard()->setText(u"second"_s);
        QVERIFY(android.pumpUntil([&] { return android.selections == 2; }));
        QCOMPARE(android.paste("text/plain"), "second"_ba);
        QCOMPARE(m_clipboard->text(), u"second"_s);

        // The same text again is not news.
        QGuiApplication::clipboard()->setText(u"second"_s);
        for (int i = 0; i < 20; ++i)
            android.pump();
        QCOMPARE(android.selections, 2);

        // Something that isn't text: Android has nothing to paste.
        auto *image = new QMimeData;
        image->setImageData(QImage(2, 2, QImage::Format_RGB32));
        QGuiApplication::clipboard()->setMimeData(image);
        QVERIFY(android.pumpUntil([&] { return android.selections == 3; }));
        QVERIFY(!android.selection);
    }

    void whatAndroidCopiesReachesTheDesktop()
    {
        start(u"old"_s);
        Android android;
        QVERIFY(boot(android));
        android.copy("from Android ✓");
        QVERIFY(android.pumpUntil(
                [&] { return QGuiApplication::clipboard()->text() == u"from Android ✓"_s; }));
        // Read once, as the best type it offers, and not told back to it.
        QCOMPARE(android.asked, QList<QByteArray> { "text/plain;charset=utf-8" });
        for (int i = 0; i < 20; ++i)
            android.pump();
        QCOMPARE(android.selections, 1);
        QVERIFY(!android.cancelled);

        // A second copy replaces the first, which is told so.
        android.copy("again", { "STRING" });
        QVERIFY(android.pumpUntil(
                [&] { return QGuiApplication::clipboard()->text() == u"again"_s; }));
        QVERIFY(android.cancelled);
        QCOMPARE(android.asked.last(), "STRING"_ba);
    }

    void theDesktopReplacesAndroidsCopy()
    {
        start({ });
        Android android;
        QVERIFY(boot(android));
        android.copy("from Android");
        QVERIFY(android.pumpUntil(
                [&] { return QGuiApplication::clipboard()->text() == u"from Android"_s; }));
        QGuiApplication::clipboard()->setText(u"from the desktop"_s);
        QVERIFY(android.pumpUntil([&] { return android.cancelled && android.selection; }));
        QCOMPARE(android.paste("UTF8_STRING"), "from the desktop"_ba);
    }

    void whatIsNotTextStaysInAndroid()
    {
        start(u"kept"_s);
        Android android;
        QVERIFY(boot(android));
        android.copy("\x89PNG", { "image/png" });
        for (int i = 0; i < 30; ++i)
            android.pump();
        QVERIFY(android.asked.isEmpty());
        QCOMPARE(QGuiApplication::clipboard()->text(), u"kept"_s);
        // And a type nobody offered gets an empty answer, not a wait.
        QCOMPARE(android.paste("image/png"), ""_ba);
        QVERIFY(!android.paste("image/png").isNull());
    }

    void aLongTextGoesThroughWhole()
    {
        // More than a pipe holds.
        const QByteArray big = QByteArray(200 * 1024, 'a') + "end";
        start({ });
        Android android;
        QVERIFY(boot(android));
        QGuiApplication::clipboard()->setText(QString::fromLatin1(big));
        QVERIFY(android.pumpUntil([&] { return android.selections == 2; }));
        QCOMPARE(android.paste("text/plain"), big);

        // More than Android's clipboard moves: nothing to paste.
        QGuiApplication::clipboard()->setText(QString(Clipboard::MaxBytes + 1, u'a'));
        QVERIFY(android.pumpUntil([&] { return android.selections == 3; }));
        QVERIFY(!android.selection);
    }

    void nothingIsSharedWhenSwitchedOff()
    {
        start(u"the desktop's"_s);
        Android android;
        QVERIFY(boot(android));
        QVERIFY(android.selection);
        auto refocus = [&] {
            m_compositor->defaultSeat()->setKeyboardFocus(nullptr);
            m_compositor->defaultSeat()->setKeyboardFocus(m_window);
            for (int i = 0; i < 30; ++i)
                android.pump();
        };

        // The desktop's text is taken back from Android, once.
        m_clipboard->setShared(false);
        QVERIFY(!m_clipboard->shared());
        QVERIFY(android.pumpUntil([&] { return android.selections == 2; }));
        QVERIFY(!android.selection);
        // The desktop's next text isn't told, also not with the keyboard.
        QGuiApplication::clipboard()->setText(u"secret"_s);
        refocus();
        QCOMPARE(android.selections, 2);
        // What Android copies stays there, unasked for, and Android is
        // never told that it is gone.
        android.copy("Android's");
        refocus();
        QVERIFY(android.asked.isEmpty());
        QVERIFY(!android.cancelled);
        QCOMPARE(android.selections, 2);
        QCOMPARE(QGuiApplication::clipboard()->text(), u"secret"_s);

        // On again: what the desktop has now.
        m_clipboard->setShared(true);
        QVERIFY(android.pumpUntil([&] { return android.selections == 3 && android.selection; }));
        QCOMPARE(android.paste("text/plain"), "secret"_ba);
        android.copy("shared again");
        QVERIFY(android.pumpUntil(
                [&] { return QGuiApplication::clipboard()->text() == u"shared again"_s; }));
    }

    void switchedOffWhileAndroidHasNoKeyboard()
    {
        // The switch is on a tab of the window's own.
        start(u"the desktop's"_s);
        Android android;
        QVERIFY(boot(android));
        m_compositor->defaultSeat()->setKeyboardFocus(nullptr);
        m_clipboard->setShared(false);
        for (int i = 0; i < 30; ++i)
            android.pump();
        QCOMPARE(android.selections, 1);
        // Taken back when Android's window is used again.
        m_compositor->defaultSeat()->setKeyboardFocus(m_window);
        QVERIFY(android.pumpUntil([&] { return android.selections == 2; }));
        QVERIFY(!android.selection);
    }

    void androidsOwnCopyIsNeverEmptied()
    {
        // Shared: what Android copied comes back to it as it was, and
        // switched off it is left alone.
        start({ });
        Android android;
        QVERIFY(boot(android));
        QVERIFY(!android.selection);
        android.copy("Android's own");
        QVERIFY(android.pumpUntil(
                [&] { return QGuiApplication::clipboard()->text() == u"Android's own"_s; }));
        m_compositor->defaultSeat()->setKeyboardFocus(nullptr);
        m_compositor->defaultSeat()->setKeyboardFocus(m_window);
        QVERIFY(android.pumpUntil([&] { return android.selections == 2; }));
        QCOMPARE(android.paste("text/plain"), "Android's own"_ba);

        m_clipboard->setShared(false);
        m_compositor->defaultSeat()->setKeyboardFocus(nullptr);
        m_compositor->defaultSeat()->setKeyboardFocus(m_window);
        for (int i = 0; i < 30; ++i)
            android.pump();
        QCOMPARE(android.selections, 2);
        QVERIFY(android.selection);

        // Nor by a desktop without text, while it copies something that
        // isn't text.
        m_clipboard->setShared(true);
        android.copy("\x89PNG", { "image/png" });
        for (int i = 0; i < 30; ++i)
            android.pump();
        QGuiApplication::clipboard()->clear();
        m_compositor->defaultSeat()->setKeyboardFocus(nullptr);
        m_compositor->defaultSeat()->setKeyboardFocus(m_window);
        for (int i = 0; i < 30; ++i)
            android.pump();
        QVERIFY(android.selection);
    }

    void theSameTextCopiedAgainIsSetAgain()
    {
        // The desktop may have refused it the first time.
        start({ });
        Android android;
        QVERIFY(boot(android));
        android.copy("twice");
        QVERIFY(android.pumpUntil(
                [&] { return QGuiApplication::clipboard()->text() == u"twice"_s; }));
        // Something else took the desktop's clipboard unseen.
        QSignalBlocker unseen(QGuiApplication::clipboard());
        QGuiApplication::clipboard()->setText(u"other"_s);
        unseen.unblock();
        android.copy("twice");
        QVERIFY(android.pumpUntil(
                [&] { return QGuiApplication::clipboard()->text() == u"twice"_s; }));
    }

    void aClientThatLeavesIsNoHarm()
    {
        start(u"text"_s);
        {
            Android android;
            QVERIFY(boot(android));
            // It asks for the text and never reads it.
            int fds[2];
            QVERIFY(pipe(fds) == 0);
            wl_data_offer_receive(android.selection, "text/plain", fds[1]);
            close(fds[1]);
            close(fds[0]);
            android.copy("half");
            android.pump();
        }
        QGuiApplication::clipboard()->setText(u"after"_s);
        QCoreApplication::processEvents();
        Android next;
        QVERIFY(boot(next));
        QCOMPARE(next.paste("text/plain"), "after"_ba);
    }
};

QTEST_MAIN(TestClipboard)
#include "tst_clipboard.moc"
