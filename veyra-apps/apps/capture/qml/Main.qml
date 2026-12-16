// SPDX-License-Identifier: MIT
pragma ComponentBehavior: Bound

import QtQuick
import Veyra.UI

QtObject {
    id: root

    property var paletteBinding: Binding {
        target: Theme
        property: "palette"
        value: AppBridge.palette
    }

    property var darkBinding: Binding {
        target: Theme
        property: "darkMode"
        value: AppBridge.darkMode
    }

    property var accentBinding: Binding {
        target: Theme
        property: "accentColor"
        value: AppBridge.accentColor
    }

    property var mainWindow: null
    property var overlayWindow: null
    property Component mainComponent: Component {
        MainWindow {}
    }
    property Component overlayComponent: Component {
        OverlayWindow {}
    }

    function syncMainWindow(): void {
        if (Capture.mainWindowVisible) {
            if (!root.mainWindow)
                root.mainWindow = root.mainComponent.createObject(null);
            if (root.mainWindow) {
                root.mainWindow.show();
                root.mainWindow.raise();
                root.mainWindow.requestActivate();
            }
        } else if (root.mainWindow) {
            const oldWin = root.mainWindow;
            root.mainWindow = null;
            oldWin.hide();
            oldWin.destroy();
        }
    }

    function syncOverlayWindow(): void {
        if (Capture.overlayVisible) {
            if (!root.overlayWindow) {
                root.overlayWindow = root.overlayComponent.createObject(null);
                if (root.overlayWindow) {
                    const isLayer = Capture.configureOverlayWindow(root.overlayWindow);
                    if (isLayer)
                        root.overlayWindow.showLayerAndFocus();
                    else
                        root.overlayWindow.showAndFocus();
                    return;
                }
            }
            if (root.overlayWindow)
                root.overlayWindow.showAndFocus();
        } else if (root.overlayWindow) {
            const oldOverlay = root.overlayWindow;
            root.overlayWindow = null;
            oldOverlay.hide();
            oldOverlay.destroy();
        }
    }

    Component.onCompleted: {
        syncMainWindow();
        syncOverlayWindow();
    }

    property var pinWindows: ({})
    property Component pinComponent: Component {
        PinWindow {}
    }

    property var controllerConn: Connections {
        target: Capture

        function onMainWindowVisibleChanged(): void {
            root.syncMainWindow();
        }

        function onOverlayVisibleChanged(): void {
            root.syncOverlayWindow();
        }

        function onPinRequested(pinId: string, pixelWidth: int, pixelHeight: int): void {
            const win = root.pinComponent.createObject(null, {
                pinId: pinId,
                pinWidth: pixelWidth,
                pinHeight: pixelHeight
            });
            if (win) {
                root.pinWindows[pinId] = win;
                win.show();
            }
        }

        function onPinClosed(pinId: string): void {
            const win = root.pinWindows[pinId];
            if (win) {
                delete root.pinWindows[pinId];
                win.destroy();
            }
        }
    }
}
