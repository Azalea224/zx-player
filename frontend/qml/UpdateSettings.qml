import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

// The Settings tab's zx-player section: the installed version, whether a
// newer one is out, and how to get it, which depends on how this one was
// installed (CheckUpdate, docs/api.md). A view: SettingsPage binds it to an
// UpdateModel, and the tests to plain values.
ColumnLayout {
    id: section

    // The daemon can check for updates (capability `update`).
    property bool available: false
    // A check is underway, and one has answered.
    property bool checking: false
    property bool checked: false
    // The installed version and the newest release's, and whether that one
    // is newer.
    property string current: ""
    property string latest: ""
    // This window's own version and the daemon's, which is the older one
    // after an update of the package until the daemon restarts.
    property string own: ""
    property string service: ""
    property bool newer: false
    // The release's web page.
    property string url: ""
    // How zx-player was installed: `pacman`, `appimage` or `source`, and
    // the pacman package that owns it.
    property string install: ""
    property string packageName: ""
    // Why the last check failed, or empty.
    property string error: ""

    signal checkRequested()
    signal openRequested(string url)

    visible: available
    spacing: 8

    Label {
        text: qsTr("zx-player")
        font.weight: Font.DemiBold
        topPadding: 8
    }

    Frame {
        Layout.fillWidth: true
        padding: 12

        ColumnLayout {
            anchors.fill: parent
            spacing: 10

            RowLayout {
                Layout.fillWidth: true
                spacing: 12

                Label {
                    objectName: "installedVersion"
                    Layout.fillWidth: true
                    text: {
                        // The window's own; the daemon's where it is another
                        // (Main's banner says what to do about it).
                        const shown = section.own !== "" ? section.own : section.current;
                        if (shown === "")
                            return "";

                        if (section.own !== "" && section.service !== "" && section.service !== section.own)
                            return qsTr("Version %1, its service %2").arg(section.own).arg(section.service);

                        return qsTr("Version %1").arg(shown);
                    }
                    elide: Text.ElideRight
                }

                Button {
                    objectName: "releaseNotes"
                    visible: section.checked && section.newer && section.url !== ""
                    text: qsTr("Release notes")
                    onClicked: section.openRequested(section.url)
                }

                Button {
                    objectName: "checkUpdate"
                    enabled: !section.checking
                    text: section.checking ? qsTr("Checking…") : qsTr("Check for updates")
                    onClicked: section.checkRequested()
                }

            }

            Label {
                objectName: "zxUpdateStatus"
                Layout.fillWidth: true
                visible: text !== ""
                wrapMode: Text.Wrap
                text: {
                    if (section.checking)
                        return "";

                    if (section.error !== "")
                        return qsTr("Couldn't check for updates: %1").arg(section.error);

                    if (!section.checked)
                        return "";

                    if (!section.newer)
                        return qsTr("zx-player %1 is the newest version.").arg(section.current);

                    switch (section.install) {
                    case "pacman":
                        return qsTr("zx-player %1 is out. Take the package %2, or its PKGBUILD, from the release's page and install it again.").arg(section.latest).arg(section.packageName !== "" ? section.packageName : "zx-player");
                    case "appimage":
                        return qsTr("zx-player %1 is out. Download the new AppImage from its release page.").arg(section.latest);
                    }
                    return qsTr("zx-player %1 is out. Update the source tree, then build and install it again.").arg(section.latest);
                }
            }

        }

    }

}
