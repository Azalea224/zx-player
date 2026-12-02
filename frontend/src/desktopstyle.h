#pragma once

#include <QString>
#include <QStringList>

/// The desktop's look for the window (docs/frontend.md, "Look").
namespace desktopstyle {

/// The Qt Quick Controls style to set, or "" to keep the one Qt resolved. A
/// style the environment chose stays: `QT_QUICK_CONTROLS_STYLE`
/// (`environmentStyle`), or any style but Qt's default, Fusion
/// (`resolvedStyle`, from `QQuickStyle::name()`, e.g. a platform theme's).
/// Otherwise it is KDE's `org.kde.desktop`, which draws the controls with the
/// desktop's widget style, if it is under one of `importPaths`. That style
/// needs a QApplication.
QString quickStyle(const QString &environmentStyle, const QString &resolvedStyle,
                   const QStringList &importPaths);

/// The icon themes to look in, in order, when the current one lacks the
/// window's icons (`iconTheme`): the ones with all of the window's icons
/// first, as installed on this machine on 2026-12-02 (docs/packaging.md).
QStringList iconThemeCandidates();

/// The icon theme to switch to when the current one lacks `icon`, as in the
/// AppImage, whose own Qt can't load the desktop's platform theme and so
/// never learns its icon theme: the first of `candidates` installed under one
/// of `searchPaths` (`<path>/<theme>/index.theme`) with `icon`'s SVG or PNG
/// somewhere in it, or "" when none has it.
QString iconTheme(const QString &icon, const QStringList &candidates,
                  const QStringList &searchPaths);

} // namespace desktopstyle
