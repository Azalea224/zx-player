#include "desktopstyle.h"

#include <QDirIterator>
#include <QFileInfo>

using namespace Qt::StringLiterals;

namespace desktopstyle {

QString quickStyle(const QString &environmentStyle, const QString &resolvedStyle,
                   const QStringList &importPaths)
{
    if (!environmentStyle.isEmpty() || (!resolvedStyle.isEmpty() && resolvedStyle != "Fusion"_L1))
        return { };
    for (const QString &path : importPaths) {
        if (QFileInfo::exists(path + "/org/kde/desktop/qmldir"_L1))
            return u"org.kde.desktop"_s;
    }
    return { };
}

QStringList iconThemeCandidates()
{
    return { u"Adwaita"_s, u"Papirus"_s, u"breeze"_s };
}

QString iconTheme(const QString &icon, const QStringList &candidates,
                  const QStringList &searchPaths)
{
    for (const QString &theme : candidates) {
        for (const QString &path : searchPaths) {
            const QString dir = path + u'/' + theme;
            if (!QFileInfo::exists(dir + "/index.theme"_L1))
                continue;
            QDirIterator files(dir, { icon + ".svg"_L1, icon + ".png"_L1 }, QDir::Files,
                               QDirIterator::Subdirectories);
            if (files.hasNext())
                return theme;
        }
    }
    return { };
}

} // namespace desktopstyle
