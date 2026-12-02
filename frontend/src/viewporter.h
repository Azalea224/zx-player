#pragma once

#include <QObject>

#include <memory>

class QWaylandCompositor;

/// wp_viewporter for Android's surfaces, through which the hwcomposer crops
/// and scales its layers, in place of Qt's QWaylandViewporter.
///
/// Qt's ends a client whose source rectangle reaches outside its buffer
/// at a commit, as the protocol allows (`out_of_buffer`). waydroid-nvidia's
/// hwcomposer does that for a moment whenever a second app comes over an
/// open one, and losing its connection takes Android's display down
/// (integration doc §7, 2026-12-03). This one never checks the source
/// against the buffer: such a frame is drawn as it is, and the next one is
/// right again.
///
/// Qt has no public way to give a surface a source rectangle or a
/// destination size, so this writes them into the surface's pending state
/// through Qt's private API. That state's layout may differ in another Qt,
/// so this is only created with the Qt it was built with
/// (AndroidDisplay::qtMismatch); with any other, Qt's own viewporter stays.
class Viewporter : public QObject
{
    Q_OBJECT

public:
    /// The global on `compositor`'s display, which must be created, in
    /// place of the one a Qt Quick compositor has of its own.
    explicit Viewporter(QWaylandCompositor *compositor);
    ~Viewporter() override;

private:
    class Global;
    std::unique_ptr<Global> m_global;
};
