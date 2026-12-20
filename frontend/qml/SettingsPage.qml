import QtQuick
import QtQuick.Layouts
import ZxPlayer.Core
import ZxPlayer.Style

// The Settings tab (docs/frontend.md, F9): Android's images, through an
// ImagesModel, which asks the update servers once the tab first shows; and
// Android's network, through a NetworkModel; ARM translation, through a
// TranslationModel; the stores to add, through a StoresModel and the
// window's change queue; the display, through the settings' store and a
// TuningModel; and zx-player's own updates, through an UpdateModel, which
// asks once, as the tab first shows.
ImagesSettings {
    id: settings

    // GameMode as the window has it (Main.qml): installed, and on now.
    property bool gameModeAvailable: false
    property bool gameModeActive: false
    property bool gameModeLacksGroup: false
    // The background mode as the window has it (Main.qml).
    property bool backgroundAvailable: false
    property bool backgroundCanMute: false
    property string backgroundLevel: ""
    property int muteSeconds: 60
    property int freezeSeconds: 300
    // The daemon can take Android's navigation bar away (capability `adb`).
    property bool navbarAvailable: false
    // And set Android's density at once (the same capability).
    property bool densityLive: false
    // The stores to add (Main.qml's StoresModel), whether Android can
    // take an install now, and the ones the window is installing.
    property bool storesAvailable: false
    property bool storesLoaded: false
    property var stores: []
    property bool androidReady: false
    property var storesPending: []

    signal storeInstallRequested(string id, string name)

    supported: images.supported
    loaded: images.loaded
    initialized: images.initialized
    preinstalled: images.preinstalled
    official: images.official
    systemType: images.systemType
    systemChannel: images.systemChannel
    vendorChannel: images.vendorChannel
    defaultSystemChannel: images.defaultSystemChannel
    defaultVendorChannel: images.defaultVendorChannel
    systemBuilt: images.systemBuilt
    nvidiaSetup: images.nvidiaSetup
    nvidiaMode: images.nvidiaMode
    nvidiaNativeGl: images.nvidiaNativeGl
    gpu: DaemonClient.gpu
    checking: images.checking
    checked: images.checked
    checkError: images.checkError
    offered: images.offered
    installedVersion: images.installedVersion
    installedAndroid: images.installedAndroid
    updateAvailable: images.updateAvailable
    job: images.job
    jobMessage: images.jobMessage
    jobDone: images.jobDone
    jobTotal: images.jobTotal
    onCheckRequested: images.check()
    onChangeRequested: (options) => {
        images.change(options);
    }
    onCancelRequested: images.cancel()
    onVisibleChanged: {
        if (visible && loaded && initialized && !checked && !checking)
            images.check();

        if (visible) {
            network.refresh();
            translation.refresh();
            tuning.refresh();
        }
        if (visible && update.available && !update.checked && !update.checking)
            update.check();

    }
    onLoadedChanged: {
        if (visible && loaded && initialized && !checked && !checking)
            images.check();

    }
    sections: [
        AppearanceSettings {
            Layout.fillWidth: true
            themes: ThemeStore.themes
            current: ThemeStore.current
            accents: ThemeStore.accents
            currentAccent: ThemeStore.currentAccent
            problems: ThemeStore.problems
            customDirectory: ThemeStore.customDirectory
            onThemeRequested: (id) => {
                Settings.set("theme", id);
            }
            onAccentRequested: (name) => {
                Settings.set("accent", name);
            }
            onFolderRequested: {
                if (ThemeStore.makeCustomDirectory())
                    Qt.openUrlExternally("file://" + ThemeStore.customDirectory);

            }
        },
        DisplaySettings {
            id: displaySection

            Layout.fillWidth: true
            followWindow: Settings.values.followWindow === true
            renderMode: Settings.values.renderSize ?? ""
            screenShape: Settings.values.screenShape ?? "16:9"
            fpsCap: Settings.values.fpsCap ?? 0
            showFps: Settings.values.showFps === true
            fitWindow: Settings.values.fitWindow !== false
            available: tuning.available
            loaded: tuning.loaded
            supported: tuning.supported
            reason: tuning.reason
            density: tuning.density
            densityLive: settings.densityLive
            liveDensity: typeof Settings.values.androidDensity === "number" ? Settings.values.androidDensity : -1
            densityError: DaemonClient.densityError
            device: tuning.device
            devices: tuning.devices
            deviceNames: tuning.deviceNames
            reconnect: tuning.reconnect
            reconnectKnown: tuning.reconnectKnown
            navbar: Settings.values.androidNavbar !== false
            navbarAvailable: settings.navbarAvailable
            shareClipboard: Settings.values.shareClipboard !== false
            busy: tuning.busy
            error: tuning.error
            onFollowWindowRequested: (follow) => {
                Settings.set("followWindow", follow);
            }
            onSettingRequested: (key, value) => {
                Settings.set(key, value);
            }
            onChangeRequested: (options) => {
                tuning.set(options);
            }
        },
        PerformanceSettings {
            Layout.fillWidth: true
            gameMode: Settings.values.gameMode === true
            gameModeAvailable: settings.gameModeAvailable
            gameModeActive: settings.gameModeActive
            gameModeLacksGroup: settings.gameModeLacksGroup
            backgroundMode: Settings.values.backgroundMode === true
            backgroundAvailable: settings.backgroundAvailable
            backgroundCanMute: settings.backgroundCanMute
            backgroundLevel: settings.backgroundLevel
            muteSeconds: settings.muteSeconds
            freezeSeconds: settings.freezeSeconds
            onSettingRequested: (key, value) => {
                Settings.set(key, value);
            }
        },
        NetworkSettings {
            Layout.fillWidth: true
            available: network.available
            loaded: network.loaded
            supported: network.supported
            reason: network.reason
            quicBlocked: network.quicBlocked
            busy: network.busy
            error: network.error
            onQuicBlockRequested: (blocked) => {
                network.setQuicBlocked(blocked);
            }
        },
        TranslationSettings {
            id: translationSection

            Layout.fillWidth: true
            available: translation.available
            loaded: translation.loaded
            supported: translation.supported
            reason: translation.reason
            installed: translation.installed
            recommended: translation.recommended
            layers: translation.layers
            busy: translation.busy
            job: translation.job
            done: translation.done
            total: translation.total
            error: translation.error
            onChangeRequested: (layer) => {
                translation.set(layer);
            }
        },
        StoresSettings {
            Layout.fillWidth: true
            available: settings.storesAvailable
            loaded: settings.storesLoaded
            stores: settings.stores
            androidReady: settings.androidReady
            pending: settings.storesPending
            onInstallRequested: (id, name) => {
                settings.storeInstallRequested(id, name);
            }
        },
        UpdateSettings {
            Layout.fillWidth: true
            available: update.available
            checking: update.checking
            checked: update.checked
            current: update.current
            own: DaemonClient.ownVersion
            service: DaemonClient.version
            latest: update.latest
            newer: update.newer
            url: update.url
            install: update.install
            packageName: update.package
            error: update.error
            onCheckRequested: update.check()
            onOpenRequested: (url) => {
                Qt.openUrlExternally(url);
            }
        }
    ]

    UpdateModel {
        id: update

        client: DaemonClient
    }

    TuningModel {
        id: tuning

        client: DaemonClient
        onFinished: (result) => {
            displaySection.result = result === "changed" ? result : "";
            if (result === "changed")
                displaySection.reset();

        }
    }

    TranslationModel {
        id: translation

        client: DaemonClient
        onFinished: (result) => {
            translationSection.result = result;
        }
    }

    NetworkModel {
        id: network

        client: DaemonClient
    }

    ImagesModel {
        id: images

        client: DaemonClient
        onFinished: (result, message) => {
            settings.result = result;
            settings.resultMessage = message;
            settings.reset();
        }
        onFailed: (method, message) => {
            if (method === "GetImages")
                return ;

            settings.result = "failed";
            settings.resultMessage = message;
        }
    }

}
