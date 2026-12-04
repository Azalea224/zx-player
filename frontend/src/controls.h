#pragma once

#include <QAbstractListModel>
#include <QJsonObject>
#include <QList>
#include <QPointF>
#include <QString>
#include <QtQml/qqmlregistration.h>

/// One control of an app's button mapping (docs/frontend.md, F8): keys that
/// become touches on Android's screen. Places are fractions of the screen,
/// so a profile fits any screen size, together with the screen's shape
/// they were set on, so it fits another shape too (`on`).
struct Control
{
    enum class Type {
        /// A finger on `at` while the key is held.
        Tap,
        /// Four keys move a finger out from `at`, `radius` far: up, left,
        /// down, right, diagonals included.
        DPad,
        /// The key drags a finger from `at` to `to` in `duration` ms.
        Swipe,
        /// Taps on `at`, `rate` a second, while the key is held.
        Repeat,
    };

    Type type = Type::Tap;
    QPointF at { 0.5, 0.5 };
    /// Swipe: where the finger ends.
    QPointF to { 0.5, 0.3 };
    /// D-pad: how far the finger goes, as a fraction of the screen's height,
    /// so that the pad is round on any screen.
    qreal radius = 0.12;
    /// Qt keys (`Qt::Key`), 0 for none yet: one, or the D-pad's up, left,
    /// down and right.
    QList<int> keys;
    int duration = 200;
    int rate = 10;
    /// The shape of the screen `at` and `to` were set on, its width over
    /// its height, or 0 for not known yet.
    qreal aspect = 0;

    /// How large a game draws its buttons on a screen of shape `aspect`,
    /// in screen heights: games design for 16:9 and scale to the screen's
    /// height, or to its width on a narrower one (measured in Honkai: Star
    /// Rail at 1.65 and 1.74, 2026-12-04; Unity's "expand").
    static qreal unit(qreal aspect);
    /// `point` of a screen of shape `from` on one of shape `to`. Games lay
    /// their buttons out from the screen's edges in that unit: a button in
    /// the right third keeps its distance from the right edge, one in the
    /// left third from the left edge, one in between from the middle, and
    /// the same from the top, the bottom and the middle.
    static QPointF place(const QPointF &point, qreal from, qreal to);
    /// This control on a screen of shape `aspect`: `at` moved by place(),
    /// a D-pad's reach and a swipe's path as large as the game's buttons
    /// are there. As it is where either shape isn't known.
    Control on(qreal aspect) const;

    static QString typeName(Type type);
    /// The type named `name`, or false.
    static bool typeFromName(const QString &name, Type *type);
    /// How many keys a control of `type` has: a D-pad's four, or one.
    static int keyCount(Type type);
    /// A control as a profile's file has it. False for a type nobody knows;
    /// anything else that is missing or out of range becomes what fits.
    static bool fromJson(const QJsonObject &object, Control *control);
    QJsonObject toJson() const;
};

/// An app's button mapping: its controls and two switches, saved in
/// `<directory>/<package>.json` whenever something changes
/// (docs/frontend.md, F8).
class ControlsModel : public QAbstractListModel
{
    Q_OBJECT
    QML_ELEMENT

    /// The app, e.g. `org.example.game`. Setting it loads its profile.
    Q_PROPERTY(QString packageName READ packageName WRITE setPackageName NOTIFY packageNameChanged)
    /// Where profiles are: `$XDG_CONFIG_HOME/zx-player/controls`.
    Q_PROPERTY(QString directory READ directory WRITE setDirectory NOTIFY directoryChanged)
    /// The mouse is a finger (the default), or else a mouse.
    Q_PROPERTY(bool mouseAsFinger READ mouseAsFinger WRITE setMouseAsFinger NOTIFY
                       mouseAsFingerChanged)
    /// The controls show faintly while playing (the default), or not at all.
    Q_PROPERTY(bool shownWhilePlaying READ shownWhilePlaying WRITE setShownWhilePlaying NOTIFY
                       shownWhilePlayingChanged)
    Q_PROPERTY(int count READ count NOTIFY countChanged)
    /// The shape of Android's screen, its width over its height, or 0
    /// while not known. Every place the model gives and takes is on that
    /// screen; controls set on another shape are moved to fit
    /// (Control::on), and ones from before shapes were kept take this one.
    Q_PROPERTY(qreal aspect READ aspect WRITE setAspect NOTIFY aspectChanged)
    /// Why the profile couldn't be read or written, or empty.
    Q_PROPERTY(QString error READ error NOTIFY errorChanged)

public:
    enum Role {
        /// "tap", "dpad", "swipe" or "repeat".
        TypeRole = Qt::UserRole + 1,
        /// Where it is, as "atX" and "atY": "x" and "y" would hide a
        /// delegate's own.
        XRole,
        YRole,
        ToXRole,
        ToYRole,
        RadiusRole,
        /// The Qt keys, as in Control::keys.
        KeysRole,
        /// Their names, empty for none.
        KeyNamesRole,
        DurationRole,
        RateRole,
    };
    Q_ENUM(Role)

    explicit ControlsModel(QObject *parent = nullptr);

    QString packageName() const { return m_packageName; }
    void setPackageName(const QString &packageName);
    QString directory() const { return m_directory; }
    void setDirectory(const QString &directory);
    bool mouseAsFinger() const { return m_mouseAsFinger; }
    void setMouseAsFinger(bool mouseAsFinger);
    bool shownWhilePlaying() const { return m_shownWhilePlaying; }
    void setShownWhilePlaying(bool shown);
    int count() const { return int(m_controls.size()); }
    qreal aspect() const { return m_aspect; }
    void setAspect(qreal aspect);
    QString error() const { return m_error; }

    int rowCount(const QModelIndex &parent = { }) const override;
    QVariant data(const QModelIndex &index, int role = Qt::DisplayRole) const override;
    QHash<int, QByteArray> roleNames() const override;

    /// A new control of `type` at `x`, `y`, with keys to set (a D-pad gets
    /// W, A, S and D); its row, or -1.
    Q_INVOKABLE int add(const QString &type, qreal x, qreal y);
    Q_INVOKABLE void remove(int row);
    /// Moves a control, kept on the screen. A swipe's end moves along.
    Q_INVOKABLE void moveTo(int row, qreal x, qreal y);
    /// Moves a swipe's end, kept on the screen.
    Q_INVOKABLE void moveEndTo(int row, qreal x, qreal y);
    /// A D-pad's radius, between 0.03 and 0.4 of the screen's height.
    Q_INVOKABLE void setRadius(int row, qreal radius);
    /// Key `slot` of a control (0, or a D-pad's 0 to 3) becomes `key`.
    Q_INVOKABLE void setKey(int row, int slot, int key);
    /// Whether some control uses `key`.
    Q_INVOKABLE bool hasKey(int key) const;

    /// A key's name for a control's label: "W", "Space", empty for none.
    Q_INVOKABLE static QString keyName(int key);
    /// Whether `name` is an Android package name, e.g. `org.example.game`.
    static bool isPackageName(const QString &name);
    /// The profile's file for `packageName`, or empty if that isn't a
    /// package name.
    static QString fileFor(const QString &directory, const QString &packageName);

    /// The controls on the screen as it is (aspect).
    QList<Control> controls() const;
    void setControls(const QList<Control> &controls);

signals:
    void packageNameChanged();
    void directoryChanged();
    void mouseAsFingerChanged();
    void shownWhilePlayingChanged();
    void countChanged();
    void aspectChanged();
    void errorChanged();
    /// The controls changed: added, removed, moved or keyed.
    void controlsChanged();

private:
    void load();
    void save();
    void setError(const QString &error);
    void changed(int row, const QList<int> &roles);
    /// Controls without a shape take the screen's: true if any did.
    bool stamp();
    /// The control of `row` as set on the screen as it is, to change there.
    Control &here(int row);

    QString m_packageName;
    QString m_directory;
    bool m_mouseAsFinger = true;
    bool m_shownWhilePlaying = true;
    /// As set, each on the screen of its own `aspect`.
    QList<Control> m_controls;
    qreal m_aspect = 0;
    QString m_error;
    bool m_loading = false;
};
