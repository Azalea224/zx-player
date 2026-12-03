#pragma once

#include <QObject>
#include <QString>
#include <QVariant>
#include <QVariantMap>
#include <QtQml/qqmlregistration.h>

/// The window's own settings, the ones that aren't Android's or the
/// daemon's: one JSON object in `~/.config/zx-player/settings.json`, beside
/// the control profiles (controls.h). A view binds to `values`:
///
///     Settings.values.theme ?? "catppuccin-mocha"
///
/// and changes one with set(), which saves at once. A file that can't be
/// read counts as empty, and a value of the wrong kind is the reader's to
/// replace with its default.
class Settings : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    QML_SINGLETON

    /// The settings' file. Set by tests; the default is the one above.
    Q_PROPERTY(QString file READ file WRITE setFile NOTIFY fileChanged)
    /// Every setting by its key.
    Q_PROPERTY(QVariantMap values READ values NOTIFY valuesChanged)
    /// What went wrong when the file was last written, or empty.
    Q_PROPERTY(QString error READ error NOTIFY errorChanged)

public:
    explicit Settings(QObject *parent = nullptr);

    QString file() const { return m_file; }
    void setFile(const QString &file);

    QVariantMap values() const { return m_values; }
    QString error() const { return m_error; }

    /// The setting `key`, or `fallback` if there is none.
    Q_INVOKABLE QVariant value(const QString &key, const QVariant &fallback = { }) const;
    /// Sets `key` and saves. An invalid `value` (undefined in QML) removes
    /// the key, so the reader's default applies again.
    Q_INVOKABLE void set(const QString &key, const QVariant &value);

    /// The default file: `zx-player/settings.json` under the config home.
    static QString defaultFile();

signals:
    void fileChanged();
    void valuesChanged();
    void errorChanged();
    /// One setting changed, by set().
    void changed(const QString &key);

private:
    void load();
    void save();
    void setError(const QString &error);

    QString m_file;
    QVariantMap m_values;
    QString m_error;
};
