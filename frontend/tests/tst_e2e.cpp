#include "desktopstyle.h"

#include <QApplication>
#include <QQmlContext>
#include <QQmlEngine>
#include <QQuickStyle>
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
        // The window in the style the app gives it (src/main.cpp).
        const QString style =
                desktopstyle::quickStyle(qEnvironmentVariable("QT_QUICK_CONTROLS_STYLE"),
                                         QQuickStyle::name(), engine->importPathList());
        if (!style.isEmpty())
            QQuickStyle::setStyle(style);

        auto *context = engine->rootContext();
        context->setContextProperty(u"e2eApk"_s, qEnvironmentVariable("ZX_E2E_APK"));
        context->setContextProperty(u"e2ePackage"_s,
                                    qEnvironmentVariable("ZX_E2E_PACKAGE", u"org.fdroid.fdroid"_s));
    }
};

int main(int argc, char **argv)
{
    // A QApplication, like the app's, for its style (src/desktopstyle.h).
    QApplication app(argc, argv);
    QTEST_SET_MAIN_SOURCE_PATH
    Setup setup;
    return quick_test_main_with_setup(argc, argv, "zxplayer_e2e", QUICK_TEST_SOURCE_DIR, &setup);
}

#include "tst_e2e.moc"
