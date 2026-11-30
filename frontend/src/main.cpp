#include <QCoreApplication>
#include <QGuiApplication>
#include <QQmlApplicationEngine>
#include <QtQml/QQmlExtensionPlugin>

Q_IMPORT_QML_PLUGIN(ZxPlayer_CorePlugin)

int main(int argc, char *argv[])
{
    QGuiApplication app(argc, argv);
    QGuiApplication::setApplicationName(QStringLiteral("zx-player"));
    // The Wayland app id, and the name of the desktop file (docs/frontend.md).
    QGuiApplication::setDesktopFileName(QStringLiteral("io.github.Azalea224.ZxPlayer"));

    QQmlApplicationEngine engine;
    QObject::connect(
            &engine, &QQmlApplicationEngine::objectCreationFailed, &app,
            [] { QCoreApplication::exit(1); }, Qt::QueuedConnection);
    engine.loadFromModule("ZxPlayer", "Main");
    return app.exec();
}
