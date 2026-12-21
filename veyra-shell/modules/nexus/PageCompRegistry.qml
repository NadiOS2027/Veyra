// Modified for Veyra (2026-12-03, updated 2026-12-05): Bind Display/Desktop/Input/Power/Services and Nadi OS pages inside Caelestia Nexus (ADR-014).
pragma Singleton

import QtQuick
import QtQuick.Layouts
import Caelestia.Config
import Caelestia.I18n
import qs.components
import qs.services
import qs.modules.nexus.common
import qs.modules.nexus.pages
import qs.modules.nexus.pages.apps
import qs.modules.nexus.pages.audio
import qs.modules.nexus.pages.bluetooth
import qs.modules.nexus.pages.network
import qs.modules.nexus.pages.panels
import qs.modules.nexus.pages.services
import qs.modules.nexus.pages.wallandstyle
import qs.modules.nexus.pages.panels.taskbar

QtObject {
    id: root

    readonly property list<Component> pageComps: [
        // Appearance
        Component {
            // 0: Wallpaper & style
            StackPage {
                Component {
                    WallpaperAndStyle {}
                }
                Component {
                    WallpaperSelect {}
                }
                Component {
                    WallpaperCategory {}
                }
                Component {
                    ColourSelect {}
                }
            }
        },

        // System
        Component {
            // 1: Display & Prism
            StackPage {
                Component {
                    DisplayPage {}
                }
            }
        },
        Component {
            // 2: Desktop & Flow
            StackPage {
                Component {
                    DesktopPage {}
                }
            }
        },
        Component {
            // 3: Input & IME
            StackPage {
                Component {
                    InputPage {}
                }
            }
        },
        Component {
            // 4: Shortcuts
            StackPage {
                Component {
                    ShortcutsPage {}
                }
            }
        },
        Component {
            // 5: Power & lock
            StackPage {
                Component {
                    PowerPage {}
                }
            }
        },

        // Connectivity
        Component {
            // 5: Network
            StackPage {
                Component {
                    NetworkPage {}
                }
                Component {
                    EthernetDetailPage {}
                }
                Component {
                    AddNetworkPage {}
                }
                Component {
                    NetworkDetailPage {}
                }
                Component {
                    AddVpnPage {}
                }
                Component {
                    AllNetworksPage {}
                }
                Component {
                    SavedNetworksPage {}
                }
            }
        },
        Component {
            // 6: Bluetooth
            StackPage {
                Component {
                    BluetoothPage {}
                }
                Component {
                    BtDeviceInfo {}
                }
                Component {
                    BluetoothPairing {}
                }
            }
        },
        Component {
            // 7: Link to Nadi OS
            StackPage {
                Component {
                    LinkPage {}
                }
            }
        },
        Component {
            // 8: Remote Desktop
            StackPage {
                Component {
                    RemoteDesktopPage {}
                }
            }
        },
        Component {
            // 9: Audio
            StackPage {
                Component {
                    AudioPage {}
                }
                Component {
                    AppVolumes {}
                }
            }
        },

        // Shell
        Component {
            // 8: Panels
            StackPage {
                Component {
                    PanelsPage {}
                }
                Component {
                    DashboardPanel {}
                }
                Component {
                    TaskbarPanel {}
                }
                Component {
                    LauncherPanel {}
                }
                Component {
                    SidebarPanel {}
                }
                Component {
                    UtilitiesPanel {}
                }

                // Taskbar component sub-pages
                Component {
                    BarWorkspaces {}
                }
                Component {
                    BarActiveWindow {}
                }
                Component {
                    BarTray {}
                }
                Component {
                    BarStatusIcons {}
                }
                Component {
                    BarClock {}
                }
            }
        },
        Component {
            // 9: Apps
            StackPage {
                Component {
                    AppsPage {}
                }
                Component {
                    AllApps {}
                }
                Component {
                    AppInfo {}
                }
            }
        },
        Component {
            // 10: Services
            StackPage {
                Component {
                    ServicesPage {}
                }
                Component {
                    NotificationsPage {}
                }
            }
        },
        Component {
            // 11: Language & region
            StackPage {
                Component {
                    LanguageAndRegion {}
                }
            }
        },

        // Nadi OS
        Component {
            // 12: Nadi OS
            StackPage {
                Component {
                    NadiPage {}
                }
            }
        },
        Component {
            // 13: Emily AI
            StackPage {
                Component {
                    EmilyPage {}
                }
            }
        },

        // About
        Component {
            // 13: About
            StackPage {
                Component {
                    AboutPage {}
                }
                Component {
                    CreditsPage {}
                }
            }
        }
    ]

    readonly property Component placeholderComp: Component {
        PlaceholderComp {}
    }

    component PlaceholderComp: Item {
        property NexusState nState // To avoid the warning from non-existent property

        ColumnLayout {
            anchors.centerIn: parent
            spacing: Tokens.padding.extraSmall

            MaterialIcon {
                Layout.alignment: Qt.AlignHCenter
                text: "handyman"
                color: Colours.palette.m3outlineVariant
                fontStyle: Tokens.font.icon.extraLarge
            }

            StyledText {
                Layout.alignment: Qt.AlignHCenter
                text: Tr.tr("Page under construction")
                color: Colours.palette.m3outlineVariant
                font: Tokens.font.title.large
            }

            StyledText {
                Layout.alignment: Qt.AlignHCenter
                text: Tr.tr("This page will be available in a future update.")
                color: Colours.palette.m3outlineVariant
                font: Tokens.font.body.large
            }
        }
    }
}
