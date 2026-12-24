import QtQuick
import QtQuick.Layouts
import QtQuick.Templates as T
import Hyperbox.Ui

// Authentication (artboards ViewOriginalAuth, AuthFailed, AuthNone): what the receiving server
// checked, in plain words, with its own words under them. `checks` is `info.checks` of
// OriginalMessage; only results that the receiving server wrote are in it.
FocusScope {
    id: root

    required property var checks
    property bool canMarkSpam: false
    readonly property bool none: checks.verdict === "none"
    signal spamRequested()
    signal headersRequested()

    readonly property string domain: checks.fromDomain || qsTr("this sender")
    readonly property bool allPassed: [checks.spf, checks.dkim, checks.dmarc].every(c => c.outcome === "pass")
    readonly property var verdict: ({
        proven: { tone: "success", title: qsTr("This message really comes from %1").arg(domain),
                  body: allPassed ? qsTr("All three checks passed. They prove the domain, not that the person or the content is safe.")
                                  : qsTr("The checks prove the domain, not that the person or the content is safe.") },
        failed: { tone: "danger", title: qsTr("This message may not come from %1").arg(domain),
                  body: qsTr("The From address says %1, but the checks failed. Do not open its links or reply with personal details.").arg(checks.fromName || checks.from) },
        unproven: { tone: "neutral", title: qsTr("Nothing proves that this message comes from %1").arg(domain),
                    body: qsTr("The checks do not confirm the From address, and they do not reject it. This is common for forwarded mail and mailing lists.") }
    })[checks.verdict] ?? { tone: "neutral", title: "", body: "" }

    readonly property var icons: ({ pass: "check", fail: "x", weak: "alert", missing: "info", unsure: "alert", unchecked: "info" })
    readonly property var inks: ({ pass: Theme.success, fail: Theme.danger, weak: Theme.warning, unsure: Theme.warning })
    readonly property string unsure: qsTr("The server could not finish this check.")
    readonly property string unchecked: qsTr("The server wrote no result.")
    function row(name, check, status, text) {
        // A weak "no" of SPF often is only a forwarded message.
        const outcome = check.result === "softfail" ? "weak" : check.outcome
        const words = { unsure: [qsTr("Not clear"), unsure], unchecked: [qsTr("Not checked"), unchecked] }[outcome]
        return { name, outcome, status: words?.[0] ?? status, text: words?.[1] ?? text, detail: check.detail }
    }
    readonly property var rows: {
        const spf = checks.spf, dkim = checks.dkim, dmarc = checks.dmarc
        const sender = spf.domain || domain, signer = dkim.domain || domain
        const asks = { quarantine: qsTr("The domain asks servers to put such mail in Spam."), reject: qsTr("The domain asks servers to refuse such mail.") }[checks.policy] ?? ""
        return [
            row("SPF", spf, ({ pass: qsTr("Passed"), fail: qsTr("Failed") })[spf.outcome] ?? qsTr("No rule"),
                spf.outcome === "pass" ? qsTr("%1 lets this server send its mail.").arg(sender)
                : spf.result === "softfail" ? qsTr("%1 does not list this server, but it does not refuse it.").arg(sender)
                : spf.outcome === "fail" ? qsTr("%1 does not let this server send its mail.").arg(sender)
                : qsTr("%1 does not say which servers send its mail.").arg(sender)),
            row("DKIM", dkim, ({ pass: qsTr("Passed"), fail: qsTr("Failed") })[dkim.outcome] ?? qsTr("Not signed"),
                dkim.outcome === "pass" ? qsTr("%1 signed the message, and nobody changed it on the way.").arg(signer)
                : dkim.outcome === "fail" ? qsTr("The signature does not match the message. It is false, or the message changed on the way.")
                : qsTr("The message has no signature.")),
            row("DMARC", dmarc, ({ pass: qsTr("Passed"), fail: qsTr("Failed") })[dmarc.outcome] ?? qsTr("No rule"),
                dmarc.outcome === "pass" ? qsTr("The From address matches the domain that passed.")
                : dmarc.outcome === "fail" ? [qsTr("No check passed for the From domain."), asks].filter(Boolean).join(" ")
                : qsTr("%1 does not say what to do with mail that fails.").arg(domain))
        ]
    }
    readonly property var addresses: {
        const list = [], spf = checks.spf, dkim = checks.dkim
        const proven = checks.verdict === "proven"
        list.push({ outcome: proven ? "pass" : checks.verdict === "failed" ? "fail" : "", label: qsTr("From"),
                    value: checks.from || qsTr("Not set"), note: proven ? "" : qsTr("not proven") })
        if (checks.relay)
            list.push({ outcome: spf.outcome === "pass" ? "pass" : spf.outcome === "fail" ? (spf.result === "softfail" ? "weak" : "fail") : "",
                        label: qsTr("Server"), value: checks.relay,
                        note: spf.outcome === "pass" ? qsTr("allowed by %1").arg(spf.domain)
                            : spf.outcome === "fail" ? qsTr("not allowed by %1").arg(spf.domain) : "" })
        if (dkim.domain) {
            const same = dkim.domain === checks.fromDomain || checks.fromDomain.endsWith("." + dkim.domain) || dkim.domain.endsWith("." + checks.fromDomain)
            list.push({ outcome: dkim.outcome === "pass" && same ? "pass" : dkim.outcome === "fail" ? "fail" : "", label: qsTr("Signed by"),
                        value: dkim.domain, note: same ? qsTr("same domain") : qsTr("another domain") })
        }
        const reply = checks.reply
        list.push({ outcome: reply === "same" ? "pass" : reply === "other" ? "weak" : "", label: qsTr("Reply to"),
                    value: reply === "notSet" ? qsTr("Not set") : checks.replyTo,
                    note: reply === "notSet" ? qsTr("replies go to From") : reply === "same" ? qsTr("same domain") : qsTr("another domain") })
        return list
    }

    EmptyState {
        anchors.centerIn: parent
        width: Math.min(parent.width, implicitWidth)
        visible: root.none
        icon: "shield"
        title: qsTr("No authentication results")
        body: qsTr("The server of this account did not add its checks to the message. Hyperbox shows only results that your own server added.")
        actions: [{ label: qsTr("Show headers"), ghost: true }]
        onActionClicked: root.headersRequested()
    }

    OriginalPage {
        visible: !root.none
        anchors.fill: parent

        OriginalVerdict {
            Layout.fillWidth: true
            tone: root.verdict.tone
            title: root.verdict.title
            body: root.verdict.body
            Button {
                objectName: "originalSpam"
                visible: root.checks.verdict === "failed" && root.canMarkSpam
                icon.name: "spam"
                text: qsTr("Mark as spam")
                onClicked: root.spamRequested()
            }
        }
        ColumnLayout {
            Layout.fillWidth: true
            spacing: 8
            Label { style: Theme.text.labelSm; color: Theme.fgSubtle; text: qsTr("Checks") }
            Surface {
                Layout.fillWidth: true
                implicitHeight: checkRows.implicitHeight
                level: Theme.shadow.card
                ColumnLayout {
                    id: checkRows
                    anchors { left: parent.left; right: parent.right }
                    spacing: 0
                    Repeater {
                        model: root.rows
                        ColumnLayout {
                            id: check
                            required property var modelData
                            required property int index
                            readonly property color ink: root.inks[modelData.outcome] ?? Theme.fgSubtle
                            Layout.fillWidth: true
                            spacing: 0
                            Separator { visible: check.index > 0 }
                            RowLayout {
                                Layout.fillWidth: true
                                Layout.margins: 12
                                Layout.leftMargin: 16
                                Layout.rightMargin: 16
                                spacing: 10
                                Icon { Layout.alignment: Qt.AlignTop; Layout.topMargin: 2; Layout.rightMargin: 5; size: 15; name: root.icons[check.modelData.outcome]; color: check.ink }
                                Label { Layout.alignment: Qt.AlignTop; Layout.preferredWidth: 72; style: Theme.text.row; font.weight: Font.Medium; text: check.modelData.name }
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 2
                                    // RichText for the colored first word: every other word is escaped.
                                    Label {
                                        Layout.fillWidth: true
                                        style: Theme.text.row
                                        wrapMode: Text.Wrap
                                        textFormat: Text.RichText
                                        text: `<span style="color:${check.ink}; font-weight:500">${root.escaped(check.modelData.status)}.</span> ${root.escaped(check.modelData.text)}`
                                        Accessible.name: check.modelData.name + ": " + check.modelData.status + ". " + check.modelData.text
                                    }
                                    Label {
                                        visible: text !== ""
                                        Layout.fillWidth: true
                                        style: Theme.text.monoQuery
                                        font.weight: Font.Normal
                                        color: Theme.fgSubtle
                                        wrapMode: Text.Wrap
                                        text: check.modelData.detail
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        ColumnLayout {
            Layout.fillWidth: true
            spacing: 8
            Label { style: Theme.text.labelSm; color: Theme.fgSubtle; text: qsTr("Addresses on this message") }
            Surface {
                Layout.fillWidth: true
                implicitHeight: addressRows.implicitHeight
                level: Theme.shadow.card
                ColumnLayout {
                    id: addressRows
                    anchors { left: parent.left; right: parent.right }
                    spacing: 0
                    Repeater {
                        model: root.addresses
                        ColumnLayout {
                            id: address
                            required property var modelData
                            required property int index
                            Layout.fillWidth: true
                            spacing: 0
                            Separator { visible: address.index > 0 }
                            RowLayout {
                                Layout.fillWidth: true
                                Layout.topMargin: 10
                                Layout.bottomMargin: 10
                                Layout.leftMargin: 16
                                Layout.rightMargin: 16
                                spacing: 10
                                Item {
                                    Layout.alignment: Qt.AlignTop
                                    Layout.topMargin: 1
                                    implicitWidth: 20
                                    implicitHeight: 15
                                    Icon { visible: address.modelData.outcome !== ""; size: 15; name: root.icons[address.modelData.outcome] ?? "info"; color: root.inks[address.modelData.outcome] ?? Theme.fgSubtle }
                                }
                                Label { Layout.alignment: Qt.AlignTop; Layout.preferredWidth: root.width < 640 ? 72 : 120; style: Theme.text.row; color: Theme.fgSubtle; text: address.modelData.label }
                                Label {
                                    Layout.fillWidth: true
                                    style: Theme.text.row
                                    wrapMode: Text.Wrap
                                    textFormat: Text.StyledText
                                    text: root.escaped(address.modelData.value)
                                        + (address.modelData.note ? `<font color="${Theme.fgSubtle}"> · ${root.escaped(address.modelData.note)}</font>` : "")
                                    Accessible.name: [address.modelData.value, address.modelData.note].filter(Boolean).join(", ")
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    function escaped(t) { return String(t).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;") }
}
