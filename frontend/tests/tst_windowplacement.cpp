#include "windowplacement.h"

#include <QSize>
#include <QTest>

using namespace Qt::StringLiterals;
using Kind = WindowPlacement::Kind;

class TestWindowPlacement : public QObject
{
    Q_OBJECT

private slots:
    void desktopsAreToldApart()
    {
        // A tiling desktop's own variable decides, whatever the name.
        QCOMPARE(WindowPlacement::kindOf(u"Hyprland"_s, true, false, false, false), Kind::Hyprland);
        QCOMPARE(WindowPlacement::kindOf(u"GNOME"_s, true, false, false, false), Kind::Hyprland);
        QCOMPARE(WindowPlacement::kindOf(QString(), false, true, false, false), Kind::Sway);
        QCOMPARE(WindowPlacement::kindOf(QString(), false, false, true, false), Kind::I3);
        QCOMPARE(WindowPlacement::kindOf(QString(), false, false, false, true), Kind::Niri);
        QCOMPARE(WindowPlacement::kindOf(u"sway"_s, false, false, false, false), Kind::Sway);
        // The stacking ones, by any of their names.
        for (const QString &name :
             { u"GNOME"_s, u"KDE"_s, u"X-Cinnamon"_s, u"Budgie:GNOME"_s, u"XFCE"_s, u"MATE"_s,
               u"LXQt"_s, u"Deepin"_s, u"Cutefish"_s, u"COSMIC"_s, u"Enlightenment"_s,
               u"labwc:wlroots"_s, u"ubuntu:GNOME"_s })
            QCOMPARE(WindowPlacement::kindOf(name, false, false, false, false), Kind::Stacking);
        // Tiling ones nobody can ask, and no desktop at all.
        for (const QString &name :
             { u"river"_s, u"bspwm"_s, u"awesome"_s, u"qtile"_s, u"xmonad"_s, QString() })
            QCOMPARE(WindowPlacement::kindOf(name, false, false, false, false), Kind::Unknown);
        QVERIFY(WindowPlacement::questionFor(Kind::Stacking).isEmpty());
        QCOMPARE(WindowPlacement::questionFor(Kind::Hyprland).first(), u"hyprctl"_s);
    }

    void hyprlandSaysByProcess()
    {
        const QByteArray clients = R"([
            {"address": "0x1", "pid": 10, "floating": false, "fullscreen": 0},
            {"address": "0x2", "pid": 20, "floating": true, "fullscreen": 0},
            {"address": "0x3", "pid": 30, "floating": true, "fullscreen": 2},
            {"address": "0x4", "pid": 40}])";
        QCOMPARE(WindowPlacement::floatingIn(Kind::Hyprland, clients, 10, 0), 0);
        QCOMPARE(WindowPlacement::floatingIn(Kind::Hyprland, clients, 20, 0), 1);
        // Fullscreen isn't floating.
        QCOMPARE(WindowPlacement::floatingIn(Kind::Hyprland, clients, 30, 0), 0);
        // Not said, not there, not JSON.
        QCOMPARE(WindowPlacement::floatingIn(Kind::Hyprland, clients, 40, 0), -1);
        QCOMPARE(WindowPlacement::floatingIn(Kind::Hyprland, clients, 50, 0), -1);
        QCOMPARE(WindowPlacement::floatingIn(Kind::Hyprland, "junk", 10, 0), -1);
        QCOMPARE(WindowPlacement::floatingIn(Kind::Unknown, clients, 20, 0), -1);
    }

    void hyprlandResizesTheOneWindowItNames()
    {
        const QByteArray clients = R"([
            {"address": "0x1", "pid": 10, "floating": false},
            {"address": "0x55728dcca820", "pid": 20, "floating": true},
            {"address": "0x3, exec x", "pid": 30, "floating": true}])";
        QCOMPARE(WindowPlacement::addressIn(clients, 20), u"0x55728dcca820"_s);
        QCOMPARE(WindowPlacement::addressIn(clients, 50), QString());
        // Only an address goes into a command.
        QCOMPARE(WindowPlacement::addressIn(clients, 30), QString());
        QCOMPARE(WindowPlacement::addressIn("junk", 20), QString());

        const QByteArray placed = R"([
            {"address": "0x2", "pid": 20, "at": [2853, -30], "size": [1516, 875]},
            {"address": "0x4", "pid": 40}])";
        QCOMPARE(WindowPlacement::cornerIn(placed, 20), QPoint(2853, -30));
        QVERIFY(!WindowPlacement::cornerIn(placed, 40));
        QVERIFY(!WindowPlacement::cornerIn(placed, 50));

        // Hyprland resizes around the middle: the corner is put back.
        const QList<QStringList> commands = WindowPlacement::resizeFor(
                Kind::Hyprland, u"0x55728dcca820"_s, QSize(1296, 760), QPoint(2853, -30));
        QCOMPARE(commands.size(), 2);
        // 0.57's Lua dispatchers first, then the ones before.
        QCOMPARE(commands.at(0),
                 QStringList({ u"hyprctl"_s, u"--batch"_s,
                               u"dispatch hl.dsp.window.resize({x=1296,y=760,"
                               "window=\"address:0x55728dcca820\"}) ; "
                               "dispatch hl.dsp.window.move({x=2853,y=-30,relative=false,"
                               "window=\"address:0x55728dcca820\"})"_s }));
        QCOMPARE(commands.at(1),
                 QStringList({ u"hyprctl"_s, u"--batch"_s,
                               u"dispatch resizewindowpixel exact 1296 760,address:0x55728dcca820"
                               " ; dispatch movewindowpixel exact 2853 -30,"
                               "address:0x55728dcca820"_s }));
        // Never without a window named, and elsewhere the window resizes itself.
        const QSize size(1296, 760);
        QVERIFY(WindowPlacement::resizeFor(Kind::Hyprland, QString(), size, { }).isEmpty());
        QVERIFY(WindowPlacement::resizeFor(Kind::Hyprland, u"0x1"_s, QSize(), { }).isEmpty());
        QVERIFY(WindowPlacement::resizeFor(Kind::Sway, u"0x1"_s, size, { }).isEmpty());
        QVERIFY(WindowPlacement::resizeFor(Kind::Stacking, u"0x1"_s, size, { }).isEmpty());
    }

    void niriSaysByProcess()
    {
        const QByteArray windows = R"([{"id": 1, "pid": 10, "is_floating": false},
                                       {"id": 2, "pid": 20, "is_floating": true}])";
        QCOMPARE(WindowPlacement::floatingIn(Kind::Niri, windows, 10, 0), 0);
        QCOMPARE(WindowPlacement::floatingIn(Kind::Niri, windows, 20, 0), 1);
        QCOMPARE(WindowPlacement::floatingIn(Kind::Niri, windows, 30, 0), -1);
    }

    void swayAndI3SayByTheirTree()
    {
        // sway names the process, i3 the X11 window; a floating window
        // hangs under floating_nodes.
        const QByteArray tree = R"({"type": "root", "nodes": [{"type": "output", "nodes": [
            {"type": "workspace",
             "nodes": [{"type": "con", "pid": 10, "window": 100, "nodes": []}],
             "floating_nodes": [{"type": "floating_con", "pid": 20, "nodes": []},
                                {"type": "floating_con", "nodes": [
                                    {"type": "con", "window": 300, "nodes": []}]}]}]}]})";
        QCOMPARE(WindowPlacement::floatingIn(Kind::Sway, tree, 10, 0), 0);
        QCOMPARE(WindowPlacement::floatingIn(Kind::Sway, tree, 20, 0), 1);
        QCOMPARE(WindowPlacement::floatingIn(Kind::I3, tree, 0, 100), 0);
        QCOMPARE(WindowPlacement::floatingIn(Kind::I3, tree, 0, 300), 1);
        QCOMPARE(WindowPlacement::floatingIn(Kind::Sway, tree, 99, 0), -1);
        QCOMPARE(WindowPlacement::floatingIn(Kind::Sway, "[]", 10, 0), -1);
    }
};

QTEST_GUILESS_MAIN(TestWindowPlacement)
#include "tst_windowplacement.moc"
