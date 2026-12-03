#include "settings.h"

#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSaveFile>
#include <QStandardPaths>

using namespace Qt::StringLiterals;

Settings::Settings(QObject *parent)
    : QObject(parent)
    , m_file(defaultFile())
{
    load();
}

QString Settings::defaultFile()
{
    return QDir(QStandardPaths::writableLocation(QStandardPaths::GenericConfigLocation))
            .filePath(u"zx-player/settings.json"_s);
}

void Settings::setFile(const QString &file)
{
    if (m_file == file)
        return;
    m_file = file;
    emit fileChanged();
    load();
}

QVariant Settings::value(const QString &key, const QVariant &fallback) const
{
    const auto found = m_values.constFind(key);
    return found == m_values.constEnd() ? fallback : *found;
}

void Settings::set(const QString &key, const QVariant &value)
{
    if (key.isEmpty())
        return;
    if (!value.isValid()) {
        if (m_values.remove(key) == 0)
            return;
    } else {
        if (m_values.value(key) == value && m_values.contains(key))
            return;
        m_values.insert(key, value);
    }
    emit valuesChanged();
    emit changed(key);
    save();
}

void Settings::load()
{
    QVariantMap values;
    QFile file(m_file);
    if (file.open(QIODevice::ReadOnly)) {
        const QJsonDocument document = QJsonDocument::fromJson(file.readAll());
        if (document.isObject())
            values = document.object().toVariantMap();
        else
            qWarning("settings: %s isn't a JSON object, starting empty", qPrintable(m_file));
    }
    setError({ });
    if (values == m_values)
        return;
    m_values = values;
    emit valuesChanged();
}

void Settings::save()
{
    if (!QDir().mkpath(QFileInfo(m_file).absolutePath())) {
        setError(u"Couldn't create the folder for %1"_s.arg(m_file));
        return;
    }
    // Written beside the file and renamed over it, so a crash leaves the
    // old settings rather than half of the new ones.
    QSaveFile file(m_file);
    const QByteArray json = QJsonDocument(QJsonObject::fromVariantMap(m_values)).toJson();
    if (!file.open(QIODevice::WriteOnly) || file.write(json) != json.size() || !file.commit()) {
        setError(u"Couldn't save %1: %2"_s.arg(m_file, file.errorString()));
        return;
    }
    setError({ });
}

void Settings::setError(const QString &error)
{
    if (m_error == error)
        return;
    m_error = error;
    emit errorChanged();
}
