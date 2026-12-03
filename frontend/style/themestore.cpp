#include "themestore.h"

#include <QCoreApplication>
#include <QDir>
#include <QEvent>
#include <QFile>
#include <QFileInfo>
#include <QGuiApplication>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLoggingCategory>
#include <QRegularExpression>
#include <QSet>
#include <QStandardPaths>

#include <cmath>

using namespace Qt::StringLiterals;

namespace {

Q_LOGGING_CATEGORY(lc, "zxplayer.theme")

/// A role worked out from two others when a file leaves it out: `from`
/// with `share` of `toward` mixed in.
struct Derived
{
    QLatin1StringView role;
    QLatin1StringView from;
    QLatin1StringView toward;
    qreal share;
};
const Derived kDerived[] = {
    { "controlHover"_L1, "control"_L1, "text"_L1, 0.10 },
    { "controlDown"_L1, "control"_L1, "text"_L1, 0.20 },
    { "outlineStrong"_L1, "outline"_L1, "text"_L1, 0.12 },
};

/// "#rrggbb", and nothing else: no names, no alpha.
bool hexColor(const QString &text, QColor *color)
{
    static const QRegularExpression hex(u"^#[0-9a-fA-F]{6}$"_s);
    if (!hex.match(text).hasMatch())
        return false;
    *color = QColor::fromString(text);
    return color->isValid();
}

bool isDark(const QColor &window)
{
    return window.lightnessF() < 0.5;
}

/// The states' colors where a source has none: Catppuccin's, Mocha's on a
/// dark window and Latte's on a light one.
void stateColors(ThemeData *theme)
{
    theme->colors[u"danger"_s] = QColor(theme->dark ? 0xf38ba8 : 0xd20f39);
    theme->colors[u"warning"_s] = QColor(theme->dark ? 0xf9e2af : 0xdf8e1d);
    theme->colors[u"info"_s] = QColor(theme->dark ? 0x89b4fa : 0x1e66f5);
}

QVariantMap listed(const ThemeData &theme, const QString &kind)
{
    const QColor accent = theme.accents.isEmpty() ? QColor() : theme.accents.constFirst().second;
    return {
        { u"id"_s, theme.id },
        { u"name"_s, theme.name },
        { u"dark"_s, theme.dark },
        { u"kind"_s, kind },
        { u"swatch"_s,
          QVariantList { theme.colors.value(u"window"_s), theme.colors.value(u"card"_s),
                         theme.colors.value(u"text"_s), accent } },
    };
}

} // namespace

ThemeStore::ThemeStore(QObject *parent)
    : QObject(parent)
    , m_customDirectory(
              QDir(QStandardPaths::writableLocation(QStandardPaths::GenericConfigLocation))
                      .filePath(u"zx-player/themes"_s))
{
    QString state = qEnvironmentVariable("XDG_STATE_HOME");
    if (state.isEmpty())
        state = QDir::home().filePath(u".local/state"_s);
    m_caelestiaFile = QDir(state).filePath(u"caelestia/scheme.json"_s);

    connect(&m_watcher, &QFileSystemWatcher::directoryChanged, this, &ThemeStore::reload);
    connect(&m_watcher, &QFileSystemWatcher::fileChanged, this, &ThemeStore::reload);
    loadBuiltins();
    if (qobject_cast<QGuiApplication *>(QCoreApplication::instance())) {
        m_system = fromPalette(QGuiApplication::palette());
        QCoreApplication::instance()->installEventFilter(this);
    } else {
        m_system = fromPalette(QPalette());
    }
    reload();
}

QString ThemeStore::defaultTheme()
{
    return u"catppuccin-mocha"_s;
}

QStringList ThemeStore::roles()
{
    return {
        u"window"_s,      u"page"_s,       u"card"_s,          u"control"_s, u"controlHover"_s,
        u"controlDown"_s, u"outline"_s,    u"outlineStrong"_s, u"text"_s,    u"subtext"_s,
        u"faint"_s,       u"accentText"_s, u"danger"_s,        u"warning"_s, u"info"_s,
    };
}

QStringList ThemeStore::requiredRoles()
{
    QStringList required = roles();
    for (const Derived &derived : kDerived)
        required.removeAll(derived.role);
    return required;
}

qreal ThemeStore::contrast(const QColor &a, const QColor &b)
{
    const auto luminance = [](const QColor &color) {
        const auto channel = [](qreal v) {
            return v <= 0.03928 ? v / 12.92 : std::pow((v + 0.055) / 1.055, 2.4);
        };
        return 0.2126 * channel(color.redF()) + 0.7152 * channel(color.greenF())
                + 0.0722 * channel(color.blueF());
    };
    const qreal la = luminance(a);
    const qreal lb = luminance(b);
    return (qMax(la, lb) + 0.05) / (qMin(la, lb) + 0.05);
}

QColor ThemeStore::mix(const QColor &a, const QColor &b, qreal t)
{
    t = qBound(0.0, t, 1.0);
    return QColor::fromRgbF(a.redF() + (b.redF() - a.redF()) * t,
                            a.greenF() + (b.greenF() - a.greenF()) * t,
                            a.blueF() + (b.blueF() - a.blueF()) * t);
}

bool ThemeStore::parse(const QByteArray &json, const QString &id,
                       const QHash<QString, ThemeData> &bases, ThemeData *theme, QString *why)
{
    QJsonParseError error;
    const QJsonDocument document = QJsonDocument::fromJson(json, &error);
    if (!document.isObject()) {
        *why = error.error != QJsonParseError::NoError ? error.errorString()
                                                       : u"it isn't a JSON object"_s;
        return false;
    }
    const QJsonObject root = document.object();
    static const QStringList known { u"name"_s,    u"dark"_s,  u"extends"_s, u"colors"_s,
                                     u"accents"_s, u"radii"_s, u"font"_s };
    for (auto it = root.begin(); it != root.end(); ++it) {
        if (!known.contains(it.key())) {
            *why = u"\"%1\" isn't something a theme has"_s.arg(it.key());
            return false;
        }
    }

    ThemeData out;
    const bool extends = root.contains("extends"_L1);
    if (extends) {
        const QString base = root.value("extends"_L1).toString();
        if (!bases.contains(base)) {
            *why = u"it extends \"%1\", which isn't a built-in theme"_s.arg(base);
            return false;
        }
        out = bases.value(base);
    }
    out.id = id;
    out.name = root.value("name"_L1).toString().trimmed();
    if (out.name.isEmpty() || out.name.size() > 60) {
        *why = u"it has no name, or one over 60 characters"_s;
        return false;
    }

    QSet<QString> given;
    QColor accent;
    if (root.contains("colors"_L1) && !root.value("colors"_L1).isObject()) {
        *why = u"\"colors\" isn't an object"_s;
        return false;
    }
    const QJsonObject colors = root.value("colors"_L1).toObject();
    const QStringList roleNames = roles();
    for (auto it = colors.begin(); it != colors.end(); ++it) {
        QColor color;
        if (!hexColor(it.value().toString(), &color)) {
            *why = u"the color \"%1\" isn't written as #rrggbb"_s.arg(it.key());
            return false;
        }
        if (it.key() == "accent"_L1) {
            accent = color;
        } else if (roleNames.contains(it.key())) {
            out.colors[it.key()] = color;
            given.insert(it.key());
        } else {
            *why = u"\"%1\" isn't a color a theme has"_s.arg(it.key());
            return false;
        }
    }
    for (const QString &role : requiredRoles()) {
        if (!out.colors.contains(role)) {
            *why = u"the color \"%1\" is missing"_s.arg(role);
            return false;
        }
    }
    for (const Derived &derived : kDerived) {
        const bool stale = given.contains(derived.from) || given.contains(derived.toward);
        if (!given.contains(derived.role) && (stale || !out.colors.contains(derived.role))) {
            out.colors[derived.role] = mix(out.colors.value(derived.from),
                                           out.colors.value(derived.toward), derived.share);
        }
    }

    if (root.contains("accents"_L1)) {
        const QJsonArray accents = root.value("accents"_L1).toArray();
        if (accents.isEmpty() || accents.size() > 16 || accent.isValid()) {
            *why = accent.isValid() ? u"it has both an \"accent\" color and \"accents\""_s
                                    : u"\"accents\" isn't a list of 1 to 16"_s;
            return false;
        }
        out.accents.clear();
        QSet<QString> names;
        for (const QJsonValue &value : accents) {
            const QJsonObject object = value.toObject();
            const QString name = object.value("name"_L1).toString().trimmed();
            QColor color;
            if (name.isEmpty() || name.size() > 30 || names.contains(name)
                || !hexColor(object.value("color"_L1).toString(), &color)) {
                *why = u"an accent has no name of its own, or no #rrggbb color"_s;
                return false;
            }
            names.insert(name);
            out.accents.append({ name, color });
        }
    } else if (accent.isValid()) {
        out.accents = { { u"Accent"_s, accent } };
    }
    if (out.accents.isEmpty()) {
        *why = u"it has no accent"_s;
        return false;
    }

    if (root.contains("dark"_L1)) {
        if (!root.value("dark"_L1).isBool()) {
            *why = u"\"dark\" isn't true or false"_s;
            return false;
        }
        out.dark = root.value("dark"_L1).toBool();
    } else if (!extends || given.contains(u"window"_s)) {
        out.dark = isDark(out.colors.value(u"window"_s));
    }

    if (root.contains("radii"_L1)) {
        const QJsonObject radii = root.value("radii"_L1).toObject();
        if (!root.value("radii"_L1).isObject()) {
            *why = u"\"radii\" isn't an object"_s;
            return false;
        }
        for (auto it = radii.begin(); it != radii.end(); ++it) {
            const double radius = it.value().toDouble(-1);
            int *target = it.key() == "control"_L1 ? &out.radiusControl
                    : it.key() == "card"_L1        ? &out.radiusCard
                    : it.key() == "page"_L1        ? &out.radiusPage
                                                   : nullptr;
            if (!target || !it.value().isDouble() || radius < 0 || radius > 32
                || radius != int(radius)) {
                *why = u"the radius \"%1\" isn't control, card or page with a whole number "
                       "from 0 to 32"_s.arg(it.key());
                return false;
            }
            *target = int(radius);
        }
    }

    if (root.contains("font"_L1)) {
        out.font = root.value("font"_L1).toString().trimmed();
        if (!root.value("font"_L1).isString() || out.font.size() > 100) {
            *why = u"\"font\" isn't a font's name"_s;
            return false;
        }
    }
    *theme = out;
    return true;
}

ThemeData ThemeStore::fromPalette(const QPalette &palette)
{
    ThemeData theme;
    theme.id = u"system"_s;
    theme.name = u"System"_s;
    const QColor window = palette.color(QPalette::Window);
    const QColor text = palette.color(QPalette::WindowText);
    const QColor control = palette.color(QPalette::Button);
    theme.dark = isDark(window);
    theme.colors = {
        { u"window"_s, window },
        { u"page"_s, palette.color(QPalette::Base) },
        { u"card"_s, palette.color(QPalette::AlternateBase) },
        { u"control"_s, control },
        { u"outline"_s, mix(window, text, 0.15) },
        { u"text"_s, text },
        { u"subtext"_s, mix(text, window, 0.3) },
        { u"faint"_s, mix(text, window, 0.55) },
        { u"accentText"_s, palette.color(QPalette::HighlightedText) },
    };
    stateColors(&theme);
    for (const Derived &derived : kDerived) {
        theme.colors[derived.role] = mix(theme.colors.value(derived.from),
                                         theme.colors.value(derived.toward), derived.share);
    }
    theme.accents = { { u"System"_s, palette.color(QPalette::Accent) } };
    return theme;
}

bool ThemeStore::fromCaelestia(const QByteArray &json, ThemeData *theme, QString *why)
{
    QJsonParseError error;
    const QJsonDocument document = QJsonDocument::fromJson(json, &error);
    const QJsonObject colours = document.object().value("colours"_L1).toObject();
    if (colours.isEmpty()) {
        *why = error.error != QJsonParseError::NoError ? error.errorString()
                                                       : u"it has no \"colours\""_s;
        return false;
    }
    // Material 3's roles, as hex without the "#".
    QString missing;
    const auto colour = [&](QLatin1StringView role) {
        QString text = colours.value(role).toString();
        if (!text.startsWith(u'#'))
            text.prepend(u'#');
        QColor color;
        if (!hexColor(text, &color) && missing.isEmpty())
            missing = role;
        return color;
    };
    ThemeData out;
    out.id = u"caelestia"_s;
    out.name = u"Caelestia"_s;
    out.colors = {
        { u"window"_s, colour("surface"_L1) },
        { u"page"_s, colour("surfaceContainerLow"_L1) },
        { u"card"_s, colour("surfaceContainer"_L1) },
        { u"control"_s, colour("surfaceContainerHigh"_L1) },
        { u"controlHover"_s, colour("surfaceContainerHighest"_L1) },
        { u"controlDown"_s, colour("surfaceBright"_L1) },
        { u"outline"_s, colour("outlineVariant"_L1) },
        { u"outlineStrong"_s, colour("outline"_L1) },
        { u"text"_s, colour("onSurface"_L1) },
        { u"subtext"_s, colour("onSurfaceVariant"_L1) },
        { u"faint"_s, colour("outline"_L1) },
        { u"accentText"_s, colour("onPrimary"_L1) },
    };
    out.accents = {
        { u"Primary"_s, colour("primary"_L1) },
        { u"Secondary"_s, colour("secondary"_L1) },
        { u"Tertiary"_s, colour("tertiary"_L1) },
    };
    const QColor danger = colour("error"_L1);
    if (!missing.isEmpty()) {
        *why = u"its colour \"%1\" is missing or isn't hex"_s.arg(missing);
        return false;
    }
    const QString mode = document.object().value("mode"_L1).toString();
    out.dark = mode.isEmpty() ? isDark(out.colors.value(u"window"_s)) : mode != "light"_L1;
    stateColors(&out);
    out.colors[u"danger"_s] = danger;
    out.colors[u"info"_s] = out.accents.at(2).second;
    *theme = out;
    return true;
}

void ThemeStore::loadBuiltins()
{
    const QDir dir(u":/themes"_s);
    for (const QString &entry : dir.entryList({ u"*.json"_s }, QDir::Files, QDir::Name)) {
        QFile file(dir.filePath(entry));
        if (!file.open(QIODevice::ReadOnly))
            continue;
        const QString id = QFileInfo(entry).completeBaseName();
        ThemeData theme;
        QString why;
        if (!parse(file.readAll(), id, { }, &theme, &why)) {
            qCWarning(lc).noquote() << "the built-in theme" << id << "is left out:" << why;
            continue;
        }
        m_builtins.insert(id, theme);
        m_builtinOrder << id;
    }
    // The default first, the rest by their file names.
    if (m_builtinOrder.removeAll(defaultTheme()) > 0)
        m_builtinOrder.prepend(defaultTheme());
}

void ThemeStore::reload()
{
    m_custom.clear();
    m_problems.clear();
    const QDir dir(m_customDirectory);
    if (dir.exists()) {
        for (const QString &entry : dir.entryList({ u"*.json"_s }, QDir::Files, QDir::Name)) {
            QFile file(dir.filePath(entry));
            // A theme is a few hundred bytes: anything large isn't one.
            if (!file.open(QIODevice::ReadOnly) || file.size() > 64 * 1024) {
                m_problems << u"%1: it can't be read, or is over 64 kB"_s.arg(entry);
                continue;
            }
            ThemeData theme;
            QString why;
            if (parse(file.readAll(), u"custom:"_s + QFileInfo(entry).completeBaseName(),
                      m_builtins, &theme, &why)) {
                m_custom << theme;
            } else {
                m_problems << u"%1: %2"_s.arg(entry, why);
            }
        }
    }

    m_hasCaelestia = false;
    QFile scheme(m_caelestiaFile);
    if (scheme.open(QIODevice::ReadOnly) && scheme.size() <= 64 * 1024) {
        QString why;
        m_hasCaelestia = fromCaelestia(scheme.readAll(), &m_caelestia, &why);
        if (!m_hasCaelestia)
            qCWarning(lc).noquote() << m_caelestiaFile << "is left out:" << why;
    }

    // Watch what was read, and where a file may yet appear: a replaced
    // file drops out of the watcher, and a directory tells of new ones.
    const QStringList watched = m_watcher.files() + m_watcher.directories();
    if (!watched.isEmpty())
        m_watcher.removePaths(watched);
    QStringList watch;
    if (dir.exists()) {
        watch << dir.path();
        for (const QString &entry : dir.entryList({ u"*.json"_s }, QDir::Files))
            watch << dir.filePath(entry);
    } else if (QFileInfo(m_customDirectory).dir().exists()) {
        watch << QFileInfo(m_customDirectory).dir().path();
    }
    const QFileInfo schemeInfo(m_caelestiaFile);
    if (schemeInfo.dir().exists())
        watch << schemeInfo.dir().path();
    if (schemeInfo.exists())
        watch << schemeInfo.filePath();
    if (!watch.isEmpty())
        m_watcher.addPaths(watch);

    emit themesChanged();
    resolve();
}

void ThemeStore::resolve()
{
    ThemeData chosen = m_builtins.value(defaultTheme());
    if (m_builtins.contains(m_theme)) {
        chosen = m_builtins.value(m_theme);
    } else if (m_theme == "system"_L1) {
        chosen = m_system;
    } else if (m_theme == "caelestia"_L1 && m_hasCaelestia) {
        chosen = m_caelestia;
    } else {
        for (const ThemeData &custom : std::as_const(m_custom)) {
            if (custom.id == m_theme)
                chosen = custom;
        }
    }
    m_current = chosen;
    m_currentAccent.clear();
    m_accent = QColor();
    for (const auto &[name, color] : std::as_const(m_current.accents)) {
        if (name == m_accentName || m_currentAccent.isEmpty()) {
            m_currentAccent = name;
            m_accent = color;
        }
        if (name == m_accentName)
            break;
    }
    // One text color can't read on every accent: where the theme's doesn't
    // (a yellow in a light theme), the first that does of the theme's
    // text, its window, white and black.
    m_accentText = m_current.colors.value(u"accentText"_s);
    if (contrast(m_accentText, m_accent) < 3.0) {
        const QColor others[] = { m_current.colors.value(u"text"_s),
                                  m_current.colors.value(u"window"_s), QColor(Qt::white),
                                  QColor(Qt::black) };
        for (const QColor &other : others) {
            if (contrast(other, m_accent) >= 3.0) {
                m_accentText = other;
                break;
            }
        }
    }
    emit changed();
}

void ThemeStore::setTheme(const QString &theme)
{
    if (m_theme == theme)
        return;
    m_theme = theme;
    emit themeChanged();
    resolve();
}

void ThemeStore::setAccentName(const QString &name)
{
    if (m_accentName == name)
        return;
    m_accentName = name;
    emit accentNameChanged();
    resolve();
}

void ThemeStore::setCustomDirectory(const QString &directory)
{
    if (m_customDirectory == directory)
        return;
    m_customDirectory = directory;
    emit customDirectoryChanged();
    reload();
}

bool ThemeStore::makeCustomDirectory()
{
    return QDir().mkpath(m_customDirectory);
}

void ThemeStore::setCaelestiaFile(const QString &file)
{
    if (m_caelestiaFile == file)
        return;
    m_caelestiaFile = file;
    emit caelestiaFileChanged();
    reload();
}

QVariantList ThemeStore::themes() const
{
    QVariantList list;
    for (const QString &id : m_builtinOrder)
        list << listed(m_builtins.value(id), u"builtin"_s);
    list << listed(m_system, u"system"_s);
    if (m_hasCaelestia)
        list << listed(m_caelestia, u"caelestia"_s);
    for (const ThemeData &custom : m_custom)
        list << listed(custom, u"custom"_s);
    return list;
}

QVariantList ThemeStore::accents() const
{
    QVariantList list;
    for (const auto &[name, color] : m_current.accents)
        list << QVariantMap { { u"name"_s, name }, { u"color"_s, color } };
    return list;
}

QColor ThemeStore::accentHover() const
{
    return mix(m_accent, m_current.dark ? QColor(Qt::white) : QColor(Qt::black), 0.2);
}

bool ThemeStore::eventFilter(QObject *watched, QEvent *event)
{
    if (event->type() == QEvent::ApplicationPaletteChange
        && watched == QCoreApplication::instance()) {
        m_system = fromPalette(QGuiApplication::palette());
        emit themesChanged();
        if (m_current.id == "system"_L1)
            resolve();
    }
    return QObject::eventFilter(watched, event);
}
