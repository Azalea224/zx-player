import QtQuick
import QtQuick.Templates as T

T.Label {
    color: enabled ? Theme.text : Theme.faint
    linkColor: Theme.info
}
