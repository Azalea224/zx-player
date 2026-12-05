#include "api.h"
#include "mockdaemon.h"

#include <QCoreApplication>
#include <QDBusConnection>
#include <QDBusConnectionInterface>
#include <QDir>
#include <QFileInfo>

using namespace Qt::StringLiterals;

// A stand-in zx-playerd for looking at the frontend without Waydroid
// (docs/frontend.md): Android running and ready, rendering in software as on
// the development machine, and one launcher app per PNG in the directory
// given, named after it (e.g. <waydroid_data>/icons). Only on a private bus
// (tests/session.conf), never where the real daemon is.
//
// Two environment variables, for a look at what needs more: the
// capabilities in ZX_FAKE_CAPABILITIES are added to its own (e.g. `adb`),
// and ZX_FAKE_DISPLAY is the Wayland socket its Android says it draws on.
// With the window's own (`zx-player-<the window's pid>`, so the window is
// started first), Android is "in the window", and any Wayland client
// started on that socket is an Android app with a tab.
int main(int argc, char *argv[])
{
    QCoreApplication app(argc, argv);
    auto *bus = QDBusConnection::sessionBus().interface();
    if (!bus || bus->activatableServiceNames().value().contains(api::service())
        || bus->isServiceRegistered(api::service()).value()) {
        qCritical("zx-fake-daemon: the real daemon lives on this bus; run me on a private one "
                  "(dbus-run-session --config-file=tests/session.conf)");
        return 1;
    }

    QList<QVariantMap> apps;
    if (argc > 1) {
        const QDir dir(QString::fromLocal8Bit(argv[1]));
        for (const QFileInfo &file : dir.entryInfoList({ u"*.png"_s }, QDir::Files)) {
            const QString package = file.completeBaseName();
            QString name = package.section(u'.', -1);
            name[0] = name[0].toUpper();
            apps << QVariantMap {
                { u"package"_s, package },
                { u"name"_s, name },
                { u"categories"_s, QStringList() },
                { u"launchable"_s, true },
                { u"icon"_s, file.absoluteFilePath() },
            };
        }
    }
    MockDaemon daemon;
    QStringList capabilities { u"launch"_s, u"install"_s, u"remove"_s,    u"cached-list"_s,
                               u"tuning"_s, u"stores"_s,  u"background"_s };
    capabilities += qEnvironmentVariable("ZX_FAKE_CAPABILITIES").split(u',', Qt::SkipEmptyParts);
    daemon.set({ { u"State"_s, u"running"_s },
                 { u"Ready"_s, true },
                 { u"Gpu"_s, u"software"_s },
                 { u"Display"_s, qEnvironmentVariable("ZX_FAKE_DISPLAY") },
                 { u"Capabilities"_s, capabilities } });
    // As on an image without Google apps: stores to add, none installed.
    const auto store = [](const QString &id, const QString &name, const QString &summary,
                          const QString &source) {
        return QVariantMap {
            { u"id"_s, id },
            { u"name"_s, name },
            { u"package"_s, u"store."_s + id },
            { u"summary"_s, summary },
            { u"source"_s, source },
            { u"installed"_s, false },
            { u"reason"_s, QString() },
            { u"job"_s, QString() },
        };
    };
    daemon.setStores({
            store(u"fdroid"_s, u"F-Droid"_s, u"Free and open source apps"_s, u"f-droid.org"_s),
            store(u"aurora"_s, u"Aurora Store"_s, u"Google Play's apps, without a Google account"_s,
                  u"auroraoss.com"_s),
            store(u"obtainium"_s, u"Obtainium"_s,
                  u"Apps straight from their projects' release pages"_s,
                  u"github.com/ImranR98/Obtainium"_s),
    });
    daemon.script(u"InstallStore"_s, { .delayMs = 3000 });
    daemon.setTuning(
            { { u"supported"_s, true },
              { u"reason"_s, QString() },
              { u"density"_s, QVariant::fromValue(240U) },
              { u"device"_s, QString() },
              { u"devices"_s, QStringList { u"pixel-7-pro"_s, u"rog-phone-7"_s } },
              { u"device_names"_s, QStringList { u"Google Pixel 7 Pro"_s, u"ASUS ROG Phone 7"_s } },
              { u"reconnect"_s, false },
              { u"reconnect_known"_s, true },
              { u"busy"_s, false } });
    daemon.setApps(apps);
    daemon.setCachedApps(apps);
    if (!daemon.up()) {
        qCritical("zx-fake-daemon: could not take the bus name");
        return 1;
    }
    return app.exec();
}
