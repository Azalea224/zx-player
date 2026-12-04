import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import ZxPlayer.Style

// The Settings tab's Android section (docs/frontend.md, F9): Android's
// version and its updates, Google apps, the update server, the graphics
// driver, and a bar that applies what was picked. A view: SettingsPage
// binds it to an ImagesModel, and the tests to plain values.
Pane {
    id: page

    // What is installed (GetImages, docs/api.md).
    property bool supported: false
    property bool loaded: false
    property bool initialized: false
    property bool preinstalled: false
    property bool official: true
    property string systemType: ""
    property string systemChannel: ""
    property string vendorChannel: ""
    property string defaultSystemChannel: ""
    property string defaultVendorChannel: ""
    property date systemBuilt
    property bool nvidiaSetup: false
    property string nvidiaMode: ""
    property bool nvidiaNativeGl: false
    // How Android renders, the daemon's Gpu.
    property string gpu: ""
    // What the update servers offer (CheckImages).
    property bool checking: false
    property bool checked: false
    property string checkError: ""
    property var offered: []
    property string installedVersion: ""
    property string installedAndroid: ""
    property bool updateAvailable: false
    // A change underway (ImagesProgress).
    property string job: ""
    property string jobMessage: ""
    property real jobDone: 0
    property real jobTotal: 0
    // How the last change ended, `changed`, `cancelled` or `failed`, and
    // why: shown until the next one.
    property string result: ""
    property string resultMessage: ""
    // Sections of the Settings tab below Android's (SettingsPage's).
    property alias sections: moreSections.data
    // What is picked here. Empty, -1 or false keeps what is installed.
    property string pickedType: ""
    property string pickedDriver: ""
    property int pickedNativeGl: -1
    property bool pickedUpdate: false
    property bool editingServer: false
    property string pickedSystemChannel: ""
    property string pickedVendorChannel: ""
    readonly property string effectiveType: pickedType !== "" ? pickedType : systemType
    readonly property string installedDriver: nvidiaMode !== "" ? nvidiaMode : "official"
    readonly property string effectiveDriver: pickedDriver !== "" ? pickedDriver : installedDriver
    readonly property bool effectiveNativeGl: pickedNativeGl >= 0 ? pickedNativeGl === 1 : nvidiaNativeGl
    readonly property bool typeChanges: effectiveType !== systemType
    readonly property bool systemServerChanges: pickedSystemChannel !== "" && pickedSystemChannel !== systemChannel
    readonly property bool vendorServerChanges: pickedVendorChannel !== "" && pickedVendorChannel !== vendorChannel
    readonly property bool serverChanges: systemServerChanges || vendorServerChanges
    readonly property bool driverChanges: effectiveDriver !== installedDriver
    readonly property bool glChanges: effectiveDriver !== "official" && pickedNativeGl >= 0 && effectiveNativeGl !== nvidiaNativeGl
    readonly property bool downloads: typeChanges || serverChanges || pickedUpdate
    readonly property bool pending: downloads || driverChanges || glChanges
    readonly property bool canChange: supported && loaded && !preinstalled && job === ""
    // The system types to offer: those the server has, else the usual two.
    readonly property var types: {
        const known = ["VANILLA", "FOSS", "GAPPS"];
        const have = (offered ?? []).map((b) => {
            return b.type;
        });
        return known.filter((t) => {
            return have.length === 0 ? t !== "FOSS" : have.indexOf(t) >= 0 || t === systemType;
        });
    }

    signal checkRequested()
    signal changeRequested(var options)
    signal cancelRequested()

    // ChangeImages' options for what is picked.
    function options() {
        const o = {
        };
        if (typeChanges)
            o.system_type = effectiveType;

        if (systemServerChanges)
            o.system_channel = pickedSystemChannel;

        if (vendorServerChanges)
            o.vendor_channel = pickedVendorChannel;

        if (pickedUpdate)
            o.update = true;

        if (driverChanges)
            o.nvidia_mode = effectiveDriver;

        if (glChanges)
            o.nvidia_native_gl = effectiveNativeGl;

        return o;
    }

    function pickType(type: string) {
        pickedType = type === systemType ? "" : type;
    }

    function pickDriver(mode: string) {
        pickedDriver = mode === installedDriver ? "" : mode;
    }

    // Back to what is installed.
    function reset() {
        pickedType = "";
        pickedDriver = "";
        pickedNativeGl = -1;
        pickedUpdate = false;
        pickedSystemChannel = "";
        pickedVendorChannel = "";
        editingServer = false;
    }

    function apply() {
        result = "";
        resultMessage = "";
        changeRequested(options());
        reset();
    }

    // The download of the newest build of `type`, in bytes, 0 if unknown.
    function sizeOf(type: string) : real {
        const build = (offered ?? []).find((b) => {
            return b.type === type;
        });
        return build ? build.size : 0;
    }

    function formatSize(bytes: real) : string {
        return bytes >= 1e+09 ? qsTr("%1 GB").arg((bytes / 1e+09).toFixed(1)) : qsTr("%1 MB").arg(Math.max(1, Math.round(bytes / 1e+06)));
    }

    function dateText(date: date) : string {
        return isNaN(date.getTime()) ? "" : Qt.formatDate(date, "d MMM yyyy");
    }

    function typeName(type: string) : string {
        switch (type) {
        case "VANILLA":
            return qsTr("Without");
        case "GAPPS":
            return qsTr("With");
        case "FOSS":
            return qsTr("Free software only");
        }
        return type;
    }

    // What applying does, for the bar.
    function summary() : string {
        const parts = [];
        if (downloads) {
            const size = typeChanges && !serverChanges ? sizeOf(effectiveType) : 0;
            parts.push(size > 0 ? qsTr("Downloads %1 and stops Android while it switches.").arg(formatSize(size)) : qsTr("Downloads Android's images and stops Android while it switches."));
            parts.push(qsTr("Your apps and data stay."));
            if (typeChanges && systemType === "GAPPS")
                parts.push(qsTr("Apps that need Google services stop working."));

            if (serverChanges)
                parts.push(qsTr("Waydroid asks for your password to use another server."));

        } else {
            parts.push(qsTr("Stops Android while it switches."));
        }
        if (driverChanges || glChanges)
            parts.push(qsTr("Setting up the graphics driver asks for your password."));

        return parts.join(" ");
    }

    // The page: a rounded surface on the window.
    topPadding: 0
    leftPadding: 8
    rightPadding: 8
    bottomPadding: 8

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        ScrollView {
            id: scroll

            Layout.fillWidth: true
            Layout.fillHeight: true
            contentWidth: availableWidth

            ColumnLayout {
                x: Math.max(16, (scroll.availableWidth - width) / 2)
                width: Math.min(scroll.availableWidth - 32, 600)
                spacing: 8

                Item {
                    Layout.preferredHeight: 8
                }

                // Why nothing can be changed here.
                Label {
                    objectName: "unsupported"
                    Layout.fillWidth: true
                    visible: !page.supported
                    text: qsTr("Android's images can't be changed here: the zx-player service isn't running, or is older than this window.")
                    wrapMode: Text.Wrap
                }

                BusyIndicator {
                    Layout.alignment: Qt.AlignHCenter
                    visible: page.supported && !page.loaded
                    running: visible
                }

                // How the last change ended.
                Label {
                    objectName: "result"
                    Layout.fillWidth: true
                    visible: text !== ""
                    wrapMode: Text.Wrap
                    text: {
                        switch (page.result) {
                        case "changed":
                            return qsTr("Android's images changed. Start Android to use them.");
                        case "cancelled":
                            return page.resultMessage !== "" && page.resultMessage !== "Cancelled" ? qsTr("Not changed: %1.").arg(page.resultMessage) : qsTr("Cancelled. Android's images stay as they were.");
                        case "failed":
                            return qsTr("Couldn't change Android's images: %1").arg(page.resultMessage);
                        }
                        return "";
                    }
                }

                Label {
                    objectName: "preinstalled"
                    Layout.fillWidth: true
                    visible: page.loaded && page.preinstalled
                    text: qsTr("Android's images come with your system's packages, so they can't be changed here.")
                    wrapMode: Text.Wrap
                }

                Label {
                    visible: page.loaded
                    text: qsTr("Android")
                    font.weight: Font.DemiBold
                    topPadding: 8
                }

                Frame {
                    Layout.fillWidth: true
                    visible: page.loaded
                    enabled: page.canChange
                    padding: 12

                    ColumnLayout {
                        anchors.fill: parent
                        spacing: 10

                        // The version, and its updates.
                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 12

                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 2

                                Label {
                                    objectName: "version"
                                    text: page.installedAndroid !== "" ? qsTr("Android %1").arg(page.installedAndroid) : (page.initialized ? qsTr("Android") : qsTr("Not set up yet"))
                                }

                                Label {
                                    objectName: "build"
                                    Layout.fillWidth: true
                                    visible: text !== ""
                                    color: Theme.subtext
                                    wrapMode: Text.Wrap
                                    text: {
                                        const parts = [];
                                        if (page.installedVersion !== "")
                                            parts.push(qsTr("LineageOS %1").arg(page.installedVersion));

                                        const built = page.dateText(page.systemBuilt);
                                        if (built !== "")
                                            parts.push(qsTr("built %1").arg(built));

                                        const line = parts.join(qsTr(", "));
                                        return line.charAt(0).toUpperCase() + line.slice(1);
                                    }
                                }

                            }

                            Label {
                                objectName: "updateStatus"
                                visible: text !== ""
                                leftPadding: 10
                                rightPadding: 10
                                topPadding: 3
                                bottomPadding: 3
                                text: {
                                    if (page.checking)
                                        return qsTr("Checking…");

                                    if (page.checkError !== "")
                                        return qsTr("Couldn't check");

                                    if (page.pickedUpdate)
                                        return qsTr("Update picked");

                                    if (page.updateAvailable)
                                        return qsTr("Update available");

                                    return page.checked ? qsTr("Up to date") : "";
                                }
                                ToolTip.text: page.checkError
                                ToolTip.visible: page.checkError !== "" && statusHover.hovered
                                ToolTip.delay: 500

                                HoverHandler {
                                    id: statusHover
                                }

                                background: Rectangle {
                                    radius: height / 2
                                    color: Theme.control
                                }

                            }

                            Button {
                                objectName: "update"
                                visible: page.updateAvailable && !page.pickedUpdate && !page.checking
                                text: qsTr("Update")
                                onClicked: page.pickedUpdate = true
                            }

                            Button {
                                objectName: "checkUpdates"
                                visible: !page.updateAvailable || page.pickedUpdate || page.checking
                                enabled: !page.checking && page.initialized
                                text: qsTr("Check for updates")
                                onClicked: page.checkRequested()
                            }

                        }

                        // Google apps, the system image's type.
                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 12

                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 2

                                Label {
                                    text: qsTr("Google apps")
                                }

                                Label {
                                    Layout.fillWidth: true
                                    text: qsTr("Play Store and Google services")
                                    color: Theme.subtext
                                    wrapMode: Text.Wrap
                                }

                            }

                            // A picker: the thumb slides under the type picked.
                            Rectangle {
                                id: typePicker

                                readonly property Item current: [typeVanilla, typeFoss, typeGapps].find((button) => {
                                    return button.visible && button.checked;
                                }) ?? null

                                implicitWidth: typeRow.implicitWidth + 6
                                implicitHeight: typeRow.implicitHeight + 6
                                radius: height / 2
                                color: Theme.control

                                Rectangle {
                                    objectName: "typeThumb"
                                    x: typeRow.x + (typePicker.current ? typePicker.current.x : 0)
                                    y: typeRow.y
                                    width: typePicker.current ? typePicker.current.width : 0
                                    height: typeRow.height
                                    radius: height / 2
                                    visible: typePicker.current !== null
                                    color: Theme.accent

                                    Behavior on x {
                                        NumberAnimation {
                                            duration: Theme.durationMedium
                                            easing.type: Easing.OutCubic
                                        }

                                    }

                                    Behavior on width {
                                        NumberAnimation {
                                            duration: Theme.durationMedium
                                            easing.type: Easing.OutCubic
                                        }

                                    }

                                }

                                Row {
                                    id: typeRow

                                    x: 3
                                    y: 3
                                    spacing: 0

                                    SegmentButton {
                                        id: typeVanilla

                                        objectName: "type-VANILLA"
                                        visible: page.types.indexOf("VANILLA") >= 0
                                        text: page.typeName("VANILLA")
                                        checked: page.effectiveType === "VANILLA"
                                        onClicked: page.pickType("VANILLA")
                                    }

                                    SegmentButton {
                                        id: typeFoss

                                        objectName: "type-FOSS"
                                        visible: page.types.indexOf("FOSS") >= 0
                                        text: page.typeName("FOSS")
                                        checked: page.effectiveType === "FOSS"
                                        onClicked: page.pickType("FOSS")
                                    }

                                    SegmentButton {
                                        id: typeGapps

                                        objectName: "type-GAPPS"
                                        visible: page.types.indexOf("GAPPS") >= 0
                                        text: page.typeName("GAPPS")
                                        checked: page.effectiveType === "GAPPS"
                                        onClicked: page.pickType("GAPPS")
                                    }

                                }

                            }

                        }

                        // The update server.
                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 12

                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 2

                                Label {
                                    text: qsTr("Update server")
                                }

                                Label {
                                    objectName: "server"
                                    Layout.fillWidth: true
                                    text: page.official ? qsTr("Waydroid's own") : page.systemChannel
                                    color: Theme.subtext
                                    elide: Text.ElideMiddle
                                }

                            }

                            Button {
                                objectName: "changeServer"
                                text: page.editingServer ? qsTr("Keep this server") : qsTr("Change")
                                onClicked: {
                                    if (page.editingServer) {
                                        page.pickedSystemChannel = "";
                                        page.pickedVendorChannel = "";
                                    }
                                    page.editingServer = !page.editingServer;
                                }
                            }

                        }

                        GridLayout {
                            Layout.fillWidth: true
                            visible: page.editingServer
                            columns: 2
                            columnSpacing: 12
                            rowSpacing: 6

                            Label {
                                text: qsTr("System images")
                            }

                            TextField {
                                objectName: "systemChannel"
                                Layout.fillWidth: true
                                text: page.pickedSystemChannel !== "" ? page.pickedSystemChannel : page.systemChannel
                                placeholderText: "https://ota.example.org/system"
                                onTextEdited: page.pickedSystemChannel = text
                            }

                            Label {
                                text: qsTr("Vendor images")
                            }

                            TextField {
                                objectName: "vendorChannel"
                                Layout.fillWidth: true
                                text: page.pickedVendorChannel !== "" ? page.pickedVendorChannel : page.vendorChannel
                                placeholderText: "https://ota.example.org/vendor"
                                onTextEdited: page.pickedVendorChannel = text
                            }

                            Label {
                                Layout.columnSpan: 2
                                Layout.fillWidth: true
                                text: qsTr("Other servers can offer other Android versions. Waydroid asks for your password before it uses one, since it can't vouch for it.")
                                color: Theme.subtext
                                wrapMode: Text.Wrap
                            }

                            Button {
                                objectName: "officialServer"
                                Layout.columnSpan: 2
                                visible: page.defaultSystemChannel !== ""
                                flat: true
                                text: qsTr("Use Waydroid's own")
                                onClicked: {
                                    page.pickedSystemChannel = page.defaultSystemChannel;
                                    page.pickedVendorChannel = page.defaultVendorChannel;
                                }
                            }

                        }

                    }

                }

                Label {
                    visible: page.loaded
                    text: qsTr("Graphics driver")
                    font.weight: Font.DemiBold
                    topPadding: 8
                }

                Frame {
                    Layout.fillWidth: true
                    visible: page.loaded
                    enabled: page.canChange
                    padding: 12

                    ColumnLayout {
                        anchors.fill: parent
                        spacing: 4

                        ButtonGroup {
                            id: drivers
                        }

                        // waydroid-nvidia's modes (its README, "Driver modes").
                        RadioButton {
                            objectName: "driver-official"
                            visible: page.nvidiaSetup
                            text: qsTr("Waydroid's own")
                            checked: page.effectiveDriver === "official"
                            ButtonGroup.group: drivers
                            onClicked: page.pickDriver("official")
                        }

                        Label {
                            Layout.fillWidth: true
                            visible: page.nvidiaSetup
                            leftPadding: 24
                            text: qsTr("Draws on the CPU on Nvidia cards")
                            color: Theme.subtext
                            wrapMode: Text.Wrap
                        }

                        RadioButton {
                            objectName: "driver-nvidia-prolapse"
                            visible: page.nvidiaSetup
                            text: qsTr("NVK inside Android")
                            checked: page.effectiveDriver === "nvidia-prolapse"
                            ButtonGroup.group: drivers
                            onClicked: page.pickDriver("nvidia-prolapse")
                        }

                        Label {
                            Layout.fillWidth: true
                            visible: page.nvidiaSetup
                            leftPadding: 24
                            text: qsTr("waydroid-nvidia's default: video decoding, and the most driver versions")
                            color: Theme.subtext
                            wrapMode: Text.Wrap
                        }

                        RadioButton {
                            objectName: "driver-venus"
                            visible: page.nvidiaSetup
                            text: qsTr("Through the desktop's driver")
                            checked: page.effectiveDriver === "venus"
                            ButtonGroup.group: drivers
                            onClicked: page.pickDriver("venus")
                        }

                        Label {
                            Layout.fillWidth: true
                            visible: page.nvidiaSetup
                            leftPadding: 24
                            text: qsTr("waydroid-nvidia's Venus mode, the slowest")
                            color: Theme.subtext
                            wrapMode: Text.Wrap
                        }

                        RadioButton {
                            objectName: "driver-glibc-shim"
                            visible: page.nvidiaSetup
                            text: qsTr("Nvidia's own driver")
                            checked: page.effectiveDriver === "glibc-shim"
                            ButtonGroup.group: drivers
                            onClicked: page.pickDriver("glibc-shim")
                        }

                        Label {
                            Layout.fillWidth: true
                            visible: page.nvidiaSetup
                            leftPadding: 24
                            text: qsTr("waydroid-nvidia's glibc-shim mode")
                            color: Theme.subtext
                            wrapMode: Text.Wrap
                        }

                        Switch {
                            objectName: "nativeGl"
                            visible: page.nvidiaSetup && page.effectiveDriver !== "official"
                            text: qsTr("Android's own OpenGL ES driver instead of ANGLE")
                            checked: page.effectiveNativeGl
                            onToggled: page.pickedNativeGl = checked === page.nvidiaNativeGl && page.pickedDriver === "" ? -1 : (checked ? 1 : 0)
                        }

                        // Without waydroid-nvidia: how Android draws, and where
                        // Nvidia's drivers come from.
                        Label {
                            objectName: "rendering"
                            Layout.fillWidth: true
                            visible: !page.nvidiaSetup && text !== ""
                            wrapMode: Text.Wrap
                            text: {
                                switch (page.gpu) {
                                case "software":
                                    return qsTr("Android draws on the CPU here, because Waydroid has no driver for this GPU.");
                                case "hardware":
                                    return qsTr("Android draws with the GPU, through Waydroid's own drivers.");
                                }
                                return "";
                            }
                        }

                        Label {
                            objectName: "nvidiaNote"
                            Layout.fillWidth: true
                            visible: !page.nvidiaSetup
                            text: qsTr("On Nvidia cards, waydroid-nvidia adds GPU drivers inside Android. It replaces the waydroid package. Once it's installed, its drivers show up here.")
                            color: Theme.subtext
                            wrapMode: Text.Wrap
                        }

                        Button {
                            objectName: "aboutNvidia"
                            visible: !page.nvidiaSetup
                            flat: true
                            text: qsTr("About waydroid-nvidia")
                            onClicked: Qt.openUrlExternally("https://github.com/Shiro836/waydroid-nvidia")
                        }

                    }

                }

                ColumnLayout {
                    id: moreSections

                    Layout.fillWidth: true
                    spacing: 8
                }

                Item {
                    Layout.preferredHeight: 16
                }

            }

        }

        // What applying does, or how a change goes.
        Pane {
            objectName: "applyBar"
            Layout.fillWidth: true
            visible: page.job !== "" || (page.pending && page.canChange)
            padding: 12

            RowLayout {
                anchors.fill: parent
                spacing: 10

                // Picked, not applied yet.
                Label {
                    objectName: "summary"
                    Layout.fillWidth: true
                    visible: page.job === ""
                    text: page.summary()
                    wrapMode: Text.Wrap
                }

                Button {
                    objectName: "discard"
                    visible: page.job === ""
                    text: qsTr("Cancel")
                    onClicked: page.reset()
                }

                Button {
                    objectName: "apply"
                    visible: page.job === ""
                    highlighted: true
                    text: page.typeChanges ? qsTr("Switch") : (page.pickedUpdate && !page.serverChanges ? qsTr("Update") : qsTr("Apply"))
                    onClicked: page.apply()
                }

                // Underway.
                ColumnLayout {
                    Layout.fillWidth: true
                    visible: page.job !== ""
                    spacing: 4

                    Label {
                        objectName: "jobMessage"
                        Layout.fillWidth: true
                        text: page.jobMessage !== "" ? page.jobMessage : qsTr("Changing Android's images…")
                        elide: Text.ElideRight
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 10

                        ProgressBar {
                            objectName: "progress"
                            Layout.fillWidth: true
                            indeterminate: page.jobTotal <= 0
                            value: page.jobTotal > 0 ? page.jobDone / page.jobTotal : 0
                        }

                        Label {
                            objectName: "amount"
                            visible: page.jobTotal > 0
                            text: qsTr("%1 of %2").arg(Math.round(page.jobDone / 1e+06)).arg(page.formatSize(page.jobTotal))
                        }

                    }

                }

                Button {
                    objectName: "cancelJob"
                    visible: page.job !== ""
                    // waydroid-nvidia's setup runs as root: it can't be stopped.
                    enabled: page.job !== "driver"
                    text: qsTr("Cancel")
                    onClicked: page.cancelRequested()
                }

            }

            background: Rectangle {
                color: Theme.card
                radius: Theme.radiusCard
                border.width: 1
                border.color: Theme.outlineStrong
            }

        }

    }

    background: Rectangle {
        color: Theme.window

        Rectangle {
            anchors.fill: parent
            anchors.leftMargin: 8
            anchors.rightMargin: 8
            anchors.bottomMargin: 8
            radius: Theme.radiusPage
            color: Theme.page
        }

    }

}
