// Modified for Veyra (2026-12-03): Full file-category Default Apps manager backed by xdg-mime and org.veyra.Services1 (ADR-014).
// Modified for Veyra (2026-12-05): Batch-query default apps via direct XDG mimeapps.list parsing so opening Apps settings never blocks the UI thread.
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Quickshell
import Quickshell.Widgets
import Caelestia
import Caelestia.Config
import Caelestia.I18n
import Caelestia.Models
import Caelestia.Services
import qs.components
import qs.components.containers
import qs.services
import qs.utils
import qs.modules.nexus.common

PageBase {
    id: root

    readonly property var defaultAppsCfg: VeyraServices.config?.shell?.default_apps ?? ({})

    readonly property var fileCategories: [
        {
            key: "web",
            icon: "public",
            label: Tr.trCtx("Web browser", "default app category"),
            extensions: ".html, .htm, http://, https://",
            mimes: ["x-scheme-handler/http", "x-scheme-handler/https", "text/html", "application/xhtml+xml"]
        },
        {
            key: "mail",
            icon: "mail",
            label: Tr.trCtx("Email client", "default app category"),
            extensions: ".eml, mailto://",
            mimes: ["x-scheme-handler/mailto", "message/rfc822"]
        },
        {
            key: "explorer",
            icon: "folder",
            label: Tr.trCtx("File manager", "default app category"),
            extensions: "Directories / Folders",
            mimes: ["inode/directory"]
        },
        {
            key: "terminal",
            icon: "terminal",
            label: Tr.trCtx("Terminal", "default app category"),
            extensions: "Shell / CLI",
            mimes: []
        },
        {
            key: "editor",
            icon: "code",
            label: Tr.trCtx("Text & code editor", "default app category"),
            extensions: ".txt, .md, .json, .toml, .py, .rs, .c, .cpp, .qml",
            mimes: ["text/plain", "text/markdown", "application/json", "application/toml", "text/x-python", "text/rust", "text/x-csrc", "text/x-c++src", "application/xml"]
        },
        {
            key: "image",
            icon: "image",
            label: Tr.trCtx("Images", "default app category"),
            extensions: ".png, .jpg, .jpeg, .webp, .gif, .bmp, .svg, .avif",
            mimes: ["image/png", "image/jpeg", "image/webp", "image/gif", "image/bmp", "image/svg+xml", "image/tiff", "image/avif"]
        },
        {
            key: "video",
            icon: "movie",
            label: Tr.trCtx("Video playback", "default app category"),
            extensions: ".mp4, .mkv, .webm, .mov, .avi, .flv",
            mimes: ["video/mp4", "video/x-matroska", "video/webm", "video/quicktime", "video/x-msvideo", "video/mpeg"]
        },
        {
            key: "audio",
            icon: "music_note",
            label: Tr.trCtx("Audio & music", "default app category"),
            extensions: ".mp3, .flac, .ogg, .wav, .aac, .m4a, .opus",
            mimes: ["audio/mpeg", "audio/flac", "audio/ogg", "audio/wav", "audio/aac", "audio/mp4", "audio/opus"]
        },
        {
            key: "document",
            icon: "picture_as_pdf",
            label: Tr.trCtx("PDF & eBooks", "default app category"),
            extensions: ".pdf, .epub, .djvu",
            mimes: ["application/pdf", "application/epub+zip"]
        },
        {
            key: "office",
            icon: "description",
            label: Tr.trCtx("Office & spreadsheets", "default app category"),
            extensions: ".docx, .doc, .xlsx, .xls, .csv, .pptx, .odt, .ods",
            mimes: [
                "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
                "application/msword",
                "application/vnd.oasis.opendocument.text",
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
                "application/vnd.ms-excel",
                "text/csv",
                "application/vnd.openxmlformats-officedocument.presentationml.presentation",
                "application/vnd.ms-powerpoint"
            ]
        },
        {
            key: "archive",
            icon: "folder_zip",
            label: Tr.trCtx("Archives & compressed", "default app category"),
            extensions: ".zip, .tar, .gz, .bz2, .xz, .7z, .rar, .zst",
            mimes: ["application/zip", "application/x-tar", "application/gzip", "application/x-bzip2", "application/x-xz", "application/x-7z-compressed", "application/vnd.rar", "application/zstd"]
        }
    ]

    property var resolvedCache: ({})

    function refreshResolvedDefaults(): void {
        const mimes = [];
        for (let i = 0; i < fileCategories.length; ++i) {
            const cat = fileCategories[i];
            if (cat.mimes.length > 0)
                mimes.push(cat.mimes[0]);
        }
        const resolved = VeyraServices.queryDefaultApps(mimes);
        const next = {};
        for (let i = 0; i < fileCategories.length; ++i) {
            const cat = fileCategories[i];
            if (cat.mimes.length > 0)
                next[cat.key] = String(resolved[cat.mimes[0]] ?? "");
        }
        resolvedCache = next;
    }

    function currentAppLabel(cat: var): string {
        const configured = String(defaultAppsCfg[cat.key] ?? "");
        const systemDefault = String(resolvedCache[cat.key] ?? "");
        const desktopId = configured || systemDefault;
        if (desktopId.length > 0)
            return `${desktopId} · ${cat.extensions}`;
        if (cat.key === "terminal")
            return `${GlobalConfig.general.apps.terminal.join(" ")} · ${cat.extensions}`;
        if (cat.key === "explorer")
            return `${GlobalConfig.general.apps.explorer.join(" ")} · ${cat.extensions}`;
        if (cat.key === "audio")
            return `${GlobalConfig.general.apps.audio.join(" ")} · ${cat.extensions}`;
        if (cat.key === "video")
            return `${GlobalConfig.general.apps.playback.join(" ")} · ${cat.extensions}`;
        return `${Tr.tr("Not set")} · ${cat.extensions}`;
    }

    function assignCategoryApp(cat: var, app: var): void {
        const deskId = app.id.endsWith(".desktop") ? app.id : `${app.id}.desktop`;
        if (cat.key === "terminal")
            GlobalConfig.general.apps.terminal = app.command;
        else if (cat.key === "explorer")
            GlobalConfig.general.apps.explorer = app.command;
        else if (cat.key === "audio")
            GlobalConfig.general.apps.audio = app.command;
        else if (cat.key === "video")
            GlobalConfig.general.apps.playback = app.command;

        if (cat.mimes.length > 0)
            VeyraServices.setDefaultAppForMimes(deskId, cat.mimes);
        if (VeyraServices.available)
            VeyraServices.setValue(`shell.default_apps.${cat.key}`, deskId);

        const copy = Object.assign({}, resolvedCache);
        copy[cat.key] = deskId;
        resolvedCache = copy;
    }

    Component.onCompleted: {
        DesktopAppRegistry.refresh();
        refreshResolvedDefaults();
    }

    title: Tr.tr("Apps")

    ColumnLayout {
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.top: parent.top
        width: root.cappedWidth
        spacing: Tokens.spacing.extraSmall / 2

        SectionHeader {
            first: true
            text: Tr.tr("Default applications & file associations")
        }

        Repeater {
            model: root.fileCategories

            delegate: DefaultRow {
                required property var modelData
                required property int index

                first: index === 0
                last: index === root.fileCategories.length - 1
                icon: modelData.icon
                label: modelData.label
                status: root.currentAppLabel(modelData)
                onSelected: app => root.assignCategoryApp(modelData, app)
            }
        }

        SectionHeader {
            text: Tr.trCtx("Library", "app library")
        }

        NavRow {
            first: true
            last: true
            icon: "apps"
            text: Tr.tr("All apps")
            subtext: Tr.tr("Browse installed apps, set favourites and hidden")
            onClicked: root.nState.openSubPage(1)
        }
    }

    component DefaultRow: PopupRow {
        id: row

        readonly property int popupHeight: root.flickable.height - y + root.flickable.contentY - Tokens.padding.large - Tokens.padding.extraExtraLarge

        signal selected(app: var)

        keepPopupAsChild: {
            if (root.nState.animatingContainer || root.opacity < 1)
                return true;

            let p = root.parent;
            while (p && p.objectName !== "PageContainer")
                p = p.parent;
            return p?.opacity < 1;
        }
        popup.topMovement: Math.max(Tokens.sizes.nexus.minPopupHeight - popupHeight, Tokens.padding.large)

        Loader {
            anchors.centerIn: parent
            active: row.popup.animDriver > 0

            sourceComponent: VerticalFadeListView {
                id: list

                Component.onCompleted: DesktopAppRegistry.refresh()

                implicitWidth: Tokens.sizes.nexus.popupWidth
                implicitHeight: CUtils.clamp(row.popupHeight, Tokens.sizes.nexus.minPopupHeight, Tokens.sizes.nexus.maxPopupHeight)

                model: {
                    const apps = [...DesktopAppRegistry.entries];
                    const favourited = new Set(apps.filter(a => Strings.testRegexList(GlobalConfig.launcher.favouriteApps, a.id)));
                    return apps.sort((a, b) => (favourited.has(b) - favourited.has(a)) || a.name.localeCompare(b.name));
                }

                delegate: StateLayer {
                    id: appItem

                    required property var modelData
                    required property int index

                    anchors.fill: undefined
                    anchors.left: list.contentItem.left
                    anchors.right: list.contentItem.right
                    implicitHeight: itemLayout.implicitHeight + itemLayout.anchors.margins * 2
                    radius: Tokens.rounding.small

                    onClicked: {
                        row.popup.open = false;
                        row.selected(modelData);
                    }

                    RowLayout {
                        id: itemLayout

                        anchors.fill: parent
                        anchors.margins: Tokens.padding.medium
                        spacing: Tokens.spacing.medium

                        PapirusAppIcon {
                            implicitSize: Math.round(Tokens.font.icon.large.pointSize * 1.8)
                            iconName: appItem.modelData.icon ?? ""
                            appId: appItem.modelData.id ?? ""
                            startupClass: appItem.modelData.startupClass ?? ""
                            fallbackLabel: appItem.modelData.name ?? ""
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 0

                            StyledText {
                                Layout.fillWidth: true
                                text: appItem.modelData.name
                                font: Tokens.font.body.small
                                elide: Text.ElideRight
                            }

                            StyledText {
                                Layout.fillWidth: true
                                visible: text
                                text: (appItem.modelData.comment || appItem.modelData.genericName) ?? ""
                                color: Colours.palette.m3outline
                                font: Tokens.font.label.small
                                elide: Text.ElideRight
                            }
                        }

                        MaterialIcon {
                            visible: Strings.testRegexList(GlobalConfig.launcher.favouriteApps, appItem.modelData.id)
                            text: "favorite"
                            fill: 1
                            color: Colours.palette.m3primary
                            fontStyle: Tokens.font.icon.small
                        }
                    }
                }
            }
        }
    }
}
