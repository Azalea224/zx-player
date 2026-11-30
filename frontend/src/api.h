#pragma once

#include <QString>

/// Names of zx-playerd's D-Bus API (docs/api.md).
namespace api {

inline QString service()
{
    return QStringLiteral("io.github.Azalea224.ZxPlayer");
}

inline QString objectPath()
{
    return QStringLiteral("/io/github/Azalea224/ZxPlayer");
}

inline QString interfaceName()
{
    return QStringLiteral("io.github.Azalea224.ZxPlayer.Manager1");
}

/// Every error name the daemon sends starts with this.
inline QString errorPrefix()
{
    return QStringLiteral("io.github.Azalea224.ZxPlayer.Error.");
}

} // namespace api
