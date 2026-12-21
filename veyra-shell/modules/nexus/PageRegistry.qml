// Modified for Veyra (2026-12-03, updated 2026-12-05): Canonical Nexus settings registry unified with ~/.config/veyra/config.toml (ADR-014) and Nadi OS M3 page.
pragma Singleton

import QtQuick
import Caelestia.I18n

QtObject {
    id: root

    readonly property list<var> pages: [
        // Appearance
        {
            key: "appearance",
            label: Tr.tr("Wallpaper & style"),
            icon: "palette",
            description: Tr.tr("Wallpaper, theme, typography, radius"),
            category: "appearance"
        },

        // System
        {
            key: "display",
            label: Tr.tr("Display & Prism"),
            icon: "monitor",
            description: Tr.tr("Output scale, Prism mode, connected displays"),
            category: "system"
        },
        {
            key: "desktop",
            label: Tr.tr("Desktop & Flow"),
            icon: "view_column",
            description: Tr.tr("Column width, gaps, workspace layout"),
            category: "system"
        },
        {
            key: "input",
            label: Tr.tr("Input & IME"),
            icon: "keyboard",
            description: Tr.tr("fcitx5 Chinese IME, keyboard, pointer"),
            category: "system"
        },
        {
            key: "shortcuts",
            label: Tr.tr("Shortcuts"),
            icon: "keyboard_command_key",
            description: Tr.tr("Compositor window, Flow, and session keybindings"),
            category: "system"
        },
        {
            key: "power",
            label: Tr.tr("Power & lock"),
            icon: "bolt",
            description: Tr.tr("Power profile, idle lock, sleep lock"),
            category: "system"
        },

        // Connectivity
        {
            key: "network",
            label: Tr.tr("Network"),
            icon: "wifi",
            description: Tr.tr("Wi-Fi, ethernet, VPN"),
            category: "connectivity"
        },
        {
            key: "bluetooth",
            label: Tr.tr("Connected devices"),
            icon: "devices_other",
            description: Tr.tr("Bluetooth, pairing"),
            category: "connectivity",
            noFill: true
        },
        {
            key: "link",
            label: Tr.tr("Link to Nadi OS"),
            icon: "devices",
            description: Tr.tr("Cross-device clipboard, file transfer & pairing"),
            category: "connectivity"
        },
        {
            key: "remote_desktop",
            label: Tr.tr("Remote Desktop"),
            icon: "cast_connected",
            description: Tr.tr("Virtual displays, privacy blanking & remote access"),
            category: "connectivity"
        },
        {
            key: "audio",
            label: Tr.tr("Audio"),
            icon: "volume_up",
            description: Tr.tr("App volumes, sound devices"),
            category: "connectivity"
        },

        // Shell
        {
            key: "panels",
            label: Tr.tr("Panels"),
            icon: "dock_to_bottom",
            description: Tr.tr("Dashboard, taskbar, launcher, sidebar"),
            category: "shell"
        },
        {
            key: "apps",
            label: Tr.tr("Apps"),
            icon: "apps",
            description: Tr.tr("Default apps, favourites, hidden apps"),
            category: "shell"
        },
        {
            key: "services",
            label: Tr.tr("Services"),
            icon: "build",
            description: Tr.tr("Notifications, clipboard, increments, polling"),
            category: "shell"
        },
        {
            key: "language",
            label: Tr.tr("Language & region"),
            icon: "globe",
            description: Tr.tr("UI language, weather location, display units"),
            category: "shell"
        },

        // Nadi OS
        {
            key: "nadi",
            label: Tr.tr("Nadi OS"),
            icon: "deployed_code_update",
            description: Tr.tr("System core, custom.nix overrides & system rollback"),
            category: "os",
            nadiOnly: true
        },
        {
            key: "emily",
            label: Tr.tr("Emily AI"),
            icon: "auto_awesome",
            description: Tr.tr("Voice assistant, cloud model & permissions"),
            category: "os",
            nadiOnly: true
        },

        // About
        {
            key: "about",
            label: Tr.tr("About"),
            icon: "info",
            description: Tr.tr("System information, credits"),
            category: "about"
        }
    ]

    function indexFor(raw: var): int {
        if (typeof raw === "number") {
            const idx = Math.trunc(raw);
            return idx >= 0 && idx < pages.length ? idx : 0;
        }
        const key = String(raw || "").trim().toLowerCase();
        if (key === "shell")
            return indexFor("panels");
        for (let i = 0; i < pages.length; i++) {
            if (pages[i].key === key)
                return i;
        }
        return 0;
    }
}
