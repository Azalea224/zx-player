#include "desktopstyle.h"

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

} // namespace desktopstyle
