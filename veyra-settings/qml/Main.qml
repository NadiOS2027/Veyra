pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Veyra.UI
import "pages"

ApplicationWindow {
    id: root

    width: 1020
    height: 700
    minimumWidth: 820
    minimumHeight: 560
    visible: true
    color: Theme.surface
    title: zh ? "Veyra 设置" : "Veyra Settings"

    readonly property var bridge: Services
    readonly property string languageCode: String(bridge.valueAt("shell.language", "zh_CN"))
    readonly property bool zh: languageCode.startsWith("zh")
    readonly property string colorScheme: String(bridge.valueAt("appearance.color_scheme", "dark"))
    readonly property string accentHex: String(bridge.valueAt("appearance.accent_color", "#F48FB1"))

    Binding {
        target: Theme
        property: "darkMode"
        value: root.colorScheme === "dark"
    }

    Binding {
        target: Theme
        property: "accentColor"
        value: root.accentHex
    }

    property string activePage: bridge.initialPage || "display"

    readonly property var navItems: [
        { id: "display", icon: "monitor", zhLabel: "显示与 Prism", enLabel: "Display & Prism" },
        { id: "input", icon: "keyboard", zhLabel: "输入与 fcitx5", enLabel: "Input & fcitx5" },
        { id: "appearance", icon: "palette", zhLabel: "外观与材质", enLabel: "Appearance" },
        { id: "desktop", icon: "view_carousel", zhLabel: "Flow 桌面", enLabel: "Flow Desktop" },
        { id: "shell", icon: "dock_to_left", zhLabel: "桌面外壳", enLabel: "Shell" },
        { id: "power", icon: "battery_charging_full", zhLabel: "电源与锁屏", enLabel: "Power & Lock" },
        { id: "services", icon: "tune", zhLabel: "服务与配置", enLabel: "Services & Config" }
    ]

    function pageIndex(pageId: string): int {
        switch (pageId) {
        case "input":
            return 1;
        case "appearance":
            return 2;
        case "desktop":
            return 3;
        case "shell":
            return 4;
        case "power":
            return 5;
        case "services":
            return 6;
        default:
            return 0;
        }
    }

    RowLayout {
        anchors.fill: parent
        spacing: 0

        // Left navigation rail
        StyledRect {
            Layout.fillHeight: true
            Layout.preferredWidth: 236
            radius: 0
            color: Theme.surfaceLow

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: Tokens.spaceLarge
                spacing: Tokens.spaceSmall

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Tokens.spaceSmall

                    VeyraIcon {
                        text: "settings"
                        color: Theme.primary
                        font.pixelSize: Tokens.fontSizeExtraLarge
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 0

                        VeyraText {
                            text: root.zh ? "Veyra 设置" : "Veyra Settings"
                            font.pixelSize: Tokens.fontSizeLarge
                            font.weight: Font.Bold
                            color: Theme.ink
                        }

                        VeyraText {
                            text: "config.toml"
                            font.family: Tokens.fontMono
                            font.pixelSize: Tokens.fontSizeExtraSmall
                            color: Theme.inkMuted
                        }
                    }
                }

                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 1
                    color: Theme.outlineVariant
                }

                Repeater {
                    model: root.navItems

                    delegate: StyledRect {
                        id: navPill

                        required property var modelData
                        readonly property bool selected: root.activePage === modelData.id

                        Layout.fillWidth: true
                        implicitHeight: 42
                        radius: Tokens.radiusFull
                        color: selected ? Theme.primaryContainer : "transparent"
                        activeFocusOnTab: true

                        Accessible.role: Accessible.ListItem
                        Accessible.name: root.zh ? modelData.zhLabel : modelData.enLabel

                        Keys.onReturnPressed: event => {
                            event.accepted = true;
                            root.activePage = navPill.modelData.id;
                        }
                        Keys.onSpacePressed: event => {
                            event.accepted = true;
                            root.activePage = navPill.modelData.id;
                        }

                        RowLayout {
                            anchors.fill: parent
                            anchors.leftMargin: Tokens.spaceMedium
                            anchors.rightMargin: Tokens.spaceMedium
                            spacing: Tokens.spaceMedium

                            VeyraIcon {
                                text: navPill.modelData.icon
                                fill: navPill.selected ? 1.0 : 0.0
                                color: navPill.selected ? Theme.primaryContainerInk : Theme.inkMuted
                                font.pixelSize: Tokens.fontSizeLarge
                            }

                            VeyraText {
                                Layout.fillWidth: true
                                text: root.zh ? navPill.modelData.zhLabel : navPill.modelData.enLabel
                                color: navPill.selected ? Theme.primaryContainerInk : Theme.ink
                                font.pixelSize: Tokens.fontSizeNormal
                                font.weight: navPill.selected ? Font.DemiBold : Font.Normal
                            }
                        }

                        StateLayer {
                            radius: navPill.radius
                            color: navPill.selected ? Theme.primaryContainerInk : Theme.ink
                            onClicked: root.activePage = navPill.modelData.id
                        }
                    }
                }

                Item {
                    Layout.fillHeight: true
                }

                VeyraBadge {
                    Layout.fillWidth: true
                    text: root.bridge.serviceConnected
                        ? (root.zh ? "org.veyra.Services1 已连接" : "org.veyra.Services1 Connected")
                        : (root.zh ? "配置服务未连接" : "Services Disconnected")
                    tone: root.bridge.serviceConnected ? "success" : "error"
                }
            }
        }

        Rectangle {
            Layout.fillHeight: true
            Layout.preferredWidth: 1
            color: Theme.outlineVariant
        }

        // Main content pane
        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 0

            // Diagnostic banner when service is offline or an error occurred
            StyledRect {
                visible: !root.bridge.serviceConnected || root.bridge.lastError.length > 0
                Layout.fillWidth: true
                Layout.margins: Tokens.spaceLarge
                Layout.bottomMargin: 0
                radius: Tokens.radiusMedium
                color: Theme.withAlpha(Theme.error, 0.14)
                border.width: 1
                border.color: Theme.error
                implicitHeight: bannerRow.implicitHeight + Tokens.spaceMedium * 2

                RowLayout {
                    id: bannerRow

                    anchors.fill: parent
                    anchors.margins: Tokens.spaceMedium
                    spacing: Tokens.spaceMedium

                    VeyraIcon {
                        text: "warning"
                        color: Theme.error
                        font.pixelSize: Tokens.fontSizeLarge
                    }

                    VeyraText {
                        Layout.fillWidth: true
                        wrapMode: Text.WordWrap
                        color: Theme.ink
                        font.pixelSize: Tokens.fontSizeSmall
                        text: root.bridge.lastError.length > 0
                            ? root.bridge.lastError
                            : (root.zh ? "无法连接到 org.veyra.Services1，请先启动 veyra-services。" : "Unable to reach org.veyra.Services1; start veyra-services.")
                    }

                    VeyraButton {
                        text: root.zh ? "重试" : "Retry"
                        variant: "outlined"
                        onClicked: root.bridge.refreshAll()
                    }
                }
            }

            ScrollView {
                id: scrollArea

                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true

                Item {
                    width: scrollArea.availableWidth
                    implicitHeight: pageStack.implicitHeight

                    StackLayout {
                        id: pageStack

                        anchors.left: parent.left
                        anchors.right: parent.right
                        currentIndex: root.pageIndex(root.activePage)

                        DisplayPage { services: root.bridge; zh: root.zh }
                        InputPage { services: root.bridge; zh: root.zh }
                        AppearancePage { services: root.bridge; zh: root.zh }
                        DesktopPage { services: root.bridge; zh: root.zh }
                        ShellPage { services: root.bridge; zh: root.zh }
                        PowerPage { services: root.bridge; zh: root.zh }
                        ServicesPage { services: root.bridge; zh: root.zh }
                    }
                }
            }
        }
    }
}
