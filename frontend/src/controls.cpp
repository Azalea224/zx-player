#include "controls.h"

#include <QDir>
#include <QFile>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QKeySequence>
#include <QRegularExpression>
#include <QSaveFile>
#include <QStandardPaths>

#include <algorithm>
#include <cmath>

using namespace Qt::StringLiterals;

namespace {

QPointF onScreen(qreal x, qreal y)
{
    return { std::clamp(x, 0.0, 1.0), std::clamp(y, 0.0, 1.0) };
}

/// Two shapes are one: within what rounding a size to pixels changes.
bool sameShape(qreal a, qreal b)
{
    return std::abs(a - b) < 0.005;
}

} // namespace

qreal Control::unit(qreal aspect)
{
    return std::min(1.0, aspect * 9 / 16);
}

namespace {

/// `at` of a side `from` long on one `to` long, lengths in screen heights
/// and `at` a fraction: its distance from the nearer end, or from the
/// middle in the middle third, grows by `scale`.
qreal along(qreal at, qreal from, qreal to, qreal scale)
{
    const qreal x = at * from;
    qreal moved = x * scale;
    if (at > 2.0 / 3)
        moved = to - (from - x) * scale;
    else if (at >= 1.0 / 3)
        moved = to / 2 + (x - from / 2) * scale;
    return moved / to;
}

} // namespace

QPointF Control::place(const QPointF &point, qreal from, qreal to)
{
    if (from <= 0 || to <= 0 || sameShape(from, to))
        return point;
    const qreal scale = unit(to) / unit(from);
    // The screen is `from` and then `to` heights wide, and 1 high.
    return onScreen(along(point.x(), from, to, scale), along(point.y(), 1, 1, scale));
}

Control Control::on(qreal screen) const
{
    if (aspect <= 0 || screen <= 0 || sameShape(aspect, screen))
        return *this;
    const qreal scale = unit(screen) / unit(aspect);
    Control control = *this;
    control.at = place(at, aspect, screen);
    control.to = onScreen(control.at.x() + (to.x() - at.x()) * aspect * scale / screen,
                          control.at.y() + (to.y() - at.y()) * scale);
    control.radius = std::clamp(radius * scale, 0.03, 0.4);
    control.aspect = screen;
    return control;
}

QString Control::typeName(Type type)
{
    switch (type) {
    case Type::Tap:
        return u"tap"_s;
    case Type::DPad:
        return u"dpad"_s;
    case Type::Swipe:
        return u"swipe"_s;
    case Type::Repeat:
        return u"repeat"_s;
    }
    return { };
}

bool Control::typeFromName(const QString &name, Type *type)
{
    for (Type t : { Type::Tap, Type::DPad, Type::Swipe, Type::Repeat }) {
        if (typeName(t) == name) {
            *type = t;
            return true;
        }
    }
    return false;
}

int Control::keyCount(Type type)
{
    return type == Type::DPad ? 4 : 1;
}

bool Control::fromJson(const QJsonObject &object, Control *control)
{
    if (!typeFromName(object.value(u"type"_s).toString(), &control->type))
        return false;
    control->at = onScreen(object.value(u"x"_s).toDouble(0.5), object.value(u"y"_s).toDouble(0.5));
    control->to = onScreen(object.value(u"toX"_s).toDouble(control->at.x()),
                           object.value(u"toY"_s).toDouble(control->at.y()));
    control->radius = std::clamp(object.value(u"radius"_s).toDouble(0.12), 0.03, 0.4);
    control->duration = std::clamp(object.value(u"duration"_s).toInt(200), 16, 5000);
    control->rate = std::clamp(object.value(u"rate"_s).toInt(10), 1, 30);
    control->keys = QList<int>(keyCount(control->type), 0);
    control->aspect = object.value(u"aspect"_s).toDouble(0);
    if (!(control->aspect >= 0.2 && control->aspect <= 5))
        control->aspect = 0;
    const QJsonArray keys = object.value(u"keys"_s).toArray();
    for (qsizetype i = 0; i < control->keys.size() && i < keys.size(); ++i)
        control->keys[i] = keys.at(i).toInt();
    return true;
}

QJsonObject Control::toJson() const
{
    QJsonObject object {
        { u"type"_s, typeName(type) },
        { u"x"_s, at.x() },
        { u"y"_s, at.y() },
    };
    QJsonArray array;
    for (int key : keys)
        array << key;
    object.insert(u"keys"_s, array);
    if (aspect > 0)
        object.insert(u"aspect"_s, aspect);
    switch (type) {
    case Type::DPad:
        object.insert(u"radius"_s, radius);
        break;
    case Type::Swipe:
        object.insert(u"toX"_s, to.x());
        object.insert(u"toY"_s, to.y());
        object.insert(u"duration"_s, duration);
        break;
    case Type::Repeat:
        object.insert(u"rate"_s, rate);
        break;
    case Type::Tap:
        break;
    }
    return object;
}

ControlsModel::ControlsModel(QObject *parent)
    : QAbstractListModel(parent)
    , m_directory(QDir(QStandardPaths::writableLocation(QStandardPaths::GenericConfigLocation))
                          .filePath(u"zx-player/controls"_s))
{
}

void ControlsModel::setPackageName(const QString &packageName)
{
    if (m_packageName == packageName)
        return;
    m_packageName = packageName;
    emit packageNameChanged();
    load();
}

void ControlsModel::setDirectory(const QString &directory)
{
    if (m_directory == directory)
        return;
    m_directory = directory;
    emit directoryChanged();
    load();
}

void ControlsModel::setMouseAsFinger(bool mouseAsFinger)
{
    if (m_mouseAsFinger == mouseAsFinger)
        return;
    m_mouseAsFinger = mouseAsFinger;
    emit mouseAsFingerChanged();
    save();
}

void ControlsModel::setShownWhilePlaying(bool shown)
{
    if (m_shownWhilePlaying == shown)
        return;
    m_shownWhilePlaying = shown;
    emit shownWhilePlayingChanged();
    save();
}

void ControlsModel::setAspect(qreal aspect)
{
    if (!(aspect > 0))
        aspect = 0;
    if (sameShape(m_aspect, aspect))
        return;
    beginResetModel();
    m_aspect = aspect;
    const bool stamped = stamp();
    endResetModel();
    emit aspectChanged();
    emit controlsChanged();
    if (stamped)
        save();
}

QList<Control> ControlsModel::controls() const
{
    QList<Control> controls;
    controls.reserve(m_controls.size());
    for (const Control &control : m_controls)
        controls << control.on(m_aspect);
    return controls;
}

bool ControlsModel::stamp()
{
    bool any = false;
    if (m_aspect <= 0)
        return any;
    for (Control &control : m_controls) {
        if (control.aspect <= 0) {
            control.aspect = m_aspect;
            any = true;
        }
    }
    return any;
}

Control &ControlsModel::here(int row)
{
    Control &control = m_controls[row];
    control = control.on(m_aspect);
    if (m_aspect > 0)
        control.aspect = m_aspect;
    return control;
}

int ControlsModel::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : count();
}

QVariant ControlsModel::data(const QModelIndex &index, int role) const
{
    if (!checkIndex(index, CheckIndexOption::IndexIsValid | CheckIndexOption::ParentIsInvalid))
        return { };
    const Control control = m_controls.at(index.row()).on(m_aspect);
    switch (role) {
    case TypeRole:
        return Control::typeName(control.type);
    case XRole:
        return control.at.x();
    case YRole:
        return control.at.y();
    case ToXRole:
        return control.to.x();
    case ToYRole:
        return control.to.y();
    case RadiusRole:
        return control.radius;
    case KeysRole: {
        QVariantList keys;
        for (int key : control.keys)
            keys << key;
        return keys;
    }
    case KeyNamesRole: {
        QStringList names;
        for (int key : control.keys)
            names << keyName(key);
        return names;
    }
    case DurationRole:
        return control.duration;
    case RateRole:
        return control.rate;
    }
    return { };
}

QHash<int, QByteArray> ControlsModel::roleNames() const
{
    return {
        { TypeRole, "type" },
        { XRole, "atX" },
        { YRole, "atY" },
        { ToXRole, "toX" },
        { ToYRole, "toY" },
        { RadiusRole, "radius" },
        { KeysRole, "keys" },
        { KeyNamesRole, "keyNames" },
        { DurationRole, "duration" },
        { RateRole, "rate" },
    };
}

int ControlsModel::add(const QString &type, qreal x, qreal y)
{
    Control control;
    if (!Control::typeFromName(type, &control.type))
        return -1;
    control.at = onScreen(x, y);
    control.aspect = m_aspect;
    control.keys = QList<int>(Control::keyCount(control.type), 0);
    if (control.type == Control::Type::DPad)
        control.keys = { Qt::Key_W, Qt::Key_A, Qt::Key_S, Qt::Key_D };
    // A swipe goes up from where it starts, or down near the top.
    const qreal endY = control.at.y() >= 0.2 ? control.at.y() - 0.2 : control.at.y() + 0.2;
    control.to = onScreen(control.at.x(), endY);
    const int row = count();
    beginInsertRows({ }, row, row);
    m_controls << control;
    endInsertRows();
    emit countChanged();
    emit controlsChanged();
    save();
    return row;
}

void ControlsModel::remove(int row)
{
    if (row < 0 || row >= count())
        return;
    beginRemoveRows({ }, row, row);
    m_controls.removeAt(row);
    endRemoveRows();
    emit countChanged();
    emit controlsChanged();
    save();
}

void ControlsModel::moveTo(int row, qreal x, qreal y)
{
    if (row < 0 || row >= count())
        return;
    Control &control = here(row);
    const QPointF at = onScreen(x, y);
    const QPointF by = at - control.at;
    control.at = at;
    control.to = onScreen(control.to.x() + by.x(), control.to.y() + by.y());
    changed(row, { XRole, YRole, ToXRole, ToYRole });
}

void ControlsModel::moveEndTo(int row, qreal x, qreal y)
{
    if (row < 0 || row >= count())
        return;
    here(row).to = onScreen(x, y);
    changed(row, { ToXRole, ToYRole });
}

void ControlsModel::setRadius(int row, qreal radius)
{
    if (row < 0 || row >= count())
        return;
    here(row).radius = std::clamp(radius, 0.03, 0.4);
    changed(row, { RadiusRole });
}

void ControlsModel::setKey(int row, int slot, int key)
{
    if (row < 0 || row >= count() || slot < 0 || slot >= m_controls.at(row).keys.size())
        return;
    m_controls[row].keys[slot] = key;
    changed(row, { KeysRole, KeyNamesRole });
}

bool ControlsModel::hasKey(int key) const
{
    return key != 0 && std::any_of(m_controls.cbegin(), m_controls.cend(), [key](const Control &c) {
               return c.keys.contains(key);
           });
}

QString ControlsModel::keyName(int key)
{
    switch (key) {
    case 0:
        return { };
    case Qt::Key_Shift:
        return u"Shift"_s;
    case Qt::Key_Control:
        return u"Ctrl"_s;
    case Qt::Key_Alt:
        return u"Alt"_s;
    case Qt::Key_Meta:
        return u"Meta"_s;
    case Qt::Key_Space:
        return u"Space"_s;
    }
    const QString name = QKeySequence(key).toString(QKeySequence::NativeText);
    return name.isEmpty() ? u"?"_s : name;
}

bool ControlsModel::isPackageName(const QString &name)
{
    static const QRegularExpression package(u"^[A-Za-z][A-Za-z0-9_]*(\\.[A-Za-z0-9_]+)+$"_s);
    return package.match(name).hasMatch();
}

QString ControlsModel::fileFor(const QString &directory, const QString &packageName)
{
    if (directory.isEmpty() || !isPackageName(packageName))
        return { };
    return QDir(directory).filePath(packageName + u".json"_s);
}

void ControlsModel::setControls(const QList<Control> &controls)
{
    beginResetModel();
    m_controls = controls;
    stamp();
    endResetModel();
    emit countChanged();
    emit controlsChanged();
    save();
}

void ControlsModel::load()
{
    QList<Control> controls;
    bool mouseAsFinger = true;
    bool shown = true;
    QString error;

    const QString path = fileFor(m_directory, m_packageName);
    QFile file(path);
    if (!path.isEmpty() && file.exists()) {
        QJsonParseError parse;
        const QJsonDocument document = file.open(QIODevice::ReadOnly)
                ? QJsonDocument::fromJson(file.readAll(), &parse)
                : QJsonDocument();
        if (!document.isObject()) {
            error = tr("The controls in %1 couldn't be read.").arg(path);
        } else {
            const QJsonObject root = document.object();
            mouseAsFinger = root.value(u"mouseAsFinger"_s).toBool(true);
            shown = root.value(u"shownWhilePlaying"_s).toBool(true);
            for (const QJsonValue &value : root.value(u"controls"_s).toArray()) {
                Control control;
                if (Control::fromJson(value.toObject(), &control))
                    controls << control;
            }
        }
    }

    m_loading = true;
    beginResetModel();
    m_controls = controls;
    const bool stamped = stamp();
    endResetModel();
    setMouseAsFinger(mouseAsFinger);
    setShownWhilePlaying(shown);
    m_loading = false;
    if (stamped)
        save();
    emit countChanged();
    emit controlsChanged();
    setError(error);
}

void ControlsModel::save()
{
    if (m_loading)
        return;
    const QString path = fileFor(m_directory, m_packageName);
    if (path.isEmpty())
        return;

    QJsonArray controls;
    for (const Control &control : std::as_const(m_controls))
        controls << control.toJson();
    const QJsonObject root {
        { u"version"_s, 1 },
        { u"mouseAsFinger"_s, m_mouseAsFinger },
        { u"shownWhilePlaying"_s, m_shownWhilePlaying },
        { u"controls"_s, controls },
    };

    QSaveFile file(path);
    if (!QDir().mkpath(m_directory) || !file.open(QIODevice::WriteOnly)
        || file.write(QJsonDocument(root).toJson()) < 0 || !file.commit()) {
        setError(tr("The controls couldn't be saved to %1.").arg(path));
        return;
    }
    setError({ });
}

void ControlsModel::setError(const QString &error)
{
    if (m_error == error)
        return;
    m_error = error;
    emit errorChanged();
}

void ControlsModel::changed(int row, const QList<int> &roles)
{
    const QModelIndex at = index(row);
    emit dataChanged(at, at, roles);
    emit controlsChanged();
    save();
}
