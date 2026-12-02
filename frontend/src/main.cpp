#include "androiddisplay.h"
#include "desktopstyle.h"

#include <QApplication>
#include <QCoreApplication>
#include <QFont>
#include <QGuiApplication>
#include <QIcon>
#include <QQmlApplicationEngine>
#include <QQuickStyle>
#include <QQuickWindow>
#include <QSGRendererInterface>
#include <QtQml/QQmlExtensionPlugin>

Q_IMPORT_QML_PLUGIN(ZxPlayer_CorePlugin)
Q_IMPORT_QML_PLUGIN(ZxPlayer_StylePlugin)

int main(int argc, char *argv[])
{
    // A QApplication, not a QGuiApplication, so that a widget-drawn style
    // from the environment (org.kde.desktop) still works (desktopstyle.h).
    QApplication app(argc, argv);
    QGuiApplication::setApplicationName(QStringLiteral("zx-player"));
    // The Wayland app id, and the name of the desktop file (docs/frontend.md).
    QGuiApplication::setDesktopFileName(QStringLiteral("io.github.Azalea224.ZxPlayer"));
    // Compositors on Wayland mostly take the icon from the desktop file; this
    // one is for the others, and for runs from the build directory.
    QGuiApplication::setWindowIcon(
            QIcon(QStringLiteral(":/icons/io.github.Azalea224.ZxPlayer.svg")));
    QFont font = QGuiApplication::font();
    font.setFamilies(desktopstyle::fontFamilies(font.family()));
    QGuiApplication::setFont(font);
    // The icon-only buttons need an icon theme with the desktop's symbolic
    // icons, which Qt learns from the platform theme. Without one, look
    // for an installed theme.
    const QString power = QStringLiteral("system-shutdown-symbolic");
    if (!QIcon::hasThemeIcon(power)) {
        const QString theme = desktopstyle::iconTheme(power, desktopstyle::iconThemeCandidates(),
                                                      QIcon::themeSearchPaths());
        if (!theme.isEmpty())
            QIcon::setThemeName(theme);
    }

    // Android's GPU buffers (dmabufs) reach the window only through Qt's
    // linux-dmabuf integration, chosen before the compositor starts
    // (docs/frontend.md, "GPU buffers").
    const QString backend = AndroidDisplay::sceneGraphBackend(
            QCoreApplication::arguments(), qEnvironmentVariable("QMLSCENE_DEVICE"),
            qEnvironmentVariable("QT_QUICK_BACKEND"));
    const QByteArray integration = AndroidDisplay::bufferIntegration(
            backend, QQuickWindow::graphicsApi() == QSGRendererInterface::OpenGL,
            qgetenv("QT_WAYLAND_HARDWARE_INTEGRATION"),
            qgetenv("QT_WAYLAND_CLIENT_BUFFER_INTEGRATION"));
    if (!integration.isEmpty())
        qputenv("QT_WAYLAND_HARDWARE_INTEGRATION", integration);

    QQmlApplicationEngine engine;
    // The window's own style, set before any QML imports Qt Quick Controls.
    const QString style = desktopstyle::quickStyle(qEnvironmentVariable("QT_QUICK_CONTROLS_STYLE"));
    if (!style.isEmpty())
        QQuickStyle::setStyle(style);

    QObject::connect(
            &engine, &QQmlApplicationEngine::objectCreationFailed, &app,
            [] { QCoreApplication::exit(1); }, Qt::QueuedConnection);
    engine.loadFromModule("ZxPlayer", "Main");
    return app.exec();
}
