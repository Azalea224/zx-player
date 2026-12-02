#pragma once

#include "controls.h"

#include <QList>
#include <QObject>
#include <QString>
#include <QStringList>
#include <QVariantList>
#include <QtQml/qqmlregistration.h>

/// A ready-made button mapping that ships with the app: a profile as
/// ControlsModel saves it, with a name and what it is for.
struct ControlPreset
{
    /// Its file's name without `.json`.
    QString id;
    QString name;
    QString description;
    /// The apps it is made for. None: a template, offered for every app.
    QStringList packages;
    QList<Control> controls;
    bool mouseAsFinger = true;
    bool shownWhilePlaying = true;
};

/// The presets in `directory`, one JSON file each (presets/ in the source,
/// compiled in). A file is either a layout of its own:
///
///     { "id", "name", "description", "packages": [...],
///       "profile": { "version": 1, "controls": [...] } }
///
/// or, instead of "profile", "template": the id of a template whose layout
/// it takes, as a place to start from for an app nobody placed controls
/// for. A file that isn't right is left out with a warning.
class ControlPresets : public QObject
{
    Q_OBJECT
    QML_ELEMENT

    /// Where the presets are: `:/presets`, inside the binary.
    Q_PROPERTY(QString directory READ directory WRITE setDirectory NOTIFY directoryChanged)

public:
    explicit ControlPresets(QObject *parent = nullptr);

    QString directory() const { return m_directory; }
    void setDirectory(const QString &directory);

    /// Every preset: the apps' own by id, then the templates by id.
    QList<ControlPreset> presets() const;
    /// The presets to offer for `packageName`: the ones made for it, then
    /// the templates.
    QList<ControlPreset> presetsFor(const QString &packageName) const;
    /// The preset `id`, or false.
    bool find(const QString &id, ControlPreset *preset) const;

    /// presetsFor() for the editor: each an object with `id`, `name`,
    /// `description` and `forApp`, true for one made for this app.
    Q_INVOKABLE QVariantList fitting(const QString &packageName) const;
    /// Replaces `model`'s controls and switches with the preset's. False,
    /// and nothing changed, without such a preset.
    Q_INVOKABLE bool apply(const QString &id, ControlsModel *model) const;

    /// A preset from a file's contents, named `id`. `templates` are the
    /// layouts a "template" may name. Otherwise false, and why.
    static bool parse(const QByteArray &json, const QString &id,
                      const QList<ControlPreset> &templates, ControlPreset *preset, QString *why);

signals:
    void directoryChanged();

private:
    void load() const;

    QString m_directory;
    // Read when first asked: every app's tab has an editor, few open it.
    mutable bool m_loaded = false;
    mutable QList<ControlPreset> m_presets;
};
