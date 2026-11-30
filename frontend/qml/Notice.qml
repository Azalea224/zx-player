import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

// A message in the middle of the window, for the states that leave no app
// list to show. `command`, if any, can be selected and copied.
Item {
    id: notice

    property string title
    property string body
    property string command

    ColumnLayout {
        anchors.centerIn: parent
        width: Math.min(notice.width - 48, 520)
        spacing: 12

        Label {
            Layout.fillWidth: true
            text: notice.title
            font.pointSize: Application.font.pointSize * 1.5
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.Wrap
        }

        Label {
            Layout.fillWidth: true
            visible: text !== ""
            text: notice.body
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.Wrap
        }

        TextField {
            Layout.alignment: Qt.AlignHCenter
            // As wide as the command, which its default width may cut off.
            Layout.preferredWidth: Math.min(contentWidth + leftPadding + rightPadding + 2, notice.width - 48)
            visible: text !== ""
            text: notice.command
            readOnly: true
            selectByMouse: true
            font.family: "monospace"
            horizontalAlignment: TextInput.AlignHCenter
            // If it is still cut off, show its start.
            onTextChanged: cursorPosition = 0
        }

    }

}
