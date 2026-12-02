#include "androidwindows.h"

#include <QSignalSpy>
#include <QTest>

using namespace Qt::StringLiterals;

namespace {

/// Stands in for QWaylandXdgToplevel: its app id and title.
class FakeToplevel : public QObject
{
    Q_OBJECT
    Q_PROPERTY(QString appId READ appId NOTIFY appIdChanged)
    Q_PROPERTY(QString title READ title NOTIFY titleChanged)

public:
    FakeToplevel(const QString &appId, const QString &title)
        : m_appId(appId)
        , m_title(title)
    {
    }

    QString appId() const { return m_appId; }
    QString title() const { return m_title; }
    void setAppId(const QString &appId)
    {
        m_appId = appId;
        emit appIdChanged();
    }
    void setTitle(const QString &title)
    {
        m_title = title;
        emit titleChanged();
    }

signals:
    void appIdChanged();
    void titleChanged();

private:
    QString m_appId;
    QString m_title;
};

QString role(const AndroidWindows &windows, int row, AndroidWindows::Role role)
{
    return windows.data(windows.index(row), role).toString();
}

} // namespace

class TestAndroidWindows : public QObject
{
    Q_OBJECT

private slots:
    void readsThePackageFromTheAppId()
    {
        QCOMPARE(AndroidWindows::packageFromAppId(u"waydroid.org.fdroid.fdroid"_s),
                 u"org.fdroid.fdroid"_s);
        // Waydroid's own window while Android boots, and odd ones.
        QCOMPARE(AndroidWindows::packageFromAppId(u"Waydroid"_s), QString());
        QCOMPARE(AndroidWindows::packageFromAppId(u"waydroid."_s), QString());
        QCOMPARE(AndroidWindows::packageFromAppId(QString()), QString());
    }

    void addsARowPerToplevel()
    {
        AndroidWindows windows;
        QSignalSpy added(&windows, &AndroidWindows::windowAdded);
        FakeToplevel calculator(u"waydroid.com.android.calculator2"_s, u"Calculator"_s);
        FakeToplevel settings(u"waydroid.com.android.settings"_s, u"Settings"_s);
        QObject shell;

        windows.add(&calculator, &shell);
        windows.add(&settings, nullptr);
        windows.add(&calculator, &shell);
        QCOMPARE(windows.count(), 2);
        QCOMPARE(added.count(), 2);
        QCOMPARE(added.at(1).at(0).toInt(), 1);
        QCOMPARE(role(windows, 0, AndroidWindows::PackageNameRole), u"com.android.calculator2"_s);
        QCOMPARE(role(windows, 0, AndroidWindows::TitleRole), u"Calculator"_s);
        QCOMPARE(
                windows.data(windows.index(0), AndroidWindows::ShellSurfaceRole).value<QObject *>(),
                &shell);
        QCOMPARE(windows.rowOf(u"com.android.settings"_s), 1);
        QCOMPARE(windows.rowOf(u"org.example.none"_s), -1);
        QCOMPARE(windows.rowOf(QString()), -1);
        QCOMPARE(windows.toplevelAt(1), &settings);
        QCOMPARE(windows.toplevelAt(2), nullptr);
    }

    void anOverlayWindowGetsNoRow()
    {
        QVERIFY(AndroidWindows::isOverlay(u"waydroid.GoogleDiscoverWindow#100"_s));
        QVERIFY(!AndroidWindows::isOverlay(u"waydroid.org.example.app"_s));
        QVERIFY(!AndroidWindows::isOverlay(u"Waydroid"_s));
        QVERIFY(!AndroidWindows::isOverlay(QString()));

        AndroidWindows windows;
        FakeToplevel known(u"waydroid.GoogleDiscoverWindow#100"_s, QString());
        windows.add(&known, nullptr);
        QCOMPARE(windows.count(), 0);

        // The app id usually comes after the window.
        FakeToplevel late { QString(), QString() };
        FakeToplevel app(u"waydroid.org.example.app"_s, u"Example"_s);
        windows.add(&late, nullptr);
        windows.add(&app, nullptr);
        QCOMPARE(windows.count(), 2);
        late.setAppId(u"waydroid.GoogleDiscoverWindow#95"_s);
        QCOMPARE(windows.count(), 1);
        QCOMPARE(role(windows, 0, AndroidWindows::PackageNameRole), u"org.example.app"_s);
    }

    void followsTheTitle()
    {
        AndroidWindows windows;
        FakeToplevel app(u"waydroid.org.example.app"_s, QString());
        windows.add(&app, nullptr);
        QSignalSpy changed(&windows, &QAbstractItemModel::dataChanged);

        app.setTitle(u"Example"_s);
        QCOMPARE(changed.count(), 1);
        QCOMPARE(role(windows, 0, AndroidWindows::TitleRole), u"Example"_s);
    }

    void dropsTheRowWhenTheToplevelGoes()
    {
        AndroidWindows windows;
        auto *first = new FakeToplevel(u"waydroid.org.example.a"_s, u"A"_s);
        FakeToplevel second(u"waydroid.org.example.b"_s, u"B"_s);
        windows.add(first, nullptr);
        windows.add(&second, nullptr);
        QSignalSpy count(&windows, &AndroidWindows::countChanged);

        delete first;
        QCOMPARE(windows.count(), 1);
        QCOMPARE(count.count(), 1);
        QCOMPARE(role(windows, 0, AndroidWindows::PackageNameRole), u"org.example.b"_s);

        // An object without the toplevel's properties and signals is a row too.
        QObject plain;
        windows.add(&plain, nullptr);
        QCOMPARE(windows.count(), 2);
        QCOMPARE(role(windows, 1, AndroidWindows::PackageNameRole), QString());
    }
};

QTEST_GUILESS_MAIN(TestAndroidWindows)
#include "tst_androidwindows.moc"
