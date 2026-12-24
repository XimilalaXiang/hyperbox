import QtQuick
import QtQuick.Layouts
import Hyperbox.Ui

// Delivery path (artboard ViewOriginalPath): each server that moved the message, oldest first, with
// the time between them. `path` is `info.path` of OriginalMessage. What the servers of the sender
// wrote and what the receiving server wrote are two groups: only the second one is sure.
FocusScope {
    id: root

    required property var path
    // "Gmail"; empty for a provider without a name.
    property string provider
    property string address
    // The person who wrote it, for the name of the first dot.
    property string sender
    readonly property var nodes: path.nodes
    readonly property int slowAt: nodes.findIndex(n => n.slow)
    readonly property bool wide: width >= 640
    signal headersRequested()

    function duration(seconds) {
        if (seconds < 1) return qsTr("Less than 1 s")
        const d = Math.floor(seconds / 86400), h = Math.floor(seconds / 3600) % 24, m = Math.floor(seconds / 60) % 60, s = seconds % 60
        if (d > 0) return h > 0 ? qsTr("%1 d %2 hr").arg(d).arg(h) : qsTr("%1 d").arg(d)
        if (h > 0) return m > 0 ? qsTr("%1 hr %2 min").arg(h).arg(m) : qsTr("%1 hr").arg(h)
        if (m > 0) return s > 0 ? qsTr("%1 min %2 s").arg(m).arg(s) : qsTr("%1 min").arg(m)
        return qsTr("%1 s").arg(s)
    }
    function nameOf(node) {
        if (node.kind === "inbox") return provider ? qsTr("Your %1 inbox").arg(provider) : qsTr("Your inbox")
        if (node.kind === "person") return sender ? qsTr("%1’s computer").arg(sender) : qsTr("The computer of the sender")
        return node.name || node.ip || qsTr("A server with no name")
    }
    function detailOf(node) {
        if (node.kind === "inbox") return address
        return [node.name === "" && node.kind !== "person" ? "" : node.ip, node.software].filter(Boolean).join(" · ")
    }
    readonly property var checked: ["spf", "dkim", "dmarc"].filter(c => checks?.[c].outcome !== "unchecked").map(c => c.toUpperCase())
    property var checks: null
    readonly property int arrival: nodes.findIndex((n, i) => n.own && n.kind === "server")
    function subtitle(node, at) {
        if (at === arrival && checks && checks.verdict !== "none" && checked.length)
            return qsTr("Checked %1").arg(checked.length === 1 ? checked[0] : checked.slice(0, -1).join(", ") + " " + qsTr("and") + " " + checked[checked.length - 1])
        return detailOf(node)
    }

    EmptyState {
        anchors.centerIn: parent
        width: Math.min(parent.width, implicitWidth)
        visible: root.nodes.length === 0
        icon: "clock"
        title: qsTr("No delivery path")
        body: qsTr("No server wrote a step in this message. A draft or a message you sent has none.")
        actions: [{ label: qsTr("Show headers"), ghost: true }]
        onActionClicked: root.headersRequested()
    }

    OriginalPage {
        visible: root.nodes.length > 0
        anchors.fill: parent

        OriginalVerdict {
            Layout.fillWidth: true
            title: Number.isInteger(root.path.total) ? qsTr("Delivered in %1").arg(root.path.total < 1 ? qsTr("less than 1 s") : root.duration(root.path.total)) : qsTr("The time is not known")
            body: {
                if (!Number.isInteger(root.path.total)) return qsTr("The servers did not write their times, or their clocks do not agree.")
                if (root.slowAt > 0) {
                    const before = root.nodes[root.slowAt - 1], after = root.nodes[root.slowAt]
                    return qsTr("One step took most of the time: %1 kept the message for %2 before %3 got it.")
                        .arg(root.nameOf(before)).arg(root.duration(after.gap)).arg(after.own && root.provider ? root.provider : root.nameOf(after))
                }
                return root.path.total < 60 ? qsTr("No server kept the message for long.") : qsTr("No single step took most of the time.")
            }
        }
        ColumnLayout {
            Layout.fillWidth: true
            spacing: 0
            Repeater {
                model: root.nodes
                ColumnLayout {
                    id: step
                    required property var modelData
                    required property int index
                    readonly property var next: root.nodes[index + 1] ?? null
                    readonly property bool first: index === 0 || root.nodes[index - 1].own !== modelData.own
                    Layout.fillWidth: true
                    spacing: 0

                    // The group's heading; between the groups the line goes on beside it.
                    RowLayout {
                        visible: step.first
                        spacing: 12
                        PathLine { drawn: step.index > 0; slow: step.modelData.slow; Layout.leftMargin: root.timeWidth + 12; Layout.fillHeight: true }
                        Label {
                            Layout.fillWidth: true
                            Layout.bottomMargin: 8
                            style: Theme.text.labelSm
                            color: Theme.fgSubtle
                            text: !step.modelData.own ? qsTr("Written by the servers of the sender") : root.provider ? qsTr("Written by %1").arg(root.provider) : qsTr("Written by your server")
                        }
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 12
                        Label {
                            Layout.alignment: Qt.AlignTop
                            Layout.preferredWidth: root.timeWidth
                            horizontalAlignment: Text.AlignRight
                            style: Theme.text.row
                            lineHeight: Theme.px(20)
                            color: Theme.fgMuted
                            font.features: { "tnum": 1 }
                            text: Number.isInteger(step.modelData.time) ? Qt.formatTime(new Date(step.modelData.time * 1000), "HH:mm:ss") : ""
                        }
                        Item {
                            implicitWidth: 20
                            Layout.fillHeight: true
                            PathLine { visible: step.next !== null; anchors { top: parent.top; bottom: parent.bottom; topMargin: 10; horizontalCenter: parent.horizontalCenter } drawn: true; slow: step.next?.slow ?? false }
                            Rectangle {
                                anchors { top: parent.top; topMargin: 5; horizontalCenter: parent.horizontalCenter }
                                width: 10
                                height: 10
                                radius: 5
                                color: step.modelData.kind === "inbox" ? Theme.fg : Theme.pageGround
                                border.width: 2
                                border.color: step.modelData.kind === "inbox" ? Theme.fg : Theme.fgMuted
                            }
                        }
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 0
                            Label { Layout.fillWidth: true; style: Theme.text.row; font.weight: Font.Medium; lineHeight: Theme.px(20); wrapMode: Text.Wrap; text: root.nameOf(step.modelData) }
                            Label { visible: text !== ""; Layout.fillWidth: true; style: Theme.text.caption; color: Theme.fgSubtle; wrapMode: Text.Wrap; text: root.subtitle(step.modelData, step.index) }
                            Link { visible: !root.wide && label !== ""; Layout.topMargin: 2; node: step.modelData }
                        }
                        Link { visible: root.wide && label !== ""; Layout.alignment: Qt.AlignTop; node: step.modelData }
                    }
                    // The time to the next server.
                    RowLayout {
                        visible: step.next !== null
                        Layout.fillWidth: true
                        spacing: 12
                        PathLine { drawn: true; slow: step.next?.slow ?? false; Layout.leftMargin: root.timeWidth + 12; Layout.fillHeight: true }
                        RowLayout {
                            Layout.preferredHeight: 44
                            spacing: 6
                            Icon { visible: step.next?.slow ?? false; size: 13; name: "clock"; color: Theme.warning }
                            Label {
                                style: step.next?.slow ? Theme.text.labelSm : Theme.text.caption
                                color: step.next?.slow ? Theme.warning : Theme.fgSubtle
                                font.features: { "tnum": 1 }
                                text: !Number.isInteger(step.next?.gap) ? "" : step.next.gap < 0 ? qsTr("The clocks do not agree") : root.duration(step.next.gap)
                            }
                        }
                        Item { Layout.fillWidth: true }
                    }
                }
            }
        }
        Label {
            Layout.fillWidth: true
            Layout.leftMargin: root.timeWidth + 44
            style: Theme.text.caption
            color: Theme.fgSubtle
            wrapMode: Text.Wrap
            text: root.provider
                ? qsTr("Each server uses its own clock, and a sender can write false steps above %1’s. Only the steps that %1 wrote are sure.").arg(root.provider)
                : qsTr("Each server uses its own clock, and a sender can write false steps above your server’s. Only the steps that your server wrote are sure.")
        }
    }
    readonly property int timeWidth: wide ? 76 : 58

    // The line between two dots, in the warning color for the slow step.
    component PathLine: Item {
        property bool drawn: false
        property bool slow: false
        implicitWidth: 20
        Rectangle {
            visible: parent.drawn
            anchors { top: parent.top; bottom: parent.bottom; horizontalCenter: parent.horizontalCenter }
            width: 2
            color: parent.slow ? Theme.warning : Theme.lineStrong
        }
    }
    // How this server got the message.
    component Link: RowLayout {
        required property var node
        readonly property string label: node.link === "tls" ? (node.version ? "TLS " + node.version : "TLS") : node.link === "plain" ? qsTr("No encryption") : ""
        spacing: 5
        Icon { size: 13; name: parent.node.link === "plain" ? "alert" : "lock"; color: parent.node.link === "plain" ? Theme.warning : Theme.fgSubtle }
        Label { style: Theme.text.caption; lineHeight: Theme.px(20); color: parent.node.link === "plain" ? Theme.warning : Theme.fgSubtle; text: parent.label }
    }
}
