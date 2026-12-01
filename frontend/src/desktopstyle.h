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

} // namespace desktopstyle
