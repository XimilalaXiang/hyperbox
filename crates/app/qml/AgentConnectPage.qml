import QtQuick
import QtQuick.Layouts
import Hyperbox.Ui

// Settings › AI › Connect an agent (Hyperbox Screens, board SettingsAgents: AgentConnect,
// AgentConnectOther): which agent (Claude Code, Codex or another, with its name), and its access,
// Read only to start; "Make command" makes the agent and its key.
//     AgentConnectPage { columns: …; onMakeClicked: (name, kind, access) => …; onCancelClicked: … }
SettingsPage {
    id: root

    property var columns: []
    property string kind: "claude"
    property var access: readOnly()
    // The command is being made: the button waits.
    property bool making: false

    readonly property var kinds: [
        { value: "claude", label: qsTr("Claude Code") },
        { value: "codex", label: qsTr("Codex") },
        { value: "opencode", label: qsTr("OpenCode") },
        { value: "other", label: qsTr("Other") },
    ]
    readonly property string name: {
        for (const k of kinds) if (k.value === kind && k.value !== "other") return k.label
        return nameField.text.trim()
    }
    readonly property alias nameField: nameField
    readonly property alias table: table

    signal makeClicked(string name, string kind, var access)
    signal cancelClicked()

    // A new agent: Read only in every account, nothing in Later.
    function readOnly() {
        const accounts = {}
        for (const c of columns) accounts[String(c.id)] = c.calendar ? ["read", "see"] : ["read"]
        return { accounts: accounts, later: [], hyperbox: [] }
    }
    function reset() {
        kind = "claude"
        nameField.text = ""
        access = readOnly()
        making = false
        scrollTop()
    }
    onColumnsChanged: if (!making) access = readOnly()

    back: qsTr("AI")
    title: qsTr("Connect an agent")
    lede: qsTr("Choose the agent and what it can use.")

    SettingGroup {
        SettingCard {
            SettingRow {
                title: qsTr("Agent")
                description: qsTr("Hyperbox makes a key for this agent only.")
                Segmented {
                    objectName: "agentKind"
                    Layout.minimumWidth: 300
                    label: qsTr("Agent")
                    options: root.kinds
                    value: root.kind
                    onActivated: v => {
                        root.kind = v
                        if (v === "other") Qt.callLater(() => nameField.input.forceActiveFocus())
                    }
                }
            }
            SettingRow {
                visible: root.kind === "other"
                title: qsTr("Name")
                description: qsTr("Hyperbox shows it in the list and in the activity.")
                TextField {
                    id: nameField
                    objectName: "agentName"
                    Layout.preferredWidth: Theme.px(240)
                    label: qsTr("Agent name")
                    hideLabel: true
                }
            }
        }
    }

    SettingGroup {
        title: qsTr("Access")
        subtitle: qsTr("Start with Read only. The agent’s AI provider sees what it reads.")
        AgentAccessTable {
            id: table
            Layout.fillWidth: true
            notes: false
            columns: root.columns
            access: root.access
            onEdited: (access, note) => root.access = access
        }
        RowLayout {
            Layout.fillWidth: true
            Layout.topMargin: 16
            spacing: 8
            Item { Layout.fillWidth: true }
            Button {
                objectName: "cancelConnect"
                variant: "ghost"
                text: qsTr("Cancel")
                onClicked: root.cancelClicked()
            }
            Button {
                id: make
                objectName: "makeCommand"
                variant: "primary"
                text: qsTr("Make command")
                enabled: root.name !== "" && !root.making
                onClicked: {
                    root.making = true
                    root.makeClicked(root.name, root.kind, root.access)
                }
            }
        }
    }
}
