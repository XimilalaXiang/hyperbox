import QtQuick
import QtQuick.Layouts
import Hyperbox.Ui

// Settings › AI › Connect <agent> (Hyperbox Screens, board SettingsAgents: AgentCommand,
// AgentCommandCopied, AgentCommandOther, AgentConnected, AgentMotionConnected): the command with
// the agent's key, shown only now, and whether the agent has connected. Claude Code and Codex get
// one command to run; another agent gets its MCP settings as JSON, or one command.
// When the agent connects, "Waiting for …" fades out (duration-fast, from 80 ms) and
// "… is connected" comes in 2 px up (duration-base, ease-enter), its check with a scale.
//     AgentCommandPage { name: "Claude Code"; kind: "claude"; command: …; json: …; connected: … }
SettingsPage {
    id: root

    property string name
    // claude | codex | opencode | other
    property string kind: "claude"
    // The command with the key, and for another agent the JSON and the bare command.
    property string command
    property string json
    property string plain
    property bool connected: false
    // Another agent: show one command in place of the JSON.
    property bool oneCommand: false

    readonly property bool other: kind === "other"
    readonly property alias copyField: copyField

    signal closeClicked()

    back: qsTr("AI")
    title: qsTr("Connect %1").arg(name)
    lede: qsTr("Hyperbox made a key for %1 with the access you chose.").arg(name)

    SettingGroup {
        SettingCard {
            SettingRow {
                title: root.other ? qsTr("Add this to your agent’s MCP settings") : qsTr("Run this command once in a terminal")
                description: root.other
                    ? qsTr("Paste it in the MCP settings of %1 (in most agents, a file named mcp.json).").arg(root.name) + "\n"
                      + qsTr("The key is for %1 only, and Hyperbox shows it only now.").arg(root.name)
                    : qsTr("It holds a key for %1 only. Hyperbox shows the key only now.").arg(root.name)
                Button {
                    visible: root.other
                    objectName: "oneCommand"
                    variant: "ghost"
                    size: "sm"
                    text: root.oneCommand ? qsTr("Show as MCP settings") : qsTr("Show as one command")
                    onClicked: root.oneCommand = !root.oneCommand
                }
            }
            // The command, or the JSON with its Copy button at the top right.
            Item {
                Layout.fillWidth: true
                Layout.leftMargin: 16
                Layout.rightMargin: 16
                Layout.bottomMargin: 16
                implicitHeight: root.other && !root.oneCommand ? jsonBox.implicitHeight : copyField.implicitHeight
                CopyField {
                    id: copyField
                    objectName: "agentCommand"
                    visible: !root.other || root.oneCommand
                    anchors { left: parent.left; right: parent.right }
                    boxHeight: 36
                    action: qsTr("Copy")
                    Accessible.name: qsTr("Command")
                    value: root.other ? root.plain : root.command
                }
                Rectangle {
                    id: jsonBox
                    visible: root.other && !root.oneCommand
                    anchors { left: parent.left; right: parent.right }
                    implicitHeight: jsonText.implicitHeight + 20
                    // Lines longer than the box are cut, as the board's.
                    clip: true
                    radius: Theme.radiusMd
                    color: Theme.surface
                    border.width: 1
                    border.color: Theme.controlOff
                    Label {
                        id: jsonText
                        anchors { left: parent.left; right: copyJson.left; top: parent.top; leftMargin: 12; topMargin: 10; rightMargin: 8 }
                        font.family: Theme.fontMono
                        font.pixelSize: Theme.px(12)
                        lineHeight: Theme.px(18)
                        lineHeightMode: Text.FixedHeight
                        color: Theme.fg
                        elide: Text.ElideRight
                        text: root.json
                    }
                    Button {
                        id: copyJson
                        objectName: "copyAgentJson"
                        anchors { right: parent.right; top: parent.top; rightMargin: 6; topMargin: 6 }
                        variant: "ghost"
                        size: "sm"
                        icon.name: copiedJson.running ? "check" : "copy"
                        text: copiedJson.running ? qsTr("Copied") : qsTr("Copy")
                        Accessible.name: qsTr("Copy the MCP settings")
                        onClicked: {
                            clipboard.text = root.json
                            clipboard.selectAll()
                            clipboard.copy()
                            clipboard.text = ""
                            copiedJson.restart()
                        }
                    }
                    Timer { id: copiedJson; interval: Theme.timing.durationCopied }
                    // QClipboard through a text edit's copy(): QML has no clipboard API.
                    TextEdit { id: clipboard; visible: false }
                }
            }
            // Waiting, then connected.
            Item {
                objectName: "agentStatus"
                Layout.fillWidth: true
                implicitHeight: Math.max(wait.implicitHeight, ok.implicitHeight) + 24
                Accessible.role: Accessible.StaticText
                Accessible.name: root.connected ? ok.title : wait.title
                Rectangle {
                    anchors { left: parent.left; right: parent.right; top: parent.top; leftMargin: 16; rightMargin: 16 }
                    height: 1
                    color: Theme.lineStrong
                }
                Status {
                    id: wait
                    shown: !root.connected
                    title: qsTr("Waiting for %1").arg(root.name)
                    line: qsTr("You can close this page. %1 shows in the list when it connects.").arg(root.name)
                    Spinner { anchors.centerIn: parent; size: 14; decorative: true }
                }
                Status {
                    id: ok
                    shown: root.connected
                    rise: 2
                    title: qsTr("%1 is connected").arg(root.name)
                    line: qsTr("It can use Hyperbox now, with the access you chose.")
                    Icon {
                        anchors.centerIn: parent
                        name: "check"
                        size: 15
                        color: Theme.success
                        scale: ok.shown ? 1 : 0.6
                        Behavior on scale { NumberAnimation { duration: Theme.duration.base * Theme.motionScale; easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.enter } }
                    }
                }
            }
        }
        RowLayout {
            Layout.fillWidth: true
            Layout.topMargin: 16
            Item { Layout.fillWidth: true }
            Button {
                objectName: "closeCommand"
                variant: root.connected ? "primary" : "secondary"
                text: root.connected ? qsTr("Done") : qsTr("Close")
                onClicked: root.closeClicked()
            }
        }
    }

    // One state line: a 32 px lead (the spinner or the check) and its two lines. It fades out over
    // duration-fast from 80 ms, and in over duration-base after that, `rise` px up.
    component Status: RowLayout {
        id: status
        property bool shown: false
        property string title
        property string line
        property real rise: 0
        default property alias lead: leadSlot.data
        anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; leftMargin: 16; rightMargin: 16 }
        spacing: 12
        opacity: shown ? 1 : 0
        transform: Translate {
            y: status.shown ? 0 : status.rise
            Behavior on y {
                SequentialAnimation {
                    PauseAnimation { duration: (80 + Theme.duration.fast) * Theme.motionScale }
                    NumberAnimation { duration: Theme.duration.base * Theme.motionScale; easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.enter }
                }
            }
        }
        Behavior on opacity {
            SequentialAnimation {
                PauseAnimation { duration: (status.shown ? 80 + Theme.duration.fast : 80) * Theme.motionScale }
                NumberAnimation {
                    duration: Theme.fade(status.shown ? Theme.duration.base : Theme.duration.fast)
                    easing.type: Easing.BezierSpline
                    easing.bezierCurve: status.shown ? Theme.easing.enter : Theme.easing.exit
                }
            }
        }
        Item {
            id: leadSlot
            Layout.preferredWidth: 32
            Layout.preferredHeight: 32
        }
        ColumnLayout {
            Layout.fillWidth: true
            spacing: 0
            Label { Layout.fillWidth: true; style: Theme.text.label; color: Theme.fg; text: status.title; wrapMode: Text.WordWrap }
            Label { Layout.fillWidth: true; style: Theme.text.caption; color: Theme.fgSubtle; text: status.line; wrapMode: Text.WordWrap }
        }
    }
}
