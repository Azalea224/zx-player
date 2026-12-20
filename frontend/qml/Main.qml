import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs
import QtQuick.Layouts
import ZxPlayer.Core
import ZxPlayer.Style

ApplicationWindow {
    // The command for this system, where one is known (InstallHints).

    id: window

    // Where Android is, for the main area (docs/frontend.md, "States").
    readonly property string situation: {
        if (!DaemonClient.available)
            return "noDaemon";

        if (DaemonClient.state === "running")
            return DaemonClient.ready ? "ready" : "booting";

        if (DaemonClient.state === "frozen")
            return "ready";

        return DaemonClient.state;
    }
    // What the main area says in each situation.
    readonly property var contents: ({
        "noDaemon": {
            "title": qsTr("The zx-player service isn't running"),
            "body": qsTr("zx-player needs its background service, zx-playerd, which is installed with it and didn't start. Start it with:"),
            "command": "systemctl --user start zx-playerd"
        },
        "unavailable": {
            "title": qsTr("Waydroid isn't installed"),
            "body": InstallHints.waydroidCommand !== "" ? qsTr("zx-player runs Android apps through Waydroid. Install it with the command below, then set it up with \"sudo waydroid init\". %1").arg(InstallHints.waydroidNote).trim() : qsTr("zx-player runs Android apps through Waydroid. Install it with your distribution's package manager, then set it up with:"),
            "command": InstallHints.waydroidCommand !== "" ? InstallHints.waydroidCommand : "sudo waydroid init"
        },
        "uninitialized": {
            "title": qsTr("Waydroid isn't set up"),
            "body": qsTr("Waydroid needs Android's system images once. Set it up with:"),
            "command": "sudo waydroid init"
        },
        "stopped": {
            "title": qsTr("Android is off"),
            "body": qsTr("Start Android to see and open your apps.")
        },
        "starting": {
            "title": qsTr("Starting Android"),
            "body": qsTr("This takes a few seconds, about a minute the first time.")
        },
        "booting": {
            "title": qsTr("Android is booting"),
            "body": qsTr("Your apps show up once it has finished.")
        },
        "stopping": {
            "title": qsTr("Stopping Android")
        },
        "loading": {
            "title": qsTr("Loading your apps…")
        },
        "listFailed": {
            "title": qsTr("Couldn't list your apps"),
            "body": apps.listError,
            "action": qsTr("Try again")
        },
        "empty": {
            "title": qsTr("No apps yet"),
            "body": qsTr("Apps installed in Android show up here.")
        },
        "noMatch": {
            "title": qsTr("No apps match “%1”").arg(apps.filterText.trim()),
            "body": qsTr("Try another name, or turn on All packages while Android is up."),
            "action": qsTr("Clear search")
        }
    })
    // Situations with nothing to show but a notice.
    readonly property bool blocked: situation === "noDaemon" || situation === "unavailable" || situation === "uninitialized"
    // What the daemon can do (Capabilities): anything else stays hidden.
    readonly property bool canLaunchApps: DaemonClient.capabilities.indexOf("launch") >= 0
    readonly property bool canInstall: DaemonClient.capabilities.indexOf("install") >= 0
    // Home offers a store while Android has none: no Play Store among the
    // apps, and none of the stores that can be added (frontend.md,
    // "Stores"). Until hidden, and not while a search narrows the apps.
    readonly property bool offerStores: !blocked && canInstall && storeList.available && storeList.loaded && storeList.stores.length > 0 && !storeList.anyInstalled && apps.loaded && apps.packages.indexOf("com.android.vending") < 0 && apps.filterText === "" && Settings.values.offerStores !== false
    // The apps opened this run after the compatibility list's warning.
    property var warned: []
    readonly property bool canRemove: DaemonClient.capabilities.indexOf("remove") >= 0
    readonly property bool removesSilently: DaemonClient.capabilities.indexOf("adb") >= 0
    // Android's own navigation bar, as Settings' Display section has it
    // (undefined while never set: then Android keeps what it has), and
    // whether the daemon can be told now. Told whenever either changes:
    // Android keeps it, and telling it again costs little.
    // An app from this window's own command line, not opened yet.
    property string owedLaunch: ""
    readonly property var navbarWanted: Settings.values.androidNavbar
    // Android's density as Settings' Display section last asked for it
    // over adb (undefined while never: then Android keeps what it has; 0
    // for its own), told as the navigation bar is. The daemon sends
    // Android nothing when it already has it.
    readonly property var densityWanted: Settings.values.androidDensity
    readonly property bool navbarTellable: removesSilently && situation === "ready"
    // The apps, also while Android is down, dimmed.
    readonly property bool showGrid: !blocked && apps.count > 0
    // The bar above the apps: their count, the filter, and installing.
    readonly property bool showToolbar: !blocked && (apps.count > 0 || situation === "ready")
    // An installed app to show once the list has it.
    property string revealPackage: ""
    // Where Android draws (F7): in this window, or outside it, on the
    // desktop, for a session started elsewhere.
    readonly property bool canShowAndroid: DaemonClient.capabilities.indexOf("display") >= 0
    readonly property bool androidUp: ["starting", "running", "frozen"].indexOf(DaemonClient.state) >= 0
    readonly property bool androidHere: androidUp && DaemonClient.display !== "" && DaemonClient.display === DaemonClient.ownDisplay
    readonly property bool androidElsewhere: canShowAndroid && androidUp && DaemonClient.display !== "" && DaemonClient.display !== DaemonClient.ownDisplay
    // Closing the window stops Android first, then quits (F7).
    property bool quitting: false
    // Android outside this window, stopped to start here.
    property bool restarting: false
    // An app's tab is current: not Home, nor Settings.
    readonly property bool appTabCurrent: tabs.currentIndex > 0 && tabs.currentIndex <= androidWindows.count
    // Device pixels per window unit, for Android's screen in pixels.
    readonly property real pixelRatio: Screen.devicePixelRatio
    readonly property var content: {
        if (!blocked && apps.filterText.trim() !== "" && apps.count === 0)
            return contents.noMatch;

        if (situation !== "ready")
            return contents[situation] ?? contents.loading;

        if (apps.loaded)
            return contents.empty;

        return apps.listError !== "" && !apps.loading ? contents.listFailed : contents.loading;
    }
    // Leaving fullscreen. A tiling compositor tells its tiled windows that
    // they are maximized, and Hyprland then leaves one that was fullscreen
    // maximized for real, at another size than before. So: the size the
    // window had outside fullscreen is kept, and one that comes back from
    // fullscreen maximized at a different size is asked to be normal
    // again. A window that was maximized before comes back as it was.
    property size restSize: Qt.size(width, height)
    // A floating window takes the shape of Android's screen while an app
    // shows (frontend.md, "A floating window fits Android's screen"): with
    // one shape for the screen, which the window doesn't change. The size
    // asked for last, and the size after the last fit.
    readonly property bool fitsScreen: Settings.values.fitWindow !== false && (Settings.values.screenShape ?? "16:9") === "16:9" && appTabCurrent && AndroidDisplay.screenFixed && visibility !== Window.FullScreen && visibility !== Window.Minimized && visibility !== Window.Hidden
    // The background mode's two waits, in seconds (Settings,
    // Performance): a minute and five unless the settings' file says
    // otherwise (`backgroundMuteAfter`, `backgroundFreezeAfter`).
    readonly property int muteSeconds: typeof Settings.values.backgroundMuteAfter === "number" && Settings.values.backgroundMuteAfter >= 1 ? Math.round(Settings.values.backgroundMuteAfter) : 60
    readonly property int freezeSeconds: typeof Settings.values.backgroundFreezeAfter === "number" && Settings.values.backgroundFreezeAfter >= 1 ? Math.round(Settings.values.backgroundFreezeAfter) : 300
    property size fitAsked: Qt.size(0, 0)
    property size fitLast: Qt.size(0, 0)
    property bool wasFullScreen: false

    // Scroll to the app just installed, once the list has it.
    function reveal() {
        if (revealPackage === "")
            return ;

        const row = apps.rowOf(revealPackage);
        if (row < 0)
            return ;

        grid.reveal(row, revealPackage);
        revealPackage = "";
    }

    // The Settings tab (F9), last among the tabs.
    function openSettings() {
        tabs.settingsOpen = true;
        tabs.currentIndex = tabs.settingsIndex;
    }

    function closeSettings() {
        if (tabs.currentIndex === tabs.settingsIndex)
            tabs.currentIndex = 0;

        tabs.settingsOpen = false;
    }

    function stopAndQuit() {
        quitting = true;
        if (DaemonClient.state === "stopped")
            Qt.quit();
        else
            DaemonClient.stop();
    }

    function restartHere() {
        restarting = true;
        DaemonClient.stop();
    }

    // The app the command line asked for waits until the daemon has said
    // how Android is: before that nothing can be opened or started.
    function payOwedLaunch() {
        if (owedLaunch === "" || ["ready", "stopped", "starting", "booting"].indexOf(situation) < 0)
            return ;

        const packageName = owedLaunch;
        owedLaunch = "";
        askOpenApp(packageName);
    }

    function tellNavbar() {
        if (navbarWanted !== undefined && navbarTellable)
            DaemonClient.setNavigationBar(navbarWanted !== false);

    }

    function tellDensity() {
        if (typeof densityWanted === "number" && densityWanted >= 0 && navbarTellable)
            DaemonClient.setDensity(densityWanted);

    }

    // An app asked for: by a click on its tile, this window's own command
    // line, or another zx-player's (WindowInstance). One the compatibility
    // list has as not supported is asked about first, once per run.
    function askOpenApp(packageName: string) {
        const known = CompatList.entry(packageName);
        if (known.state === "unsupported" && warned.indexOf(packageName) < 0 && androidWindows.rowOf(packageName) < 0) {
            compatDialog.ask(packageName, known, true);
            return ;
        }
        openApp(packageName);
    }

    function openApp(packageName: string) {
        const row = androidWindows.rowOf(packageName);
        if (row >= 0)
            tabs.currentIndex = row + 1;

        apps.launch(packageName);
    }

    // The window's size with Android's screen filling the stage: the side
    // the user changed last is kept, and with neither changed, the one
    // that leaves no bars by shrinking. A size that wouldn't fit the
    // monitor keeps the other side instead.
    function fitTarget() : size {
        const screen = AndroidDisplay.screenSize;
        const aspect = screen.width / screen.height;
        const stageWidth = pages.width - AndroidDisplay.railWidth;
        const stageHeight = pages.height;
        if (!(aspect > 0) || stageWidth <= 0 || stageHeight <= 0)
            return Qt.size(width, height);

        const byWidth = Qt.size(width, Math.round(stageWidth / aspect) + height - stageHeight);
        const byHeight = Qt.size(Math.round(stageHeight * aspect) + width - stageWidth, height);
        let keepWidth = stageWidth / stageHeight < aspect;
        if (fitLast.width > 0) {
            const across = Math.abs(width - fitLast.width) / fitLast.width;
            const down = Math.abs(height - fitLast.height) / fitLast.height;
            if (across !== down)
                keepWidth = across > down;

        }
        const target = keepWidth ? byWidth : byHeight;
        const fits = target.width <= Screen.desktopAvailableWidth && target.height <= Screen.desktopAvailableHeight && target.width >= minimumWidth && target.height >= minimumHeight;
        return fits ? target : (keepWidth ? byHeight : byWidth);
    }

    // Once the window's size has settled: ask the desktop whether the
    // window floats, unless it fits already. One ask per change: what
    // comes back after ours, taken or not, is left alone.
    function considerFit() {
        if (!fitsScreen)
            return ;

        const target = fitTarget();
        const asked = fitAsked;
        fitAsked = Qt.size(0, 0);
        if (asked.width > 0 || (Math.abs(target.width - width) <= 1 && Math.abs(target.height - height) <= 1)) {
            fitLast = Qt.size(width, height);
            return ;
        }
        placement.ask();
    }

    function keepRestSize() {
        if (visibility !== Window.FullScreen && !unmaximize.running)
            restSize = Qt.size(width, height);

    }

    // The theme's colors, for everything that reads the palette.
    palette.window: Theme.window
    palette.windowText: Theme.text
    palette.base: Theme.page
    palette.alternateBase: Theme.control
    palette.text: Theme.text
    palette.button: Theme.control
    palette.buttonText: Theme.text
    palette.highlight: Theme.accent
    palette.highlightedText: Theme.accentText
    palette.placeholderText: Theme.subtext
    palette.mid: Theme.controlHover
    palette.dark: Theme.accent
    palette.toolTipBase: Theme.control
    palette.toolTipText: Theme.text
    onWidthChanged: {
        keepRestSize();
        fitSettle.restart();
    }
    onHeightChanged: {
        keepRestSize();
        fitSettle.restart();
    }
    onFitsScreenChanged: fitSettle.restart()
    onVisibilityChanged: {
        if (wasFullScreen && visibility !== Window.FullScreen)
            unmaximize.restart();

        wasFullScreen = visibility === Window.FullScreen;
    }
    onNavbarWantedChanged: tellNavbar()
    onDensityWantedChanged: tellDensity()
    onSituationChanged: {
        payOwedLaunch();
        tuningHere.refresh();
    }
    onNavbarTellableChanged: {
        tellNavbar();
        tellDensity();
    }
    // Android's display ends with this window: stop Android first, after
    // asking while apps are open in it (F7). If the window quits anyway, the
    // daemon stops Android once this process has left the bus.
    onClosing: (close) => {
        if (quitting || !androidHere)
            return ;

        close.accepted = false;
        if (androidWindows.count > 0)
            closeDialog.open();
        else
            stopAndQuit();
    }
    Component.onCompleted: {
        DaemonClient.ownDisplay = AndroidDisplay.socketName;
        owedLaunch = WindowInstance.takePending();
        payOwedLaunch();
    }
    width: 960
    height: 640
    minimumWidth: 480
    minimumHeight: 320
    visible: true
    title: qsTr("zx-player")

    Timer {
        id: fitSettle

        interval: 400
        onTriggered: window.considerFit()
    }

    WindowPlacement {
        id: placement

        target: window
        onAnswered: (floating) => {
            if (!floating || !window.fitsScreen)
                return ;

            const target = window.fitTarget();
            window.fitAsked = target;
            placement.resize(target);
        }
        onRefused: window.fitAsked = Qt.size(0, 0)
    }

    Timer {
        id: unmaximize

        // Once the compositor has said the window's size out of fullscreen.
        interval: 150
        onTriggered: {
            if (window.visibility === Window.Maximized && (window.width !== window.restSize.width || window.height !== window.restSize.height))
                window.showNormal();
            else
                window.restSize = Qt.size(window.width, window.height);
        }
    }

    Item {
        anchors.fill: parent

        // The banners push Home and Settings down, and lie over an app's
        // tab: Android's screen keeps its size while one shows.
        ColumnLayout {
            id: banners

            z: 1
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            spacing: 0

            // The daemon's reason for its last failed transition.
            Banner {
                Layout.fillWidth: true
                floating: window.appTabCurrent
                text: DaemonClient.available ? DaemonClient.lastError : ""
            }

            // A call asked for here failing: Start, Stop, opening an app.
            Banner {
                id: failure

                objectName: "failure"
                tone: Theme.danger
                Layout.fillWidth: true
                floating: window.appTabCurrent
                timeout: 10000
            }

            // Where a screenshot went (F7).
            Banner {
                id: notice

                objectName: "notice"
                Layout.fillWidth: true
                floating: window.appTabCurrent
                timeout: 6000
            }

            // The daemon kept running through an update of the package, or
            // this window did.
            Banner {
                objectName: "otherVersion"
                tone: Theme.warning
                Layout.fillWidth: true
                floating: window.appTabCurrent
                text: {
                    switch (DaemonClient.versionState) {
                    case "older":
                        return DaemonClient.version !== "" ? qsTr("zx-player was updated to %1, but its service is still %2, so some features are missing.").arg(DaemonClient.ownVersion).arg(DaemonClient.version) : qsTr("zx-player was updated to %1, but its service is still an older version, so some features are missing.").arg(DaemonClient.ownVersion);
                    case "newer":
                        return qsTr("zx-player was updated to %1. Close this window and open it again to use it.").arg(DaemonClient.version);
                    }
                    return "";
                }
                action: DaemonClient.versionState === "older" ? qsTr("Restart the service") : ""
                onActionRequested: DaemonClient.restartService()
            }

            // Android started outside this window draws on the desktop (F7).
            Banner {
                objectName: "elsewhere"
                tone: Theme.warning
                Layout.fillWidth: true
                floating: window.appTabCurrent
                text: window.androidElsewhere && !window.restarting ? qsTr("Android is running outside this window, so its apps open on the desktop.") : ""
                action: qsTr("Restart it here")
                onActionRequested: window.restartHere()
            }

        }

        StackLayout {
            id: pages

            anchors.fill: parent
            anchors.topMargin: window.appTabCurrent ? 0 : banners.height
            currentIndex: tabs.currentIndex
            // Fullscreen is for an app's tab: as the app goes, Home comes
            // back in the window, with the top bar, and so does Settings.
            onCurrentIndexChanged: {
                if (!window.appTabCurrent && window.visibility === Window.FullScreen)
                    window.showNormal();

            }

            // Home: a rounded page on the window.
            Item {
                Rectangle {
                    anchors.fill: parent
                    anchors.leftMargin: 8
                    anchors.rightMargin: 8
                    anchors.bottomMargin: 8
                    radius: Theme.radiusPage
                    color: Theme.page
                }

                ColumnLayout {
                    anchors.fill: parent
                    anchors.leftMargin: 8
                    anchors.rightMargin: 8
                    anchors.bottomMargin: 8
                    spacing: 0

                    RowLayout {
                        Layout.fillWidth: true
                        Layout.leftMargin: 20
                        Layout.rightMargin: 20
                        Layout.topMargin: 16
                        Layout.bottomMargin: 4
                        spacing: 12
                        visible: window.showToolbar

                        Label {
                            text: qsTr("Your apps")
                            font.pointSize: Application.font.pointSize * 1.25
                            font.weight: Font.DemiBold
                        }

                        Label {
                            Layout.fillWidth: true
                            Layout.alignment: Qt.AlignBaseline
                            text: apps.count
                            color: Theme.subtext
                        }

                        TextField {
                            id: search

                            objectName: "search"
                            Layout.preferredWidth: 200
                            visible: apps.count > 0 || apps.filterText !== ""
                            placeholderText: qsTr("Search apps")
                            onTextChanged: apps.filterText = text
                        }

                        // Every package comes from Android: on only while it is up, but
                        // it can always go off again.
                        Switch {
                            visible: apps.count > 0 || apps.filterText !== ""
                            enabled: apps.showAll || window.situation === "ready"
                            text: qsTr("All packages")
                            checked: apps.showAll
                            onToggled: apps.showAll = checked
                        }

                        Button {
                            visible: window.canInstall
                            enabled: window.situation === "ready"
                            highlighted: true
                            icon.name: "list-add-symbolic"
                            text: qsTr("Install app…")
                            onClicked: fileDialog.open()
                        }

                    }

                    StoresOffer {
                        objectName: "storesOffer"
                        Layout.fillWidth: true
                        Layout.leftMargin: 20
                        Layout.rightMargin: 20
                        Layout.topMargin: 8
                        visible: window.offerStores
                        stores: storeList.stores
                        androidReady: window.situation === "ready"
                        pending: changes.pendingStores
                        onInstallRequested: (id, name) => {
                            changes.installStore(id, name);
                        }
                        onDetailsRequested: window.openSettings()
                        onHideRequested: Settings.set("offerStores", false)
                    }

                    Notice {
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        visible: !window.showGrid
                        title: window.content.title
                        body: window.content.body ?? ""
                        command: window.content.command ?? ""
                        action: window.content.action ?? ""
                        // Listing failed, or the search found nothing.
                        onActionRequested: {
                            if (window.content === window.contents.noMatch)
                                search.clear();
                            else
                                apps.refresh();
                        }
                    }

                    AppGrid {
                        id: grid

                        objectName: "grid"
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        // Tiles in line with the heading, 20 from the edge.
                        Layout.leftMargin: 16
                        Layout.rightMargin: 16
                        Layout.topMargin: 8
                        Layout.bottomMargin: 8
                        visible: window.showGrid
                        model: apps
                        // While Android is off or coming up too: the app then waits for
                        // it, and a click starts it if it is off (F6).
                        canLaunch: window.canLaunchApps && ["ready", "stopped", "starting", "booting"].indexOf(window.situation) >= 0
                        canRemove: window.situation === "ready" && window.canRemove
                        // With adb the daemon removes without Android's own
                        // dialog, so the window asks; without, that dialog
                        // does (api.md, `RemoveApp`).
                        onRemoveRequested: (packageName, name) => {
                            if (window.removesSilently)
                                removeDialog.ask(packageName, name);
                            else
                                changes.remove(packageName, name);
                        }
                        onLaunchRequested: (packageName) => {
                            // An app with a window already: its tab, as Android brings it back.
                            window.askOpenApp(packageName);
                        }
                        compatOf: (packageName) => {
                            return CompatList.entry(packageName);
                        }
                        onCompatRequested: (packageName) => {
                            compatDialog.ask(packageName, CompatList.entry(packageName), false);
                        }
                    }

                }

            }

            Repeater {
                model: androidWindows

                AndroidView {
                    current: StackLayout.isCurrentItem && Window.active
                    showFps: Settings.values.showFps === true
                }

            }

            // After the apps' pages, as its tab comes after theirs (F9).
            SettingsPage {
                objectName: "settingsPage"
                gameModeAvailable: gameMode.available
                navbarAvailable: window.removesSilently
                densityLive: window.removesSilently
                storesAvailable: storeList.available && window.canInstall
                storesLoaded: storeList.loaded
                stores: storeList.stores
                androidReady: window.situation === "ready"
                storesPending: changes.pendingStores
                onStoreInstallRequested: (id, name) => {
                    changes.installStore(id, name);
                }
                gameModeActive: gameMode.active
                gameModeLacksGroup: gameMode.lacksGroup
                backgroundAvailable: rest.available
                backgroundCanMute: rest.canMute
                backgroundLevel: rest.level
                muteSeconds: window.muteSeconds
                freezeSeconds: window.freezeSeconds
            }

        }

        // Installs and removals, as a browser shows its status: bottom
        // left, over whatever is there, and no wider than it needs.
        ChangesPanel {
            objectName: "changesPanel"
            silentRemoval: window.removesSilently
            z: 2
            anchors.left: parent.left
            anchors.bottom: parent.bottom
            anchors.leftMargin: 12
            anchors.bottomMargin: 12
            width: Math.min(460, parent.width - AndroidDisplay.railWidth - 24)
            visible: count > 0
            model: changes
            nameOf: (packageName) => {
                return apps.nameOf(packageName);
            }
            onDismissRequested: (row) => {
                return changes.dismiss(row);
            }
        }

    }

    // Apps dropped anywhere on the window are installed: .apk files, and
    // the archives of several (.xapk, .apks, .apkm).
    DropArea {
        id: dropArea

        anchors.fill: parent
        enabled: window.canInstall && window.situation === "ready"
        onEntered: (drag) => {
            drag.accepted = drag.hasUrls && drag.urls.some((url) => {
                return changes.installable(url);
            });
        }
        onDropped: (drop) => {
            for (const url of drop.urls) {
                if (changes.installable(url))
                    changes.install(url);

            }
            drop.accept();
        }

        Rectangle {
            anchors.fill: parent
            visible: dropArea.containsDrag
            radius: Theme.radiusPage
            color: Theme.tint(Theme.accent, 0.18)
            border.width: 2
            border.color: Theme.accent

            Label {
                anchors.centerIn: parent
                text: qsTr("Drop to install")
                font.pointSize: Application.font.pointSize * 1.5
            }

        }

    }

    FileDialog {
        id: fileDialog

        title: qsTr("Install apps")
        fileMode: FileDialog.OpenFiles
        nameFilters: [qsTr("Android apps (%1)").arg(changes.installablePatterns().join(" "))]
        onAccepted: {
            for (const file of selectedFiles) changes.install(file)
        }
    }

    ChangeQueue {
        id: changes

        objectName: "changes"
        client: DaemonClient
    }

    StoresModel {
        id: storeList

        client: DaemonClient
    }

    Connections {
        function onInstalled(packageName: string) {
            window.revealPackage = packageName;
            window.reveal();
            // A store, maybe: its row says so at once.
            storeList.refresh();
        }

        target: changes
    }

    // Android's display: this window, as a Wayland compositor (F7).
    AndroidWindows {
        id: androidWindows

        objectName: "androidWindows"
        // Android shows a new window: its tab.
        onWindowAdded: (row) => {
            tabs.currentIndex = row + 1;
        }
        onCountChanged: {
            // Settings stays, after the remaining apps.
            const settings = tabs.settingsOpen && tabs.currentIndex === count + 1;
            if (tabs.currentIndex > count && !settings)
                tabs.currentIndex = 0;

        }
    }

    // The theme and accent chosen in Settings, Appearance.
    Binding {
        target: ThemeStore
        property: "theme"
        value: Settings.values.theme ?? ""
    }

    Binding {
        target: ThemeStore
        property: "accentName"
        value: Settings.values.accent ?? ""
    }

    // A theme's own font, where it names one.
    Binding {
        target: window
        property: "font.family"
        value: ThemeStore.font
        when: ThemeStore.font !== ""
    }

    // GameMode for as long as an app is open here, where it is asked for
    // (Settings, Performance), and not for an Android that is frozen.
    GameMode {
        id: gameMode

        wanted: Settings.values.gameMode === true && androidWindows.count > 0 && rest.level !== "frozen"
    }

    // The background mode (Settings, Performance): with an app open here
    // and none of zx-player's windows the active one, Android is muted,
    // then frozen, and woken when the window is used again. Never frozen
    // while the window installs or removes something.
    BackgroundMode {
        id: rest

        objectName: "background"
        client: DaemonClient
        enabled: Settings.values.backgroundMode === true
        used: Application.state === Qt.ApplicationActive
        eligible: window.androidHere && window.situation === "ready" && androidWindows.count > 0
        busy: changes.active
        muteAfter: window.muteSeconds * 1000
        freezeAfter: window.freezeSeconds * 1000
    }

    // Whether this machine's hwcomposer follows a resize (GetTuning),
    // asked again as Android's state changes: the property is set with
    // Android stopped.
    TuningModel {
        id: tuningHere

        client: DaemonClient
    }

    AndroidCompositor {
        outputWindow: window
        windows: androidWindows
        // From Settings' Display section, and only where Android takes a
        // new size: a hwcomposer that needs its reconnect property for
        // that (waydroid-nvidia's) and hasn't got it keeps its old size
        // and shows a part of it, so there the picture is scaled instead.
        followsWindow: Settings.values.followWindow === true && tuningHere.loaded && (!tuningHere.reconnectKnown || tuningHere.reconnect)
        renderMode: Settings.values.renderSize ?? ""
        // 16:9 unless the window's shape is asked for (frontend.md, F8,
        // "One shape").
        shape: Settings.values.screenShape ?? "16:9"
        fpsCap: Settings.values.fpsCap ?? 0
        sharesClipboard: Settings.values.shareClipboard !== false
        // Android's screen when Android starts: the stage beside the rail.
        stageSize: Qt.size(Math.round((pages.width - AndroidDisplay.railWidth) * window.pixelRatio), Math.round(pages.height * window.pixelRatio))
    }

    Connections {
        function onScreenshotSaved(path: string) {
            notice.show(qsTr("Screenshot saved to %1").arg(path));
        }

        function onScreenshotFailed(reason: string) {
            failure.show(qsTr("Couldn't save the screenshot: %1").arg(reason));
        }

        target: AndroidDisplay
    }

    Connections {
        function onLaunchRequested(packageName: string) {
            window.askOpenApp(packageName);
        }

        function onActivateRequested() {
            // As far as the desktop lets a window come forward by itself.
            window.show();
            window.raise();
            window.requestActivate();
        }

        target: WindowInstance
    }

    AppListModel {
        id: apps

        objectName: "apps"
        client: DaemonClient
    }

    Connections {
        function onFailed(method: string, packageName: string, error: string, message: string) {
            if (method === "ListApps" || method === "ListCachedApps") {
                // Before the first list, the main area says it (listFailed).
                if (apps.loaded)
                    failure.show(qsTr("Couldn't refresh the app list: %1").arg(message));

                return ;
            }
            failure.show(qsTr("Couldn't open %1: %2").arg(apps.nameOf(packageName)).arg(message));
        }

        function onCountChanged() {
            window.reveal();
        }

        target: apps
    }

    Connections {
        function onFailed(method: string, error: string, message: string) {
            // The daemon stops Android anyway once this process has gone.
            if (method === "Stop" && window.quitting) {
                Qt.quit();
                return ;
            }
            if (method === "RestartService") {
                failure.show(qsTr("Couldn't restart the zx-player service: %1. Log out and in again, or run: systemctl --user restart zx-playerd").arg(message));
                return ;
            }
            window.restarting = false;
            failure.show(method === "Stop" ? qsTr("Couldn't stop Android: %1").arg(message) : qsTr("Couldn't start Android: %1").arg(message));
        }

        function onStateChanged() {
            if (DaemonClient.state !== "stopped")
                return ;

            // The next boot's screen matches the window then.
            AndroidDisplay.releaseScreenSize();
            if (window.quitting) {
                Qt.quit();
            } else if (window.restarting) {
                window.restarting = false;
                DaemonClient.start();
            }
        }

        target: DaemonClient
    }

    // What the compatibility list says of an app: before opening one
    // that isn't supported, or from its tile's menu.
    Dialog {
        id: compatDialog

        property string packageName
        property var known: ({
        })
        // Asked before opening: accepting opens the app.
        property bool opening: false

        function ask(packageName, known, opening) {
            compatDialog.packageName = packageName;
            compatDialog.known = known;
            compatDialog.opening = opening;
            open();
        }

        objectName: "compatDialog"
        anchors.centerIn: Overlay.overlay
        modal: true
        title: {
            switch (known.state) {
            case "unsupported":
                return qsTr("%1 isn't supported").arg(known.name);
            case "broken":
                return qsTr("%1 doesn't run here").arg(known.name);
            case "issues":
                return qsTr("%1 runs with trouble").arg(known.name);
            default:
                return qsTr("%1 runs here").arg(known.name ?? "");
            }
        }
        onAccepted: {
            if (!opening)
                return ;

            window.warned = window.warned.concat([packageName]);
            window.openApp(packageName);
        }

        ColumnLayout {
            width: Math.min(460, window.width * 0.8)
            spacing: 8

            Label {
                objectName: "compatNote"
                Layout.fillWidth: true
                visible: text !== ""
                text: compatDialog.known.note ?? ""
                wrapMode: Text.Wrap
            }

            Label {
                objectName: "compatSeen"
                Layout.fillWidth: true
                visible: text !== ""
                color: Theme.subtext
                wrapMode: Text.Wrap
                text: {
                    const known = compatDialog.known;
                    const parts = [known.checked ?? "", known.hardware ?? "", known.layer ?? ""].filter((part) => {
                        return part !== "";
                    });
                    return parts.length > 0 ? qsTr("Seen: %1").arg(parts.join(", ")) : "";
                }
            }

        }

        footer: DialogButtonBox {
            Button {
                objectName: "compatOpen"
                visible: compatDialog.opening
                text: qsTr("Open anyway")
                DialogButtonBox.buttonRole: DialogButtonBox.AcceptRole
            }

            Button {
                text: compatDialog.opening ? qsTr("Cancel") : qsTr("Close")
                DialogButtonBox.buttonRole: DialogButtonBox.RejectRole
            }

        }

    }

    Dialog {
        id: removeDialog

        property string packageName
        property string name

        function ask(packageName, name) {
            removeDialog.packageName = packageName;
            removeDialog.name = name;
            open();
        }

        objectName: "removeDialog"
        anchors.centerIn: Overlay.overlay
        modal: true
        title: qsTr("Uninstall %1?").arg(name)
        onAccepted: changes.remove(packageName, name)

        Label {
            width: Math.min(implicitWidth, window.width * 0.8)
            text: qsTr("The app and everything it saved in Android are removed.")
            wrapMode: Text.Wrap
        }

        footer: DialogButtonBox {
            Button {
                objectName: "removeConfirm"
                text: qsTr("Uninstall")
                DialogButtonBox.buttonRole: DialogButtonBox.AcceptRole
            }

            Button {
                text: qsTr("Cancel")
                DialogButtonBox.buttonRole: DialogButtonBox.RejectRole
            }

        }

    }

    Dialog {
        id: closeDialog

        objectName: "closeDialog"
        anchors.centerIn: Overlay.overlay
        modal: true
        title: qsTr("Stop Android?")
        onAccepted: window.stopAndQuit()

        Label {
            width: Math.min(implicitWidth, window.width * 0.8)
            text: qsTr("Android runs in this window. Closing it stops Android and the apps open in it.")
            wrapMode: Text.Wrap
        }

        footer: DialogButtonBox {
            Button {
                text: qsTr("Stop and close")
                DialogButtonBox.buttonRole: DialogButtonBox.AcceptRole
            }

            Button {
                text: qsTr("Cancel")
                DialogButtonBox.buttonRole: DialogButtonBox.RejectRole
            }

        }

    }

    header: StatusHeader {
        // Hidden while an app's tab is fullscreen.
        visible: window.visibility !== Window.FullScreen || !window.appTabCurrent
        available: DaemonClient.available
        daemonState: DaemonClient.state
        ready: DaemonClient.ready
        busy: DaemonClient.busy
        gpu: DaemonClient.gpu
        qtMismatch: AndroidDisplay.qtMismatch
        qtBuiltWith: AndroidDisplay.qtBuiltWith
        qtRunning: AndroidDisplay.qtRunning
        onStartRequested: DaemonClient.start()
        onStopRequested: DaemonClient.stop()
        onSettingsRequested: window.openSettings()

        // Home, the app grid, and one tab per open Android app (F7).
        AppTabs {
            id: tabs

            objectName: "tabs"
            anchors.verticalCenter: parent.verticalCenter
            width: Math.min(implicitWidth, parent.width)
            windows: androidWindows
            appModel: apps
            onOpenRequested: (packageName) => {
                apps.launch(packageName);
            }
            onSettingsCloseRequested: window.closeSettings()
        }

    }

}
