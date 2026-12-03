#pragma once

#include <QList>
#include <QObject>
#include <QString>
#include <QStringList>
#include <QVariantMap>
#include <QtQml/qqmlregistration.h>

/// What is known about one app, or one game under its regional packages.
struct CompatEntry
{
    QString name;
    QStringList packages;
    /// `works`, `issues` (runs, with trouble the note names), `broken`
    /// (doesn't start or can't be played) or `unsupported` (won't be made
    /// to work: the note says why).
    QString state;
    QString note;
    /// What it was seen with, each empty when unknown: the ARM translation
    /// layer's id, the graphics card, and the day as YYYY-MM-DD.
    QString layer;
    QString hardware;
    QString checked;
};

/// The compatibility list that ships with the app (docs/frontend.md):
/// what is known of how apps run here, from real runs only, and the games
/// that won't be supported. `data/compat/compat.json` in the source,
/// compiled in:
///
///     { "version": 1, "apps": [ { "name", "packages": [...], "state",
///       "note", "layer", "hardware", "checked" } ] }
///
/// A file that isn't right counts as empty, with a warning.
class CompatList : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    QML_SINGLETON

    /// Where the list is: `:/compat/compat.json`, inside the binary.
    Q_PROPERTY(QString file READ file WRITE setFile NOTIFY fileChanged)

public:
    explicit CompatList(QObject *parent = nullptr);

    QString file() const { return m_file; }
    void setFile(const QString &file);

    QList<CompatEntry> entries() const;
    /// What is known of `packageName`: an object with `name`, `state`,
    /// `note`, `layer`, `hardware` and `checked`, or an empty one.
    Q_INVOKABLE QVariantMap entry(const QString &packageName) const;
    /// Its state, or "" for an app nothing is known of.
    Q_INVOKABLE QString state(const QString &packageName) const;

    /// The entries of a file's contents. Otherwise false, and why: the
    /// whole file is refused for one wrong entry.
    static bool parse(const QByteArray &json, QList<CompatEntry> *entries, QString *why);

signals:
    void fileChanged();

private:
    void load() const;

    QString m_file;
    // Read when first asked.
    mutable bool m_loaded = false;
    mutable QList<CompatEntry> m_entries;
};
