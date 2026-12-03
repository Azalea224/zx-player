#include "themestore.h"

#include <QDir>
#include <QFile>
#include <QGuiApplication>
#include <QPalette>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

using namespace Qt::StringLiterals;

namespace {

/// A whole theme of its own, as a user would write one.
const QByteArray kWhole = R"j({
    "name": "Mine",
    "colors": {
        "window": "#101010", "page": "#181818", "card": "#202020", "control": "#303030",
        "outline": "#303030", "text": "#f0f0f0", "subtext": "#c0c0c0", "faint": "#808080",
        "accentText": "#101010", "danger": "#ff0000", "warning": "#ffff00", "info": "#0000ff",
        "accent": "#00ff00"
    }
})j";

/// JSON written with ' for its quotes: moc trips over some raw strings.
QByteArray json(const char *text)
{
    return QByteArray(text).replace('\'', '"');
}

void write(const QString &path, const QByteArray &contents)
{
    QFile file(path);
    QVERIFY(file.open(QIODevice::WriteOnly | QIODevice::Truncate));
    file.write(contents);
}

/// A store that reads nothing of the user's own.
struct Fixture
{
    QTemporaryDir dir;
    ThemeStore store;
    Fixture()
    {
        store.setCustomDirectory(dir.filePath(u"themes"_s));
        store.setCaelestiaFile(dir.filePath(u"caelestia/scheme.json"_s));
    }
    QStringList ids() const
    {
        QStringList ids;
        for (const QVariant &theme : store.themes())
            ids << theme.toMap().value(u"id"_s).toString();
        return ids;
    }
};

} // namespace

class TestThemeStore : public QObject
{
    Q_OBJECT

private slots:
    void theDefaultIsMochaAsTheWindowAlwaysWas()
    {
        Fixture f;
        QCOMPARE(f.store.current(), u"catppuccin-mocha"_s);
        QVERIFY(f.store.dark());
        QCOMPARE(f.store.window(), QColor(0x11111b));
        QCOMPARE(f.store.page(), QColor(0x181825));
        QCOMPARE(f.store.card(), QColor(0x1e1e2e));
        QCOMPARE(f.store.control(), QColor(0x313244));
        QCOMPARE(f.store.controlHover(), QColor(0x45475a));
        QCOMPARE(f.store.controlDown(), QColor(0x585b70));
        QCOMPARE(f.store.outline(), QColor(0x313244));
        QCOMPARE(f.store.outlineStrong(), QColor(0x45475a));
        QCOMPARE(f.store.text(), QColor(0xcdd6f4));
        QCOMPARE(f.store.subtext(), QColor(0xa6adc8));
        QCOMPARE(f.store.faint(), QColor(0x6c7086));
        QCOMPARE(f.store.accent(), QColor(0xa6e3a1));
        QCOMPARE(f.store.accentText(), QColor(0x11111b));
        QCOMPARE(qRound(ThemeStore::contrast(Qt::white, Qt::black)), 21);
        QCOMPARE(ThemeStore::contrast(Qt::red, Qt::red), 1.0);
        QCOMPARE(f.store.danger(), QColor(0xf38ba8));
        QCOMPARE(f.store.warning(), QColor(0xf9e2af));
        QCOMPARE(f.store.info(), QColor(0x89b4fa));
        QCOMPARE(f.store.radiusControl(), 10);
        QCOMPARE(f.store.radiusCard(), 14);
        QCOMPARE(f.store.radiusPage(), 18);
        QCOMPARE(f.store.currentAccent(), u"Green"_s);
        // A theme that isn't there is the default too.
        f.store.setTheme(u"no-such-theme"_s);
        QCOMPARE(f.store.current(), u"catppuccin-mocha"_s);
    }

    void everyBuiltInThemeIsWholeAndReadable()
    {
        Fixture f;
        const QStringList ids = f.ids();
        QCOMPARE(ids.first(), u"catppuccin-mocha"_s);
        // Fifteen of ours, and the system's.
        QCOMPARE(ids.size(), 16);
        QVERIFY(ids.contains(u"system"_s));
        QVERIFY(!ids.contains(u"caelestia"_s));
        QVERIFY(f.store.problems().isEmpty());
        for (const QString &id : ids) {
            f.store.setTheme(id);
            QCOMPARE(f.store.current(), id);
            QVERIFY2(!f.store.accents().isEmpty(), qPrintable(id));
            if (id == u"system"_s)
                continue;
            // Text that can be read: on the card, and on every accent.
            const auto contrast = &ThemeStore::contrast;
            QVERIFY2(contrast(f.store.text(), f.store.card()) >= 4.5, qPrintable(id));
            QVERIFY2(contrast(f.store.subtext(), f.store.card()) >= 3.0, qPrintable(id));
            QCOMPARE(f.store.dark(), f.store.window().lightnessF() < 0.5);
            for (const QVariant &accent : f.store.accents()) {
                const QString name = accent.toMap().value(u"name"_s).toString();
                f.store.setAccentName(name);
                QCOMPARE(f.store.currentAccent(), name);
                QVERIFY2(contrast(f.store.accent(), f.store.accentText()) >= 3.0,
                         qPrintable(id + u' ' + name));
            }
            f.store.setAccentName({ });
        }
    }

    void anAccentIsChosenByNameWithTheThemesOwnAsTheFallback()
    {
        Fixture f;
        QSignalSpy changed(&f.store, &ThemeStore::changed);
        f.store.setAccentName(u"Mauve"_s);
        QCOMPARE(changed.size(), 1);
        QCOMPARE(f.store.currentAccent(), u"Mauve"_s);
        QCOMPARE(f.store.accent(), QColor(0xcba6f7));
        QVERIFY(f.store.accentHover().lightnessF() > f.store.accent().lightnessF());
        // Nord has no Mauve: its own first accent.
        f.store.setTheme(u"nord"_s);
        QCOMPARE(f.store.currentAccent(), u"Frost"_s);
        QCOMPARE(f.store.accent(), QColor(0x88c0d0));
        // On a light theme, hovering darkens.
        f.store.setTheme(u"catppuccin-latte"_s);
        QVERIFY(!f.store.dark());
        QVERIFY(f.store.accentHover().lightnessF() < f.store.accent().lightnessF());
    }

    void aWholeThemeOfTheUsersIsRead()
    {
        ThemeData theme;
        QString why;
        QVERIFY2(ThemeStore::parse(kWhole, u"custom:mine"_s, { }, &theme, &why), qPrintable(why));
        QCOMPARE(theme.id, u"custom:mine"_s);
        QCOMPARE(theme.name, u"Mine"_s);
        QVERIFY(theme.dark);
        QCOMPARE(theme.accents.size(), 1);
        QCOMPARE(theme.accents.first().second, QColor(0x00ff00));
        // What it leaves out is worked out from what it gives.
        QCOMPARE(theme.colors.value(u"controlHover"_s),
                 ThemeStore::mix(QColor(0x303030), QColor(0xf0f0f0), 0.10));
        QCOMPARE(theme.colors.value(u"controlDown"_s),
                 ThemeStore::mix(QColor(0x303030), QColor(0xf0f0f0), 0.20));
        QVERIFY(theme.colors.contains(u"outlineStrong"_s));
        QCOMPARE(theme.radiusCard, 14);
    }

    void aThemeMayExtendABuiltInOne()
    {
        Fixture f;
        QDir().mkpath(f.store.customDirectory());
        write(f.store.customDirectory() + u"/pink.json"_s,
              json("{ "
                   "'name': 'Mocha, pink and square', "
                   "'extends': 'catppuccin-mocha', "
                   "'colors': { 'control': '#402040' }, "
                   "'accents': [ { 'name': 'Pink', 'color': '#f5c2e7' }, "
                   "{ 'name': 'Red', 'color': '#f38ba8' } ], "
                   "'radii': { 'control': 0, 'card': 2 }, "
                   "'font': 'Inter' "
                   "}"));
        QTRY_VERIFY(f.ids().contains(u"custom:pink"_s));
        QVERIFY2(f.store.problems().isEmpty(), qPrintable(f.store.problems().join(u'\n')));
        f.store.setTheme(u"custom:pink"_s);
        QCOMPARE(f.store.current(), u"custom:pink"_s);
        QCOMPARE(f.store.window(), QColor(0x11111b));
        QCOMPARE(f.store.control(), QColor(0x402040));
        // Its hover follows the control it changed, not Mocha's.
        QCOMPARE(f.store.controlHover(), ThemeStore::mix(QColor(0x402040), QColor(0xcdd6f4), 0.10));
        QCOMPARE(f.store.outlineStrong(), QColor(0x45475a));
        QCOMPARE(f.store.accent(), QColor(0xf5c2e7));
        QCOMPARE(f.store.accents().size(), 2);
        QCOMPARE(f.store.radiusControl(), 0);
        QCOMPARE(f.store.radiusCard(), 2);
        QCOMPARE(f.store.radiusPage(), 18);
        QCOMPARE(f.store.font(), u"Inter"_s);
    }

    void aWrongThemeIsRefusedAndSaysWhy_data()
    {
        QTest::addColumn<QByteArray>("json");
        QTest::addColumn<QString>("why");
        const auto with = [](const QByteArray &from, const QByteArray &to) {
            QByteArray whole = kWhole;
            Q_ASSERT(whole.contains(from));
            return whole.replace(from, to);
        };
        QTest::newRow("not json") << QByteArray("{") << QString();
        QTest::newRow("a list") << QByteArray("[]") << u"it isn't a JSON object"_s;
        QTest::newRow("no name") << with(R"j("name": "Mine",)j", "")
                                 << u"it has no name, or one over 60 characters"_s;
        QTest::newRow("an unknown key")
                << with(R"j("name": "Mine",)j", R"j("name": "Mine", "qml": "x",)j")
                << u"\"qml\" isn't something a theme has"_s;
        QTest::newRow("a missing color")
                << with(json("'faint': '#808080',"), "") << u"the color \"faint\" is missing"_s;
        QTest::newRow("a color by name")
                << with("#f0f0f0", "white") << u"the color \"text\" isn't written as #rrggbb"_s;
        QTest::newRow("a color with alpha")
                << with("#f0f0f0", "#80f0f0f0") << u"the color \"text\" isn't written as #rrggbb"_s;
        QTest::newRow("an unknown color")
                << with(R"j("faint":)j", json("'shadow': '#000000', 'faint':"))
                << u"\"shadow\" isn't a color a theme has"_s;
        QTest::newRow("no accent") << with(R"j(,
        "accent": "#00ff00")j",
                                           "")
                                   << u"it has no accent"_s;
        QTest::newRow("accent and accents")
                << with(R"j("name": "Mine",)j",
                        json("'name': 'Mine', 'accents': [{'name': 'A', 'color': '#00ff00'}],"))
                << u"it has both an \"accent\" color and \"accents\""_s;
        QTest::newRow("an unknown base")
                << with(R"j("name": "Mine",)j", R"j("name": "Mine", "extends": "custom:other",)j")
                << u"it extends \"custom:other\", which isn't a built-in theme"_s;
        QTest::newRow("a radius out of range")
                << with(R"j("name": "Mine",)j", R"j("name": "Mine", "radii": {"card": 99},)j")
                << QString();
        QTest::newRow("an unknown radius")
                << with(R"j("name": "Mine",)j", R"j("name": "Mine", "radii": {"tile": 4},)j")
                << QString();
        QTest::newRow("dark that isn't a boolean")
                << with(R"j("name": "Mine",)j", R"j("name": "Mine", "dark": "yes",)j")
                << u"\"dark\" isn't true or false"_s;
    }

    void aWrongThemeIsRefusedAndSaysWhy()
    {
        QFETCH(QByteArray, json);
        QFETCH(QString, why);
        ThemeData theme;
        QString said;
        QVERIFY(!ThemeStore::parse(json, u"custom:x"_s, { }, &theme, &said));
        QVERIFY(!said.isEmpty());
        if (!why.isEmpty())
            QCOMPARE(said, why);
    }

    void theUsersThemesAreReloadedAsTheirFilesChange()
    {
        Fixture f;
        QSignalSpy changed(&f.store, &ThemeStore::changed);
        // The directory doesn't exist yet: making it is seen.
        QDir().mkpath(f.store.customDirectory());
        const QString path = f.store.customDirectory() + u"/mine.json"_s;
        write(path, kWhole);
        QTRY_VERIFY(f.ids().contains(u"custom:mine"_s));
        f.store.setTheme(u"custom:mine"_s);
        QCOMPARE(f.store.window(), QColor(0x101010));
        QVERIFY(f.store.dark());

        // Edited while the window is open: the new colors hold at once.
        QByteArray edited = kWhole;
        write(path, edited.replace("#101010", "#fafafa"));
        QTRY_COMPARE(f.store.window(), QColor(0xfafafa));
        QVERIFY(!f.store.dark());

        // Broken while editing: the default, and why, until it is right.
        write(path, "{ \"name\": ");
        QTRY_COMPARE(f.store.problems().size(), 1);
        QVERIFY(f.store.problems().first().startsWith(u"mine.json: "_s));
        QCOMPARE(f.store.current(), u"catppuccin-mocha"_s);
        write(path, kWhole);
        QTRY_COMPARE(f.store.current(), u"custom:mine"_s);
        QVERIFY(f.store.problems().isEmpty());

        // Removed: the default again.
        QVERIFY(QFile::remove(path));
        QTRY_COMPARE(f.store.current(), u"catppuccin-mocha"_s);
        QVERIFY(!f.ids().contains(u"custom:mine"_s));
        QVERIFY(changed.size() >= 4);
    }

    void theSystemThemeIsQtsPalette()
    {
        QPalette palette;
        palette.setColor(QPalette::Window, QColor(0xeeeeee));
        palette.setColor(QPalette::WindowText, QColor(0x111111));
        palette.setColor(QPalette::Base, QColor(0xffffff));
        palette.setColor(QPalette::AlternateBase, QColor(0xf5f5f5));
        palette.setColor(QPalette::Button, QColor(0xdddddd));
        palette.setColor(QPalette::Accent, QColor(0x3366cc));
        palette.setColor(QPalette::HighlightedText, QColor(0xffffff));
        const ThemeData theme = ThemeStore::fromPalette(palette);
        QCOMPARE(theme.id, u"system"_s);
        QVERIFY(!theme.dark);
        QCOMPARE(theme.colors.value(u"window"_s), QColor(0xeeeeee));
        QCOMPARE(theme.colors.value(u"page"_s), QColor(0xffffff));
        QCOMPARE(theme.colors.value(u"card"_s), QColor(0xf5f5f5));
        QCOMPARE(theme.colors.value(u"control"_s), QColor(0xdddddd));
        QCOMPARE(theme.colors.value(u"text"_s), QColor(0x111111));
        QCOMPARE(theme.colors.value(u"accentText"_s), QColor(0xffffff));
        QCOMPARE(theme.accents.first().second, QColor(0x3366cc));
        // The states are chosen for a light window.
        QCOMPARE(theme.colors.value(u"danger"_s), QColor(0xd20f39));
        for (const QString &role : ThemeStore::roles())
            QVERIFY2(theme.colors.value(role).isValid(), qPrintable(role));

        palette.setColor(QPalette::Window, QColor(0x202020));
        QVERIFY(ThemeStore::fromPalette(palette).dark);
        QCOMPARE(ThemeStore::fromPalette(palette).colors.value(u"danger"_s), QColor(0xf38ba8));
    }

    void theSystemThemeFollowsThePaletteLive()
    {
        const QPalette before = QGuiApplication::palette();
        Fixture f;
        f.store.setTheme(u"system"_s);
        QCOMPARE(f.store.current(), u"system"_s);
        QPalette palette = before;
        palette.setColor(QPalette::Window, QColor(0x123456));
        palette.setColor(QPalette::Accent, QColor(0xabcdef));
        QGuiApplication::setPalette(palette);
        QTRY_COMPARE(f.store.window(), QColor(0x123456));
        QCOMPARE(f.store.accent(), QColor(0xabcdef));
        QGuiApplication::setPalette(before);
        QTRY_COMPARE(f.store.window(), before.color(QPalette::Window));
    }

    void caelestiasSchemeIsAThemeThatFollowsItsFile()
    {
        const QByteArray scheme = R"j({"name": "dynamic", "mode": "dark", "colours": {
            "surface": "0a0f10", "surfaceContainerLow": "0e1416", "surfaceContainer": "141b1c",
            "surfaceContainerHigh": "192123", "surfaceContainerHighest": "1e272a",
            "surfaceBright": "242e30", "outlineVariant": "404a4c", "outline": "6d777a",
            "onSurface": "dde7ea", "onSurfaceVariant": "a3adb0", "onPrimary": "0f4750",
            "primary": "9dcfda", "secondary": "b2cbd1", "tertiary": "c2dcff",
            "error": "fa746f"}})j";
        ThemeData theme;
        QString why;
        QVERIFY2(ThemeStore::fromCaelestia(scheme, &theme, &why), qPrintable(why));
        QVERIFY(theme.dark);
        QCOMPARE(theme.colors.value(u"window"_s), QColor(0x0a0f10));
        QCOMPARE(theme.colors.value(u"card"_s), QColor(0x141b1c));
        QCOMPARE(theme.colors.value(u"text"_s), QColor(0xdde7ea));
        QCOMPARE(theme.colors.value(u"danger"_s), QColor(0xfa746f));
        QCOMPARE(theme.accents.first().second, QColor(0x9dcfda));
        QCOMPARE(theme.accents.size(), 3);
        for (const QString &role : ThemeStore::roles())
            QVERIFY2(theme.colors.value(role).isValid(), qPrintable(role));
        QVERIFY(!ThemeStore::fromCaelestia("{}", &theme, &why));
        QVERIFY(!ThemeStore::fromCaelestia(R"j({"colours": {"surface": "zz"}})j", &theme, &why));

        // Listed only where the file is, and followed as it changes.
        Fixture f;
        f.store.setTheme(u"caelestia"_s);
        QCOMPARE(f.store.current(), u"catppuccin-mocha"_s);
        QDir().mkpath(QFileInfo(f.store.caelestiaFile()).path());
        f.store.setCaelestiaFile(f.store.caelestiaFile() + u".moved"_s);
        write(f.store.caelestiaFile(), scheme);
        QTRY_COMPARE(f.store.current(), u"caelestia"_s);
        QVERIFY(f.ids().contains(u"caelestia"_s));
        QCOMPARE(f.store.accent(), QColor(0x9dcfda));
        QByteArray light = scheme;
        light.replace("\"dark\"", "\"light\"").replace("9dcfda", "356670");
        write(f.store.caelestiaFile(), light);
        QTRY_COMPARE(f.store.accent(), QColor(0x356670));
        QVERIFY(!f.store.dark());
    }
};

QTEST_MAIN(TestThemeStore)
#include "tst_themestore.moc"
