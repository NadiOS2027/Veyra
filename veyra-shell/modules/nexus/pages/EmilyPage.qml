// Modified for Veyra (2026-12-18): Nadi OS AI Assistant Emily configuration with overflow/overlap-free layout, OAuth-first OpenCode integration, live model picker, and clean naming.
pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import Caelestia.Config
import Caelestia.I18n
import Caelestia.Services
import qs.components
import qs.components.controls
import qs.services
import qs.modules.emily
import qs.modules.nexus.common

PageBase {
    id: root

    readonly property var emilyCfg: VeyraServices.config?.emily ?? ({})
    readonly property var permsCfg: emilyCfg.tool_permissions ?? ({})
    readonly property var kbCfg: VeyraServices.config?.keybindings ?? ({})
    readonly property var secrets: NadiEmily.secretSummary ?? ({})
    readonly property bool hasLlmKey: Boolean(secrets.has_llm_api_key)

    readonly property var oauthState: NadiEmily.activeOAuth ?? ({})
    readonly property string oauthStatus: String(oauthState.status ?? "")
    readonly property bool hasActiveOAuth: oauthStatus.length > 0

    property string selectedIntegrationId: String(emilyCfg.provider ?? "openai")
    property string providerSearchText: ""
    property string modelSearchText: ""
    property string actionFeedback: ""
    property bool actionOk: true
    property string speakerFeedback: ""
    property bool speakerFeedbackOk: true
    property string probeStatus: ""
    property bool probeOk: false
    property bool showAdvancedEndpoint: false
    property var formAnswers: ({})

    readonly property var featuredProviders: [
        { id: "openai", label: "OpenAI · ChatGPT / Codex" },
        { id: "github-copilot", label: "GitHub Copilot" },
        { id: "anthropic", label: "Anthropic · Claude" },
        { id: "google", label: "Google Gemini" },
        { id: "opencode", label: "OpenCode" },
        { id: "deepseek", label: "DeepSeek" },
        { id: "openrouter", label: "OpenRouter" },
        { id: "xai", label: "xAI · SuperGrok" }
    ]

    function toJsArray(seq: var): var {
        if (!seq || seq.length === undefined)
            return [];
        const out = [];
        for (let i = 0; i < seq.length; i++)
            out.push(seq[i]);
        return out;
    }

    function sortedMethods(methods: var): var {
        const arr = toJsArray(methods);
        const rank = t => {
            if (t === "oauth")
                return 0;
            if (t === "key")
                return 1;
            if (t === "external" || t === "command")
                return 2;
            return 3;
        };
        const filtered = arr.filter(m => {
            const t = String(m.type ?? "");
            return t === "oauth" || t === "key" || t === "external" || t === "command";
        });
        filtered.sort((a, b) => rank(String(a.type ?? "")) - rank(String(b.type ?? "")));
        return filtered;
    }

    function integrationById(id: string): var {
        const ints = toJsArray(NadiEmily.integrations);
        for (const item of ints) {
            if (String(item.id ?? "") === id)
                return item;
        }
        return null;
    }

    function integrationDisplayName(id: string): string {
        const item = integrationById(id);
        return item && item.name ? String(item.name) : id;
    }

    function filteredIntegrations(): var {
        const q = providerSearchText.trim().toLowerCase();
        if (q.length === 0)
            return [];
        const ints = toJsArray(NadiEmily.integrations);
        const matches = [];
        for (const item of ints) {
            const iid = String(item.id ?? "").toLowerCase();
            const iname = String(item.name ?? "").toLowerCase();
            if (iid.includes(q) || iname.includes(q)) {
                matches.push(item);
                if (matches.length >= 12)
                    break;
            }
        }
        return matches;
    }

    function resolveAnswerMap(methodObj: var): var {
        const fields = toJsArray(methodObj?.form);
        const ans = {};
        for (const f of fields) {
            const k = String(f.key ?? "");
            if (!k)
                continue;
            if (root.formAnswers[k] !== undefined && String(root.formAnswers[k]).length > 0) {
                ans[k] = root.formAnswers[k];
            } else if (f.default !== undefined) {
                ans[k] = f.default;
            } else {
                const opts = toJsArray(f.options);
                if (opts.length > 0 && opts[0].value !== undefined)
                    ans[k] = opts[0].value;
            }
        }
        return ans;
    }

    function fieldVisible(field: var, currentAnswers: var): bool {
        if (Boolean(field.hidden))
            return false;
        const whenList = toJsArray(field.when);
        for (const cond of whenList) {
            const k = String(cond.key ?? "");
            const op = String(cond.op ?? "eq");
            const val = currentAnswers[k];
            if (op === "eq" && String(val ?? "") !== String(cond.value ?? ""))
                return false;
        }
        return true;
    }

    function connectedProviderIds(): var {
        const ids = {};
        for (const c of toJsArray(NadiEmily.credentials)) {
            const iid = String(c.integrationID ?? "");
            if (iid)
                ids[iid] = true;
        }
        // Providers authenticated through environment variables (e.g. OPENAI_API_KEY) also count as connected.
        for (const item of toJsArray(NadiEmily.integrations)) {
            if (toJsArray(item.connections).length > 0)
                ids[String(item.id ?? "")] = true;
        }
        return ids;
    }

    readonly property bool hasConnectedProvider: Object.keys(connectedProviderIds()).length > 0

    function connectedModels(): var {
        const ids = connectedProviderIds();
        return toJsArray(NadiEmily.availableModels).filter(m => ids[String(m.providerID ?? "")] === true);
    }

    function filteredAvailableModels(): var {
        const q = modelSearchText.trim().toLowerCase();
        const all = connectedModels();
        const curProvider = String(root.emilyCfg.provider ?? "");
        const preferred = [];
        const others = [];
        for (const m of all) {
            const mid = String(m.id ?? m.modelID ?? "");
            const pid = String(m.providerID ?? "");
            const name = String(m.name ?? mid);
            if (q.length > 0 && !mid.toLowerCase().includes(q) && !pid.toLowerCase().includes(q) && !name.toLowerCase().includes(q))
                continue;
            if (pid === curProvider)
                preferred.push(m);
            else
                others.push(m);
        }
        return preferred.concat(others).slice(0, 18);
    }

    function setFormAnswer(key: string, val: var): void {
        const copy = Object.assign({}, root.formAnswers);
        copy[key] = val;
        root.formAnswers = copy;
    }

    readonly property var selectedIntegration: integrationById(selectedIntegrationId)

    title: Tr.tr("Emily AI")

    ColumnLayout {
        id: mainCol

        anchors.horizontalCenter: parent.horizontalCenter
        anchors.top: parent.top
        width: root.cappedWidth
        spacing: Tokens.spacing.extraSmall / 2

        Component.onCompleted: {
            NadiEmily.refresh();
            NadiEmily.refreshProviders();
        }

        Connections {
            target: NadiEmily

            function onProviderTestFinished(ok: bool, message: string, latencyMs: int): void {
                root.probeOk = ok;
                root.probeStatus = ok ? `${message} (${latencyMs} ms)` : message;
            }

            function onProviderActionFinished(ok: bool, message: string): void {
                root.actionOk = ok;
                root.actionFeedback = message;
            }

            function onSpeakerActionFinished(ok: bool, message: string): void {
                root.speakerFeedbackOk = ok;
                root.speakerFeedback = message;
            }

            function onOauthFinished(ok: bool, integrationId: string, message: string): void {
                root.actionOk = ok;
                root.actionFeedback = message;
                if (ok && integrationId.length > 0)
                    VeyraServices.setValue("emily.provider", integrationId);
            }
        }

        // Status hero card with live fluid GLSL orb
        ConnectedRect {
            first: true
            last: true
            Layout.fillWidth: true
            implicitHeight: statusCol.implicitHeight + Tokens.padding.extraLarge * 2
            Layout.preferredHeight: implicitHeight
            Layout.minimumHeight: implicitHeight

            Column {
                id: statusCol

                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.margins: Tokens.padding.extraLarge
                spacing: Tokens.spacing.medium

                RowLayout {
                    width: parent.width
                    spacing: Tokens.spacing.medium

                    IridescentOrb {
                        implicitWidth: 56
                        implicitHeight: 56
                        active: root.visible
                        state: NadiEmily.available ? NadiEmily.state : "offline"
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 2

                        StyledText {
                            Layout.fillWidth: true
                            text: {
                                if (!NadiEmily.available)
                                    return Tr.tr("Emily Service Offline");
                                if (NadiEmily.state === "disabled")
                                    return Tr.tr("Emily Ready (Standby)");
                                return Tr.tr("Emily Active");
                            }
                            font: Tokens.font.title.large
                            elide: Text.ElideRight
                        }

                        StyledText {
                            Layout.fillWidth: true
                            text: {
                                if (!NadiEmily.available)
                                    return Tr.tr("Emily background service is not running in this session");
                                const credsCount = root.toJsArray(NadiEmily.credentials).length;
                                const modelStr = String(root.emilyCfg.model ?? "").length > 0
                                    ? `${String(root.emilyCfg.provider ?? "")}/${String(root.emilyCfg.model ?? "")}`
                                    : Tr.tr("OpenCode default model");
                                if (NadiEmily.state === "disabled")
                                    return Tr.tr("Turn on Emily below to activate voice & %1 · %2 connected").arg(modelStr).arg(credsCount);
                                return `OpenCode · ${modelStr} · ${NadiEmily.state}`;
                            }
                            color: Colours.palette.m3outline
                            font: Tokens.font.label.small
                            wrapMode: Text.WordWrap
                        }
                    }
                }

                Flow {
                    width: parent.width
                    spacing: Tokens.spacing.small

                    IconTextButton {
                        text: Tr.tr("Summon Emily")
                        icon: "auto_awesome"
                        type: IconTextButton.Filled
                        onClicked: ShellState.openEmily("orb")
                    }

                    IconTextButton {
                        text: Tr.tr("Ask Emily")
                        icon: "chat"
                        type: IconTextButton.Tonal
                        onClicked: ShellState.openEmily("text")
                    }

                    IconTextButton {
                        text: Tr.tr("OpenCode CLI Login")
                        icon: "terminal"
                        type: IconTextButton.Tonal
                        onClicked: NadiEmily.openAuthCliInTerminal("")
                    }

                    IconTextButton {
                        text: NadiEmily.providersLoading ? Tr.tr("Syncing...") : Tr.tr("Refresh")
                        icon: "refresh"
                        type: IconTextButton.Tonal
                        onClicked: {
                            NadiEmily.refresh();
                            NadiEmily.refreshProviders();
                        }
                    }
                }
            }
        }

        SectionHeader {
            text: Tr.tr("Assistant & OpenCode Providers")
        }

        ToggleRow {
            id: enableRow

            first: true
            text: Tr.tr("Enable Emily assistant")
            subtext: Tr.tr("Built-in desktop assistant (local speech + OpenCode sessions & OAuth subscriptions)")
            onToggled: {
                VeyraServices.setValue("emily.enabled", checked);
                NadiEmily.reloadConfig();
            }
        }

        Binding {
            target: enableRow
            property: "checked"
            value: Boolean(root.emilyCfg.enabled ?? false)
        }

        // Connected OpenCode accounts (OAuth subscriptions + saved keys)
        ConnectedRect {
            Layout.fillWidth: true
            implicitHeight: accountsCol.implicitHeight + Tokens.padding.large * 2
            Layout.preferredHeight: implicitHeight
            Layout.minimumHeight: implicitHeight

            Column {
                id: accountsCol

                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.margins: Tokens.padding.large
                spacing: Tokens.spacing.small

                RowLayout {
                    width: parent.width

                    StyledText {
                        Layout.fillWidth: true
                        text: Tr.tr("Connected Accounts (OpenCode)")
                        font: Tokens.font.label.medium
                    }

                    StyledText {
                        visible: NadiEmily.providersLoading
                        text: Tr.tr("Loading...")
                        color: Colours.palette.m3primary
                        font: Tokens.font.label.small
                    }
                }

                StyledText {
                    width: parent.width
                    visible: root.toJsArray(NadiEmily.credentials).length === 0
                    text: Tr.tr("No accounts connected yet. Sign in via OAuth (e.g. ChatGPT / Codex subscription, GitHub Copilot) or API Key below.")
                    color: Colours.palette.m3outline
                    font: Tokens.font.label.small
                    wrapMode: Text.WordWrap
                }

                Repeater {
                    model: root.toJsArray(NadiEmily.credentials)

                    delegate: StyledRect {
                        required property var modelData
                        readonly property string credId: String(modelData.id ?? "")
                        readonly property string intId: String(modelData.integrationID ?? "")
                        readonly property string methodKind: String(modelData.method ?? "unknown")
                        readonly property bool isActive: Boolean(modelData.active ?? false)

                        width: accountsCol.width
                        implicitHeight: credRow.implicitHeight + Tokens.padding.small * 2
                        height: implicitHeight
                        radius: Tokens.rounding.medium
                        color: isActive ? Qt.alpha(Colours.palette.m3primaryContainer, 0.45) : Colours.palette.m3surfaceContainer

                        RowLayout {
                            id: credRow

                            anchors.fill: parent
                            anchors.margins: Tokens.padding.small
                            spacing: Tokens.spacing.small

                            MaterialIcon {
                                text: methodKind === "oauth" ? "verified_user" : "key"
                                color: isActive ? Colours.palette.m3primary : Colours.palette.m3outline
                            }

                            ColumnLayout {
                                Layout.fillWidth: true
                                Layout.minimumWidth: 0
                                spacing: 1

                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: Tokens.spacing.small

                                    StyledText {
                                        text: root.integrationDisplayName(intId)
                                        font: Tokens.font.body.small
                                    }

                                    StyledRect {
                                        color: methodKind === "oauth" ? Colours.palette.m3tertiaryContainer : Colours.palette.m3surfaceContainerHigh
                                        radius: Tokens.rounding.full
                                        implicitWidth: methodBadgeText.implicitWidth + 12
                                        implicitHeight: methodBadgeText.implicitHeight + 4

                                        StyledText {
                                            id: methodBadgeText

                                            anchors.centerIn: parent
                                            text: methodKind === "oauth" ? "OAuth" : (methodKind === "key" ? "API Key" : methodKind)
                                            color: methodKind === "oauth" ? Colours.palette.m3onTertiaryContainer : Colours.palette.m3onSurface
                                            font: Tokens.font.label.small
                                        }
                                    }

                                    StyledRect {
                                        visible: isActive
                                        color: Colours.palette.m3primary
                                        radius: Tokens.rounding.full
                                        implicitWidth: activeBadgeText.implicitWidth + 12
                                        implicitHeight: activeBadgeText.implicitHeight + 4

                                        StyledText {
                                            id: activeBadgeText

                                            anchors.centerIn: parent
                                            text: Tr.tr("Active")
                                            color: Colours.palette.m3onPrimary
                                            font: Tokens.font.label.small
                                        }
                                    }
                                }

                                StyledText {
                                    Layout.fillWidth: true
                                    visible: String(modelData.label ?? "").length > 0
                                    text: String(modelData.label ?? "")
                                    color: Colours.palette.m3outline
                                    font: Tokens.font.label.small
                                    elide: Text.ElideRight
                                }
                            }

                            TextButton {
                                visible: !isActive
                                text: Tr.tr("Use")
                                type: TextButton.Tonal
                                onClicked: {
                                    NadiEmily.activateCredential(credId);
                                    VeyraServices.setValue("emily.provider", intId);
                                }
                            }

                            TextButton {
                                text: Tr.tr("Disconnect")
                                type: TextButton.Tonal
                                onClicked: NadiEmily.disconnectCredential(credId)
                            }
                        }
                    }
                }
            }
        }

        // Live in-progress OAuth browser/device flow card
        ConnectedRect {
            visible: root.hasActiveOAuth
            Layout.fillWidth: true
            implicitHeight: root.hasActiveOAuth ? (oauthCol.implicitHeight + Tokens.padding.large * 2) : 0
            Layout.preferredHeight: implicitHeight
            Layout.minimumHeight: implicitHeight

            Column {
                id: oauthCol

                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.margins: Tokens.padding.large
                spacing: Tokens.spacing.small

                RowLayout {
                    width: parent.width
                    spacing: Tokens.spacing.small

                    MaterialIcon {
                        text: "passkey"
                        color: Colours.palette.m3primary
                    }

                    StyledText {
                        Layout.fillWidth: true
                        text: `${String(root.oauthState.integrationName ?? root.oauthState.integrationId ?? "")} · ${String(root.oauthState.methodLabel ?? "OAuth")}`
                        font: Tokens.font.title.small
                        elide: Text.ElideRight
                    }

                    StyledText {
                        text: String(root.oauthState.status ?? "pending")
                        color: root.oauthStatus === "failed" || root.oauthStatus === "expired"
                            ? Colours.palette.m3error
                            : Colours.palette.m3primary
                        font: Tokens.font.label.medium
                    }
                }

                StyledText {
                    width: parent.width
                    visible: String(root.oauthState.instructions ?? "").length > 0
                    text: String(root.oauthState.instructions ?? "")
                    font: Tokens.font.body.small
                    wrapMode: Text.WordWrap
                }

                StyledText {
                    width: parent.width
                    visible: String(root.oauthState.error ?? "").length > 0
                    text: String(root.oauthState.error ?? "")
                    color: Colours.palette.m3error
                    font: Tokens.font.label.small
                    wrapMode: Text.WordWrap
                }

                Flow {
                    width: parent.width
                    spacing: Tokens.spacing.small

                    IconTextButton {
                        visible: String(root.oauthState.url ?? "").length > 0
                        text: Tr.tr("Open Browser")
                        icon: "open_in_new"
                        type: IconTextButton.Filled
                        onClicked: NadiEmily.openExternalUrl(String(root.oauthState.url ?? ""))
                    }

                    IconTextButton {
                        visible: String(root.oauthState.url ?? "").length > 0
                        text: Tr.tr("Copy Link")
                        icon: "content_copy"
                        type: IconTextButton.Tonal
                        onClicked: NadiEmily.copyText(String(root.oauthState.url ?? ""))
                    }

                    TextButton {
                        text: Tr.tr("Cancel")
                        type: TextButton.Tonal
                        onClicked: NadiEmily.cancelOAuthLogin()
                    }
                }

                RowLayout {
                    width: parent.width
                    visible: String(root.oauthState.mode ?? "") === "code" || Boolean(root.oauthState.paste)
                    spacing: Tokens.spacing.small

                    StyledTextField {
                        id: oauthCodeField

                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        placeholderText: Tr.tr("Paste authorization code or callback URL here...")
                    }

                    TextButton {
                        text: Tr.tr("Complete Sign-In")
                        type: TextButton.Filled
                        disabled: oauthCodeField.text.trim().length === 0
                        onClicked: {
                            NadiEmily.completeOAuthLogin(oauthCodeField.text);
                            oauthCodeField.text = "";
                        }
                    }
                }
            }
        }

        // Connect Provider picker (OAuth methods prioritized at top!)
        ConnectedRect {
            Layout.fillWidth: true
            implicitHeight: connectCol.implicitHeight + Tokens.padding.large * 2
            Layout.preferredHeight: implicitHeight
            Layout.minimumHeight: implicitHeight

            Column {
                id: connectCol

                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.margins: Tokens.padding.large
                spacing: Tokens.spacing.medium

                StyledText {
                    width: parent.width
                    text: Tr.tr("Connect Provider")
                    font: Tokens.font.label.medium
                }

                Flow {
                    width: parent.width
                    spacing: Tokens.spacing.small

                    Repeater {
                        model: root.featuredProviders

                        delegate: TextButton {
                            required property var modelData
                            readonly property bool selected: root.selectedIntegrationId === modelData.id

                            text: modelData.label
                            type: selected ? TextButton.Filled : TextButton.Tonal
                            onClicked: {
                                root.selectedIntegrationId = modelData.id;
                                root.formAnswers = ({});
                            }
                        }
                    }
                }

                StyledTextField {
                    id: providerSearchField

                    width: parent.width
                    placeholderText: Tr.tr("Search all %1 OpenCode integrations...").arg(root.toJsArray(NadiEmily.integrations).length)
                    onTextChanged: root.providerSearchText = text
                }

                Flow {
                    visible: root.filteredIntegrations().length > 0
                    width: parent.width
                    spacing: Tokens.spacing.small

                    Repeater {
                        model: root.filteredIntegrations()

                        delegate: TextButton {
                            required property var modelData
                            readonly property string iid: String(modelData.id ?? "")

                            text: `${String(modelData.name ?? iid)} (${iid})`
                            type: root.selectedIntegrationId === iid ? TextButton.Filled : TextButton.Tonal
                            onClicked: {
                                root.selectedIntegrationId = iid;
                                root.formAnswers = ({});
                            }
                        }
                    }
                }

                // Dynamic methods card for selected provider (strictly Column-driven height -> zero overlap!)
                StyledRect {
                    visible: root.selectedIntegration !== null
                    width: parent.width
                    implicitHeight: root.selectedIntegration !== null ? (methodsCol.implicitHeight + Tokens.padding.medium * 2) : 0
                    height: implicitHeight
                    radius: Tokens.rounding.large
                    color: Colours.palette.m3surfaceContainer

                    Column {
                        id: methodsCol

                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.top: parent.top
                        anchors.margins: Tokens.padding.medium
                        spacing: Tokens.spacing.medium

                        StyledText {
                            width: parent.width
                            text: root.selectedIntegration
                                ? `${String(root.selectedIntegration.name ?? "")} (${String(root.selectedIntegration.id ?? "")})`
                                : ""
                            font: Tokens.font.title.small
                        }

                        Repeater {
                            model: root.sortedMethods(root.selectedIntegration?.methods)

                            delegate: Column {
                                id: methodDelegate

                                required property var modelData
                                readonly property string mType: String(modelData.type ?? "")
                                readonly property string mId: String(modelData.id ?? mType)
                                readonly property string mLabel: String(modelData.label ?? (mType === "key" ? Tr.tr("API Key") : mId))
                                readonly property string intId: String(root.selectedIntegration?.id ?? "")
                                readonly property string intName: String(root.selectedIntegration?.name ?? intId)

                                width: methodsCol.width
                                spacing: Tokens.spacing.small

                                // Optional form fields defined by OpenCode (e.g. GitHub Enterprise URL)
                                Repeater {
                                    model: root.toJsArray(methodDelegate.modelData.form)

                                    delegate: Column {
                                        required property var modelData
                                        readonly property string fKey: String(modelData.key ?? "")
                                        readonly property var resolved: root.resolveAnswerMap(methodDelegate.modelData)

                                        width: methodDelegate.width
                                        visible: root.fieldVisible(modelData, resolved)
                                        spacing: 4

                                        StyledText {
                                            width: parent.width
                                            text: String(modelData.title ?? fKey)
                                            font: Tokens.font.label.small
                                        }

                                        Flow {
                                            visible: root.toJsArray(modelData.options).length > 0
                                            width: parent.width
                                            spacing: Tokens.spacing.small

                                            Repeater {
                                                model: root.toJsArray(modelData.options)

                                                delegate: TextButton {
                                                    required property var modelData
                                                    readonly property string optVal: String(modelData.value ?? "")
                                                    readonly property bool chosen: String(resolved[fKey] ?? "") === optVal

                                                    text: String(modelData.label ?? optVal)
                                                    type: chosen ? TextButton.Filled : TextButton.Tonal
                                                    onClicked: root.setFormAnswer(fKey, optVal)
                                                }
                                            }
                                        }

                                        StyledTextField {
                                            visible: root.toJsArray(modelData.options).length === 0 || Boolean(modelData.custom)
                                            width: parent.width
                                            placeholderText: String(modelData.placeholder ?? modelData.default ?? "")
                                            text: String(root.formAnswers[fKey] ?? modelData.default ?? "")
                                            onTextEdited: root.setFormAnswer(fKey, text)
                                        }
                                    }
                                }

                                // OAuth sign-in action (prioritized first!)
                                IconTextButton {
                                    visible: methodDelegate.mType === "oauth"
                                    text: methodDelegate.mLabel
                                    icon: "login"
                                    type: IconTextButton.Filled
                                    disabled: !NadiEmily.available
                                    onClicked: {
                                        const ans = root.resolveAnswerMap(methodDelegate.modelData);
                                        NadiEmily.startOAuthLogin(
                                            methodDelegate.intId,
                                            methodDelegate.intName,
                                            methodDelegate.mId,
                                            methodDelegate.mLabel,
                                            ans,
                                            ""
                                        );
                                    }
                                }

                                // API Key input row
                                RowLayout {
                                    visible: methodDelegate.mType === "key"
                                    width: parent.width
                                    spacing: Tokens.spacing.small

                                    StyledTextField {
                                        id: methodKeyField

                                        Layout.fillWidth: true
                                        Layout.minimumWidth: 0
                                        Layout.preferredWidth: 0
                                        echoMode: TextInput.Password
                                        placeholderText: `${methodDelegate.mLabel} (${methodDelegate.intId})`
                                    }

                                    TextButton {
                                        text: Tr.tr("Connect Key")
                                        type: TextButton.Tonal
                                        disabled: !NadiEmily.available || methodKeyField.text.trim().length === 0
                                        onClicked: {
                                            const ans = root.resolveAnswerMap(methodDelegate.modelData);
                                            NadiEmily.connectApiKey(methodDelegate.intId, methodKeyField.text, ans, "");
                                            methodKeyField.text = "";
                                        }
                                    }
                                }

                                // External / Command login fallback -> launches interactive `opencode auth login`
                                IconTextButton {
                                    visible: methodDelegate.mType === "external" || methodDelegate.mType === "command"
                                    text: `${methodDelegate.mLabel} (Terminal CLI)`
                                    icon: "terminal"
                                    type: IconTextButton.Tonal
                                    onClicked: NadiEmily.openAuthCliInTerminal(methodDelegate.intId)
                                }
                            }
                        }
                    }
                }

                StyledText {
                    width: parent.width
                    visible: root.actionFeedback.length > 0
                    text: root.actionFeedback
                    color: root.actionOk ? Colours.palette.m3primary : Colours.palette.m3error
                    font: Tokens.font.label.small
                    wrapMode: Text.WordWrap
                }
            }
        }

        // Active Model picker populated dynamically from OpenCode GET /api/model
        ConnectedRect {
            Layout.fillWidth: true
            implicitHeight: modelPickerCol.implicitHeight + Tokens.padding.large * 2
            Layout.preferredHeight: implicitHeight
            Layout.minimumHeight: implicitHeight

            Column {
                id: modelPickerCol

                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.margins: Tokens.padding.large
                spacing: Tokens.spacing.small

                RowLayout {
                    width: parent.width
                    spacing: Tokens.spacing.small

                    StyledText {
                        Layout.fillWidth: true
                        text: Tr.tr("Active Model")
                        font: Tokens.font.label.medium
                    }

                    StyledText {
                        text: root.hasConnectedProvider
                            ? `${String(root.emilyCfg.provider ?? "")}/${String(root.emilyCfg.model ?? "")}`
                            : Tr.tr("Not connected")
                        color: root.hasConnectedProvider ? Colours.palette.m3primary : Colours.palette.m3outline
                        font: Tokens.font.label.small
                    }
                }

                StyledTextField {
                    visible: root.hasConnectedProvider
                    width: parent.width
                    placeholderText: Tr.tr("Filter available models (%1 ready)...").arg(root.connectedModels().length)
                    onTextChanged: root.modelSearchText = text
                }

                StyledText {
                    width: parent.width
                    visible: !root.hasConnectedProvider
                    text: Tr.tr("Connect at least one OpenCode account above to populate available models automatically.")
                    color: Colours.palette.m3outline
                    font: Tokens.font.label.small
                    wrapMode: Text.WordWrap
                }

                Flow {
                    visible: root.filteredAvailableModels().length > 0
                    width: parent.width
                    spacing: Tokens.spacing.small

                    Repeater {
                        model: root.filteredAvailableModels()

                        delegate: TextButton {
                            required property var modelData
                            readonly property string pid: String(modelData.providerID ?? "")
                            readonly property string mid: String(modelData.id ?? modelData.modelID ?? "")
                            readonly property string labelStr: String(modelData.name ?? mid)
                            readonly property bool active: String(root.emilyCfg.provider ?? "") === pid && String(root.emilyCfg.model ?? "") === mid

                            text: `${labelStr} (${pid})`
                            type: active ? TextButton.Filled : TextButton.Tonal
                            onClicked: VeyraServices.patchConfig({
                                emily: {
                                    provider: pid,
                                    model: mid
                                }
                            })
                        }
                    }
                }

                Flow {
                    width: parent.width
                    spacing: Tokens.spacing.small

                    IconTextButton {
                        visible: root.hasConnectedProvider
                        text: Tr.tr("Test Connection")
                        icon: "network_check"
                        type: IconTextButton.Tonal
                        disabled: !NadiEmily.available
                        onClicked: {
                            root.probeStatus = Tr.tr("Testing...");
                            NadiEmily.testProviderConnection();
                        }
                    }

                    TextButton {
                        text: root.showAdvancedEndpoint ? Tr.tr("Hide Custom Endpoint") : Tr.tr("Custom / Self-Hosted Endpoint")
                        type: TextButton.Tonal
                        onClicked: root.showAdvancedEndpoint = !root.showAdvancedEndpoint
                    }
                }

                StyledText {
                    width: parent.width
                    visible: root.probeStatus.length > 0
                    text: root.probeStatus
                    color: root.probeOk ? Colours.palette.m3primary : Colours.palette.m3error
                    font: Tokens.font.label.small
                    wrapMode: Text.WordWrap
                }
            }
        }

        // Collapsible advanced manual / self-hosted endpoint settings
        ConnectedRect {
            visible: root.showAdvancedEndpoint
            Layout.fillWidth: true
            implicitHeight: root.showAdvancedEndpoint ? (advCol.implicitHeight + Tokens.padding.large * 2) : 0
            Layout.preferredHeight: implicitHeight
            Layout.minimumHeight: implicitHeight

            Column {
                id: advCol

                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.margins: Tokens.padding.large
                spacing: Tokens.spacing.small

                StyledText {
                    width: parent.width
                    text: Tr.tr("Manual Provider ID & Custom Endpoint (Optional)")
                    font: Tokens.font.label.medium
                }

                StyledTextField {
                    id: manualProviderField

                    width: parent.width
                    placeholderText: "openai / anthropic / deepseek / ollama"
                    onEditingFinished: VeyraServices.setValue("emily.provider", text.trim())
                }

                Binding {
                    target: manualProviderField
                    property: "text"
                    value: String(root.emilyCfg.provider ?? "openai")
                }

                StyledTextField {
                    id: baseUrlField

                    width: parent.width
                    placeholderText: "https://api.openai.com/v1"
                    onEditingFinished: VeyraServices.setValue("emily.base_url", text.trim())
                }

                Binding {
                    target: baseUrlField
                    property: "text"
                    value: String(root.emilyCfg.base_url ?? "https://api.openai.com/v1")
                }

                StyledTextField {
                    id: modelIdField

                    width: parent.width
                    placeholderText: "gpt-4o-mini"
                    onEditingFinished: VeyraServices.setValue("emily.model", text.trim())
                }

                Binding {
                    target: modelIdField
                    property: "text"
                    value: String(root.emilyCfg.model ?? "gpt-4o-mini")
                }

                StyledText {
                    width: parent.width
                    text: root.hasLlmKey
                        ? Tr.tr("Fallback Key Override (Stored in 0600 secrets.json)")
                        : Tr.tr("Fallback Key Override (Not set; OpenCode OAuth/Key above preferred)")
                    font: Tokens.font.label.small
                    color: Colours.palette.m3outline
                    wrapMode: Text.WordWrap
                }

                RowLayout {
                    width: parent.width
                    spacing: Tokens.spacing.small

                    StyledTextField {
                        id: apiKeyField

                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        Layout.preferredWidth: 0
                        echoMode: TextInput.Password
                        placeholderText: root.hasLlmKey ? "••••••••••••••••" : Tr.tr("Optional fallback API key")
                    }

                    TextButton {
                        text: Tr.tr("Save")
                        type: TextButton.Tonal
                        disabled: !NadiEmily.available || apiKeyField.text.trim().length === 0
                        onClicked: {
                            if (NadiEmily.setSecret("llm", apiKeyField.text))
                                apiKeyField.text = "";
                        }
                    }

                    TextButton {
                        text: Tr.tr("Clear")
                        type: TextButton.Tonal
                        disabled: !NadiEmily.available || !root.hasLlmKey
                        onClicked: NadiEmily.clearSecret("llm")
                    }
                }
            }
        }

        // Response speed & reasoning depth selector for OpenCode
        ConnectedRect {
            Layout.fillWidth: true
            implicitHeight: reasoningCol.implicitHeight + Tokens.padding.large * 2
            Layout.preferredHeight: implicitHeight
            Layout.minimumHeight: implicitHeight

            Column {
                id: reasoningCol

                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.margins: Tokens.padding.large
                spacing: Tokens.spacing.small

                StyledText {
                    width: parent.width
                    text: Tr.tr("Response Speed & Reasoning")
                    font: Tokens.font.label.medium
                }

                StyledText {
                    width: parent.width
                    text: Tr.tr("Control OpenCode reasoning depth (Fast mode significantly reduces reply latency on reasoning models)")
                    color: Colours.palette.m3outline
                    font: Tokens.font.label.small
                    wrapMode: Text.WordWrap
                }

                Flow {
                    width: parent.width
                    spacing: Tokens.spacing.small

                    Repeater {
                        model: [
                            { id: "low", label: Tr.tr("Fast (Low latency)") },
                            { id: "medium", label: Tr.tr("Medium (Balanced)") },
                            { id: "high", label: Tr.tr("Deep (Thorough)") }
                        ]

                        delegate: TextButton {
                            required property var modelData
                            readonly property bool active: String(root.emilyCfg.reasoning_effort ?? "low") === modelData.id

                            text: modelData.label
                            type: active ? TextButton.Filled : TextButton.Tonal
                            onClicked: {
                                VeyraServices.setValue("emily.reasoning_effort", modelData.id);
                                NadiEmily.reloadConfig();
                            }
                        }
                    }
                }
            }
        }

        // Keyboard shortcuts summary
        ConnectedRect {
            last: true
            Layout.fillWidth: true
            implicitHeight: shortcutSummaryCol.implicitHeight + Tokens.padding.large * 2
            Layout.preferredHeight: implicitHeight
            Layout.minimumHeight: implicitHeight

            Column {
                id: shortcutSummaryCol

                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.margins: Tokens.padding.large
                spacing: 4

                StyledText {
                    width: parent.width
                    text: `${Tr.tr("Shortcut")}: ${String(root.kbCfg.toggle_emily_text ?? "Super+A")}`
                    font: Tokens.font.label.medium
                    wrapMode: Text.WordWrap
                }

                StyledText {
                    width: parent.width
                    text: Tr.tr("Opens the Emily dialog. Change it in Nexus → Shortcuts.")
                    color: Colours.palette.m3outline
                    font: Tokens.font.label.small
                    wrapMode: Text.WordWrap
                }
            }
        }

        SectionHeader {
            text: Tr.tr("Local Speech & TTS")
        }

        ToggleRow {
            id: wakeWordRow

            first: true
            text: Tr.tr("Always-on voice wake (\"Emily\" / \"Hey, Emily\")")
            subtext: Tr.tr("Low-power local Silero VAD + Zipformer KWS with PipeWire WebRTC echo cancellation & voice barge-in")
            onToggled: {
                VeyraServices.setValue("emily.wake_word_enabled", checked);
                NadiEmily.reloadConfig();
            }
        }

        Binding {
            target: wakeWordRow
            property: "checked"
            value: Boolean(root.emilyCfg.wake_word_enabled ?? false)
        }

        ToggleRow {
            id: continuousConvRow

            text: Tr.tr("Continuous conversation")
            subtext: Tr.tr("Keep listening for follow-up replies after Emily speaks without repeating the wake word")
            onToggled: {
                VeyraServices.setValue("emily.continuous_conversation", checked);
                if (checked && !Boolean(root.emilyCfg.wake_word_enabled ?? false))
                    VeyraServices.setValue("emily.wake_word_enabled", true);
                NadiEmily.reloadConfig();
            }
        }

        Binding {
            target: continuousConvRow
            property: "checked"
            value: Boolean(root.emilyCfg.continuous_conversation ?? false)
        }

        SliderRow {
            id: wakeSensitivityRow

            icon: "graphic_eq"
            label: Tr.tr("Wake-word sensitivity")
            valueLabel: `${Math.round(Number(root.emilyCfg.wake_sensitivity ?? 0.65) * 100)}%`
            value: Number(root.emilyCfg.wake_sensitivity ?? 0.65)
            onMoved: v => {
                const rounded = Math.round(Math.max(0.05, Math.min(0.95, v)) * 100) / 100;
                VeyraServices.setValue("emily.wake_sensitivity", rounded);
                NadiEmily.reloadConfig();
            }
        }

        ToggleRow {
            id: hardMuteRow

            text: Tr.tr("Microphone hard mute")
            subtext: Tr.tr("Immediately cut off Emily audio capture and wake monitoring (synced with taskbar indicator)")
            onToggled: NadiEmily.setMicMuted(checked)
        }

        Binding {
            target: hardMuteRow
            property: "checked"
            value: NadiEmily.micMuted
        }

        ConnectedRect {
            Layout.fillWidth: true
            implicitHeight: voiceprintCol.implicitHeight + Tokens.padding.large * 2
            Layout.preferredHeight: implicitHeight
            Layout.minimumHeight: implicitHeight

            Column {
                id: voiceprintCol

                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.margins: Tokens.padding.large
                spacing: Tokens.spacing.small

                RowLayout {
                    width: parent.width
                    spacing: Tokens.spacing.small

                    StyledText {
                        Layout.fillWidth: true
                        text: Tr.tr("Voiceprint Verification")
                        font: Tokens.font.label.medium
                        elide: Text.ElideRight
                    }

                    StyledText {
                        text: {
                            if (!NadiEmily.speakerModelReady)
                                return Tr.tr("Model not downloaded");
                            if (NadiEmily.speakerEnrolled)
                                return Tr.tr("Enrolled (%1/3)").arg(NadiEmily.speakerSampleCount);
                            return Tr.tr("Not enrolled");
                        }
                        color: NadiEmily.speakerEnrolled ? Colours.palette.m3primary : Colours.palette.m3outline
                        font: Tokens.font.label.small
                    }
                }

                StyledText {
                    width: parent.width
                    text: Tr.tr("Local 3D-Speaker embedding verification (only voiceprint vectors are saved locally; raw audio never leaves this device).")
                    color: Colours.palette.m3outline
                    font: Tokens.font.label.small
                    wrapMode: Text.WordWrap
                }

                Flow {
                    width: parent.width
                    spacing: Tokens.spacing.small

                    Repeater {
                        model: [
                            { id: "sensitive_only", label: Tr.tr("Sensitive actions") },
                            { id: "strict", label: Tr.tr("Strict (Owner only)") },
                            { id: "off", label: Tr.tr("Disabled") }
                        ]

                        delegate: TextButton {
                            required property var modelData
                            readonly property bool active: String(root.emilyCfg.speaker_verify_policy ?? "sensitive_only") === modelData.id

                            text: modelData.label
                            type: active ? TextButton.Filled : TextButton.Tonal
                            onClicked: {
                                VeyraServices.setValue("emily.speaker_verify_policy", modelData.id);
                                NadiEmily.reloadConfig();
                            }
                        }
                    }
                }

                StyledRect {
                    visible: NadiEmily.speakerCaptureMode.length > 0
                    width: parent.width
                    implicitHeight: capturePromptCol.implicitHeight + Tokens.padding.medium * 2
                    radius: Tokens.rounding.medium
                    color: Qt.alpha(Colours.palette.m3primaryContainer, 0.45)

                    Column {
                        id: capturePromptCol

                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.top: parent.top
                        anchors.margins: Tokens.padding.medium
                        spacing: Tokens.spacing.small

                        StyledText {
                            width: parent.width
                            text: {
                                if (NadiEmily.speakerCaptureMode === "test")
                                    return Tr.tr("Speak a short phrase clearly, then click Finish Test:");
                                const prompts = [
                                    "“Hey Emily，今天天气怎么样？”",
                                    "“Emily，帮我查看一下系统状态。”",
                                    "“Hey Emily，切换到第二个工作区。”"
                                ];
                                const idx = Math.min(prompts.length - 1, NadiEmily.speakerSampleCount);
                                return Tr.tr("Read aloud clearly, then click Finish Recording: %1").arg(prompts[idx]);
                            }
                            color: Colours.palette.m3onPrimaryContainer
                            font: Tokens.font.body.small
                            wrapMode: Text.WordWrap
                        }

                        StyledRect {
                            width: parent.width
                            implicitHeight: 6
                            radius: Tokens.rounding.full
                            color: Qt.alpha(Colours.palette.m3onPrimaryContainer, 0.18)

                            StyledRect {
                                anchors.left: parent.left
                                anchors.top: parent.top
                                anchors.bottom: parent.bottom
                                width: Math.max(8, parent.width * Math.max(0.0, Math.min(1.0, NadiEmily.audioLevel)))
                                radius: Tokens.rounding.full
                                color: Colours.palette.m3primary
                            }
                        }
                    }
                }

                Flow {
                    width: parent.width
                    spacing: Tokens.spacing.small

                    IconTextButton {
                        visible: NadiEmily.speakerCaptureMode !== "enroll"
                        text: Tr.tr("Record Sample")
                        icon: "record_voice_over"
                        type: IconTextButton.Tonal
                        disabled: !NadiEmily.available || !NadiEmily.speakerModelReady || NadiEmily.micMuted || NadiEmily.speakerCaptureMode.length > 0
                        onClicked: NadiEmily.enrollSpeakerStart()
                    }

                    IconTextButton {
                        visible: NadiEmily.speakerCaptureMode === "enroll"
                        text: Tr.tr("Finish Recording")
                        icon: "check_circle"
                        type: IconTextButton.Filled
                        onClicked: NadiEmily.enrollSpeakerFinish()
                    }

                    IconTextButton {
                        visible: NadiEmily.speakerCaptureMode !== "test"
                        text: Tr.tr("Test Voiceprint")
                        icon: "verified_user"
                        type: IconTextButton.Tonal
                        disabled: !NadiEmily.available || !NadiEmily.speakerEnrolled || !NadiEmily.speakerModelReady || NadiEmily.micMuted || NadiEmily.speakerCaptureMode.length > 0
                        onClicked: NadiEmily.testSpeakerStart()
                    }

                    IconTextButton {
                        visible: NadiEmily.speakerCaptureMode === "test"
                        text: Tr.tr("Finish Test")
                        icon: "check_circle"
                        type: IconTextButton.Filled
                        onClicked: NadiEmily.testSpeakerFinish()
                    }

                    TextButton {
                        visible: NadiEmily.speakerCaptureMode.length > 0
                        text: Tr.tr("Cancel")
                        type: TextButton.Tonal
                        onClicked: NadiEmily.cancelSpeakerCapture()
                    }

                    TextButton {
                        visible: NadiEmily.speakerEnrolled && NadiEmily.speakerCaptureMode.length === 0
                        text: Tr.tr("Clear Voiceprint")
                        type: TextButton.Tonal
                        disabled: !NadiEmily.available
                        onClicked: NadiEmily.clearSpeakerProfile()
                    }
                }

                StyledText {
                    width: parent.width
                    visible: !NadiEmily.speakerModelReady
                    text: Tr.tr("Download the 3D-Speaker voiceprint bundle below to enable voiceprint enrollment and verification.")
                    color: Colours.palette.m3outline
                    font: Tokens.font.label.small
                    wrapMode: Text.WordWrap
                }

                StyledText {
                    width: parent.width
                    visible: root.speakerFeedback.length > 0
                    text: root.speakerFeedback
                    color: root.speakerFeedbackOk ? Colours.palette.m3primary : Colours.palette.m3error
                    font: Tokens.font.label.small
                    wrapMode: Text.WordWrap
                }
            }
        }

        ToggleRow {
            id: fastPathRow

            text: Tr.tr("Enable deterministic local fast path")
            subtext: Tr.tr("Run mute, volume, workspace, and theme commands locally without cloud round-trip")
            onToggled: VeyraServices.setValue("emily.fast_path_enabled", checked)
        }

        Binding {
            target: fastPathRow
            property: "checked"
            value: Boolean(root.emilyCfg.fast_path_enabled ?? true)
        }

        ToggleRow {
            id: autoSpeakRow

            text: Tr.tr("Speak replies automatically")
            subtext: Tr.tr("Speak replies aloud automatically (voice queries always speak unless TTS is Off)")
            onToggled: VeyraServices.setValue("emily.auto_speak", checked)
        }

        Binding {
            target: autoSpeakRow
            property: "checked"
            value: Boolean(root.emilyCfg.auto_speak ?? true)
        }

        ConnectedRect {
            Layout.fillWidth: true
            implicitHeight: ttsBackendCol.implicitHeight + Tokens.padding.large * 2
            Layout.preferredHeight: implicitHeight
            Layout.minimumHeight: implicitHeight

            Column {
                id: ttsBackendCol

                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.margins: Tokens.padding.large
                spacing: Tokens.spacing.small

                StyledText {
                    width: parent.width
                    text: Tr.tr("TTS Backend")
                    font: Tokens.font.label.medium
                }

                Flow {
                    width: parent.width
                    spacing: Tokens.spacing.small

                    Repeater {
                        model: [
                            { id: "local", label: Tr.tr("Local (Sherpa ONNX)") },
                            { id: "cloud", label: Tr.tr("Cloud TTS") },
                            { id: "off", label: Tr.tr("Disabled") }
                        ]

                        delegate: TextButton {
                            required property var modelData
                            readonly property bool active: String(root.emilyCfg.tts_backend ?? "local") === modelData.id

                            text: modelData.label
                            type: active ? TextButton.Filled : TextButton.Tonal
                            onClicked: VeyraServices.setValue("emily.tts_backend", modelData.id)
                        }
                    }
                }
            }
        }

        ConnectedRect {
            last: true
            Layout.fillWidth: true
            implicitHeight: modelsCol.implicitHeight + Tokens.padding.large * 2
            Layout.preferredHeight: implicitHeight
            Layout.minimumHeight: implicitHeight

            Column {
                id: modelsCol

                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.margins: Tokens.padding.large
                spacing: Tokens.spacing.small

                RowLayout {
                    width: parent.width
                    spacing: Tokens.spacing.small

                    StyledText {
                        Layout.fillWidth: true
                        text: Tr.tr("Offline Speech Bundles (~/.local/share/nadi-emily/models)")
                        font: Tokens.font.label.medium
                        elide: Text.ElideRight
                    }

                    IconTextButton {
                        text: Tr.tr("Download Required Models")
                        icon: "download"
                        type: IconTextButton.Tonal
                        disabled: !NadiEmily.available || NadiEmily.modelsReady
                        onClicked: NadiEmily.downloadModels("all_required")
                    }
                }

                StyledText {
                    width: parent.width
                    visible: !NadiEmily.available || root.toJsArray(NadiEmily.models).length === 0
                    text: Tr.tr("Start Emily daemon to inspect installed local SenseVoice / VAD / TTS model bundles.")
                    color: Colours.palette.m3outline
                    font: Tokens.font.label.small
                    wrapMode: Text.WordWrap
                }

                Repeater {
                    model: root.toJsArray(NadiEmily.models)

                    delegate: StyledRect {
                        required property var modelData
                        readonly property string bid: String(modelData.id ?? "")
                        readonly property bool isInstalled: Boolean(modelData.installed ?? false)
                        readonly property var dlState: (NadiEmily.modelDownloads ?? ({}))[bid] ?? null
                        readonly property string dlStatus: dlState ? String(dlState.status ?? "") : ""
                        readonly property bool isDownloading: dlStatus === "downloading" || dlStatus === "extracting"
                        readonly property real dlBytesDone: dlState ? Number(dlState.bytesDone ?? 0) : 0
                        readonly property real dlBytesTotal: dlState ? Number(dlState.bytesTotal ?? 0) : 0
                        readonly property int dlPercent: dlBytesTotal > 0 ? Math.min(100, Math.round(dlBytesDone * 100 / dlBytesTotal)) : 0

                        width: modelsCol.width
                        implicitHeight: bundleRow.implicitHeight + Tokens.padding.small * 2
                        height: implicitHeight
                        radius: Tokens.rounding.medium
                        color: Colours.palette.m3surfaceContainer

                        RowLayout {
                            id: bundleRow

                            anchors.fill: parent
                            anchors.margins: Tokens.padding.small
                            spacing: Tokens.spacing.small

                            ColumnLayout {
                                Layout.fillWidth: true
                                Layout.minimumWidth: 0
                                spacing: 2

                                StyledText {
                                    Layout.fillWidth: true
                                    text: String(modelData.title ?? bid)
                                    font: Tokens.font.body.small
                                    elide: Text.ElideRight
                                }

                                StyledText {
                                    Layout.fillWidth: true
                                    text: {
                                        if (dlStatus === "downloading") {
                                            const doneMb = (dlBytesDone / 1048576).toFixed(1);
                                            const totMb = dlBytesTotal > 0 ? (dlBytesTotal / 1048576).toFixed(1) : "?";
                                            return Tr.tr("Downloading %1% (%2 / %3 MB)...").arg(dlPercent).arg(doneMb).arg(totMb);
                                        }
                                        if (dlStatus === "extracting")
                                            return Tr.tr("Verifying SHA256 & extracting...");
                                        if (dlStatus === "failed")
                                            return Tr.tr("Download failed: %1").arg(String(dlState?.error ?? ""));
                                        if (isInstalled) {
                                            const mb = (Number(modelData.bytes_on_disk ?? 0) / 1048576).toFixed(1);
                                            return `${Tr.tr("Installed")} · ${mb} MB`;
                                        }
                                        const approxMb = (Number(modelData.approx_bytes ?? 0) / 1048576).toFixed(1);
                                        return `${Tr.tr("Not downloaded")} · ~${approxMb} MB`;
                                    }
                                    color: dlStatus === "failed"
                                        ? Colours.palette.m3error
                                        : (isInstalled || isDownloading ? Colours.palette.m3primary : Colours.palette.m3outline)
                                    font: Tokens.font.label.small
                                    elide: Text.ElideRight
                                }
                            }

                            TextButton {
                                visible: !isInstalled
                                text: isDownloading ? Tr.tr("Working...") : Tr.tr("Download")
                                type: TextButton.Tonal
                                disabled: !NadiEmily.available || isDownloading
                                onClicked: NadiEmily.downloadModels(bid)
                            }

                            TextButton {
                                visible: isInstalled
                                text: Tr.tr("Delete")
                                type: TextButton.Tonal
                                disabled: !NadiEmily.available || isDownloading
                                onClicked: NadiEmily.deleteModels(bid)
                            }
                        }
                    }
                }
            }
        }

        SectionHeader {
            text: Tr.tr("Permissions & Security")
        }

        InfoRow {
            first: true
            icon: "lock"
            iconColour: Colours.palette.m3primary
            label: Tr.tr("Lock-screen boundary")
            value: Tr.tr("Fail-closed")
            subtext: Tr.tr("Desktop controls and privacy tools are blocked by nadi-mcp-server whenever the session is locked")
        }

        ToggleRow {
            id: desktopPermRow

            text: Tr.tr("Allow desktop & workspace control")
            subtext: Tr.tr("Permit switching workspaces, moving focus, and changing theme")
            onToggled: VeyraServices.setValue("emily.tool_permissions.allow_desktop_control", checked)
        }

        Binding {
            target: desktopPermRow
            property: "checked"
            value: Boolean(root.permsCfg.allow_desktop_control ?? true)
        }

        ToggleRow {
            id: sysPermRow

            text: Tr.tr("Allow audio & radio toggles")
            subtext: Tr.tr("Permit volume, mute, Wi-Fi, and Bluetooth changes")
            onToggled: VeyraServices.setValue("emily.tool_permissions.allow_system_control", checked)
        }

        Binding {
            target: sysPermRow
            property: "checked"
            value: Boolean(root.permsCfg.allow_system_control ?? true)
        }

        ToggleRow {
            id: clipPermRow

            text: Tr.tr("Allow clipboard reading (Approval required)")
            subtext: Tr.tr("Still prompts for modal confirmation on every request")
            onToggled: VeyraServices.setValue("emily.tool_permissions.allow_clipboard_read", checked)
        }

        Binding {
            target: clipPermRow
            property: "checked"
            value: Boolean(root.permsCfg.allow_clipboard_read ?? true)
        }

        ToggleRow {
            id: screenPermRow

            text: Tr.tr("Allow screen context capture (Approval required)")
            subtext: Tr.tr("Still prompts for modal confirmation before capturing the screen")
            onToggled: VeyraServices.setValue("emily.tool_permissions.allow_screen_capture", checked)
        }

        Binding {
            target: screenPermRow
            property: "checked"
            value: Boolean(root.permsCfg.allow_screen_capture ?? true)
        }

        ToggleRow {
            id: cmdPermRow

            last: true
            text: Tr.tr("Allow command execution (Approval required)")
            subtext: Tr.tr("Still requires explicit interactive approval per command")
            onToggled: VeyraServices.setValue("emily.tool_permissions.allow_run_command", checked)
        }

        Binding {
            target: cmdPermRow
            property: "checked"
            value: Boolean(root.permsCfg.allow_run_command ?? true)
        }
    }
}
