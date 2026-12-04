#include "windowplacement.h"

#include <QCoreApplication>
#include <QGuiApplication>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLoggingCategory>
#include <QProcess>
#include <QProcessEnvironment>
#include <QRegularExpression>
#include <QStandardPaths>
#include <QTimer>
#include <QtWaylandClient/private/qwaylandwindow_p.h>

using namespace Qt::StringLiterals;

namespace {

Q_LOGGING_CATEGORY(lc, "zxplayer.placement")

/// How long a desktop's own tool may take to answer.
constexpr int kAnswerMs = 1500;

/// sway's and i3's tree: 1 or 0 once the window is found, -1 otherwise.
/// `floating`: this node hangs under a container's floating windows.
int inTree(const QJsonObject &node, bool floating, qint64 pid, quint64 windowId)
{
    const bool ours = (pid > 0 && node.value("pid"_L1).toInteger(-1) == pid)
            || (windowId != 0 && quint64(node.value("window"_L1).toInteger(0)) == windowId);
    if (ours)
        return floating || node.value("type"_L1).toString() == "floating_con"_L1 ? 1 : 0;
    for (const QJsonValue &child : node.value("nodes"_L1).toArray()) {
        const int found = inTree(child.toObject(), floating, pid, windowId);
        if (found >= 0)
            return found;
    }
    for (const QJsonValue &child : node.value("floating_nodes"_L1).toArray()) {
        const int found = inTree(child.toObject(), true, pid, windowId);
        if (found >= 0)
            return found;
    }
    return -1;
}

} // namespace

WindowPlacement::WindowPlacement(QObject *parent)
    : QObject(parent)
{
}

void WindowPlacement::setWindow(QWindow *window)
{
    if (m_window == window)
        return;
    m_window = window;
    emit windowChanged();
}

WindowPlacement::Kind WindowPlacement::kindOf(const QString &desktop, bool hyprland, bool sway,
                                              bool i3, bool niri)
{
    // A tiling desktop's own variable says more than the name, which a
    // session script may have set to anything.
    if (hyprland)
        return Kind::Hyprland;
    if (niri)
        return Kind::Niri;
    if (sway)
        return Kind::Sway;
    if (i3)
        return Kind::I3;
    static const QStringList stacking {
        u"gnome"_s,    u"kde"_s,      u"x-cinnamon"_s,    u"cinnamon"_s, u"budgie"_s,
        u"xfce"_s,     u"mate"_s,     u"lxqt"_s,          u"deepin"_s,   u"dde"_s,
        u"cutefish"_s, u"cosmic"_s,   u"enlightenment"_s, u"labwc"_s,
    };
    const QStringList names = desktop.toLower().split(u':', Qt::SkipEmptyParts);
    for (const QString &name : names) {
        if (name == "hyprland"_L1)
            return Kind::Hyprland;
        if (name == "niri"_L1)
            return Kind::Niri;
        if (name == "sway"_L1)
            return Kind::Sway;
        if (name == "i3"_L1)
            return Kind::I3;
    }
    for (const QString &name : names) {
        if (stacking.contains(name))
            return Kind::Stacking;
    }
    return Kind::Unknown;
}

QStringList WindowPlacement::questionFor(Kind kind)
{
    switch (kind) {
    case Kind::Hyprland:
        return { u"hyprctl"_s, u"clients"_s, u"-j"_s };
    case Kind::Sway:
        return { u"swaymsg"_s, u"-t"_s, u"get_tree"_s, u"-r"_s };
    case Kind::I3:
        return { u"i3-msg"_s, u"-t"_s, u"get_tree"_s };
    case Kind::Niri:
        return { u"niri"_s, u"msg"_s, u"--json"_s, u"windows"_s };
    case Kind::Stacking:
    case Kind::Unknown:
        break;
    }
    return { };
}

int WindowPlacement::floatingIn(Kind kind, const QByteArray &answer, qint64 pid, quint64 windowId)
{
    const QJsonDocument document = QJsonDocument::fromJson(answer);
    switch (kind) {
    case Kind::Hyprland:
    case Kind::Niri: {
        const QLatin1StringView key = kind == Kind::Hyprland ? "floating"_L1 : "is_floating"_L1;
        // Fullscreen is not floating, whatever the window was before.
        for (const QJsonValue &value : document.array()) {
            const QJsonObject client = value.toObject();
            if (pid <= 0 || client.value("pid"_L1).toInteger(-1) != pid)
                continue;
            if (!client.value(key).isBool())
                return -1;
            const bool full = client.value("fullscreen"_L1).toInt(0) != 0
                    || client.value("fullscreen"_L1).toBool(false);
            return client.value(key).toBool() && !full ? 1 : 0;
        }
        return -1;
    }
    case Kind::Sway:
    case Kind::I3:
        return document.isObject() ? inTree(document.object(), false, pid, windowId) : -1;
    case Kind::Stacking:
    case Kind::Unknown:
        break;
    }
    return -1;
}

QString WindowPlacement::addressIn(const QByteArray &answer, qint64 pid)
{
    static const QRegularExpression valid(u"^0x[0-9a-fA-F]+$"_s);
    for (const QJsonValue &value : QJsonDocument::fromJson(answer).array()) {
        const QJsonObject client = value.toObject();
        if (pid <= 0 || client.value("pid"_L1).toInteger(-1) != pid)
            continue;
        const QString address = client.value("address"_L1).toString();
        return valid.match(address).hasMatch() ? address : QString();
    }
    return { };
}

QList<QStringList> WindowPlacement::resizeFor(Kind kind, const QString &address, const QSize &size)
{
    if (kind != Kind::Hyprland || address.isEmpty() || size.isEmpty())
        return { };
    const QString width = QString::number(size.width());
    const QString height = QString::number(size.height());
    return {
        { u"hyprctl"_s, u"dispatch"_s,
          u"hl.dsp.window.resize({x=%1,y=%2,window=\"address:%3\"})"_s.arg(width, height, address) },
        { u"hyprctl"_s, u"dispatch"_s, u"resizewindowpixel"_s,
          u"exact %1 %2,address:%3"_s.arg(width, height, address) },
    };
}

WindowPlacement::Kind WindowPlacement::kind()
{
    const QProcessEnvironment env = QProcessEnvironment::systemEnvironment();
    return kindOf(env.value(u"XDG_CURRENT_DESKTOP"_s),
                  env.contains(u"HYPRLAND_INSTANCE_SIGNATURE"_s), env.contains(u"SWAYSOCK"_s),
                  env.contains(u"I3SOCK"_s), env.contains(u"NIRI_SOCKET"_s));
}

void WindowPlacement::resize(const QSize &size)
{
    if (!m_window || size.isEmpty())
        return;
    const Kind desktop = kind();
    if (desktop != Kind::Hyprland) {
        m_window->resize(size);
        return;
    }
    tryResize(resizeFor(desktop, m_address, size));
}

void WindowPlacement::tryResize(QList<QStringList> commands)
{
    if (commands.isEmpty()) {
        qCDebug(lc) << "the desktop wouldn't resize the window";
        emit refused();
        return;
    }
    QStringList command = commands.takeFirst();
    const QString program = QStandardPaths::findExecutable(command.takeFirst());
    if (program.isEmpty()) {
        emit refused();
        return;
    }
    auto *process = new QProcess(this);
    auto *limit = new QTimer(process);
    limit->setSingleShot(true);
    connect(limit, &QTimer::timeout, process, &QProcess::kill);
    // hyprctl says "ok", and whatever else it says it didn't.
    connect(process, &QProcess::finished, this,
            [this, process, commands](int code, QProcess::ExitStatus status) {
                const bool ok = status == QProcess::NormalExit && code == 0
                        && process->readAllStandardOutput().trimmed() == "ok";
                process->deleteLater();
                if (!ok)
                    tryResize(commands);
            });
    connect(process, &QProcess::errorOccurred, this,
            [this, process](QProcess::ProcessError error) {
                if (error != QProcess::FailedToStart)
                    return;
                process->deleteLater();
                emit refused();
            });
    process->setStandardInputFile(QProcess::nullDevice());
    process->start(program, command);
    limit->start(kAnswerMs);
}

bool WindowPlacement::floatsByItsState() const
{
    if (!m_window || m_window->visibility() != QWindow::Windowed)
        return false;
    if (QGuiApplication::platformName().startsWith("wayland"_L1)) {
        auto *handle = static_cast<QtWaylandClient::QWaylandWindow *>(m_window->handle());
        return handle
                && handle->toplevelWindowTilingStates()
                        == QtWaylandClient::QWaylandWindow::WindowNoState;
    }
    return true;
}

void WindowPlacement::ask()
{
    if (m_asking)
        return;
    const Kind kind = WindowPlacement::kind();
    // Only a window that is neither maximized nor fullscreen can float.
    if (!m_window || m_window->visibility() != QWindow::Windowed || kind == Kind::Unknown) {
        emit answered(false);
        return;
    }
    if (kind == Kind::Stacking) {
        emit answered(floatsByItsState());
        return;
    }
    QStringList question = questionFor(kind);
    const QString program = QStandardPaths::findExecutable(question.takeFirst());
    if (program.isEmpty()) {
        emit answered(false);
        return;
    }
    m_asking = true;
    auto *process = new QProcess(this);
    auto *limit = new QTimer(process);
    limit->setSingleShot(true);
    connect(limit, &QTimer::timeout, process, &QProcess::kill);
    const quint64 windowId =
            QGuiApplication::platformName() == "xcb"_L1 ? quint64(m_window->winId()) : 0;
    const auto done = [this, process, kind, windowId](bool ran) {
        if (!m_asking)
            return;
        m_asking = false;
        const QByteArray answer = process->readAllStandardOutput();
        const qint64 pid = QCoreApplication::applicationPid();
        const int floating = ran ? floatingIn(kind, answer, pid, windowId) : -1;
        m_address = ran && kind == Kind::Hyprland ? addressIn(answer, pid) : QString();
        if (floating < 0)
            qCDebug(lc) << "the desktop didn't say whether the window floats";
        process->deleteLater();
        emit answered(floating == 1);
    };
    connect(process, &QProcess::finished, this, [done](int code, QProcess::ExitStatus status) {
        done(status == QProcess::NormalExit && code == 0);
    });
    connect(process, &QProcess::errorOccurred, this, [done](QProcess::ProcessError error) {
        if (error == QProcess::FailedToStart)
            done(false);
    });
    process->setStandardInputFile(QProcess::nullDevice());
    process->start(program, question);
    limit->start(kAnswerMs);
}
