import QtQuick
import ZxPlayer.Core

// The Settings tab (docs/frontend.md, F9): Android's images, through an
// ImagesModel. It asks the update servers once it first shows.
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

    }
    onLoadedChanged: {
        if (visible && loaded && initialized && !checked && !checking)
            images.check();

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
