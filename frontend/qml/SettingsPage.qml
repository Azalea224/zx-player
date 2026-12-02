import QtQuick
import QtQuick.Layouts
import ZxPlayer.Core

// The Settings tab (docs/frontend.md, F9): Android's images, through an
// ImagesModel, which asks the update servers once the tab first shows; and
// Android's network, through a NetworkModel; ARM translation, through a
// TranslationModel; and zx-player's own updates, through an UpdateModel,
// which asks once, as the tab first shows.
ImagesSettings {
    id: settings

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
        }
        if (visible && update.available && !update.checked && !update.checking)
            update.check();

    }
    onLoadedChanged: {
        if (visible && loaded && initialized && !checked && !checking)
            images.check();

    }
    sections: [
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
        UpdateSettings {
            Layout.fillWidth: true
            available: update.available
            checking: update.checking
            checked: update.checked
            current: update.current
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
