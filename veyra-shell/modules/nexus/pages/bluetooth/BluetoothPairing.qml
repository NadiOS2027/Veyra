pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Quickshell
import Quickshell.Bluetooth
import Caelestia.Config
import Caelestia.I18n
import Caelestia.Services
import qs.components
import qs.components.controls
import qs.services
import qs.utils
import qs.modules.nexus.common

PageBase {
    id: root

    readonly property BluetoothAdapter adapter: {
        const targetPath = VeyraServices.activeBluetoothAdapterPath;
        const list = Bluetooth.adapters.values;
        if (targetPath.length > 0) {
            const matched = list.find(a => a.dbusPath === targetPath);
            if (matched)
                return matched;
        }
        return list.find(a => a.enabled) ?? Bluetooth.defaultAdapter;
    }
    property BluetoothDevice pairingDevice
    property string pairingDevicePath: ""
    property string errorText: ""
    readonly property bool busy: pairingDevicePath.length > 0 && VeyraServices.busyBluetoothDevicePath === pairingDevicePath

    function setScan(on: bool): void {
        if (adapter?.enabled)
            adapter.discovering = on;
    }

    title: Tr.tr("Pair new device")
    isSubPage: true

    Component.onCompleted: {
        VeyraServices.refreshBluetoothAdapters();
        setScan(true);
    }
    Component.onDestruction: setScan(false)
    onVisibleChanged: {
        if (!visible)
            setScan(false);
        else if (!busy)
            setScan(true);
    }

    ColumnLayout {
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.top: parent.top
        width: root.cappedWidth
        spacing: Tokens.spacing.extraSmall / 2

        Connections {
            function onEnabledChanged(): void {
                if (root.adapter && !root.adapter.enabled)
                    root.nState.closeSubPage();
            }

            target: root.adapter
        }

        Connections {
            target: VeyraServices

            function onBluetoothActionFinished(devicePath: string, action: string, ok: bool, error: string): void {
                if (action !== "pair" || devicePath !== root.pairingDevicePath)
                    return;
                root.pairingDevicePath = "";
                if (ok) {
                    root.errorText = "";
                    root.nState.closeSubPage();
                } else {
                    root.errorText = Tr.tr("Pairing failed: %1").arg(error);
                    if (root.visible)
                        root.setScan(true);
                }
            }
        }

        Connections {
            function onPairedChanged(): void {
                if (!VeyraServices.available && root.pairingDevice && root.pairingDevice.paired) {
                    root.pairingDevice.trusted = true;
                    root.pairingDevice.connected = true;
                    root.nState.closeSubPage();
                }
            }

            target: root.pairingDevice
        }

        StyledText {
            Layout.fillWidth: true
            Layout.leftMargin: Tokens.padding.large
            Layout.rightMargin: Tokens.padding.large
            Layout.bottomMargin: Tokens.spacing.small
            visible: root.errorText.length > 0
            text: root.errorText
            color: Colours.palette.m3error
            font: Tokens.font.label.small
            wrapMode: Text.WordWrap
        }

        ConnectedRect {
            Layout.fillWidth: true
            implicitHeight: headerText.implicitHeight + Tokens.padding.medium * 2
            first: true

            StyledText {
                id: headerText

                anchors.left: parent.left
                anchors.verticalCenter: parent.verticalCenter
                anchors.leftMargin: Tokens.padding.large
                anchors.verticalCenterOffset: Math.round(fontInfo.pointSize * 0.2)

                text: Tr.tr("Available devices")
                color: Colours.palette.m3onSurfaceVariant
                font: Tokens.font.body.small
            }
        }

        ItemList {
            id: deviceList

            Layout.fillWidth: true
            showList: true
            extraHeight: scanIndicator.implicitHeight
            last: true
            placeholderIcon: "bluetooth_searching"
            placeholderText: Tr.tr("Searching for devices…")
            list.anchors.top: scanIndicator.bottom

            model: ScriptModel {
                values: Bluetooth.devices.values.filter(d => (!root.adapter || d.adapter === root.adapter) && (!d.paired || d.dbusPath === root.pairingDevicePath)).sort((a, b) => ((b.dbusPath === root.pairingDevicePath) - (a.dbusPath === root.pairingDevicePath)) || (b.pairing - a.pairing) || (!a.deviceName - !b.deviceName) || a.name.localeCompare(b.name) || a.address.localeCompare(b.address))
            }

            delegate: Item {
                id: newDevice

                required property BluetoothDevice modelData
                required property int index
                readonly property bool isTargetBusy: (modelData?.dbusPath ?? "") === root.pairingDevicePath && root.busy
                readonly property bool isWorking: isTargetBusy || (modelData?.pairing ?? false)
                property real textOpacity: isWorking ? 0.5 : 1

                anchors.left: deviceList.list.contentItem.left
                anchors.right: deviceList.list.contentItem.right
                implicitHeight: newLayout.implicitHeight + newLayout.anchors.margins * 2

                Behavior on textOpacity {
                    Anim {
                        type: Anim.DefaultEffects
                    }
                }

                StateLayer {
                    radius: Tokens.rounding.extraSmall
                    bottomLeftRadius: newDevice.index === deviceList?.list.count - 1 ? Tokens.rounding.extraLarge : radius
                    bottomRightRadius: newDevice.index === deviceList?.list.count - 1 ? Tokens.rounding.extraLarge : radius
                    disabled: root.busy || newDevice.isWorking

                    onClicked: {
                        if (!newDevice.modelData || root.busy)
                            return;
                        root.errorText = "";
                        root.pairingDevice = newDevice.modelData;
                        root.pairingDevicePath = newDevice.modelData.dbusPath ?? "";
                        if (VeyraServices.available && root.pairingDevicePath.length > 0) {
                            root.setScan(false);
                            VeyraServices.pairAndConnectBluetooth(root.pairingDevicePath);
                        } else {
                            newDevice.modelData.pair();
                        }
                    }
                }

                RowLayout {
                    id: newLayout

                    anchors.fill: parent
                    anchors.margins: Tokens.padding.medium
                    anchors.leftMargin: Tokens.padding.largeIncreased
                    anchors.rightMargin: Tokens.padding.largeIncreased
                    spacing: Tokens.spacing.medium

                    MaterialIcon {
                        text: Icons.getBluetoothIcon(newDevice.modelData?.icon ?? "")
                        color: Colours.palette.m3onSurfaceVariant
                        fontStyle: Tokens.font.icon.medium
                        opacity: newDevice.textOpacity
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 0
                        opacity: newDevice.textOpacity

                        StyledText {
                            Layout.fillWidth: true
                            text: newDevice.modelData?.name || Tr.tr("Unknown device")
                            font: Tokens.font.body.small
                            elide: Text.ElideRight
                        }

                        StyledText {
                            Layout.fillWidth: true
                            text: {
                                if (newDevice.isTargetBusy)
                                    return newDevice.modelData?.paired ? Tr.tr("Connecting audio & profiles...") : Tr.tr("Pairing...");
                                if (newDevice.modelData?.pairing)
                                    return Tr.tr("Pairing...");
                                return newDevice.modelData?.address ?? "";
                            }
                            color: Colours.palette.m3outline
                            font: Tokens.font.label.small
                            elide: Text.ElideRight
                            animate: true
                        }
                    }

                    Loader {
                        asynchronous: true
                        active: opacity > 0
                        opacity: newDevice.isWorking ? 1 : 0

                        sourceComponent: LoadingIndicator {
                            implicitSize: Math.round(Tokens.font.icon.medium.pointSize * 1.3)
                        }

                        Behavior on opacity {
                            Anim {
                                type: Anim.DefaultEffects
                            }
                        }
                    }
                }
            }

            StyledProgressBar {
                id: scanIndicator

                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.margins: 1
                implicitHeight: Tokens.rounding.extraSmall
                indeterminate: true

                Behavior on implicitHeight {
                    Anim {
                        type: Anim.DefaultEffects
                    }
                }
            }
        }
    }
}
