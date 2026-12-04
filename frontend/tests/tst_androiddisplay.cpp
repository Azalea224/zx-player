#include "androiddisplay.h"

#include <QDir>
#include <QImage>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

using namespace Qt::StringLiterals;

namespace {

/// Stands in for QQuickItemGrabResult: its image.
class FakeGrab : public QObject
{
    Q_OBJECT
    Q_PROPERTY(QImage image READ image CONSTANT)

public:
    explicit FakeGrab(QImage image)
        : m_image(std::move(image))
    {
    }
    QImage image() const { return m_image; }

private:
    QImage m_image;
};

} // namespace

class TestAndroidDisplay : public QObject
{
    Q_OBJECT

private slots:
    void theRefreshRateIsTheMonitorsUpToTheCap()
    {
        // In mHz, as a Wayland output mode has it.
        QCOMPARE(AndroidDisplay::refreshFor(60, 0), 60'000);
        QCOMPARE(AndroidDisplay::refreshFor(143.98, 0), 143'980);
        QCOMPARE(AndroidDisplay::refreshFor(144, 90), 90'000);
        QCOMPARE(AndroidDisplay::refreshFor(144, 30), 30'000);
        // A cap above the monitor's rate changes nothing.
        QCOMPARE(AndroidDisplay::refreshFor(60, 120), 60'000);
        // A monitor that tells no rate.
        QCOMPARE(AndroidDisplay::refreshFor(0, 0), 60'000);
        QCOMPARE(AndroidDisplay::refreshFor(-1, 30), 30'000);

        AndroidDisplay display;
        QCOMPARE(display.fpsCap(), 0);
        QCOMPARE(display.refreshRate(), 60.0);
        QSignalSpy changed(&display, &AndroidDisplay::fpsCapChanged);
        display.setFpsCap(30);
        display.setFpsCap(30);
        display.setFpsCap(-5);
        QCOMPARE(changed.size(), 2);
        QCOMPARE(display.fpsCap(), 0);
        // With no output, as here, the next boot's rate is the cap's or 60.
        display.setFpsCap(30);
        display.fixScreenSize(QSize(1280, 720));
        QCOMPARE(display.refreshRate(), 30.0);
    }

    void theRenderSizeIsTheStagesOrSmaller()
    {
        const QSize stage(1872, 1040);
        QCOMPARE(AndroidDisplay::renderSize(stage, QString()), stage);
        QCOMPARE(AndroidDisplay::renderSize(stage, u"window"_s), stage);
        QCOMPARE(AndroidDisplay::renderSize(stage, u"junk"_s), stage);
        QCOMPARE(AndroidDisplay::renderSize(stage, u"75"_s), QSize(1404, 780));
        QCOMPARE(AndroidDisplay::renderSize(stage, u"50"_s), QSize(936, 520));
        // A fixed height keeps the stage's shape.
        QCOMPARE(AndroidDisplay::renderSize(stage, u"720"_s), QSize(1296, 720));
        QCOMPARE(AndroidDisplay::renderSize(stage, u"1080"_s), QSize(1944, 1080));
        QCOMPARE(AndroidDisplay::renderSize(QSize(1000, 2000), u"1440"_s), QSize(720, 1440));
        QCOMPARE(AndroidDisplay::renderSize(QSize(), u"720"_s), QSize());
        QCOMPARE(AndroidDisplay::renderSize(QSize(0, 500), u"50"_s), QSize(0, 500));

        // One shape whatever the stage's: the largest 16:9 that fits,
        // shares of that, and the fixed heights exactly.
        QCOMPARE(AndroidDisplay::renderSize(stage, QString(), u"16:9"_s), QSize(1848, 1040));
        QCOMPARE(AndroidDisplay::renderSize(QSize(1000, 2000), QString(), u"16:9"_s),
                 QSize(1000, 562));
        QCOMPARE(AndroidDisplay::renderSize(stage, u"50"_s, u"16:9"_s), QSize(924, 520));
        QCOMPARE(AndroidDisplay::renderSize(stage, u"1080"_s, u"16:9"_s), QSize(1920, 1080));
        QCOMPARE(AndroidDisplay::renderSize(QSize(1000, 2000), u"720"_s, u"16:9"_s),
                 QSize(1280, 720));
        QCOMPARE(AndroidDisplay::renderSize(stage, u"1080"_s, u"window"_s), QSize(1944, 1080));
        QCOMPARE(AndroidDisplay::renderSize(stage, u"900"_s, u"16:9"_s), QSize(1600, 900));
        QCOMPARE(AndroidDisplay::renderSize(stage, u"2160"_s, u"16:9"_s), QSize(3840, 2160));
        // And whatever the window becomes: nothing for a resize to change.
        QCOMPARE(AndroidDisplay::renderSize(QSize(640, 400), u"1440"_s, u"16:9"_s),
                 QSize(2560, 1440));
        QCOMPARE(AndroidDisplay::renderSize(QSize(), QString(), u"16:9"_s), QSize());

        // Fixing the screen still evens it and keeps it at least 640×360.
        AndroidDisplay display;
        display.fixScreenSize(AndroidDisplay::renderSize(QSize(1000, 500), u"50"_s));
        QCOMPARE(display.screenSize(), QSize(640, 360));
    }

    void theScreenIsFixedOncePerBoot()
    {
        AndroidDisplay display;
        QCOMPARE(display.screenSize(), QSize(1280, 720));
        QVERIFY(!display.screenFixed());
        QSignalSpy changed(&display, &AndroidDisplay::screenSizeChanged);

        // Even sizes, as the window's stage was when Android started.
        display.fixScreenSize(QSize(1601, 899));
        QCOMPARE(display.screenSize(), QSize(1600, 898));
        QVERIFY(display.screenFixed());
        // Fixed until Android stops.
        display.fixScreenSize(QSize(1920, 1080));
        QCOMPARE(display.screenSize(), QSize(1600, 898));
        QCOMPARE(changed.count(), 1);

        display.releaseScreenSize();
        QVERIFY(!display.screenFixed());
        // At least 640×360, even for a tiny window.
        display.fixScreenSize(QSize(300, 200));
        QCOMPARE(display.screenSize(), QSize(640, 360));
    }

    void theScreenFollowsAResizeWhileAndroidRuns()
    {
        AndroidDisplay display;
        QSignalSpy changed(&display, &AndroidDisplay::screenSizeChanged);

        // Not before Android's first window: that one fixes the size.
        QVERIFY(!display.resizeScreen(QSize(1920, 1080)));
        QCOMPARE(display.screenSize(), QSize(1280, 720));
        QCOMPARE(changed.count(), 0);

        display.fixScreenSize(QSize(1280, 720));
        QCOMPARE(changed.count(), 1);
        QVERIFY(display.resizeScreen(QSize(1921, 1081)));
        QCOMPARE(display.screenSize(), QSize(1920, 1080));
        QCOMPARE(changed.count(), 2);
        // The same size again needs no configure.
        QVERIFY(!display.resizeScreen(QSize(1920, 1080)));
        QVERIFY(!display.resizeScreen(QSize(1921, 1081)));
        QCOMPARE(changed.count(), 2);
        QVERIFY(display.resizeScreen(QSize(100, 100)));
        QCOMPARE(display.screenSize(), QSize(640, 360));

        display.releaseScreenSize();
        QVERIFY(!display.resizeScreen(QSize(1920, 1080)));
        QCOMPARE(display.screenSize(), QSize(640, 360));
    }

    void takesDmabufsWhenTheWindowDrawsWithOpenGL()
    {
        QCOMPARE(AndroidDisplay::bufferIntegration({ }, true, { }, { }), "linux-dmabuf-v1"_ba);
        QCOMPARE(AndroidDisplay::bufferIntegration(u"rhi"_s, true, { }, { }), "linux-dmabuf-v1"_ba);
        // With another API or the software backend nothing would import
        // them: Qt's own choice.
        QCOMPARE(AndroidDisplay::bufferIntegration({ }, false, { }, { }), QByteArray());
        QCOMPARE(AndroidDisplay::bufferIntegration(u"software"_s, true, { }, { }), QByteArray());
        // A choice made in the environment stays.
        QCOMPARE(AndroidDisplay::bufferIntegration({ }, true, "wayland-egl"_ba, { }), QByteArray());
        QCOMPARE(AndroidDisplay::bufferIntegration({ }, true, { }, "wayland-egl"_ba), QByteArray());
    }

    void readsTheSceneGraphBackendAsQtQuickWill()
    {
        const QStringList plain { u"zx-player"_s };
        QCOMPARE(AndroidDisplay::sceneGraphBackend(plain, { }, { }), QString());
        QCOMPARE(AndroidDisplay::sceneGraphBackend(plain, { }, u"software"_s), u"software"_s);
        QCOMPARE(AndroidDisplay::sceneGraphBackend(plain, u"openvg"_s, u"software"_s), u"openvg"_s);
        const QStringList device { u"zx-player"_s, u"--device=rhi"_s };
        QCOMPARE(AndroidDisplay::sceneGraphBackend(device, u"openvg"_s, u"software"_s), u"rhi"_s);
    }

    void onlyTheQtBuiltWithMatches()
    {
        QVERIFY(AndroidDisplay::qtMatches(u"6.10.1"_s, u"6.10.1"_s));
        // A patch release too: the private API has no promise at all.
        QVERIFY(!AndroidDisplay::qtMatches(u"6.10.1"_s, u"6.10.2"_s));
        QVERIFY(!AndroidDisplay::qtMatches(u"6.10.1"_s, u"6.11.0"_s));
        QVERIFY(!AndroidDisplay::qtMatches(u"6.10.1"_s, u"6.10"_s));
        QVERIFY(!AndroidDisplay::qtMatches(u"6.10.1"_s, { }));

        // The tests run with the Qt they were built with.
        const AndroidDisplay display;
        QCOMPARE(display.qtBuiltWith(), QStringLiteral(QT_VERSION_STR));
        QCOMPARE(display.qtRunning(), QString::fromLatin1(qVersion()));
        QVERIFY(!display.qtMismatch());
    }

    void appNamesBecomeFileNames()
    {
        QCOMPARE(AndroidDisplay::fileNameOf(u"Clash of Clans"_s), u"Clash-of-Clans"_s);
        QCOMPARE(AndroidDisplay::fileNameOf(u"F-Droid"_s), u"F-Droid"_s);
        QCOMPARE(AndroidDisplay::fileNameOf(u"../etc/passwd"_s), u"etcpasswd"_s);
        QCOMPARE(AndroidDisplay::fileNameOf(u"  "_s), u"android"_s);
    }

    void savesScreenshotsInItsDirectory()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        AndroidDisplay display;
        display.setScreenshotDir(dir.filePath(u"shots"_s));
        QSignalSpy saved(&display, &AndroidDisplay::screenshotSaved);
        QSignalSpy failed(&display, &AndroidDisplay::screenshotFailed);

        QImage image(64, 36, QImage::Format_RGB32);
        image.fill(Qt::darkCyan);
        FakeGrab grab(image);
        display.saveScreenshot(&grab, u"Clock"_s);
        QCOMPARE(saved.count(), 1);
        const QString path = saved.at(0).at(0).toString();
        QVERIFY(path.startsWith(dir.filePath(u"shots/Clock-"_s)));
        QVERIFY(path.endsWith(u".png"_s));
        QCOMPARE(QImage(path).size(), QSize(64, 36));

        FakeGrab empty { QImage() };
        display.saveScreenshot(&empty, u"Clock"_s);
        display.saveScreenshot(nullptr, u"Clock"_s);
        QCOMPARE(failed.count(), 2);
    }
};

QTEST_GUILESS_MAIN(TestAndroidDisplay)
#include "tst_androiddisplay.moc"
