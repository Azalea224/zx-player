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

using namespace Qt::StringLiterals;

namespace {

QPointF onScreen(qreal x, qreal y)
{
    return { std::clamp(x, 0.0, 1.0), std::clamp(y, 0.0, 1.0) };
}

int keyCount(Control::Type type)
{
    return type == Control::Type::DPad ? 4 : 1;
}

} // namespace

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

int ControlsModel::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : count();
}

QVariant ControlsModel::data(const QModelIndex &index, int role) const
{
    if (!checkIndex(index, CheckIndexOption::IndexIsValid | CheckIndexOption::ParentIsInvalid))
        return { };
    const Control &control = m_controls.at(index.row());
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
    control.keys = QList<int>(keyCount(control.type), 0);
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
    Control &control = m_controls[row];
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
    m_controls[row].to = onScreen(x, y);
    changed(row, { ToXRole, ToYRole });
}

void ControlsModel::setRadius(int row, qreal radius)
{
    if (row < 0 || row >= count())
        return;
    m_controls[row].radius = std::clamp(radius, 0.03, 0.4);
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

QString ControlsModel::fileFor(const QString &directory, const QString &packageName)
{
    static const QRegularExpression package(u"^[A-Za-z][A-Za-z0-9_]*(\\.[A-Za-z0-9_]+)+$"_s);
    if (directory.isEmpty() || !package.match(packageName).hasMatch())
        return { };
    return QDir(directory).filePath(packageName + u".json"_s);
}

void ControlsModel::setControls(const QList<Control> &controls)
{
    beginResetModel();
    m_controls = controls;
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
                const QJsonObject object = value.toObject();
                Control control;
                if (!Control::typeFromName(object.value(u"type"_s).toString(), &control.type))
                    continue;
                control.at = onScreen(object.value(u"x"_s).toDouble(0.5),
                                      object.value(u"y"_s).toDouble(0.5));
                control.to = onScreen(object.value(u"toX"_s).toDouble(control.at.x()),
                                      object.value(u"toY"_s).toDouble(control.at.y()));
                control.radius = std::clamp(object.value(u"radius"_s).toDouble(0.12), 0.03, 0.4);
                control.duration = std::clamp(object.value(u"duration"_s).toInt(200), 16, 5000);
                control.rate = std::clamp(object.value(u"rate"_s).toInt(10), 1, 30);
                control.keys = QList<int>(keyCount(control.type), 0);
                const QJsonArray keys = object.value(u"keys"_s).toArray();
                for (qsizetype i = 0; i < control.keys.size() && i < keys.size(); ++i)
                    control.keys[i] = keys.at(i).toInt();
                controls << control;
            }
        }
    }

    m_loading = true;
    beginResetModel();
    m_controls = controls;
    endResetModel();
    setMouseAsFinger(mouseAsFinger);
    setShownWhilePlaying(shown);
    m_loading = false;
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
    for (const Control &control : std::as_const(m_controls)) {
        QJsonObject object {
            { u"type"_s, Control::typeName(control.type) },
            { u"x"_s, control.at.x() },
            { u"y"_s, control.at.y() },
        };
        QJsonArray keys;
        for (int key : control.keys)
            keys << key;
        object.insert(u"keys"_s, keys);
        switch (control.type) {
        case Control::Type::DPad:
            object.insert(u"radius"_s, control.radius);
            break;
        case Control::Type::Swipe:
            object.insert(u"toX"_s, control.to.x());
            object.insert(u"toY"_s, control.to.y());
            object.insert(u"duration"_s, control.duration);
            break;
        case Control::Type::Repeat:
            object.insert(u"rate"_s, control.rate);
            break;
        case Control::Type::Tap:
            break;
        }
        controls << object;
    }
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
