#include "installhints.h"

#include <QFile>
#include <QFileInfo>
#include <QStringList>

using namespace Qt::StringLiterals;

InstallHints::InstallHints(QObject *parent)
    : QObject(parent)
{
    // The file's two places, in the order os-release(5) gives.
    for (const QString &path : { u"/etc/os-release"_s, u"/usr/lib/os-release"_s }) {
        QFile file(path);
        if (!file.open(QIODevice::ReadOnly))
            continue;
        m_waydroid = waydroid(QString::fromUtf8(file.readAll()),
                              QFileInfo::exists(u"/run/ostree-booted"_s));
        break;
    }
}

QString InstallHints::osReleaseValue(const QString &osRelease, const QString &key)
{
    const QString prefix = key + u'=';
    for (const QString &raw : osRelease.split(u'\n')) {
        const QString line = raw.trimmed();
        if (!line.startsWith(prefix))
            continue;
        QString value = line.sliced(prefix.size());
        const bool quoted = value.size() >= 2
                && ((value.startsWith(u'"') && value.endsWith(u'"'))
                    || (value.startsWith(u'\'') && value.endsWith(u'\'')));
        if (quoted)
            value = value.sliced(1, value.size() - 2);
        return value;
    }
    return { };
}

InstallHints::Hint InstallHints::waydroid(const QString &osRelease, bool ostree)
{
    const QString id = osReleaseValue(osRelease, u"ID"_s).toLower();
    const QStringList like =
            osReleaseValue(osRelease, u"ID_LIKE"_s).toLower().split(u' ', Qt::SkipEmptyParts);
    const auto based = [&](const QString &base) { return id == base || like.contains(base); };

    // SteamOS says it is like Arch, but its root is read-only and its
    // stable kernel has no binder: nothing to install with.
    if (id == "steamos"_L1)
        return { };
    // Bazzite ships Waydroid in its image, behind a setup command.
    if (id == "bazzite"_L1)
        return { u"ujust configure-waydroid"_s, { } };
    if (based(u"fedora"_s)) {
        if (ostree) {
            return { u"rpm-ostree install waydroid"_s,
                     tr("Restart the computer after it, so the new image is the one running.") };
        }
        return { u"sudo dnf install waydroid"_s, { } };
    }
    if (based(u"arch"_s))
        return { u"sudo pacman -S waydroid"_s, { } };
    if (based(u"debian"_s) || based(u"ubuntu"_s)) {
        return { u"sudo apt install waydroid"_s,
                 tr("If apt finds no waydroid, add Waydroid's own repository first: "
                    "https://docs.waydro.id") };
    }
    return { };
}
