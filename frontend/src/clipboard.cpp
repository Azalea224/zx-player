#include "clipboard.h"

#include "qtglobals.h"

#include <QClipboard>
#include <QGuiApplication>
#include <QList>
#include <QLoggingCategory>
#include <QMimeData>
#include <QPointer>
#include <QSocketNotifier>
#include <QWaylandClient>
#include <QWaylandCompositor>
#include <QWaylandSeat>
#include <QWaylandSurface>

#include <algorithm>
#include <array>
#include <cerrno>
#include <csignal>
#include <fcntl.h>
#include <unistd.h>
#include <wayland-server-core.h>
#include <wayland-server-protocol.h>

namespace {

Q_LOGGING_CATEGORY(lc, "zxplayer.clipboard")

/// What text is offered as, and looked for in what Android offers, the
/// best first. Android's hwcomposer has the same five.
constexpr std::array<const char *, 5> TextTypes = {
    "text/plain;charset=utf-8", "UTF8_STRING", "text/plain", "TEXT", "STRING",
};

bool isText(const char *type)
{
    return std::any_of(TextTypes.begin(), TextTypes.end(),
                       [type](const char *t) { return qstrcmp(t, type) == 0; });
}

/// Writes `data` to a pipe a client gave, without waiting for its reader,
/// closes it, and is gone.
class PipeWriter : public QObject
{
public:
    PipeWriter(int fd, const QByteArray &data, QObject *parent)
        : QObject(parent)
        , m_fd(fd)
        , m_data(data)
    {
        fcntl(m_fd, F_SETFL, fcntl(m_fd, F_GETFL, 0) | O_NONBLOCK);
        write();
    }
    ~PipeWriter() override { close(m_fd); }

private:
    void write()
    {
        // A reader that left must not end the window: its SIGPIPE is held
        // back for the write, and taken if it came.
        sigset_t pipe, before;
        sigemptyset(&pipe);
        sigaddset(&pipe, SIGPIPE);
        pthread_sigmask(SIG_BLOCK, &pipe, &before);
        bool done = false;
        while (!done && m_written < m_data.size()) {
            const ssize_t n =
                    ::write(m_fd, m_data.constData() + m_written, m_data.size() - m_written);
            if (n > 0) {
                m_written += n;
            } else if (errno == EAGAIN || errno == EWOULDBLOCK) {
                break;
            } else if (errno != EINTR) {
                if (errno == EPIPE) {
                    const timespec now = { 0, 0 };
                    sigtimedwait(&pipe, nullptr, &now);
                }
                done = true;
            }
        }
        pthread_sigmask(SIG_SETMASK, &before, nullptr);
        if (done || m_written >= m_data.size()) {
            deleteLater();
            if (m_notifier)
                m_notifier->setEnabled(false);
            return;
        }
        if (!m_notifier) {
            m_notifier = new QSocketNotifier(m_fd, QSocketNotifier::Write, this);
            connect(m_notifier, &QSocketNotifier::activated, this, &PipeWriter::write);
        }
    }

    int m_fd;
    QByteArray m_data;
    qsizetype m_written = 0;
    QSocketNotifier *m_notifier = nullptr;
};

} // namespace

/// Everything behind the global. Protocol objects outlive nothing they
/// point to: each has a guarded pointer to this (Node).
class Clipboard::State : public QObject
{
public:
    State(QWaylandCompositor *compositor, QObject *parent);
    ~State() override;

    QString text() const { return m_text; }
    bool shared() const { return m_shared; }
    void setShared(bool shared);

private:
    /// What a client was last told the selection is, or made it itself.
    /// "No selection" empties Android's clipboard, so it is said only to
    /// take the desktop's text back, or to a client that knows nothing
    /// yet: never over what Android copied itself.
    enum class Told { Nothing, NoSelection, DesktopText, ItsOwn };
    /// What a protocol object of ours carries.
    struct Node
    {
        QPointer<State> state;
        /// A data source's types, as its client offered them.
        QList<QByteArray> types;
        /// A data offer's text.
        QByteArray text;
        /// A data device: what its client was last told the selection is.
        Told told = Told::Nothing;
    };
    static State *of(wl_resource *resource)
    {
        auto *node = static_cast<Node *>(wl_resource_get_user_data(resource));
        return node ? node->state.data() : nullptr;
    }
    wl_resource *create(wl_client *client, const wl_interface *interface, int version, uint32_t id,
                        const void *requests, void (*gone)(State *, wl_resource *) = nullptr);

    // wl_data_device_manager, wl_data_device, wl_data_source, wl_data_offer
    static void bind(wl_client *client, void *data, uint32_t version, uint32_t id);
    static void createSource(wl_client *client, wl_resource *manager, uint32_t id);
    static void getDevice(wl_client *client, wl_resource *manager, uint32_t id, wl_resource *seat);
    static void setSelection(wl_client *client, wl_resource *device, wl_resource *source,
                             uint32_t serial);
    static void sourceOffer(wl_client *client, wl_resource *source, const char *type);
    static void offerReceive(wl_client *client, wl_resource *offer, const char *type, int32_t fd);
    static const struct wl_data_device_manager_interface managerRequests;
    static const struct wl_data_device_interface deviceRequests;
    static const struct wl_data_source_interface sourceRequests;
    static const struct wl_data_offer_interface offerRequests;

    /// The desktop's clipboard changed, perhaps by our own hand.
    void desktopChanged();
    /// Tells `device`'s client of the selection: our text, or none.
    void offerTo(wl_resource *device);
    /// Tells the client that has the keyboard, if one has.
    void offerToFocus();
    /// Android's selection is no longer the one, and what was being read
    /// of it is dropped.
    void dropSource(bool cancel);
    void readSource(const QByteArray &type);
    void readMore();
    void endRead();
    void flush();

    wl_display *m_display;
    QPointer<QWaylandSeat> m_seat;
    wl_global *m_global;
    wl_listener m_displayGone;
    QList<wl_resource *> m_devices;
    /// The data source a client set as the selection, until another
    /// selection or the desktop replaces it.
    wl_resource *m_source = nullptr;
    /// What is being read from it.
    int m_readFd = -1;
    QSocketNotifier *m_readNotifier = nullptr;
    QByteArray m_read;
    /// The text both sides have: what was last passed either way. None
    /// while nothing is shared.
    QString m_text;
    /// It was Android's copy, not the desktop's.
    bool m_textIsAndroids = false;
    bool m_shared = true;
};

// Filled in by name: a newer libwayland has more requests in these than
// the versions offered here, and an older one fewer.
const struct wl_data_device_manager_interface Clipboard::State::managerRequests = [] {
    struct wl_data_device_manager_interface r = { };
    r.create_data_source = createSource;
    r.get_data_device = getDevice;
    return r;
}();

const struct wl_data_device_interface Clipboard::State::deviceRequests = [] {
    struct wl_data_device_interface r = { };
    // Nothing is dragged between Android and the desktop.
    r.start_drag = [](wl_client *, wl_resource *, wl_resource *, wl_resource *, wl_resource *,
                      uint32_t) { };
    r.set_selection = setSelection;
    r.release = [](wl_client *, wl_resource *device) { wl_resource_destroy(device); };
    return r;
}();

const struct wl_data_source_interface Clipboard::State::sourceRequests = [] {
    struct wl_data_source_interface r = { };
    r.offer = sourceOffer;
    r.destroy = [](wl_client *, wl_resource *source) { wl_resource_destroy(source); };
    // For drags.
    r.set_actions = [](wl_client *, wl_resource *, uint32_t) { };
    return r;
}();

const struct wl_data_offer_interface Clipboard::State::offerRequests = [] {
    struct wl_data_offer_interface r = { };
    r.receive = offerReceive;
    r.destroy = [](wl_client *, wl_resource *offer) { wl_resource_destroy(offer); };
    // For drags.
    r.accept = [](wl_client *, wl_resource *, uint32_t, const char *) { };
    r.finish = [](wl_client *, wl_resource *) { };
    r.set_actions = [](wl_client *, wl_resource *, uint32_t, uint32_t) { };
    return r;
}();

Clipboard::State::State(QWaylandCompositor *compositor, QObject *parent)
    : QObject(parent)
    , m_display(compositor->display())
    , m_seat(compositor->defaultSeat())
    , m_global(wl_global_create(m_display, &wl_data_device_manager_interface, 3, this, bind))
{
    // Qt's own global of the interface stays, unseen (qtglobals.h).
    QtGlobals::showOnlyOurs(m_display, wl_data_device_manager_interface.name, this);
    // The display frees its globals itself when it goes, which is before
    // a child of the compositor does.
    m_displayGone.notify = [](wl_listener *listener, void *) {
        State *self = wl_container_of(listener, self, m_displayGone);
        self->m_global = nullptr;
        self->m_display = nullptr;
        self->m_devices.clear();
        self->m_source = nullptr;
    };
    wl_display_add_destroy_listener(m_display, &m_displayGone);

    QClipboard *desktop = QGuiApplication::clipboard();
    connect(desktop, &QClipboard::dataChanged, this, &State::desktopChanged);
    desktopChanged();
    // The selection is told to whoever gets the keyboard, and to nobody
    // else, as the protocol has it. Android's hwcomposer depends on the
    // first: it starts to listen some time after it asked for its data
    // device. wl-clipboard depends on the second: its wl-paste crashed
    // when it was told as it asked (both seen 2026-12-20).
    connect(m_seat, &QWaylandSeat::keyboardFocusChanged, this, &State::offerToFocus);
}

Clipboard::State::~State()
{
    QtGlobals::forget(this);
    endRead();
    if (m_display) {
        wl_list_remove(&m_displayGone.link);
        wl_global_destroy(m_global);
    }
}

wl_resource *Clipboard::State::create(wl_client *client, const wl_interface *interface, int version,
                                      uint32_t id, const void *requests,
                                      void (*gone)(State *, wl_resource *))
{
    wl_resource *resource = wl_resource_create(client, interface, version, id);
    if (!resource) {
        wl_client_post_no_memory(client);
        return nullptr;
    }
    // The object's end, whoever ends it, with `gone` as its user data's
    // second half: a plain function, so it fits beside the node.
    struct Held
    {
        Node node;
        void (*gone)(State *, wl_resource *);
    };
    static_assert(offsetof(Held, node) == 0);
    auto *held = new Held { { this, { }, { } }, gone };
    wl_resource_set_implementation(resource, requests, held, [](wl_resource *r) {
        auto *h = static_cast<Held *>(wl_resource_get_user_data(r));
        if (h->gone && h->node.state)
            h->gone(h->node.state, r);
        delete h;
    });
    return resource;
}

void Clipboard::State::bind(wl_client *client, void *data, uint32_t version, uint32_t id)
{
    auto *self = static_cast<State *>(data);
    self->create(client, &wl_data_device_manager_interface, int(version), id, &managerRequests);
}

void Clipboard::State::createSource(wl_client *client, wl_resource *manager, uint32_t id)
{
    State *self = of(manager);
    if (!self)
        return;
    self->create(client, &wl_data_source_interface, wl_resource_get_version(manager), id,
                 &sourceRequests, [](State *s, wl_resource *source) {
                     if (s->m_source == source)
                         s->dropSource(false);
                 });
}

void Clipboard::State::getDevice(wl_client *client, wl_resource *manager, uint32_t id,
                                 wl_resource *)
{
    State *self = of(manager);
    if (!self)
        return;
    wl_resource *device = self->create(client, &wl_data_device_interface,
                                       wl_resource_get_version(manager), id, &deviceRequests,
                                       [](State *s, wl_resource *d) { s->m_devices.removeAll(d); });
    if (!device)
        return;
    self->m_devices.append(device);
}

void Clipboard::State::sourceOffer(wl_client *, wl_resource *source, const char *type)
{
    static_cast<Node *>(wl_resource_get_user_data(source))->types.append(type);
}

void Clipboard::State::setSelection(wl_client *, wl_resource *device, wl_resource *source, uint32_t)
{
    State *self = of(device);
    if (!self || source == self->m_source)
        return;
    self->dropSource(true);
    if (!source)
        return;
    self->m_source = source;
    // Its clipboard is its own again, shared or not.
    for (wl_resource *d : std::as_const(self->m_devices)) {
        if (wl_resource_get_client(d) == wl_resource_get_client(device))
            static_cast<Node *>(wl_resource_get_user_data(d))->told = Told::ItsOwn;
    }
    if (!self->m_shared)
        return;
    const auto &types = static_cast<Node *>(wl_resource_get_user_data(source))->types;
    for (const char *type : TextTypes) {
        if (types.contains(type)) {
            self->readSource(type);
            return;
        }
    }
    qCDebug(lc) << "Android copied something that isn't text:" << types;
}

void Clipboard::State::offerReceive(wl_client *, wl_resource *offer, const char *type, int32_t fd)
{
    State *self = of(offer);
    if (!self || !isText(type)) {
        close(fd);
        return;
    }
    new PipeWriter(fd, static_cast<Node *>(wl_resource_get_user_data(offer))->text, self);
}

void Clipboard::State::offerTo(wl_resource *device)
{
    Told &told = static_cast<Node *>(wl_resource_get_user_data(device))->told;
    if (m_text.isEmpty()) {
        if (told == Told::NoSelection || told == Told::ItsOwn)
            return;
        told = Told::NoSelection;
        wl_data_device_send_selection(device, nullptr);
        return;
    }
    told = m_textIsAndroids ? Told::ItsOwn : Told::DesktopText;
    wl_resource *offer = create(wl_resource_get_client(device), &wl_data_offer_interface,
                                wl_resource_get_version(device), 0, &offerRequests);
    if (!offer)
        return;
    static_cast<Node *>(wl_resource_get_user_data(offer))->text = m_text.toUtf8();
    wl_data_device_send_data_offer(device, offer);
    for (const char *type : TextTypes)
        wl_data_offer_send_offer(offer, type);
    wl_data_device_send_selection(device, offer);
}

void Clipboard::State::setShared(bool shared)
{
    if (m_shared == shared)
        return;
    m_shared = shared;
    if (shared) {
        // What the desktop has now. What Android copied meanwhile stays
        // Android's until it copies again.
        desktopChanged();
        return;
    }
    // What was being read from Android is dropped, and Android is told
    // that the desktop's text is gone, if that is what it has: now, or
    // when a window of its gets the keyboard. What it copied itself
    // stays.
    endRead();
    m_text.clear();
    m_textIsAndroids = false;
    offerToFocus();
}

void Clipboard::State::desktopChanged()
{
    if (!m_shared)
        return;
    const QMimeData *data = QGuiApplication::clipboard()->mimeData();
    QString text = data && data->hasText() ? data->text() : QString();
    // Android's hwcomposer reads every selection whole, whenever it is
    // told of one, and hands it on in one binder call.
    if (text.toUtf8().size() > MaxBytes) {
        qCDebug(lc) << "the desktop's clipboard is too long for Android";
        text.clear();
    }
    // Also our own change coming back.
    if (text == m_text)
        return;
    qCDebug(lc) << "the desktop's clipboard for Android:" << text.size() << "characters";
    m_text = text;
    m_textIsAndroids = false;
    dropSource(true);
    offerToFocus();
}

void Clipboard::State::offerToFocus()
{
    QWaylandSurface *focus = m_seat ? m_seat->keyboardFocus() : nullptr;
    if (!focus || !focus->client() || !m_display)
        return;
    const wl_client *client = focus->client()->client();
    for (wl_resource *device : std::as_const(m_devices)) {
        if (wl_resource_get_client(device) == client)
            offerTo(device);
    }
    flush();
}

void Clipboard::State::dropSource(bool cancel)
{
    endRead();
    if (wl_resource *source = std::exchange(m_source, nullptr); source && cancel)
        wl_data_source_send_cancelled(source);
}

void Clipboard::State::readSource(const QByteArray &type)
{
    int fds[2];
    if (pipe2(fds, O_CLOEXEC | O_NONBLOCK) != 0) {
        qCWarning(lc) << "no pipe for Android's clipboard:" << strerror(errno);
        return;
    }
    // libwayland sends a copy of the descriptor.
    wl_data_source_send_send(m_source, type.constData(), fds[1]);
    close(fds[1]);
    m_readFd = fds[0];
    m_read.clear();
    m_readNotifier = new QSocketNotifier(m_readFd, QSocketNotifier::Read, this);
    connect(m_readNotifier, &QSocketNotifier::activated, this, &State::readMore);
    flush();
}

void Clipboard::State::readMore()
{
    char buffer[4096];
    for (;;) {
        const ssize_t n = read(m_readFd, buffer, sizeof buffer);
        if (n > 0) {
            m_read.append(buffer, n);
            if (m_read.size() > MaxBytes) {
                qCWarning(lc) << "Android's clipboard is too long to pass on";
                endRead();
                return;
            }
            continue;
        }
        if (n < 0 && errno == EINTR)
            continue;
        if (n < 0 && (errno == EAGAIN || errno == EWOULDBLOCK))
            return;
        break;
    }
    const QString text = QString::fromUtf8(m_read);
    endRead();
    if (text.isEmpty())
        return;
    qCDebug(lc) << "Android's clipboard for the desktop:" << text.size() << "characters";
    // Also a text it had before: the desktop may not have taken that one
    // (it takes a selection only after input in the window), and nothing
    // here knows whether it did. Remembered before the desktop says it
    // changed, so that isn't passed back to Android.
    const bool same = text == m_text;
    m_text = text;
    m_textIsAndroids = true;
    QGuiApplication::clipboard()->setText(text);
    if (same)
        return;
}

void Clipboard::State::endRead()
{
    if (m_readFd < 0)
        return;
    delete std::exchange(m_readNotifier, nullptr);
    close(std::exchange(m_readFd, -1));
    m_read.clear();
}

void Clipboard::State::flush()
{
    if (m_display)
        wl_display_flush_clients(m_display);
}

Clipboard::Clipboard(QWaylandCompositor *compositor)
    : QObject(compositor)
    , m_state(new State(compositor, this))
{
}

Clipboard::~Clipboard() = default;

QString Clipboard::text() const
{
    return m_state->text();
}

bool Clipboard::shared() const
{
    return m_state->shared();
}

void Clipboard::setShared(bool shared)
{
    m_state->setShared(shared);
}
