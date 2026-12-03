#pragma once

#include <QColor>
#include <QFileSystemWatcher>
#include <QHash>
#include <QList>
#include <QObject>
#include <QPalette>
#include <QString>
#include <QStringList>
#include <QVariantList>
#include <QtQml/qqmlregistration.h>

/// One theme, with every role resolved.
struct ThemeData
{
    QString id;
    QString name;
    bool dark = true;
    /// The roles in `ThemeStore::roles()`, all of them, without the accent.
    QHash<QString, QColor> colors;
    /// The accents to choose from, the first the theme's own choice.
    QList<QPair<QString, QColor>> accents;
    int radiusControl = 10;
    int radiusCard = 14;
    int radiusPage = 18;
    /// A font family to prefer, or empty.
    QString font;
};

/// The window's themes (docs/themes.md): the ones inside the binary
/// (`:/themes`, style/themes in the source), the user's own files, one
/// that follows Qt's palette (so qt6ct's and qtengine's colors), and one
/// that follows Caelestia's scheme. `Theme.qml` reads its roles from here.
///
/// A theme is a JSON file of zx-player's own roles, never QML or CSS:
///
///     { "name": "…", "dark": true, "extends": "catppuccin-mocha",
///       "colors": { "window": "#11111b", … },
///       "accents": [ { "name": "Green", "color": "#a6e3a1" }, … ],
///       "radii": { "control": 10, "card": 14, "page": 18 },
///       "font": "…" }
///
/// A file that isn't right is left out, and `problems` says why.
class ThemeStore : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    QML_SINGLETON

    /// The theme asked for, by id: a built-in's file name, `custom:<file
    /// name>`, `system` or `caelestia`. Empty, or one that isn't there:
    /// the default, Catppuccin Mocha.
    Q_PROPERTY(QString theme READ theme WRITE setTheme NOTIFY themeChanged)
    /// The accent asked for, by its name in the theme; empty or unknown:
    /// the theme's own.
    Q_PROPERTY(QString accentName READ accentName WRITE setAccentName NOTIFY accentNameChanged)
    /// Where the user's themes are: `~/.config/zx-player/themes`.
    Q_PROPERTY(QString customDirectory READ customDirectory WRITE setCustomDirectory NOTIFY
                       customDirectoryChanged)
    /// Caelestia's scheme: `$XDG_STATE_HOME/caelestia/scheme.json`.
    Q_PROPERTY(QString caelestiaFile READ caelestiaFile WRITE setCaelestiaFile NOTIFY
                       caelestiaFileChanged)
    /// Every theme there is: objects with `id`, `name`, `dark`, `kind`
    /// (`builtin`, `custom`, `system` or `caelestia`) and `swatch` (its
    /// window, card, text and accent colors).
    Q_PROPERTY(QVariantList themes READ themes NOTIFY themesChanged)
    /// The user's files that were refused, each "<file>: <why>".
    Q_PROPERTY(QStringList problems READ problems NOTIFY themesChanged)
    /// The theme in use, and its accents: objects with `name` and `color`.
    Q_PROPERTY(QString current READ current NOTIFY changed)
    Q_PROPERTY(QVariantList accents READ accents NOTIFY changed)
    Q_PROPERTY(QString currentAccent READ currentAccent NOTIFY changed)
    Q_PROPERTY(bool dark READ dark NOTIFY changed)

    // The roles (docs/themes.md), from the back to the front.
    Q_PROPERTY(QColor window READ window NOTIFY changed)
    Q_PROPERTY(QColor page READ page NOTIFY changed)
    Q_PROPERTY(QColor card READ card NOTIFY changed)
    Q_PROPERTY(QColor control READ control NOTIFY changed)
    Q_PROPERTY(QColor controlHover READ controlHover NOTIFY changed)
    Q_PROPERTY(QColor controlDown READ controlDown NOTIFY changed)
    Q_PROPERTY(QColor outline READ outline NOTIFY changed)
    Q_PROPERTY(QColor outlineStrong READ outlineStrong NOTIFY changed)
    Q_PROPERTY(QColor text READ text NOTIFY changed)
    Q_PROPERTY(QColor subtext READ subtext NOTIFY changed)
    Q_PROPERTY(QColor faint READ faint NOTIFY changed)
    Q_PROPERTY(QColor accent READ accent NOTIFY changed)
    Q_PROPERTY(QColor accentHover READ accentHover NOTIFY changed)
    Q_PROPERTY(QColor accentText READ accentText NOTIFY changed)
    Q_PROPERTY(QColor danger READ danger NOTIFY changed)
    Q_PROPERTY(QColor warning READ warning NOTIFY changed)
    Q_PROPERTY(QColor info READ info NOTIFY changed)
    Q_PROPERTY(int radiusControl READ radiusControl NOTIFY changed)
    Q_PROPERTY(int radiusCard READ radiusCard NOTIFY changed)
    Q_PROPERTY(int radiusPage READ radiusPage NOTIFY changed)
    /// The theme's font family, or empty for the window's own.
    Q_PROPERTY(QString font READ font NOTIFY changed)

public:
    explicit ThemeStore(QObject *parent = nullptr);

    QString theme() const { return m_theme; }
    void setTheme(const QString &theme);
    QString accentName() const { return m_accentName; }
    void setAccentName(const QString &name);
    QString customDirectory() const { return m_customDirectory; }
    void setCustomDirectory(const QString &directory);
    QString caelestiaFile() const { return m_caelestiaFile; }
    void setCaelestiaFile(const QString &file);

    QVariantList themes() const;
    QStringList problems() const { return m_problems; }
    QString current() const { return m_current.id; }
    QVariantList accents() const;
    QString currentAccent() const { return m_currentAccent; }
    bool dark() const { return m_current.dark; }

    QColor window() const { return role("window"); }
    QColor page() const { return role("page"); }
    QColor card() const { return role("card"); }
    QColor control() const { return role("control"); }
    QColor controlHover() const { return role("controlHover"); }
    QColor controlDown() const { return role("controlDown"); }
    QColor outline() const { return role("outline"); }
    QColor outlineStrong() const { return role("outlineStrong"); }
    QColor text() const { return role("text"); }
    QColor subtext() const { return role("subtext"); }
    QColor faint() const { return role("faint"); }
    QColor accent() const { return m_accent; }
    QColor accentHover() const;
    QColor accentText() const { return m_accentText; }
    QColor danger() const { return role("danger"); }
    QColor warning() const { return role("warning"); }
    QColor info() const { return role("info"); }
    int radiusControl() const { return m_current.radiusControl; }
    int radiusCard() const { return m_current.radiusCard; }
    int radiusPage() const { return m_current.radiusPage; }
    QString font() const { return m_current.font; }

    /// Make the user's themes' directory if it isn't there, for a file
    /// manager to open. False if that failed.
    Q_INVOKABLE bool makeCustomDirectory();

    /// The default theme's id.
    static QString defaultTheme();
    /// The color roles a theme has, without the accent; the ones a file
    /// must give unless it extends a theme; and the ones worked out from
    /// those when a file leaves them out.
    static QStringList roles();
    static QStringList requiredRoles();
    /// A theme from a file's contents, with the id `id`. `bases` are the
    /// themes an "extends" may name: the built-in ones. Otherwise false,
    /// and why.
    static bool parse(const QByteArray &json, const QString &id,
                      const QHash<QString, ThemeData> &bases, ThemeData *theme, QString *why);
    /// The theme of a Qt palette: the desktop's, as qt6ct or qtengine set
    /// it.
    static ThemeData fromPalette(const QPalette &palette);
    /// The theme of Caelestia's scheme file. Otherwise false, and why.
    static bool fromCaelestia(const QByteArray &json, ThemeData *theme, QString *why);
    /// How well `a` reads on `b`: WCAG's contrast ratio, 1 to 21.
    static qreal contrast(const QColor &a, const QColor &b);
    /// `a` with `t` of `b` mixed in, 0 to 1.
    static QColor mix(const QColor &a, const QColor &b, qreal t);

signals:
    void themeChanged();
    void accentNameChanged();
    void customDirectoryChanged();
    void caelestiaFileChanged();
    void themesChanged();
    /// The theme in use, or any of its values, changed.
    void changed();

protected:
    bool eventFilter(QObject *watched, QEvent *event) override;

private:
    QColor role(const char *name) const { return m_current.colors.value(QLatin1StringView(name)); }
    /// Read the built-in themes, once.
    void loadBuiltins();
    /// Read the user's themes and Caelestia's scheme again, and watch them.
    void reload();
    /// Work out the theme in use from what is asked for and what is there.
    void resolve();

    QString m_theme;
    QString m_accentName;
    QString m_customDirectory;
    QString m_caelestiaFile;
    QHash<QString, ThemeData> m_builtins;
    QStringList m_builtinOrder;
    QList<ThemeData> m_custom;
    bool m_hasCaelestia = false;
    ThemeData m_caelestia;
    ThemeData m_system;
    QStringList m_problems;
    ThemeData m_current;
    QString m_currentAccent;
    QColor m_accent;
    /// The theme's text for the accent, or one that reads on this accent.
    QColor m_accentText;
    QFileSystemWatcher m_watcher;
};
