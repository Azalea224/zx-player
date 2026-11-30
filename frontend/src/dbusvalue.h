#pragma once

#include <QStringList>
#include <QVariant>

/// Values as QtDBus hands them over: maybe still in their variant, and
/// arrays maybe still marshalled.
namespace dbusvalue {

/// The value inside any `QDBusVariant`s.
QVariant unwrap(const QVariant &value);
/// An `as`, marshalled or not.
QStringList toStringList(const QVariant &value);

} // namespace dbusvalue
