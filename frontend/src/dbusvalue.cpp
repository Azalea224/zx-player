#include "dbusvalue.h"

#include <QDBusArgument>
#include <QDBusVariant>

namespace dbusvalue {

QVariant unwrap(const QVariant &value)
{
    if (value.metaType() == QMetaType::fromType<QDBusVariant>())
        return unwrap(value.value<QDBusVariant>().variant());
    return value;
}

QStringList toStringList(const QVariant &value)
{
    const QVariant inner = unwrap(value);
    if (inner.metaType() == QMetaType::fromType<QDBusArgument>())
        return qdbus_cast<QStringList>(inner);
    return inner.toStringList();
}

} // namespace dbusvalue
