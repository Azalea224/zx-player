#include "qtglobals.h"

#include <QByteArray>
#include <QList>

#include <wayland-server-core.h>

namespace {

struct Ours
{
    QByteArray interface;
    void *userData;
};

QList<Ours> &ours()
{
    static QList<Ours> list;
    return list;
}

bool shown(const wl_client *, const wl_global *global, void *)
{
    const char *name = wl_global_get_interface(global)->name;
    bool replaced = false;
    for (const Ours &o : std::as_const(ours())) {
        if (o.interface != name)
            continue;
        if (wl_global_get_user_data(global) == o.userData)
            return true;
        replaced = true;
    }
    return !replaced;
}

} // namespace

void QtGlobals::showOnlyOurs(wl_display *display, const char *interface, void *userData)
{
    ours().append({ interface, userData });
    // Qt sets no filter of its own.
    wl_display_set_global_filter(display, shown, nullptr);
}

void QtGlobals::forget(void *userData)
{
    ours().removeIf([userData](const Ours &o) { return o.userData == userData; });
}
