#include <QQmlContext>
#include <QQmlEngine>
#include <QtQml/QQmlExtensionPlugin>
#include <QtQuickTest>

#include <cstdlib>

using namespace Qt::StringLiterals;

Q_IMPORT_QML_PLUGIN(ZxPlayer_CorePlugin)

// The window end to end, against the real daemon on the session bus (e2e/,
// docs/frontend.md). It starts Android, opens an app window, and uninstalls
// and reinstalls an app, so it runs only with ZX_E2E=1. ZX_E2E_APK names the
// APK to reinstall, ZX_E2E_PACKAGE its package (default: org.fdroid.fdroid).
class Setup : public QObject
{
    Q_OBJECT

public slots:
    void applicationAvailable()
    {
        if (qEnvironmentVariable("ZX_E2E") != "1"_L1
            || qEnvironmentVariable("ZX_E2E_APK").isEmpty()) {
            qCritical("tst_e2e drives the real daemon and Android: set ZX_E2E=1, and ZX_E2E_APK "
                      "to an APK of the app it uninstalls and reinstalls");
            std::exit(1);
        }
    }

    void qmlEngineAvailable(QQmlEngine *engine)
    {
        auto *context = engine->rootContext();
        context->setContextProperty(u"e2eApk"_s, qEnvironmentVariable("ZX_E2E_APK"));
        context->setContextProperty(u"e2ePackage"_s,
                                    qEnvironmentVariable("ZX_E2E_PACKAGE", u"org.fdroid.fdroid"_s));
    }
};

QUICK_TEST_MAIN_WITH_SETUP(zxplayer_e2e, Setup)
#include "tst_e2e.moc"
