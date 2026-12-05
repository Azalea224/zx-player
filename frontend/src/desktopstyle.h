#pragma once

#include <QString>
#include <QStringList>

/// The window's style, font and icon theme (docs/frontend.md, "Look").
namespace desktopstyle {

/// The Qt Quick Controls style to set, or "" to keep the one Qt resolved:
/// the window's own, `ZxPlayer.Style` (frontend/style), unless the
/// environment names one (`QT_QUICK_CONTROLS_STYLE`, `environmentStyle`),
/// such as `org.kde.desktop` for the desktop's look.
QString quickStyle(const QString &environmentStyle);

/// The window's font families, in order: Rubik, whose round shapes go with
/// the style's, where it is installed, and otherwise the system's
/// (`systemFamily`).
QStringList fontFamilies(const QString &systemFamily);

/// Where the binary carries its own fonts, when it was built with some
/// (`ZX_FONTS_DIR`, frontend/CMakeLists.txt): the AppImage's Rubik and
/// PromptFont (docs/packaging.md).
QString ownFontsDir();

/// Makes every font file in `dir` known to Qt, and returns their families.
/// None where `dir` doesn't exist, as in a build without fonts of its own,
/// which finds Rubik on the system or does without.
QStringList addFonts(const QString &dir);

/// The icon themes to look in, in order, when the current one lacks the
/// window's icons (`iconTheme`): the ones with all of the window's icons
/// first, as installed on this machine on 2026-12-02 (docs/packaging.md).
QStringList iconThemeCandidates();

/// The icon theme to switch to when the current one lacks `icon`, as where
/// Qt can't load the desktop's platform theme and so never learns its icon
/// theme: the first of `candidates` installed under one
/// of `searchPaths` (`<path>/<theme>/index.theme`) with `icon`'s SVG or PNG
/// somewhere in it, or "" when none has it.
QString iconTheme(const QString &icon, const QStringList &candidates,
                  const QStringList &searchPaths);

/// The window's own icon theme, inside the binary (`:/icons/zx-player`,
/// frontend/data/icons): Qt's fallback theme, so an icon comes from it
/// only where the desktop's theme and `iconTheme`'s have none, as on a
/// system with no icon theme installed.
QString ownIconTheme();

} // namespace desktopstyle
