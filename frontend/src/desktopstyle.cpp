#include "desktopstyle.h"

#include <QDirIterator>
#include <QFileInfo>

using namespace Qt::StringLiterals;

namespace desktopstyle {

QString quickStyle(const QString &environmentStyle)
{
    return environmentStyle.isEmpty() ? u"ZxPlayer.Style"_s : QString();
}

QStringList fontFamilies(const QString &systemFamily)
{
    return { u"Rubik"_s, systemFamily };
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

QString ownIconTheme()
{
    return u"zx-player"_s;
}

} // namespace desktopstyle
