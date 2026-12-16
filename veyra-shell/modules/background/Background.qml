// Modified for Veyra (2026-12-05): Support VEYRA_HANDOFF_ENTRANCE=1 frosted blur (1.0->0.0) and zoom (1.04->1.00) reveal choreography for greetd-handoff continuity.
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Effects
import Quickshell
import Quickshell.Wayland
import Caelestia.Config
import qs.components
import qs.components.containers
import qs.services

Variants {
    model: Screens.screens.filter(s => GlobalConfig.forScreen(s.name).background.enabled)

    StyledWindow {
        id: win

        required property ShellScreen modelData

        screen: modelData
        name: "background"
        WlrLayershell.exclusionMode: ExclusionMode.Ignore
        WlrLayershell.layer: contentItem.Config.background.wallpaperEnabled ? WlrLayer.Background : WlrLayer.Bottom
        color: contentItem.Config.background.wallpaperEnabled ? "black" : "transparent"
        surfaceFormat.opaque: false

        readonly property bool handoffEntrance: Quickshell.env("VEYRA_HANDOFF_ENTRANCE") === "1"
        property real handoffBlur: handoffEntrance ? 1.0 : 0.0
        property real handoffScale: handoffEntrance ? 1.04 : 1.0
        property bool handoffRevealStarted: false

        function startHandoffReveal(): void {
            if (!handoffEntrance || handoffRevealStarted)
                return;
            handoffRevealStarted = true;
            handoffRevealAnim.start();
        }

        Component.onCompleted: {
            if (handoffEntrance)
                handoffFallbackTimer.start();
        }

        Timer {
            id: handoffFallbackTimer

            interval: 350
            repeat: false
            onTriggered: win.startHandoffReveal()
        }

        SequentialAnimation {
            id: handoffRevealAnim

            PauseAnimation {
                duration: 80
            }
            ParallelAnimation {
                NumberAnimation {
                    target: win
                    property: "handoffBlur"
                    to: 0.0
                    duration: 420
                    easing.type: Easing.OutCubic
                }
                NumberAnimation {
                    target: win
                    property: "handoffScale"
                    to: 1.0
                    duration: 420
                    easing.type: Easing.OutCubic
                }
            }
        }

        anchors.top: true
        anchors.bottom: true
        anchors.left: true
        anchors.right: true

        ShellState.ComponentRef {
            screen: win.screen
            slot: "background"
            component: win
        }

        Item {
            id: behindClock

            anchors.fill: parent
            scale: win.handoffScale

            layer.enabled: win.handoffBlur > 0.001
            layer.effect: MultiEffect {
                autoPaddingEnabled: false
                blurEnabled: true
                blur: win.handoffBlur
                blurMax: 64
                blurMultiplier: 1
            }

            Loader {
                id: wallpaper

                asynchronous: true

                anchors.fill: parent
                active: Config.background.wallpaperEnabled

                sourceComponent: Wallpaper {}
                onStatusChanged: {
                    if (status === Loader.Ready)
                        win.startHandoffReveal();
                }
            }

            Visualiser {
                anchors.fill: parent
                screen: win.modelData
                wallpaper: wallpaper
            }
        }

        Loader {
            id: clockLoader

            asynchronous: true
            active: Config.background.desktopClock.enabled

            anchors.margins: Tokens.padding.extraLargeIncreased
            anchors.leftMargin: Tokens.padding.extraLargeIncreased + Tokens.sizes.bar.innerWidth + Math.max(Tokens.padding.small, Config.border.thickness)

            state: Config.background.desktopClock.position
            states: [
                State {
                    name: "top-left"

                    AnchorChanges {
                        target: clockLoader
                        anchors.top: parent.top
                        anchors.left: parent.left
                    }
                },
                State {
                    name: "top-center"

                    AnchorChanges {
                        target: clockLoader
                        anchors.top: parent.top
                        anchors.horizontalCenter: parent.horizontalCenter
                    }
                },
                State {
                    name: "top-right"

                    AnchorChanges {
                        target: clockLoader
                        anchors.top: parent.top
                        anchors.right: parent.right
                    }
                },
                State {
                    name: "middle-left"

                    AnchorChanges {
                        target: clockLoader
                        anchors.verticalCenter: parent.verticalCenter
                        anchors.left: parent.left
                    }
                },
                State {
                    name: "middle-center"

                    AnchorChanges {
                        target: clockLoader
                        anchors.verticalCenter: parent.verticalCenter
                        anchors.horizontalCenter: parent.horizontalCenter
                    }
                },
                State {
                    name: "middle-right"

                    AnchorChanges {
                        target: clockLoader
                        anchors.verticalCenter: parent.verticalCenter
                        anchors.right: parent.right
                    }
                },
                State {
                    name: "bottom-left"

                    AnchorChanges {
                        target: clockLoader
                        anchors.bottom: parent.bottom
                        anchors.left: parent.left
                    }
                },
                State {
                    name: "bottom-center"

                    AnchorChanges {
                        target: clockLoader
                        anchors.bottom: parent.bottom
                        anchors.horizontalCenter: parent.horizontalCenter
                    }
                },
                State {
                    name: "bottom-right"

                    AnchorChanges {
                        target: clockLoader
                        anchors.bottom: parent.bottom
                        anchors.right: parent.right
                    }
                }
            ]

            transitions: Transition {
                AnchorAnim {}
            }

            sourceComponent: DesktopClock {
                wallpaper: behindClock
                absX: clockLoader.x
                absY: clockLoader.y
            }
        }
    }
}
