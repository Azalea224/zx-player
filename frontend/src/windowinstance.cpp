#include "windowinstance.h"

#include <QDBusConnectionInterface>
#include <QDBusMessage>
#include <QQmlEngine>

using namespace Qt::StringLiterals;

namespace {
WindowInstance *s_instance = nullptr;
// Long enough for a window that is busy starting up.
constexpr int HandOverTimeoutMs = 5000;
} // namespace

WindowInstance::WindowInstance(QObject *parent)
    : QObject(parent)
{
    if (!s_instance)
        s_instance = this;
}

WindowInstance::~WindowInstance()
{
    if (s_instance == this)
        s_instance = nullptr;
}

WindowInstance *WindowInstance::create(QQmlEngine *, QJSEngine *)
{
    if (!s_instance)
        return new WindowInstance(nullptr);
    // main()'s, which outlives the engine.
    QQmlEngine::setObjectOwnership(s_instance, QQmlEngine::CppOwnership);
    return s_instance;
}

bool WindowInstance::claim(const QDBusConnection &bus)
{
    if (!bus.isConnected())
        return false;
    QDBusConnection connection(bus);
    if (!connection.registerObject(QString::fromLatin1(Path), this,
                                   QDBusConnection::ExportScriptableSlots))
        return false;
    // Not queued and not replacing: the name is the first window's.
    if (!connection.registerService(QString::fromLatin1(Service))) {
        connection.unregisterObject(QString::fromLatin1(Path));
        return false;
    }
    return true;
}

bool WindowInstance::handOver(const QDBusConnection &bus, const QString &package)
{
    if (!bus.isConnected())
        return false;
    const bool launch = isPackageName(package);
    QDBusMessage call = QDBusMessage::createMethodCall(
            QString::fromLatin1(Service), QString::fromLatin1(Path), QString::fromLatin1(Interface),
            launch ? u"Launch"_s : u"Activate"_s);
    if (launch)
        call << package;
    const QDBusMessage reply = bus.call(call, QDBus::Block, HandOverTimeoutMs);
    return reply.type() == QDBusMessage::ReplyMessage;
}

bool WindowInstance::isPackageName(const QString &package)
{
    if (package.isEmpty() || package.size() > 255 || !package.contains(u'.'))
        return false;
    if (package.startsWith(u'.') || package.endsWith(u'.'))
        return false;
    for (const QChar c : package) {
        const bool plain = (c >= u'a' && c <= u'z') || (c >= u'A' && c <= u'Z')
                || (c >= u'0' && c <= u'9') || c == u'_' || c == u'.';
        if (!plain)
            return false;
    }
    return true;
}

void WindowInstance::request(const QString &package)
{
    if (isPackageName(package))
        m_pending = package;
}

QString WindowInstance::takePending()
{
    return std::exchange(m_pending, QString());
}

void WindowInstance::Launch(const QString &package)
{
    emit activateRequested();
    if (isPackageName(package))
        emit launchRequested(package);
}

void WindowInstance::Activate()
{
    emit activateRequested();
}
