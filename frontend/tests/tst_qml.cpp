#include <QApplication>
#include <QtQml/QQmlExtensionPlugin>
#include <QtQuickTest>

Q_IMPORT_QML_PLUGIN(ZxPlayer_CorePlugin)
Q_IMPORT_QML_PLUGIN(ZxPlayer_StylePlugin)

// Runs the tst_*.qml files in tests/qml (QUICK_TEST_SOURCE_DIR). In a
// QApplication, like the app (src/main.cpp), so that the views can also run
// with KDE's org.kde.desktop style, which needs one (tst_qml_desktop_style).
int main(int argc, char **argv)
{
    QApplication app(argc, argv);
    QTEST_SET_MAIN_SOURCE_PATH
    return quick_test_main(argc, argv, "zxplayer", QUICK_TEST_SOURCE_DIR);
}
