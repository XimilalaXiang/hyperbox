import QtQuick
import QtQuick.Layouts
import QtQuick.Templates as T
import Hyperbox.Ui

// Who sent a message: avatar, name, address with a copy button, where their mail comes in, and two
// next steps. The card of the sender popover; the message header opens it in a Popup.
// SenderCard { name: "Lina Haddad"; email: "lina@example.com"; meta: qsTr("In Gmail · 23 threads · last on Tue") }
// `unknown` (a first-time sender) offers Block sender instead of All mail from them.
T.Control {
    id: root

    property string name
    property string email
    // "In Gmail · 23 threads · last on Tue", or "First message from this sender".
    property string meta
    // The meta line is still loading: a skeleton bar shows instead.
    property bool loading: false
    property bool unknown: false
    // New message, the first action: the popover moves focus here when a key opened it.
    readonly property alias firstAction: newMessage
    readonly property alias copyAction: copy
    readonly property alias lastAction: senderMail

    signal copyClicked()
    signal newMessageClicked()
    signal allMailClicked()
    signal blockClicked()

    implicitWidth: 320 // .hb-sender: width 320px
    implicitHeight: Math.round(Math.max(implicitBackgroundHeight + topInset + bottomInset, implicitContentHeight + topPadding + bottomPadding))
    padding: 14
    Accessible.role: Accessible.Dialog
    Accessible.name: name

    background: Surface {
        level: Theme.shadow.popover
        radius: Theme.radiusXl
        color: Theme.surfaceRaised
    }

    // .hb-sender: a column, gap 12px.
    contentItem: ColumnLayout {
        spacing: 12

        // .hb-sender__head: gap 12px.
        RowLayout {
            Layout.fillWidth: true
            Layout.fillHeight: false
            spacing: 12
            Avatar {
                name: root.name
                size: 40
            }
            ColumnLayout {
                Layout.fillWidth: true
                Layout.fillHeight: false
                Layout.minimumWidth: 0
                spacing: 0
                Label {
                    id: nameLabel
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    Layout.maximumWidth: Math.ceil(implicitWidth)
                    style: Theme.text.subtitle
                    elide: Text.ElideRight
                    text: root.name
                    HoverHandler { id: nameHover }
                    Tooltip {
                        visible: nameLabel.truncated && nameHover.hovered
                        y: nameLabel.height + Theme.space2
                        text: root.name
                    }
                }
                // .hb-sender__addr: 400 13px/18px, fg-muted; the copy button 2 px after it.
                RowLayout {
                    Layout.fillWidth: true
                    Layout.fillHeight: false
                    Layout.minimumWidth: 0
                    spacing: 2
                    Label {
                        id: emailLabel
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        Layout.maximumWidth: Math.ceil(implicitWidth)
                        style: Theme.text.row
                        color: Theme.fgMuted
                        elide: Text.ElideRight
                        text: root.email
                        HoverHandler { id: emailHover }
                        Tooltip {
                            visible: emailLabel.truncated && emailHover.hovered
                            y: emailLabel.height + Theme.space2
                            text: root.email
                        }
                    }
                    IconButton {
                        id: copy
                        size: "sm"
                        enabled: root.email !== ""
                        icon.name: "copy"
                        text: qsTr("Copy address")
                        onClicked: root.copyClicked()
                    }
                    Item { Layout.fillWidth: true }
                }
            }
        }

        // .hb-skel-block: 62% wide, 8 px, in --skeleton on a popover (surface-raised-selected).
        Item {
            visible: root.loading
            Layout.fillWidth: true
            implicitHeight: 8
            Rectangle {
                id: metaBar
                width: parent.width * 0.62 // a skeleton bar: a share of its line, as CSS width: 62%
                height: 8
                radius: 4
                color: Theme.surfaceRaisedSelected
                opacity: Theme.motionScale > 0 ? 1 : 0.8
                // hb-pulse: 1 → 0.6 over duration-pulse, alternating; static under reduced motion.
                SequentialAnimation {
                    running: metaBar.visible && Theme.motionScale > 0 && metaBar.WindowExposure.exposed
                    loops: Animation.Infinite
                    OpacityAnimator { target: metaBar; from: 1; to: 0.6; duration: Theme.duration.pulse; easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.pulse }
                    OpacityAnimator { target: metaBar; from: 0.6; to: 1; duration: Theme.duration.pulse; easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.pulse }
                }
            }
        }
        Label {
            visible: !root.loading && root.meta !== ""
            Layout.fillWidth: true
            style: Theme.text.caption
            color: Theme.fgSubtle
            wrapMode: Text.Wrap
            text: root.meta
        }

        // .hb-sender__actions: gap 6px. The second button gives up width, its label cut with "…": a
        // part that cannot shrink sets the whole column's minimum, and the long name and address
        // then ran out of the card with it.
        RowLayout {
            Layout.fillWidth: true
            Layout.fillHeight: false
            spacing: 6
            Button {
                id: newMessage
                enabled: root.email !== ""
                size: "sm"
                icon.name: "pencil"
                text: qsTr("New message")
                kbd: Keymap.hint("mail.compose")
                onClicked: root.newMessageClicked()
            }
            Button {
                size: "sm"
                id: senderMail
                Layout.fillWidth: true
                Layout.minimumWidth: implicitHeight
                Layout.maximumWidth: implicitWidth
                enabled: root.email !== ""
                icon.name: root.unknown ? "shield-off" : "search"
                text: root.unknown ? qsTr("Block sender") : qsTr("All mail from %1").arg(root.name.split(" ")[0])
                onClicked: root.unknown ? root.blockClicked() : root.allMailClicked()
            }
            Item { Layout.fillWidth: true }
        }
    }
}
