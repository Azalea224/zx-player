import QtQuick
import QtQuick.Layouts
import ZxPlayer.Core

// The Settings tab (docs/frontend.md, F9): Android's images, through an
// ImagesModel, which asks the update servers once the tab first shows; and
// Android's network, through a NetworkModel.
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

        if (visible)
            network.refresh();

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
        }
    ]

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
