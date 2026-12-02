#include "viewporter.h"

#include <QLoggingCategory>
#include <QPointer>
#include <QSet>
#include <QWaylandCompositor>
#include <QWaylandSurface>
#include <QtWaylandCompositor/private/qwayland-server-viewporter.h>
#include <QtWaylandCompositor/private/qwaylandsurface_p.h>

namespace {
Q_LOGGING_CATEGORY(lc, "zxplayer.viewporter")

/// One surface's viewport. It lives as long as its protocol object.
class Viewport : public QtWaylandServer::wp_viewport
{
public:
    Viewport(QWaylandSurface *surface, QSet<QWaylandSurface *> *taken, wl_client *client, uint id)
        : QtWaylandServer::wp_viewport(client, id, 1)
        , m_surface(surface)
        , m_taken(taken)
    {
        m_taken->insert(surface);
        // The set outlives no surface's entry: the viewport may go later.
        QObject::connect(surface, &QObject::destroyed, surface,
                         [taken, surface] { taken->remove(surface); });
    }

protected:
    void wp_viewport_destroy_resource(Resource *) override
    {
        if (m_surface) {
            // Back to the buffer's own size, with the next commit.
            auto *surface = QWaylandSurfacePrivate::get(m_surface);
            surface->pending.sourceGeometry = QRectF();
            surface->pending.destinationSize = QSize();
            m_taken->remove(m_surface);
        }
        delete this;
    }

    void wp_viewport_destroy(Resource *resource) override { wl_resource_destroy(resource->handle); }

    void wp_viewport_set_source(Resource *resource, wl_fixed_t x, wl_fixed_t y, wl_fixed_t width,
                                wl_fixed_t height) override
    {
        if (!surfaceOr(resource))
            return;
        const QRectF source(wl_fixed_to_double(x), wl_fixed_to_double(y), wl_fixed_to_double(width),
                            wl_fixed_to_double(height));
        const bool unset = x == wl_fixed_from_int(-1) && y == wl_fixed_from_int(-1)
                && width == wl_fixed_from_int(-1) && height == wl_fixed_from_int(-1);
        if (!unset
            && (source.x() < 0 || source.y() < 0 || source.width() <= 0 || source.height() <= 0)) {
            wl_resource_post_error(resource->handle, error_bad_value,
                                   "source %f,%f, %fx%f is not a rectangle", source.x(), source.y(),
                                   source.width(), source.height());
            return;
        }
        // Not checked against the buffer, at a commit either (viewporter.h).
        QWaylandSurfacePrivate::get(m_surface)->pending.sourceGeometry = unset ? QRectF() : source;
    }

    void wp_viewport_set_destination(Resource *resource, int32_t width, int32_t height) override
    {
        if (!surfaceOr(resource))
            return;
        const bool unset = width == -1 && height == -1;
        if (!unset && (width <= 0 || height <= 0)) {
            wl_resource_post_error(resource->handle, error_bad_value,
                                   "destination %dx%d is not a size", width, height);
            return;
        }
        QWaylandSurfacePrivate::get(m_surface)->pending.destinationSize =
                unset ? QSize() : QSize(width, height);
    }

private:
    bool surfaceOr(Resource *resource)
    {
        if (m_surface)
            return true;
        wl_resource_post_error(resource->handle, error_no_surface,
                               "the viewport's surface was destroyed");
        return false;
    }

    QPointer<QWaylandSurface> m_surface;
    QSet<QWaylandSurface *> *m_taken;
};
} // namespace

class Viewporter::Global : public QtWaylandServer::wp_viewporter
{
public:
    explicit Global(wl_display *display)
        : QtWaylandServer::wp_viewporter(display, 1)
    {
    }

protected:
    void wp_viewporter_destroy(Resource *resource) override
    {
        // The viewports stay.
        wl_resource_destroy(resource->handle);
    }

    void wp_viewporter_get_viewport(Resource *resource, uint32_t id,
                                    wl_resource *surfaceResource) override
    {
        auto *surface = QWaylandSurface::fromResource(surfaceResource);
        if (!surface || m_taken.contains(surface)) {
            wl_resource_post_error(resource->handle, error_viewport_exists,
                                   "the surface already has a viewport");
            return;
        }
        new Viewport(surface, &m_taken, resource->client(), id);
    }

private:
    /// The surfaces with a viewport.
    QSet<QWaylandSurface *> m_taken;
};

Viewporter::Viewporter(QWaylandCompositor *compositor)
    : QObject(compositor)
    , m_global(std::make_unique<Global>(compositor->display()))
{
    // A Qt Quick compositor comes with Qt's viewporter, which it owns and
    // deletes itself, so it can't be deleted here (that crashed when the
    // window closed), and its global can't be reached to remove it.
    // Clients would use that one, the later global, so the display hides
    // every viewporter global but this one from them. Qt sets no filter
    // of its own. The display goes before this object does, so the filter
    // never outlives what it points to.
    wl_display_set_global_filter(
            compositor->display(),
            [](const wl_client *, const wl_global *global, void *ours) {
                return qstrcmp(wl_global_get_interface(global)->name, "wp_viewporter") != 0
                        || wl_global_get_user_data(global) == ours;
            },
            static_cast<QtWaylandServer::wp_viewporter *>(m_global.get()));
    qCDebug(lc) << "Qt's viewporter hidden from clients";
}

Viewporter::~Viewporter() = default;
