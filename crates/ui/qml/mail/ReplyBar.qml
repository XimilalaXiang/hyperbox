import QtQuick
import QtQuick.Layouts
import QtQuick.Templates as T
import Hyperbox.Ui

// The bar under the last message: click or press R to reply; Reply all and Forward on the right.
// With Reply all as the default reply (`replyAllFirst`), the bar replies to all and the button on
// the right is Reply (Shift R).
T.Control {
    id: root

    // The person the reply goes to, as in "Reply to Lina".
    property string name
    property bool canReplyAll: true
    // Settings › Compose › Default reply is Reply all: R and the bar reply to all.
    property bool replyAllFirst: false
    readonly property bool allFirst: replyAllFirst && canReplyAll
    // Offline with the body or files not here (old-mail.md Part 2): Forward waits for the network.
    property bool forwardOffline: false

    signal replyClicked()
    signal replyAllClicked()
    signal forwardClicked()

    implicitWidth: Math.round(Math.max(implicitBackgroundWidth + leftInset + rightInset, implicitContentWidth + leftPadding + rightPadding))
    implicitHeight: Math.round(Math.max(implicitBackgroundHeight + topInset + bottomInset, implicitContentHeight + topPadding + bottomPadding))
    // .hb-replybar: height 44px, padding 0 16px 0 0; .hb-replybar__keys: gap 2px, margin-right -8px.
    padding: 0
    rightPadding: 8
    Accessible.role: Accessible.Grouping
    Accessible.name: qsTr("Reply")

    // The buttons at its end (ReaderPane.places).
    function trails() { return [{ item: endButtons, x: endButtons.mapToItem(root, 0, 0).x, y: 0, height }] }

    background: Surface {
        implicitHeight: 44
        level: Theme.shadow.card
        radius: Theme.radiusLg
        color: Theme.surfaceCard
    }

    contentItem: RowLayout {
        spacing: 0

        T.AbstractButton {
            id: main
            Layout.fillWidth: true
            Layout.fillHeight: true
            leftPadding: 18 // .hb-replybar__main: padding 0 18px
            rightPadding: 18
            hoverEnabled: true
            text: root.allFirst ? qsTr("Reply to all") : qsTr("Reply to %1").arg(root.name)
            Accessible.role: Accessible.Button
            Accessible.name: text
            Accessible.description: "R"
            contentItem: Label {
                style: Theme.text.control
                verticalAlignment: Text.AlignVCenter
                color: main.hovered ? Theme.fgMuted : Theme.fgSubtle
                elide: Text.ElideRight
                text: main.text
            }
            background: FocusRing {
                visible: main.visualFocus
                radius: Theme.radiusLg
            }
            onClicked: root.allFirst ? root.replyAllClicked() : root.replyClicked()
        }

        RowLayout {
            id: endButtons
            Layout.fillWidth: false
            spacing: 2
            Button {
                variant: "ghost"
                size: "sm"
                onCard: true
                visible: root.canReplyAll
                icon.name: root.allFirst ? "reply" : "reply-all"
                text: root.allFirst ? qsTr("Reply") : qsTr("Reply all")
                kbd: Keymap.hint("mail.replyAll")
                onClicked: root.allFirst ? root.replyClicked() : root.replyAllClicked()
            }
            Button {
                variant: "ghost"
                size: "sm"
                onCard: true
                icon.name: "forward"
                text: qsTr("Forward")
                kbd: Keymap.hint("mail.forward")
                enabled: !root.forwardOffline
                tooltip: root.forwardOffline ? qsTr("Connect to the internet to forward this message.") : ""
                onClicked: root.forwardClicked()
            }
        }
    }
}
