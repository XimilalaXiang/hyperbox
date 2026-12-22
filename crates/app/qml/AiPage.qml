import QtQuick
import QtQuick.Layouts
import Hyperbox.Ui

// Settings › AI (Hyperbox Screens, board Signatures, sections Settings and "Settings › AI: Advanced";
// board SettingsAgents: AgentsOff, AgentsEmpty, AgentsList, AgentsListHover, AgentsPaused).
// AI in Hyperbox (docs/adr/0024): "Use AI in Hyperbox", then the backend, its model and, under
// "Advanced", the command that starts it; no backend on this computer: how
// to install one. Then "Allow agents to connect", then the agents. Off with no agent:
// what to know before turning it on. On with no agent: "No agents yet" and Connect an agent.
// Agents: one row each (its summary and whether it is connected) and "Connect an agent". Off
// with agents: the rows are paused.
//     AiPage { prefs: …; backends: …; looking: …; looked: …; onLookRequested: …; agents: …; columns: …;
//              allowed: …; onOpenAgent: id => …; onConnectClicked: … }
SettingsPage {
    id: root

    // The choices: { enabled, backend, model, commands } (QtCore Settings in Main.qml). An empty `backend` is the
    // first backend that is ready; an empty `model` is the backend's own default.
    required property QtObject prefs
    // AiBackends.backendsJson parsed, AiBackends.looking and AiBackends.looked.
    property var backends: []
    property bool looking: false
    property bool looked: false
    // A seam for tests: no browser opens.
    property var openUrl: url => Qt.openUrlExternally(url)

    // The backend on show: the chosen one, else the first that is ready, else the first installed.
    readonly property var backend: {
        const chosen = backends.find(t => t.id === prefs.backend)
        if (chosen) return chosen
        return backends.find(t => t.state === "ready")
            ?? backends.find(t => t.state === "signedOut" || t.state === "unknown")
            ?? backends[0] ?? null
    }
    readonly property bool noBackend: looked && backends.length > 0 && backends.every(t => t.state === "missing" && t.problem === "")
    readonly property string backendId: backend?.id ?? ""

    // The person's own command for the backend on show, as saved and as typed. It is saved when the
    // person leaves the field, never while they type: a half-typed command can be another program.
    readonly property string command: commandsOf(prefs.commands)[backendId] ?? ""
    property string commandDraft: command
    readonly property bool commandTyped: commandDraft.trim() !== command
    // The look used this command.
    readonly property bool commandChecked: looked && backend?.command === command
    readonly property bool commandFails: commandChecked && command !== ""
        && (backend.state === "missing" || backend.version === "")
    property bool advancedOpen: false
    // Something to correct or to set: it opens on its own.
    readonly property bool needsCommand: commandFails
        || (commandChecked && prefs.backend === backendId && backend?.state === "missing")
    onNeedsCommandChanged: if (needsCommand) advancedOpen = true
    onBackendIdChanged: commandDraft = command
    onCommandChanged: commandDraft = command

    function commandsOf(json) {
        try { return JSON.parse(json || "{}") } catch (e) { return ({}) }
    }
    function saveCommand() {
        if (!commandTyped || backendId === "") return
        const all = commandsOf(prefs.commands)
        const typed = commandDraft.trim()
        if (typed !== "") all[backendId] = typed
        else delete all[backendId]
        // The backend with the command is the person's choice: the next look must not pick another.
        prefs.backend = backendId
        prefs.commands = Object.keys(all).length > 0 ? JSON.stringify(all) : ""
        commandDraft = command
        if (visible && prefs.enabled) lookRequested()
    }
    // The line under the command: { tone: "" | ok | warning | danger, text }.
    readonly property var commandStatus: {
        const name = backend?.name ?? ""
        if (commandTyped) return { tone: "", text: qsTr("Hyperbox checks this command when you leave the field.") }
        if (!commandChecked) return { tone: "", text: qsTr("Checking…") }
        if (backend.problem === "unreadable")
            return { tone: "danger", text: qsTr("Hyperbox could not read this command. Check its quotes.") }
        if (backend.problem === "noProgram")
            return { tone: "danger", text: qsTr("There is no program %1. Correct the command, or clear the field.").arg(backend.program) }
        if (backend.state === "missing")
            return { tone: "warning", text: qsTr("%1 is not in the usual folders. Set its command if it is somewhere else.").arg(name) }
        if (command === "") return { tone: "ok", text: qsTr("Found at %1").arg(backend.path) }
        if (backend.version === "")
            return { tone: "danger", text: qsTr("This command does not answer as %1. Correct it, or clear the field.").arg(name) }
        const works = qsTr("%1 %2 works with this command.").arg(name).arg(backend.version)
        return { tone: "ok", text: /^[A-Za-z_][A-Za-z0-9_]*=/.test(command)
            ? works + " " + qsTr("Hyperbox saves it as plain text in its settings file.") : works }
    }
    readonly property alias useAiSwitch: useAiSwitch

    // The backends are found when the page opens and when the switch turns on, never at app start.
    signal lookRequested()
    signal modelsRequested(string backendId)
    function maybeRequestModels() {
        if (visible && prefs.enabled && looked && backend
                && backend.state !== "missing" && backend.state !== "signedOut") {
            modelsRequested(backend.id)
        }
    }
    onVisibleChanged: {
        if (!visible) saveCommand()
        if (visible && prefs.enabled) lookRequested()
        maybeRequestModels()
    }
    onLookedChanged: maybeRequestModels()
    onBackendChanged: maybeRequestModels()

    // Agents.agentsJson and Agents.columnsJson, parsed.
    property var agents: []
    property var columns: []
    property bool allowed: false

    readonly property alias allowSwitch: allowSwitch
    readonly property alias agentList: agentList

    signal allowChanged(bool allowed)
    signal openAgent(real id)
    signal connectClicked()

    title: qsTr("AI")
    lede: qsTr("AI in Hyperbox, and the AI agents that can use your mail and calendar.")

    AgentWords { id: words; columns: root.columns }

    // A fact before turning agents on: an icon, its title and its line.
    component Fact: SettingRow {
        id: fact
        property string icon
        leading: Icon {
            anchors.centerIn: parent
            name: fact.icon
            size: 15
            color: Theme.fgMuted
        }
    }

    function backendHint(state) {
        return state === "ready" ? qsTr("Signed in")
            : state === "signedOut" ? qsTr("Not signed in")
            : state === "missing" ? qsTr("Not found") : ""
    }
    function backendWords(backend) {
        if (noBackend) return qsTr("Choose the tool that you use.")
        if (commandFails)
            return qsTr("Hyperbox cannot start %1 with your command. Correct it under Advanced.").arg(backend.name)
        if (backend?.state === "signedOut")
            return qsTr("%1 is not signed in. Sign in to it in a terminal: %2").arg(backend.name).arg(backend.signIn)
        if (backend?.state === "missing")
            return qsTr("Hyperbox cannot find %1 on this computer. Install it, or set its command under Advanced.").arg(backend.name)
        if (backend?.state === "unknown")
            return qsTr("Hyperbox could not check the sign-in of %1. It checks again when you open this page.").arg(backend.name)
        return qsTr("It uses your own sign-in. Hyperbox has no AI account of its own.")
    }

    SettingGroup {
        title: qsTr("AI in Hyperbox")
        subtitle: qsTr("Hyperbox sends the AI tool only what a task needs. For a signature: your name, address, company and logo, and the signature from your sent mail. Never a message.")
        SettingCard {
            SettingRow {
                title: qsTr("Use AI in Hyperbox")
                description: root.prefs.enabled ? qsTr("Hyperbox asks an AI tool on this computer when you ask for it.")
                    : qsTr("Off: Hyperbox sends nothing to an AI tool.")
                Switch {
                    id: useAiSwitch
                    objectName: "useAiSwitch"
                    text: qsTr("Use AI in Hyperbox")
                    hideLabel: true
                    checked: root.prefs.enabled
                    onToggled: {
                        root.prefs.enabled = checked
                        if (checked) root.lookRequested()
                    }
                }
            }
            // No backend on this computer.
            SettingRow {
                objectName: "aiMissingRow"
                visible: root.prefs.enabled && root.noBackend
                title: qsTr("No AI tool on this computer")
                description: qsTr("Install Claude Code, Codex or OpenCode and sign in to it. Hyperbox finds it on its own.")
                leadingSize: 15
                leading: Icon {
                    anchors.centerIn: parent
                    name: "alert"
                    size: 15
                    color: Theme.warning
                }
                Button {
                    objectName: "aiInstallButton"
                    icon.name: "external"
                    text: qsTr("How to install")
                    onClicked: root.openUrl(root.backend?.install ?? "")
                }
            }
            SettingRow {
                objectName: "aiBackendRow"
                visible: root.prefs.enabled
                title: qsTr("Tool")
                description: root.backendWords(root.looked ? root.backend : null)
                // The first look: what is on this computer is not known yet.
                RowLayout {
                    objectName: "aiLooking"
                    visible: !root.looked
                    spacing: 8
                    Spinner { size: 14; decorative: true; visible: parent.visible }
                    Label {
                        style: Theme.text.row
                        color: Theme.fgMuted
                        text: qsTr("Looking for AI tools…")
                        Accessible.role: Accessible.StaticText
                    }
                }
                Select {
                    objectName: "aiBackendSelect"
                    visible: root.looked
                    Layout.preferredWidth: Theme.px(240)
                    label: qsTr("Tool")
                    hideLabel: true
                    options: root.backends.map(t => ({ value: t.id, label: t.name, hint: root.backendHint(t.state) }))
                    value: root.backend?.id ?? ""
                    onActivated: v => {
                        if (v === root.backend?.id) return
                        root.saveCommand()
                        root.prefs.backend = v
                        root.prefs.model = ""
                    }
                }
            }
            SettingRow {
                visible: root.prefs.enabled && root.looked && root.backend?.state !== "missing" && !root.commandFails
                title: qsTr("Model")
                Select {
                    objectName: "aiModelSelect"
                    Layout.preferredWidth: Theme.px(240)
                    label: qsTr("Model")
                    hideLabel: true
                    options: (root.backend?.models ?? []).map(m => ({ value: m.id, label: m.name }))
                    value: options.some(o => o.value === root.prefs.model) ? root.prefs.model : ""
                    onActivated: v => root.prefs.model = v
                }
            }
            ColumnLayout {
                visible: root.prefs.enabled && root.looked
                Layout.fillWidth: true
                spacing: 0
                Rectangle {
                    Layout.fillWidth: true
                    Layout.leftMargin: 16
                    Layout.rightMargin: 16
                    implicitHeight: 1
                    color: Theme.lineStrong
                }
                Button {
                    objectName: "aiAdvancedToggle"
                    Layout.alignment: Qt.AlignLeft
                    Layout.leftMargin: 16 - leftPadding
                    Layout.topMargin: 8
                    Layout.bottomMargin: 8
                    variant: "ghost"; size: "sm"
                    text: qsTr("Advanced")
                    icon.name: "chevron-right"
                    iconRotation: 90 * advanced.progress
                    Accessible.description: root.advancedOpen ? qsTr("Expanded") : qsTr("Collapsed")
                    onClicked: {
                        root.saveCommand()
                        root.advancedOpen = !root.advancedOpen
                    }
                }
                Disclosure {
                    id: advanced
                    Layout.fillWidth: true
                    expanded: root.advancedOpen
                    sourceComponent: commandRow
                }
            }
        }
    }

    Component {
        id: commandRow
        SettingRow {
            divider: false
            title: qsTr("Command")
            description: qsTr("How Hyperbox starts %1, as you type it in a terminal: variables first, then the program. Leave it empty and Hyperbox finds %1 on its own.").arg(root.backend?.name ?? "")
            details: ColumnLayout {
                Layout.fillWidth: true
                spacing: 8
                TextField {
                    id: commandField
                    objectName: "aiCommandField"
                    Layout.fillWidth: true
                    label: qsTr("Command")
                    hideLabel: true
                    input.font.family: Theme.fontMono
                    placeholderText: qsTr("NAME=value ~/bin/%1").arg(root.backendId)
                    invalid: root.commandStatus.tone === "danger"
                    text: root.commandDraft
                    Component.onCompleted: input.cursorPosition = 0
                    Connections {
                        target: commandField.input
                        function onTextEdited() { root.commandDraft = commandField.text }
                        function onEditingFinished() { root.saveCommand() }
                        // A long command shows its start when nobody edits it.
                        function onActiveFocusChanged() { if (!commandField.input.activeFocus) commandField.input.cursorPosition = 0 }
                    }
                    // Typing ends the binding of `text`.
                    Connections {
                        target: root
                        function onCommandDraftChanged() {
                            if (commandField.text !== root.commandDraft) commandField.text = root.commandDraft
                        }
                    }
                }
                RowLayout {
                    id: statusLine
                    readonly property string tone: root.commandStatus.tone
                    Layout.fillWidth: true
                    spacing: 6
                    Icon {
                        Layout.alignment: Qt.AlignTop
                        Layout.topMargin: 1
                        name: statusLine.tone === "ok" ? "check" : statusLine.tone === "" ? "info" : "alert"
                        size: 14
                        color: statusLine.tone === "danger" ? Theme.danger : statusLine.tone === "warning" ? Theme.warning
                            : statusLine.tone === "ok" ? Theme.success : Theme.fgMuted
                    }
                    Label {
                        objectName: "aiCommandStatus"
                        Layout.fillWidth: true
                        style: Theme.text.caption
                        color: statusLine.tone === "danger" ? Theme.danger : Theme.fgMuted
                        wrapMode: Text.WrapAtWordBoundaryOrAnywhere
                        text: root.commandStatus.text
                        Accessible.role: statusLine.tone === "danger" ? Accessible.AlertMessage : Accessible.StaticText
                        Accessible.name: text
                    }
                }
            }
        }
    }

    SettingGroup {
        title: qsTr("Agent access")
        SettingCard {
            SettingRow {
                title: qsTr("Allow agents to connect")
                description: root.allowed ? qsTr("Agents use Hyperbox through MCP while Hyperbox runs, also in the background.")
                    : qsTr("No agent can use Hyperbox. Agents use it through MCP.")
                Switch {
                    id: allowSwitch
                    objectName: "allowAgentsSwitch"
                    text: qsTr("Allow agents to connect")
                    hideLabel: true
                    checked: root.allowed
                    onToggled: root.allowChanged(checked)
                }
            }
        }
    }

    SettingGroup {
        visible: root.allowed || root.agents.length > 0
        title: qsTr("Agents")
        subtitle: !root.allowed ? qsTr("Turn on Allow agents to connect to let them connect again.") : ""
        SettingCard {
            id: agentList
            objectName: "agentList"
            // No agent yet.
            SettingRow {
                visible: root.agents.length === 0
                title: qsTr("No agents yet")
                description: qsTr("Connect Claude Code, Codex, OpenCode or another agent that uses MCP.")
                leading: AgentTile { anchors.fill: parent }
                Button {
                    objectName: "connectFirstAgent"
                    variant: "primary"
                    text: qsTr("Connect an agent")
                    onClicked: root.connectClicked()
                }
            }
            Repeater {
                model: root.agents
                delegate: SettingRow {
                    id: agentRow
                    required property var modelData
                    objectName: "agentRow"
                    title: modelData.name
                    description: words.summary(modelData)
                    clickable: true
                    paused: !root.allowed
                    onClicked: root.openAgent(modelData.id)
                    leading: AgentTile { anchors.fill: parent }
                    RowLayout {
                        spacing: 6
                        Icon {
                            visible: root.allowed && agentRow.modelData.connected
                            name: "check"
                            size: 14
                            color: Theme.fgSubtle
                        }
                        Label {
                            style: Theme.text.caption
                            color: root.allowed && agentRow.modelData.connected ? Theme.fgSubtle : Theme.fgMuted
                            text: !root.allowed ? qsTr("Paused")
                                : agentRow.modelData.connected ? qsTr("Connected")
                                : agentRow.modelData.used > 0 ? qsTr("Not connected") : qsTr("Waiting to connect")
                        }
                    }
                }
            }
            SettingAddRow {
                visible: root.agents.length > 0
                objectName: "connectAgent"
                text: qsTr("Connect an agent")
                onClicked: root.connectClicked()
            }
        }
    }

    // Off with no agent: before turning it on; on with no agent: how agents use Hyperbox.
    SettingGroup {
        visible: root.agents.length === 0
        title: root.allowed ? qsTr("How agents use Hyperbox") : qsTr("Before you turn it on")
        SettingCard {
            Fact {
                icon: "eye"
                title: qsTr("The agent’s AI provider sees what it reads")
                description: qsTr("Mail and events that an agent reads go to its model’s company, such as Anthropic or OpenAI.")
            }
            Fact {
                icon: "people"
                title: qsTr("You choose for each account")
                description: qsTr("An agent sees only the accounts and actions that you allow here.")
            }
            Fact {
                icon: "send"
                title: qsTr("Nothing leaves without you")
                description: qsTr("Messages, invitations, answers and event changes for guests wait for your approval.")
            }
            Fact {
                icon: "lock"
                title: qsTr("Some things stay yours")
                description: qsTr("No agent can add or remove an account, read a password or change these settings.")
            }
        }
    }
}
