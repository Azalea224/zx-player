#pragma once

#include <QByteArray>
#include <QObject>
#include <QPoint>
#include <QPointer>
#include <QSize>
#include <QString>
#include <QStringList>
#include <QWindow>
#include <QtQml/qqmlregistration.h>

#include <optional>

/// Whether the desktop lets the window choose its own size: whether it
/// floats (docs/frontend.md, "A floating window fits Android's screen").
/// A tiled window's size is the desktop's, and one that resized itself
/// there would sit wrongly in its tile, so the window only fits itself to
/// Android's screen where this says it floats. No desktop tells a window
/// so the same way: the ways are a table by desktop (`kindOf`), going by
/// what Arch's installer offers. Only Hyprland's has been seen working.
class WindowPlacement : public QObject
{
    Q_OBJECT
    QML_ELEMENT

    Q_PROPERTY(QWindow *target READ window WRITE setWindow NOTIFY windowChanged)

public:
    /// How a desktop is asked.
    enum class Kind {
        /// Nobody to ask, or a tiling one without a way to: never floating.
        Unknown,
        /// Windows float unless maximized, fullscreen or snapped to an
        /// edge, which the window is told itself: GNOME, KDE Plasma,
        /// Cinnamon, Budgie, Xfce, MATE, LXQt, Deepin, Cutefish,
        /// Enlightenment, COSMIC, labwc.
        Stacking,
        /// `hyprctl clients -j`.
        Hyprland,
        /// `swaymsg -t get_tree -r`.
        Sway,
        /// `i3-msg -t get_tree`.
        I3,
        /// `niri msg --json windows`.
        Niri,
    };
    Q_ENUM(Kind)

    explicit WindowPlacement(QObject *parent = nullptr);

    QWindow *window() const { return m_window; }
    void setWindow(QWindow *window);

    /// The desktop, from `XDG_CURRENT_DESKTOP` (`desktop`, its names apart
    /// by colons) and which of the tiling ones' own variables are set:
    /// `HYPRLAND_INSTANCE_SIGNATURE`, `SWAYSOCK`, `I3SOCK`, `NIRI_SOCKET`.
    /// River, bspwm, awesome, Qtile and xmonad are Unknown: they tile, and
    /// have no question a window's process can ask about itself.
    static Kind kindOf(const QString &desktop, bool hyprland, bool sway, bool i3, bool niri);
    /// The command that asks a desktop of `kind`, its program first, or
    /// empty for one that isn't asked that way.
    static QStringList questionFor(Kind kind);
    /// What `answer`, the command's output, says of the window of process
    /// `pid` (or, for i3, whose X11 window is `windowId`): 1 for floating,
    /// 0 for tiled, -1 if it isn't there or the answer can't be read.
    static int floatingIn(Kind kind, const QByteArray &answer, qint64 pid, quint64 windowId);

    /// Hyprland's name for the window of process `pid` in `answer`, its
    /// `hyprctl clients -j`: "0x…", or empty.
    static QString addressIn(const QByteArray &answer, qint64 pid);
    /// Where Hyprland has that window's top left corner, in its own
    /// coordinates, or nothing.
    static std::optional<QPoint> cornerIn(const QByteArray &answer, qint64 pid);
    /// The commands that have a desktop of `kind` give the window it
    /// calls `address` the size `size` with its top left corner staying
    /// at `corner`, the one to try first first, each with its program
    /// first. Empty where the window resizes itself. Hyprland leaves a
    /// floating window at the size it gave it whatever the window asks
    /// for, so it is asked itself, and only ever for the one window
    /// named: first as its Lua configuration has dispatchers (0.57), then
    /// as the releases before had. It resizes around the window's middle,
    /// hence the move that follows.
    static QList<QStringList> resizeFor(Kind kind, const QString &address, const QSize &size,
                                        const QPoint &corner);

    /// Ask the desktop. `answered` follows, with false wherever the window
    /// may not float, or it can't be told.
    Q_INVOKABLE void ask();
    /// Give the window `size`, after an `answered(true)`: by itself, or
    /// through the desktop where it only listens to that. `refused`
    /// follows if the desktop's tool wouldn't.
    Q_INVOKABLE void resize(const QSize &size);

signals:
    void windowChanged();
    void answered(bool floating);
    void refused();

private:
    /// Stacking: the window's own state, and on Wayland no edge it is
    /// snapped to.
    bool floatsByItsState() const;

    /// The desktop this process runs on.
    static Kind kind();
    void tryResize(QList<QStringList> commands);

    QPointer<QWindow> m_window;
    /// Hyprland's name for the window, from its last answer.
    QString m_address;
    /// And where it had the window's top left corner.
    QPoint m_corner;
    bool m_asking = false;
};
