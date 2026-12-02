#include "controlpresets.h"

#include <QDir>
#include <QFile>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLoggingCategory>
#include <QRegularExpression>

#include <algorithm>

using namespace Qt::StringLiterals;

namespace {

Q_LOGGING_CATEGORY(lcPresets, "zxplayer.presets")

bool inRange(const QJsonValue &value, double min, double max)
{
    return value.isDouble() && value.toDouble() >= min && value.toDouble() <= max;
}

/// Whether `object` is a control exactly as a profile has it. A user's
/// profile is read forgivingly; a preset that needs forgiving is a mistake
/// of ours, to be found by the tests.
bool checkControl(const QJsonObject &object, QString *why)
{
    Control::Type type;
    const QString name = object.value(u"type"_s).toString();
    if (!Control::typeFromName(name, &type)) {
        *why = u"unknown control type \"%1\""_s.arg(name);
        return false;
    }
    if (!inRange(object.value(u"x"_s), 0, 1) || !inRange(object.value(u"y"_s), 0, 1)) {
        *why = u"a %1 isn't on the screen"_s.arg(name);
        return false;
    }
    const QJsonArray keys = object.value(u"keys"_s).toArray();
    const bool allKeys = std::all_of(keys.cbegin(), keys.cend(), [](const QJsonValue &key) {
        return key.isDouble() && key.toInt() > 0;
    });
    if (keys.size() != Control::keyCount(type) || !allKeys) {
        *why = u"a %1 needs %2 key(s)"_s.arg(name).arg(Control::keyCount(type));
        return false;
    }
    if (type == Control::Type::Swipe
        && (!inRange(object.value(u"toX"_s), 0, 1) || !inRange(object.value(u"toY"_s), 0, 1))) {
        *why = u"a swipe doesn't end on the screen"_s;
        return false;
    }
    if ((object.contains(u"radius"_s) && !inRange(object.value(u"radius"_s), 0.03, 0.4))
        || (object.contains(u"duration"_s) && !inRange(object.value(u"duration"_s), 16, 5000))
        || (object.contains(u"rate"_s) && !inRange(object.value(u"rate"_s), 1, 30))) {
        *why = u"a %1's radius, duration or rate is out of range"_s.arg(name);
        return false;
    }
    return true;
}

} // namespace

ControlPresets::ControlPresets(QObject *parent)
    : QObject(parent)
    , m_directory(u":/presets"_s)
{
}

void ControlPresets::setDirectory(const QString &directory)
{
    if (m_directory == directory)
        return;
    m_directory = directory;
    m_loaded = false;
    m_presets.clear();
    emit directoryChanged();
}

QList<ControlPreset> ControlPresets::presets() const
{
    load();
    return m_presets;
}

QList<ControlPreset> ControlPresets::presetsFor(const QString &packageName) const
{
    load();
    QList<ControlPreset> made;
    QList<ControlPreset> templates;
    for (const ControlPreset &preset : std::as_const(m_presets)) {
        if (preset.packages.isEmpty())
            templates << preset;
        else if (preset.packages.contains(packageName))
            made << preset;
    }
    return made + templates;
}

bool ControlPresets::find(const QString &id, ControlPreset *preset) const
{
    load();
    for (const ControlPreset &candidate : std::as_const(m_presets)) {
        if (candidate.id == id) {
            *preset = candidate;
            return true;
        }
    }
    return false;
}

QVariantList ControlPresets::fitting(const QString &packageName) const
{
    QVariantList list;
    for (const ControlPreset &preset : presetsFor(packageName)) {
        list << QVariantMap {
            { u"id"_s, preset.id },
            { u"name"_s, preset.name },
            { u"description"_s, preset.description },
            { u"forApp"_s, !preset.packages.isEmpty() },
        };
    }
    return list;
}

bool ControlPresets::apply(const QString &id, ControlsModel *model) const
{
    ControlPreset preset;
    if (!model || !find(id, &preset))
        return false;
    model->setControls(preset.controls);
    model->setMouseAsFinger(preset.mouseAsFinger);
    model->setShownWhilePlaying(preset.shownWhilePlaying);
    return true;
}

bool ControlPresets::parse(const QByteArray &json, const QString &id,
                           const QList<ControlPreset> &templates, ControlPreset *preset,
                           QString *why)
{
    QJsonParseError error;
    const QJsonDocument document = QJsonDocument::fromJson(json, &error);
    if (!document.isObject()) {
        *why = error.error != QJsonParseError::NoError ? error.errorString() : u"not an object"_s;
        return false;
    }
    const QJsonObject root = document.object();

    // The id is the file's name, so that no two presets share one.
    static const QRegularExpression idPattern(u"^[a-z0-9]+(-[a-z0-9]+)*$"_s);
    if (!idPattern.match(id).hasMatch() || root.value(u"id"_s).toString() != id) {
        *why = u"its \"id\" must be its file's name, in a-z, 0-9 and \"-\""_s;
        return false;
    }
    ControlPreset result;
    result.id = id;
    result.name = root.value(u"name"_s).toString().trimmed();
    result.description = root.value(u"description"_s).toString().trimmed();
    if (result.name.isEmpty() || result.description.isEmpty()) {
        *why = u"it needs a \"name\" and a \"description\""_s;
        return false;
    }
    const QJsonValue packages = root.value(u"packages"_s);
    if (!packages.isUndefined() && !packages.isArray()) {
        *why = u"\"packages\" isn't a list"_s;
        return false;
    }
    for (const QJsonValue &value : packages.toArray()) {
        const QString package = value.toString();
        if (!ControlsModel::isPackageName(package)) {
            *why = u"\"%1\" isn't a package name"_s.arg(package);
            return false;
        }
        result.packages << package;
    }

    const bool hasProfile = root.contains(u"profile"_s);
    if (hasProfile == root.contains(u"template"_s)) {
        *why = u"it needs a \"profile\" or a \"template\", not both"_s;
        return false;
    }
    if (!hasProfile) {
        const QString from = root.value(u"template"_s).toString();
        const auto found = std::find_if(templates.cbegin(), templates.cend(),
                                        [&from](const ControlPreset &t) { return t.id == from; });
        // A template is for every app; one for an app's own layout would
        // promise that app's places to another.
        if (found == templates.cend() || !found->packages.isEmpty()) {
            *why = u"its template \"%1\" isn't a template with a layout"_s.arg(from);
            return false;
        }
        if (result.packages.isEmpty()) {
            *why = u"a preset from a template needs \"packages\""_s;
            return false;
        }
        result.controls = found->controls;
        result.mouseAsFinger = found->mouseAsFinger;
        result.shownWhilePlaying = found->shownWhilePlaying;
        *preset = result;
        return true;
    }

    const QJsonObject profile = root.value(u"profile"_s).toObject();
    if (profile.value(u"version"_s).toInt() != 1) {
        *why = u"its profile isn't version 1"_s;
        return false;
    }
    const QJsonArray controls = profile.value(u"controls"_s).toArray();
    if (controls.isEmpty()) {
        *why = u"its profile has no controls"_s;
        return false;
    }
    for (const QJsonValue &value : controls) {
        Control control;
        if (!checkControl(value.toObject(), why) || !Control::fromJson(value.toObject(), &control))
            return false;
        result.controls << control;
    }
    result.mouseAsFinger = profile.value(u"mouseAsFinger"_s).toBool(true);
    result.shownWhilePlaying = profile.value(u"shownWhilePlaying"_s).toBool(true);
    *preset = result;
    return true;
}

void ControlPresets::load() const
{
    if (m_loaded)
        return;
    m_loaded = true;
    m_presets.clear();

    // Sorted by name, so by id. Two rounds: the layouts first, then the
    // presets that take a template's.
    const QStringList names =
            QDir(m_directory).entryList({ u"*.json"_s }, QDir::Files | QDir::Readable, QDir::Name);
    QList<ControlPreset> templates;
    QList<ControlPreset> made;
    for (const bool layouts : { true, false }) {
        const QList<ControlPreset> known = templates;
        for (const QString &name : names) {
            QFile file(QDir(m_directory).filePath(name));
            const QByteArray json = file.open(QIODevice::ReadOnly) ? file.readAll() : QByteArray();
            const bool isLayout = !QJsonDocument::fromJson(json).object().contains(u"template"_s);
            if (isLayout != layouts)
                continue;
            ControlPreset preset;
            QString why;
            if (!parse(json, name.chopped(5), known, &preset, &why)) {
                qCWarning(lcPresets).noquote()
                        << "Leaving out the controls preset" << file.fileName() << "-" << why;
                continue;
            }
            (preset.packages.isEmpty() ? templates : made) << preset;
        }
    }
    std::sort(made.begin(), made.end(),
              [](const ControlPreset &a, const ControlPreset &b) { return a.id < b.id; });
    m_presets = made + templates;
}
