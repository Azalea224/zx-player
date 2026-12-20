import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ZxPlayer.Style

// The Settings tab's Display section (docs/frontend.md): the window's own
// settings (whether Android's screen follows the window, how many pixels
// it gets, the most frames a second, and the frame counter), and
// Android's screen density, the phone it says it is and its display's
// reconnect, which are Android's properties (GetTuning, docs/api.md).
// Those are picked first and applied together, since applying stops
// Android and asks for the password. Where the daemon has adb the density
// goes that way instead, at once (`densityLive`). A view: SettingsPage
// binds it to the settings' store and a TuningModel, and the tests to
// plain values.
ColumnLayout {
    id: section

    // The window's settings: `renderMode` as AndroidDisplay.renderSize
    // takes it, `fpsCap` in frames a second with 0 for the monitor's rate.
    property bool followWindow: false
    property string renderMode: ""
    // "16:9", or "window" for the window's own shape.
    property string screenShape: "16:9"
    readonly property bool wide: screenShape !== "window"
    property int fpsCap: 0
    property bool showFps: false
    // A floating window takes the shape of Android's screen.
    property bool fitWindow: true
    // A fixed resolution is exactly that on a 16:9 screen, and that high
    // with the window's shape otherwise.
    readonly property var renderModes: [{
        "mode": "",
        "name": qsTr("The window's size")
    }, {
        "mode": "75",
        "name": qsTr("75 % of the window")
    }, {
        "mode": "50",
        "name": qsTr("50 % of the window")
    }, {
        "mode": "2160",
        "name": wide ? qsTr("3840 × 2160 (4K)") : qsTr("2160p (4K)")
    }, {
        "mode": "1440",
        "name": wide ? qsTr("2560 × 1440") : qsTr("1440p")
    }, {
        "mode": "1080",
        "name": wide ? qsTr("1920 × 1080") : qsTr("1080p")
    }, {
        "mode": "900",
        "name": wide ? qsTr("1600 × 900") : qsTr("900p")
    }, {
        "mode": "720",
        "name": wide ? qsTr("1280 × 720") : qsTr("720p")
    }]
    readonly property var fpsCaps: [0, 120, 90, 60, 30]
    // The daemon has Android's properties (capability `tuning`), and has
    // told them.
    property bool available: false
    property bool loaded: false
    // They can be changed on this machine, or why not.
    property bool supported: false
    property string reason: ""
    // The density in Android's properties, in dpi, 0 for the image's own.
    property int density: 0
    // The daemon can set the density at once over adb (capability `adb`);
    // the one last asked for that way (the setting `androidDensity`), -1
    // for never and 0 for Android's own, which Android keeps and which
    // wins over its property; and why Android didn't take it, or empty.
    property bool densityLive: false
    property int liveDensity: -1
    property string densityError: ""
    // The density Android draws with, as far as the window knows.
    readonly property int shownDensity: densityLive && liveDensity > 0 ? liveDensity : density
    // The phone Android says it is: a profile's id, empty for the image's
    // own, `custom` for values set by hand; and the profiles on offer,
    // ids and names in the same order.
    property string device: ""
    property var devices: []
    property var deviceNames: []
    property bool reconnect: false
    // This machine's hwcomposer reads the reconnect property at all.
    property bool reconnectKnown: false
    // Android draws its own navigation bar under every app (the setting
    // `androidNavbar`), and the daemon can change that (capability `adb`).
    property bool navbar: true
    property bool navbarAvailable: false
    // Text copied on the desktop can be pasted in Android, and the other
    // way (the setting `shareClipboard`).
    property bool shareClipboard: true
    // A change is underway: Android stopping, the password dialog, the
    // change.
    property bool busy: false
    // Why the last change failed, or empty; and how the last one ended
    // (`changed`, or empty).
    property string error: ""
    property string result: ""
    // What is picked and not applied yet: -1 and null for nothing.
    property int pickedDensity: -1
    property var pickedReconnect: null
    property var pickedDevice: null
    // The densities on offer, with the ones that are set if they are
    // others.
    readonly property var densities: {
        const known = [0, 160, 200, 240, 280, 320, 400, 480];
        if (known.indexOf(density) < 0)
            known.push(density);

        if (liveDensity > 0 && known.indexOf(liveDensity) < 0)
            known.push(liveDensity);

        return known.sort((a, b) => {
            return a - b;
        });
    }
    // The device profiles on offer, the image's own first, and values set
    // by hand last where there are some: they can be seen, not picked.
    readonly property var deviceIds: {
        const ids = [""];
        for (let i = 0; i < devices.length; i++) {
            ids.push(devices[i]);
        }
        if (device === "custom")
            ids.push("custom");

        return ids;
    }
    readonly property var deviceLabels: {
        const labels = [qsTr("The image's own")];
        for (let i = 0; i < devices.length; i++) {
            labels.push(i < deviceNames.length ? deviceNames[i] : devices[i]);
        }
        if (device === "custom")
            labels.push(qsTr("Set by hand"));

        return labels;
    }
    // What "Apply" would send: only what differs from what is. Each
    // answer is one object literal: Qt's QML compiler (6.12) loses a
    // property set on an object afterwards, in the built app only, where
    // "Apply" then never had anything to send (seen 2026-12-04; the view
    // tests run the QML as it is written, and passed). The fuller cases
    // come first.
    readonly property bool densityPending: pickedDensity >= 0 && pickedDensity !== density
    readonly property bool reconnectPending: pickedReconnect !== null && pickedReconnect !== reconnect
    readonly property bool devicePending: pickedDevice !== null && pickedDevice !== device && pickedDevice !== "custom"
    readonly property var pending: {
        if (densityPending && devicePending && reconnectPending)
            return {
            "density": pickedDensity,
            "device": pickedDevice,
            "reconnect": pickedReconnect
        };

        if (densityPending && devicePending)
            return {
            "density": pickedDensity,
            "device": pickedDevice
        };

        if (densityPending && reconnectPending)
            return {
            "density": pickedDensity,
            "reconnect": pickedReconnect
        };

        if (devicePending && reconnectPending)
            return {
            "device": pickedDevice,
            "reconnect": pickedReconnect
        };

        if (densityPending)
            return {
            "density": pickedDensity
        };

        if (devicePending)
            return {
            "device": pickedDevice
        };

        if (reconnectPending)
            return {
            "reconnect": pickedReconnect
        };

        return {
        };
    }
    readonly property bool hasPending: densityPending || reconnectPending || devicePending

    signal followWindowRequested(bool follow)
    // One of the window's other settings, by its key in the store:
    // `renderSize`, `fpsCap`, `showFps`, `androidNavbar` or
    // `androidDensity`.
    signal settingRequested(string key, var value)
    signal changeRequested(var options)

    function densityName(dpi: int) : string {
        return dpi === 0 ? qsTr("Android's own") : qsTr("%1 dpi").arg(dpi);
    }

    // Forget what was picked: after a change, what is shows again.
    function reset() {
        pickedDensity = -1;
        pickedReconnect = null;
        pickedDevice = null;
    }

    // A density picked. Over adb it is asked for at once, and nothing
    // waits for "Apply", unless it is Android's own while its properties
    // set another: that one has to go too, with the password.
    function pickDensity(dpi: int) {
        result = "";
        if (!densityLive) {
            pickedDensity = dpi;
            return ;
        }
        settingRequested("androidDensity", dpi);
        pickedDensity = dpi === 0 && density !== 0 && supported ? 0 : -1;
    }

    spacing: 8

    Label {
        text: qsTr("Display")
        font.weight: Font.DemiBold
        topPadding: 8
    }

    Frame {
        Layout.fillWidth: true
        padding: 12

        ColumnLayout {
            anchors.fill: parent
            spacing: 14

            RowLayout {
                Layout.fillWidth: true
                spacing: 12

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2

                    Label {
                        id: followTitle

                        text: qsTr("Android's screen follows the window")
                    }

                    Label {
                        Layout.fillWidth: true
                        text: qsTr("After you resize the window, Android's screen takes the new size and apps lay themselves out again. Off, the screen keeps its size and the picture is scaled.")
                        color: Theme.subtext
                        wrapMode: Text.Wrap
                    }

                    Label {
                        objectName: "followNeedsReconnect"
                        Layout.fillWidth: true
                        visible: section.followWindow && section.available && section.loaded && section.reconnectKnown && !section.reconnect
                        text: qsTr("This machine's graphics driver only gives Android a new screen size with \"Reconnect the display on a new size\" below.")
                        color: Theme.warning
                        wrapMode: Text.Wrap
                    }

                }

                Switch {
                    objectName: "followWindow"
                    Accessible.name: followTitle.text
                    checked: section.followWindow
                    onToggled: {
                        section.followWindowRequested(checked);
                        checked = Qt.binding(() => {
                            return section.followWindow;
                        });
                    }
                }

            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 12

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2

                    Label {
                        id: shapeTitle

                        text: qsTr("Android's screen shape")
                    }

                    Label {
                        Layout.fillWidth: true
                        text: qsTr("16:9 is the shape games are made for, and an app's controls stay on its buttons however the window is sized; the picture gets bars where the window is another shape. With the window's shape it fills the window, and games move their buttons when it changes. From Android's next start.")
                        color: Theme.subtext
                        wrapMode: Text.Wrap
                    }

                }

                ComboBox {
                    objectName: "screenShape"
                    Accessible.name: shapeTitle.text
                    Layout.preferredWidth: 210
                    model: [qsTr("16:9"), qsTr("The window's")]
                    currentIndex: section.wide ? 0 : 1
                    onActivated: (index) => {
                        section.settingRequested("screenShape", index === 0 ? "16:9" : "window");
                        currentIndex = Qt.binding(() => {
                            return section.wide ? 0 : 1;
                        });
                    }
                }

            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 12

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2

                    Label {
                        id: renderTitle

                        text: qsTr("Android's resolution")
                    }

                    Label {
                        Layout.fillWidth: true
                        text: qsTr("A fixed resolution stays whatever the window does: the picture is scaled to fit it. Fewer pixels are less work for the graphics card, so games run faster. From Android's next start.")
                        color: Theme.subtext
                        wrapMode: Text.Wrap
                    }

                }

                ComboBox {
                    objectName: "renderMode"
                    Accessible.name: renderTitle.text
                    Layout.preferredWidth: 210
                    model: section.renderModes.map((entry) => {
                        return entry.name;
                    })
                    currentIndex: Math.max(0, section.renderModes.findIndex((entry) => {
                        return entry.mode === section.renderMode;
                    }))
                    onActivated: (index) => {
                        section.settingRequested("renderSize", section.renderModes[index].mode);
                        currentIndex = Qt.binding(() => {
                            return Math.max(0, section.renderModes.findIndex((entry) => {
                                return entry.mode === section.renderMode;
                            }));
                        });
                    }
                }

            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 12

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2

                    Label {
                        id: capTitle

                        text: qsTr("Frame rate limit")
                    }

                    Label {
                        Layout.fillWidth: true
                        text: qsTr("The most frames a second Android is told its screen shows. A lower limit keeps the machine cooler and quieter. From Android's next start.")
                        color: Theme.subtext
                        wrapMode: Text.Wrap
                    }

                }

                ComboBox {
                    objectName: "fpsCap"
                    Accessible.name: capTitle.text
                    Layout.preferredWidth: 210
                    model: section.fpsCaps.map((cap) => {
                        return cap === 0 ? qsTr("The monitor's") : qsTr("%1 fps").arg(cap);
                    })
                    currentIndex: Math.max(0, section.fpsCaps.indexOf(section.fpsCap))
                    onActivated: (index) => {
                        section.settingRequested("fpsCap", section.fpsCaps[index]);
                        currentIndex = Qt.binding(() => {
                            return Math.max(0, section.fpsCaps.indexOf(section.fpsCap));
                        });
                    }
                }

            }

            RowLayout {
                Layout.fillWidth: true
                visible: section.wide
                spacing: 12

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2

                    Label {
                        id: fitTitle

                        text: qsTr("Fit a floating window to Android's screen")
                    }

                    Label {
                        Layout.fillWidth: true
                        text: qsTr("While an app shows, a window that floats takes the screen's shape after a resize, so no bars are left. Tiled, maximized and fullscreen windows keep the size the desktop gives them.")
                        color: Theme.subtext
                        wrapMode: Text.Wrap
                    }

                }

                Switch {
                    objectName: "fitWindow"
                    Accessible.name: fitTitle.text
                    checked: section.fitWindow
                    onToggled: {
                        section.settingRequested("fitWindow", checked);
                        checked = Qt.binding(() => {
                            return section.fitWindow;
                        });
                    }
                }

            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 12

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2

                    Label {
                        id: fpsTitle

                        text: qsTr("Show frames per second")
                    }

                    Label {
                        Layout.fillWidth: true
                        text: qsTr("A number at the foot of the bar beside an app: how many frames a second the app draws.")
                        color: Theme.subtext
                        wrapMode: Text.Wrap
                    }

                }

                Switch {
                    objectName: "showFps"
                    Accessible.name: fpsTitle.text
                    checked: section.showFps
                    onToggled: {
                        section.settingRequested("showFps", checked);
                        checked = Qt.binding(() => {
                            return section.showFps;
                        });
                    }
                }

            }

            RowLayout {
                Layout.fillWidth: true
                visible: section.densityLive || (section.available && section.loaded)
                spacing: 12

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2

                    Label {
                        id: densityTitle

                        text: qsTr("Screen density")
                    }

                    Label {
                        objectName: "densityNote"
                        Layout.fillWidth: true
                        text: section.densityLive ? qsTr("How large Android draws everything: a lower number fits more on the screen, a higher one makes it bigger. It changes at once while Android runs, and Android keeps it.") : qsTr("How large Android draws everything: a lower number fits more on the screen, a higher one makes it bigger. Here it is set with Apply below; with adb (Android's platform tools) on this computer it would change at once.")
                        color: Theme.subtext
                        wrapMode: Text.Wrap
                    }

                    // Android's own was picked and its override is gone,
                    // but its properties still set a density.
                    Label {
                        objectName: "densityPropertyNote"
                        Layout.fillWidth: true
                        visible: section.densityLive && section.pickedDensity === 0 && section.densityPending && !section.busy
                        text: qsTr("Android's properties still set %1 dpi: press Apply below to take that out too.").arg(section.density)
                        color: Theme.warning
                        wrapMode: Text.Wrap
                    }

                    // A density set over adb earlier, and no adb now.
                    Label {
                        objectName: "densityOverrideNote"
                        Layout.fillWidth: true
                        visible: !section.densityLive && section.liveDensity > 0 && section.available && section.loaded
                        text: qsTr("%1 dpi was set over adb earlier. Android keeps that over the one here, and taking it back needs adb.").arg(section.liveDensity)
                        color: Theme.warning
                        wrapMode: Text.Wrap
                    }

                    Label {
                        objectName: "densityError"
                        Layout.fillWidth: true
                        visible: section.densityLive && section.densityError !== ""
                        text: qsTr("Android didn't take the density: %1").arg(section.densityError)
                        color: Theme.warning
                        wrapMode: Text.Wrap
                    }

                }

                ComboBox {
                    objectName: "density"
                    Accessible.name: densityTitle.text
                    Layout.preferredWidth: 210
                    enabled: !section.busy && (section.densityLive || section.supported)
                    model: section.densities.map(section.densityName)
                    currentIndex: section.densities.indexOf(section.pickedDensity >= 0 ? section.pickedDensity : section.shownDensity)
                    onActivated: (index) => {
                        section.pickDensity(section.densities[index]);
                        currentIndex = Qt.binding(() => {
                            return section.densities.indexOf(section.pickedDensity >= 0 ? section.pickedDensity : section.shownDensity);
                        });
                    }
                }

            }

            RowLayout {
                Layout.fillWidth: true
                visible: section.available && section.loaded && section.devices.length > 0
                spacing: 12

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2

                    Label {
                        id: deviceTitle

                        text: qsTr("Device profile")
                    }

                    Label {
                        objectName: "deviceNote"
                        Layout.fillWidth: true
                        text: qsTr("The phone Android says it is. Some games offer their higher graphics settings, or 90 and 120 frames a second, only on models they know. Only the brand, the maker and the model change. From Android's next start, with Apply below.")
                        color: Theme.subtext
                        wrapMode: Text.Wrap
                    }

                }

                ComboBox {
                    objectName: "device"
                    Accessible.name: deviceTitle.text
                    Layout.preferredWidth: 210
                    enabled: section.supported && !section.busy
                    model: section.deviceLabels
                    currentIndex: section.deviceIds.indexOf(section.pickedDevice !== null ? section.pickedDevice : section.device)
                    onActivated: (index) => {
                        section.result = "";
                        section.pickedDevice = section.deviceIds[index];
                        currentIndex = Qt.binding(() => {
                            return section.deviceIds.indexOf(section.pickedDevice !== null ? section.pickedDevice : section.device);
                        });
                    }
                }

            }

            RowLayout {
                Layout.fillWidth: true
                visible: section.available && section.loaded && section.reconnectKnown
                spacing: 12

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2

                    Label {
                        id: reconnectTitle

                        text: qsTr("Reconnect the display on a new size")
                    }

                    Label {
                        Layout.fillWidth: true
                        text: qsTr("Lets this machine's graphics driver give Android a screen of another size while it runs. The driver doesn't promise it on every Android image: if the picture freezes after a resize, turn it off again.")
                        color: Theme.subtext
                        wrapMode: Text.Wrap
                    }

                    // The switch shows the pick, which is nothing yet:
                    // it was taken for on (the maintainer, 2026-12-04).
                    Label {
                        objectName: "reconnectPending"
                        Layout.fillWidth: true
                        visible: section.reconnectPending && !section.busy
                        text: section.pickedReconnect ? qsTr("Not on yet: press Apply below.") : qsTr("Not off yet: press Apply below.")
                        color: Theme.warning
                        wrapMode: Text.Wrap
                    }

                }

                Switch {
                    objectName: "reconnect"
                    Accessible.name: reconnectTitle.text
                    enabled: section.supported && !section.busy
                    checked: section.pickedReconnect !== null ? section.pickedReconnect : section.reconnect
                    onToggled: {
                        section.result = "";
                        section.pickedReconnect = checked;
                        checked = Qt.binding(() => {
                            return section.pickedReconnect !== null ? section.pickedReconnect : section.reconnect;
                        });
                    }
                }

            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 12

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2

                    Label {
                        id: navbarTitle

                        text: qsTr("Android's navigation bar")
                    }

                    Label {
                        Layout.fillWidth: true
                        objectName: "navbarNote"
                        text: section.navbarAvailable ? qsTr("The bar with Back, Home and Recents that Android draws under every app. Off, apps get that space, and Back and Android home stay on the rail beside the app.") : qsTr("The bar with Back, Home and Recents that Android draws under every app. Taking it away needs adb (Android's platform tools) on this computer.")
                        color: Theme.subtext
                        wrapMode: Text.Wrap
                    }

                }

                Switch {
                    objectName: "navbar"
                    Accessible.name: navbarTitle.text
                    enabled: section.navbarAvailable
                    checked: section.navbar
                    onToggled: {
                        section.settingRequested("androidNavbar", checked);
                        checked = Qt.binding(() => {
                            return section.navbar;
                        });
                    }
                }

            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 12

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2

                    Label {
                        id: clipboardTitle

                        text: qsTr("Share the clipboard with Android")
                    }

                    Label {
                        Layout.fillWidth: true
                        text: qsTr("Text copied on this computer can be pasted in Android's apps, and text copied there on this computer. On, Android's apps can read what you last copied here whenever this window is in use.")
                        color: Theme.subtext
                        wrapMode: Text.Wrap
                    }

                }

                Switch {
                    objectName: "shareClipboard"
                    Accessible.name: clipboardTitle.text
                    checked: section.shareClipboard
                    onToggled: {
                        section.settingRequested("shareClipboard", checked);
                        checked = Qt.binding(() => {
                            return section.shareClipboard;
                        });
                    }
                }

            }

            RowLayout {
                Layout.fillWidth: true
                visible: section.available && section.loaded && section.supported
                spacing: 12

                Button {
                    objectName: "displayApply"
                    enabled: section.hasPending && !section.busy
                    text: qsTr("Apply")
                    highlighted: section.hasPending
                    onClicked: section.changeRequested(section.pending)
                }

                Label {
                    objectName: "displayApplyNote"
                    Layout.fillWidth: true
                    visible: section.hasPending && !section.busy
                    text: qsTr("Applying stops Android and asks for your password. It holds from Android's next start.")
                    color: Theme.subtext
                    wrapMode: Text.Wrap
                }

            }

            Label {
                objectName: "displayStatus"
                Layout.fillWidth: true
                visible: text !== ""
                wrapMode: Text.Wrap
                text: {
                    if (!section.available || !section.loaded)
                        return "";

                    if (!section.supported && section.densityLive)
                        return section.reason !== "" ? qsTr("Android's properties can't be changed on this system: %1.").arg(section.reason) : qsTr("Android's properties can't be changed on this system.");

                    if (!section.supported)
                        return section.reason !== "" ? qsTr("Density can't be changed on this system: %1.").arg(section.reason) : qsTr("Density can't be changed on this system.");

                    if (section.busy)
                        return qsTr("Stopping Android, then waiting for your password…");

                    if (section.error !== "")
                        return qsTr("Couldn't change it: %1").arg(section.error);

                    if (section.result === "changed")
                        return qsTr("Done. Start Android to see it.");

                    return "";
                }
            }

        }

    }

}
