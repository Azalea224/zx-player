#pragma once

#include <QObject>
#include <QString>

class QWaylandCompositor;

/// The desktop's clipboard for Android, and Android's for the desktop:
/// text, both ways (docs/frontend.md, "The clipboard").
///
/// Android's hwcomposer keeps Android's clipboard as an ordinary Wayland
/// client would: it sets a selection on the compositor's
/// `wl_data_device_manager` when an app copies, and reads the selection
/// it is told of (integration doc §2.2). Qt's compositor has that global
/// too, but passes a selection only from one of its clients to another,
/// and Android is the only client here. So this is the global instead of
/// Qt's, with the desktop behind it:
///
/// * a selection Android sets is read and becomes the desktop's
///   clipboard (QClipboard);
/// * the desktop's clipboard is offered as the selection to the client
///   whose window has the keyboard: when it gets the keyboard, and
///   whenever the clipboard changes while it has it.
///
/// Text only, as Android's side is. No drag and drop. It uses libwayland
/// and Qt's public API alone.
class Clipboard : public QObject
{
    Q_OBJECT

public:
    /// The global on `compositor`'s display, which must be created.
    explicit Clipboard(QWaylandCompositor *compositor);
    ~Clipboard() override;

    /// The text both sides have, as far as this knows.
    QString text() const;

    /// Whether anything is passed on, which it is unless set otherwise.
    /// Not shared, the desktop's text is taken back from Android if it has
    /// it, nothing more is offered, and what Android copies stays in
    /// Android, where it can still be pasted.
    bool shared() const;
    void setShared(bool shared);

    /// The most text passed on either way, in bytes of UTF-8: what is
    /// longer stays where it was copied. Android moves a clipboard in one
    /// binder call, which holds less than 1 MiB of its two-byte text.
    static constexpr qsizetype MaxBytes = 256 * 1024;

private:
    class State;
    State *m_state;
};
