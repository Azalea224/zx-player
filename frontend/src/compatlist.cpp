#include "compatlist.h"

#include "windowinstance.h"

#include <QDate>
#include <QFile>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLoggingCategory>
#include <QSet>

using namespace Qt::StringLiterals;

namespace {

Q_LOGGING_CATEGORY(lc, "zxplayer.compat")

const QStringList kStates { u"works"_s, u"issues"_s, u"broken"_s, u"unsupported"_s };

/// A string member that may be left out; false if it is something else.
bool text(const QJsonObject &object, QLatin1StringView key, QString *out)
{
    const QJsonValue value = object.value(key);
    if (value.isUndefined()) {
        out->clear();
        return true;
    }
    if (!value.isString())
        return false;
    *out = value.toString();
    return true;
}

} // namespace

CompatList::CompatList(QObject *parent)
    : QObject(parent)
    , m_file(u":/compat/compat.json"_s)
{
}

void CompatList::setFile(const QString &file)
{
    if (m_file == file)
        return;
    m_file = file;
    m_loaded = false;
    m_entries.clear();
    emit fileChanged();
}

QList<CompatEntry> CompatList::entries() const
{
    load();
    return m_entries;
}

QVariantMap CompatList::entry(const QString &packageName) const
{
    load();
    for (const CompatEntry &entry : std::as_const(m_entries)) {
        if (!entry.packages.contains(packageName))
            continue;
        return {
            { u"name"_s, entry.name },         { u"state"_s, entry.state },
            { u"note"_s, entry.note },         { u"layer"_s, entry.layer },
            { u"hardware"_s, entry.hardware }, { u"checked"_s, entry.checked },
        };
    }
    return { };
}

QString CompatList::state(const QString &packageName) const
{
    return entry(packageName).value(u"state"_s).toString();
}

void CompatList::load() const
{
    if (m_loaded)
        return;
    m_loaded = true;
    QFile file(m_file);
    if (!file.open(QIODevice::ReadOnly)) {
        qCWarning(lc).noquote() << m_file << "can't be read:" << file.errorString();
        return;
    }
    QString why;
    if (!parse(file.readAll(), &m_entries, &why)) {
        m_entries.clear();
        qCWarning(lc).noquote() << m_file << "is left out:" << why;
    }
}

bool CompatList::parse(const QByteArray &json, QList<CompatEntry> *entries, QString *why)
{
    entries->clear();
    QJsonParseError error;
    const QJsonDocument document = QJsonDocument::fromJson(json, &error);
    if (!document.isObject()) {
        *why = error.error != QJsonParseError::NoError ? error.errorString()
                                                       : u"it isn't a JSON object"_s;
        return false;
    }
    const QJsonObject root = document.object();
    if (root.value("version"_L1).toInt() != 1) {
        *why = u"its version isn't 1"_s;
        return false;
    }
    if (!root.value("apps"_L1).isArray()) {
        *why = u"it has no \"apps\" list"_s;
        return false;
    }
    QSet<QString> seen;
    const QJsonArray apps = root.value("apps"_L1).toArray();
    for (qsizetype i = 0; i < apps.size(); ++i) {
        const QJsonObject object = apps.at(i).toObject();
        CompatEntry entry;
        entry.name = object.value("name"_L1).toString();
        const QString which = entry.name.isEmpty() ? u"app %1"_s.arg(i + 1) : entry.name;
        if (!apps.at(i).isObject() || entry.name.isEmpty()) {
            *why = u"%1 has no name"_s.arg(which);
            return false;
        }
        const QJsonValue packages = object.value("packages"_L1);
        for (const QJsonValue &value : packages.toArray()) {
            const QString package = value.toString();
            if (!WindowInstance::isPackageName(package)) {
                *why = u"%1 has a package that isn't a package name"_s.arg(which);
                return false;
            }
            if (seen.contains(package)) {
                *why = u"%1 is there twice"_s.arg(package);
                return false;
            }
            seen.insert(package);
            entry.packages << package;
        }
        if (entry.packages.isEmpty()) {
            *why = u"%1 has no packages"_s.arg(which);
            return false;
        }
        entry.state = object.value("state"_L1).toString();
        if (!kStates.contains(entry.state)) {
            *why = u"%1 has no state that is known"_s.arg(which);
            return false;
        }
        if (!text(object, "note"_L1, &entry.note) || !text(object, "layer"_L1, &entry.layer)
            || !text(object, "hardware"_L1, &entry.hardware)
            || !text(object, "checked"_L1, &entry.checked)) {
            *why = u"%1 has a member that isn't text"_s.arg(which);
            return false;
        }
        // Anything but "works" has to say what is wrong.
        if (entry.state != "works"_L1 && entry.note.trimmed().isEmpty()) {
            *why = u"%1 doesn't say what is wrong"_s.arg(which);
            return false;
        }
        if (!entry.checked.isEmpty() && !QDate::fromString(entry.checked, Qt::ISODate).isValid()) {
            *why = u"%1's day isn't a date"_s.arg(which);
            return false;
        }
        *entries << entry;
    }
    return true;
}
