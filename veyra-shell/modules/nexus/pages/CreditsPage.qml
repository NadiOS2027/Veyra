pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Caelestia.Config
import Caelestia.I18n
import qs.components
import qs.components.controls
import qs.services
import qs.utils
import qs.modules.nexus.common

PageBase {
    id: root

    title: Tr.tr("Open-source licences & credits")
    isSubPage: true

    readonly property var rawSections: [
        {
            title: Tr.tr("Veyra Desktop & Shell"),
            osOnly: false,
            items: [
                {
                    name: "caelestia-shell",
                    desc: Tr.tr("Upstream desktop shell foundation modified for Veyra"),
                    license: "GPL-3.0-only"
                },
                {
                    name: "Quickshell",
                    desc: Tr.tr("QtQuick Wayland shell runtime powering bars, drawers and Settings"),
                    license: "LGPL-3.0-only"
                },
                {
                    name: "Qt 6",
                    desc: Tr.tr("Cross-platform UI framework, QML, Wayland, SVG and multimedia"),
                    license: "LGPL-3.0-only / GPL-3.0-only"
                },
                {
                    name: "KDE LayerShellQt",
                    desc: Tr.tr("Qt Wayland wlr-layer-shell integration powering Veyra Capture overlays"),
                    license: "LGPL-3.0-or-later / BSD-3-Clause / MIT"
                },
                {
                    name: "m3shapes",
                    desc: Tr.tr("Material 3 expressive polygon and shape library for QtQuick"),
                    license: "Apache-2.0"
                },
                {
                    name: "rgbcx",
                    desc: Tr.tr("High-performance texture compressor used by shell image caching"),
                    license: "MIT OR Unlicense"
                },
                {
                    name: "Papirus Icon Theme",
                    desc: Tr.tr("Vector desktop application icon theme used by the launcher and shell"),
                    license: "GPL-3.0-only"
                },
                {
                    name: "Google Sans Flex & Material Symbols",
                    desc: Tr.tr("Variable UI typography and Material Design vector icon font"),
                    license: "OFL-1.1 / Apache-2.0"
                },
                {
                    name: "Noto Fonts, Noto Sans CJK & CaskaydiaCove Nerd Font",
                    desc: Tr.tr("System sans-serif, CJK, color emoji and terminal monospace fonts"),
                    license: "OFL-1.1 / Apache-2.0 / MIT",
                    osOnly: true
                }
            ]
        },
        {
            title: Tr.tr("Compositor & Graphics"),
            osOnly: false,
            items: [
                {
                    name: "Smithay",
                    desc: Tr.tr("Rust Wayland compositor library backing veyra-compositor"),
                    license: "MIT"
                },
                {
                    name: "Wayland & wayland-protocols",
                    desc: Tr.tr("Core display protocol and wlr/xdg/staging protocol extensions"),
                    license: "MIT"
                },
                {
                    name: "calloop & xcursor",
                    desc: Tr.tr("Callback-based event loop and XCursor theme loading for the compositor"),
                    license: "MIT"
                },
                {
                    name: "Mesa 3D, libdrm & Pixman",
                    desc: Tr.tr("OpenGL ES, GBM, EGL, DRM/KMS and pixel compositing libraries"),
                    license: "MIT"
                },
                {
                    name: "libinput & libseat",
                    desc: Tr.tr("Input device handling and unprivileged DRM/VT session switching"),
                    license: "MIT"
                },
                {
                    name: "xkeyboard-config & libxkbcommon",
                    desc: Tr.tr("Keyboard layout definitions and keymap state compilation"),
                    license: "MIT / X11 / HPND"
                },
                {
                    name: "XWayland",
                    desc: Tr.tr("Optional X11 compatibility layer for legacy desktop applications"),
                    license: "MIT",
                    osOnly: true
                }
            ]
        },
        {
            title: Tr.tr("Services & Portals"),
            osOnly: false,
            items: [
                {
                    name: "Tokio & tracing",
                    desc: Tr.tr("Asynchronous Rust runtime and structured diagnostics framework"),
                    license: "MIT"
                },
                {
                    name: "zbus",
                    desc: Tr.tr("Pure-Rust D-Bus library backing org.veyra.Services1 and portals"),
                    license: "MIT"
                },
                {
                    name: "serde, serde_json & toml",
                    desc: Tr.tr("Structured TOML/JSON configuration serialization and IPC schemas"),
                    license: "MIT OR Apache-2.0"
                },
                {
                    name: "clap, anyhow, thiserror & libc",
                    desc: Tr.tr("CLI parsing, error handling and POSIX FFI Rust crates"),
                    license: "MIT OR Apache-2.0"
                },
                {
                    name: "xdg-desktop-portal & xdg-desktop-portal-gtk",
                    desc: Tr.tr("Sandboxed file chooser, screencast and appearance portal backends"),
                    license: "LGPL-2.0-or-later / LGPL-2.1-or-later"
                }
            ]
        },
        {
            title: Tr.tr("Apps, Media & Capture"),
            osOnly: false,
            items: [
                {
                    name: "Sung & AndroidX Material Shapes",
                    desc: Tr.tr("Local music player UI base and Material 3 shape definitions behind Veyra Music"),
                    license: "MIT / Apache-2.0"
                },
                {
                    name: "Playboy & media_kit / media_cat",
                    desc: Tr.tr("Video player UI base and Flutter libmpv binding behind Veyra Video"),
                    license: "Apache-2.0 / MIT"
                },
                {
                    name: "Flutter, GTK 3, libepoxy & mimalloc",
                    desc: Tr.tr("Application runtime, Linux Wayland host, GL dispatch and allocator for Veyra Video"),
                    license: "BSD-3-Clause / LGPL-2.0-or-later / MIT"
                },
                {
                    name: "mpv (libmpv) & FFmpeg",
                    desc: Tr.tr("Media playback, decoding and metadata probing engines for Music and Video"),
                    license: "GPL-2.0-or-later / LGPL-2.1-or-later"
                },
                {
                    name: "foot",
                    desc: Tr.tr("Fast, lightweight native Wayland terminal engine behind Veyra Terminal"),
                    license: "MIT"
                },
                {
                    name: "7-Zip (7zz)",
                    desc: Tr.tr("Archive engine for ZIP, 7z, AES-256 encryption and integrity testing in Veyra Archive"),
                    license: "LGPL-2.0-or-later / BSD-3-Clause"
                },
                {
                    name: "libarchive (bsdtar)",
                    desc: Tr.tr("Streaming TAR, TAR.ZST, TAR.GZ, TAR.XZ and TAR.BZ2 engine for Veyra Archive"),
                    license: "BSD-3-Clause"
                },
                {
                    name: "The Unarchiver (unar / lsar)",
                    desc: Tr.tr("RAR / CBR and legacy multi-encoding archive extraction backend for Veyra Archive"),
                    license: "LGPL-2.1-or-later"
                },
                {
                    name: "Zstandard (zstd)",
                    desc: Tr.tr("Fast lossless Zstandard single-stream compression backend for Veyra Archive"),
                    license: "BSD-3-Clause"
                },
                {
                    name: "Chromium",
                    desc: Tr.tr("Open-source web browser preinstalled on Nadi OS with native Wayland support"),
                    license: "BSD-3-Clause",
                    osOnly: true
                },
                {
                    name: "Vim & Git",
                    desc: Tr.tr("Preinstalled terminal text editor and distributed version control system"),
                    license: "Vim / GPL-2.0-only",
                    osOnly: true
                },
                {
                    name: "PipeWire & WirePlumber",
                    desc: Tr.tr("Audio routing, session policy and screencast video stream plumbing"),
                    license: "MIT"
                },
                {
                    name: "wf-recorder",
                    desc: Tr.tr("Wayland screen recording over zwlr-screencopy-unstable-v1"),
                    license: "MIT"
                },
                {
                    name: "grim, slurp & wl-clipboard",
                    desc: Tr.tr("Wayland region selection, image capture and clipboard utilities"),
                    license: "MIT / GPL-3.0-or-later"
                },
                {
                    name: "libcava, aubio & libqalculate",
                    desc: Tr.tr("Audio spectrum visualizer, beat detection and calculator backend"),
                    license: "MIT / GPL-3.0-or-later / GPL-2.0-or-later"
                },
                {
                    name: "libnotify & xdg-utils",
                    desc: Tr.tr("Desktop notification CLI and standard MIME/URI helpers"),
                    license: "LGPL-2.1-or-later / MIT"
                },
                {
                    name: "Material Bibata Cursor",
                    desc: Tr.tr("Material Design 3 tonal XCursor and SVG cursor pack derived from Bibata Cursor"),
                    license: "GPL-3.0-or-later",
                    osOnly: true
                }
            ]
        },
        {
            title: Tr.tr("System Services & Input"),
            osOnly: false,
            items: [
                {
                    name: "Fcitx 5 & fcitx5-chinese-addons",
                    desc: Tr.tr("Modular input method framework, Chinese engines and Wayland text-input v3 support"),
                    license: "LGPL-2.1-or-later / Unicode-DFS-2016"
                },
                {
                    name: "NetworkManager & BlueZ",
                    desc: Tr.tr("Wi-Fi, Ethernet, VPN and Bluetooth device management daemons"),
                    license: "GPL-2.0-or-later / LGPL-2.1-or-later"
                },
                {
                    name: "Polkit & Polkit-Qt-1",
                    desc: Tr.tr("Privilege authorization framework and Qt agent library behind veyra-polkit-agent"),
                    license: "LGPL-2.0-or-later / GPL-2.0-or-later / BSD-3-Clause"
                },
                {
                    name: "UPower, udisks2 & GVfs",
                    desc: Tr.tr("Battery telemetry, removable storage mounting and virtual filesystem trash"),
                    license: "GPL-2.0-or-later / LGPL-2.0-or-later"
                },
                {
                    name: "power-profiles-daemon",
                    desc: Tr.tr("System power profile switching service (power-saver, balanced, performance)"),
                    license: "GPL-3.0-or-later"
                },
                {
                    name: "ddcutil & brightnessctl",
                    desc: Tr.tr("External monitor DDC/CI and laptop backlight brightness control utilities"),
                    license: "GPL-2.0-or-later / MIT"
                },
                {
                    name: "Flatpak",
                    desc: Tr.tr("Sandboxed application runtime and distribution ecosystem"),
                    license: "LGPL-2.1-or-later"
                },
                {
                    name: "lm-sensors",
                    desc: Tr.tr("Hardware temperature and fan telemetry reader"),
                    license: "GPL-2.0-or-later / LGPL-2.1-or-later"
                }
            ]
        },
        {
            title: Tr.tr("Base Operating System"),
            osOnly: true,
            items: [
                {
                    name: "Linux Kernel",
                    desc: Tr.tr("Operating system kernel, DRM/KMS display stack and hardware drivers"),
                    license: "GPL-2.0-only"
                },
                {
                    name: "Nix & Nixpkgs",
                    desc: Tr.tr("Declarative atomic system builds, generations and package recipes"),
                    license: "LGPL-2.1-or-later / MIT"
                },
                {
                    name: "systemd & dbus-broker",
                    desc: Tr.tr("Service manager, udev, logind, timedated and high-speed message bus"),
                    license: "LGPL-2.1-or-later / Apache-2.0"
                },
                {
                    name: "greetd & Plymouth",
                    desc: Tr.tr("Minimal login greeter daemon and smooth graphical boot splash"),
                    license: "GPL-3.0-only / GPL-2.0-or-later"
                },
                {
                    name: "GNU Coreutils, Bash & Gettext",
                    desc: Tr.tr("Core system utilities, POSIX shell runtime and i18n translation toolchain"),
                    license: "GPL-3.0-or-later / LGPL-2.1-or-later"
                },
                {
                    name: "Btrfs-progs, Parted, dosfstools & efibootmgr",
                    desc: Tr.tr("Filesystem, GPT partitioning, EFI system volume and UEFI boot management tools"),
                    license: "GPL-2.0-only / GPL-3.0-or-later"
                },
                {
                    name: "Python 3 & RealtimeKit (rtkit)",
                    desc: Tr.tr("Installer/greeter scripting runtime and realtime audio scheduling daemon"),
                    license: "Python-2.0 / GPL-3.0-or-later / MIT"
                }
            ]
        }
    ]

    readonly property var filteredSections: {
        const q = filterField.text.trim().toLowerCase();
        const showOs = SysInfo.isNadiOs;
        const out = [];
        for (const sec of rawSections) {
            if (sec.osOnly && !showOs)
                continue;
            const matched = [];
            for (const item of sec.items) {
                if (item.osOnly && !showOs)
                    continue;
                if (!q || item.name.toLowerCase().includes(q) || item.desc.toLowerCase().includes(q) || item.license.toLowerCase().includes(q))
                    matched.push(item);
            }
            if (matched.length > 0)
                out.push({ title: sec.title, items: matched });
        }
        return out;
    }

    ColumnLayout {
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.top: parent.top
        width: root.cappedWidth
        spacing: Tokens.spacing.extraSmall / 2

        ConnectedRect {
            Layout.fillWidth: true
            first: true
            last: true
            implicitHeight: introCol.implicitHeight + Tokens.padding.large * 2

            ColumnLayout {
                id: introCol

                anchors.fill: parent
                anchors.margins: Tokens.padding.large
                spacing: Tokens.spacing.extraSmall

                StyledText {
                    Layout.fillWidth: true
                    text: SysInfo.isNadiOs
                        ? Tr.tr("Nadi OS and Veyra Desktop are built upon the open-source projects below. We gratefully acknowledge every upstream maintainer and contributor.")
                        : Tr.tr("Veyra Desktop is built upon the open-source projects below. We gratefully acknowledge every upstream maintainer and contributor.")
                    font: Tokens.font.body.small
                    color: Colours.palette.m3onSurface
                    wrapMode: Text.WordWrap
                }

                StyledText {
                    Layout.fillWidth: true
                    text: SysInfo.isNadiOs
                        ? Tr.tr("Own licensing: veyra-shell (GPL-3.0-only), compositor / services / apps / Prism / Nadi sysd (MIT / Apache-2.0), brand & assets (CC0-1.0).")
                        : Tr.tr("Own licensing: veyra-shell (GPL-3.0-only), compositor / services / apps / Prism (MIT / Apache-2.0), brand & assets (CC0-1.0).")
                    font: Tokens.font.label.small
                    color: Colours.palette.m3onSurfaceVariant
                    wrapMode: Text.WordWrap
                }
            }
        }

        ConnectedRect {
            Layout.fillWidth: true
            Layout.topMargin: Tokens.spacing.medium
            first: true
            last: true
            implicitHeight: filterField.implicitHeight + Tokens.padding.small * 2

            StyledTextField {
                id: filterField

                anchors.fill: parent
                anchors.margins: Tokens.padding.small
                leadingIcon: "search"
                placeholderText: Tr.tr("Filter projects or licences...")
                verticalPadding: Tokens.padding.small
            }
        }

        Repeater {
            model: root.filteredSections

            ColumnLayout {
                id: sectionCol

                required property var modelData
                readonly property var items: modelData.items

                Layout.fillWidth: true
                spacing: Tokens.spacing.extraSmall / 2

                SectionHeader {
                    text: sectionCol.modelData.title
                }

                Repeater {
                    model: sectionCol.items

                    ConnectedRect {
                        id: creditRow

                        required property var modelData
                        required property int index

                        Layout.fillWidth: true
                        first: index === 0
                        last: index === sectionCol.items.length - 1
                        implicitHeight: rowLayout.implicitHeight + Tokens.padding.medium * 2

                        RowLayout {
                            id: rowLayout

                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.verticalCenter: parent.verticalCenter
                            anchors.leftMargin: Tokens.padding.largeIncreased
                            anchors.rightMargin: Tokens.padding.largeIncreased
                            spacing: Tokens.spacing.medium

                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 2

                                StyledText {
                                    Layout.fillWidth: true
                                    text: creditRow.modelData.name
                                    font: Tokens.font.body.builders.small.weight(Font.Medium).build()
                                    color: Colours.palette.m3onSurface
                                    elide: Text.ElideRight
                                }

                                StyledText {
                                    Layout.fillWidth: true
                                    text: creditRow.modelData.desc
                                    font: Tokens.font.label.small
                                    color: Colours.palette.m3onSurfaceVariant
                                    wrapMode: Text.WordWrap
                                }
                            }

                            StyledRect {
                                Layout.alignment: Qt.AlignVCenter
                                radius: Tokens.rounding.full
                                color: Colours.tPalette.m3secondaryContainer
                                implicitWidth: licenseText.implicitWidth + Tokens.padding.medium * 2
                                implicitHeight: licenseText.implicitHeight + Tokens.padding.smaller * 2

                                StyledText {
                                    id: licenseText

                                    anchors.centerIn: parent
                                    text: creditRow.modelData.license
                                    color: Colours.palette.m3onSecondaryContainer
                                    font: Tokens.font.mono.small
                                }
                            }
                        }
                    }
                }
            }
        }

        ConnectedRect {
            Layout.fillWidth: true
            Layout.topMargin: Tokens.spacing.medium
            visible: root.filteredSections.length === 0
            first: true
            last: true
            implicitHeight: emptyCol.implicitHeight + Tokens.padding.extraLarge * 2

            ColumnLayout {
                id: emptyCol

                anchors.centerIn: parent
                spacing: Tokens.spacing.extraSmall

                MaterialIcon {
                    Layout.alignment: Qt.AlignHCenter
                    text: "search_off"
                    color: Colours.palette.m3outline
                    fontStyle: Tokens.font.icon.extraLarge
                }

                StyledText {
                    Layout.alignment: Qt.AlignHCenter
                    text: Tr.tr("No matching projects")
                    color: Colours.palette.m3outline
                    font: Tokens.font.body.medium
                }
            }
        }
    }
}
