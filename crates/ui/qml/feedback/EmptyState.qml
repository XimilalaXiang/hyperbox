import QtQuick
import QtQuick.Layouts
import QtQuick.Templates as T
import Hyperbox.Ui

// What a list or reader shows when there is nothing in it, in the pane where content would be:
//     EmptyState {
//         Layout.fillWidth: true
//         icon: "check"; title: qsTr("Inbox clear"); body: qsTr("Nothing new since 09:41.")
//         actions: [{ label: qsTr("Compose"), icon: "pencil", kbd: "C" }]
//     }
// An action is { label, icon, kbd, primary, ghost } (secondary by default), at most two; they
// stack when the pane is too narrow for both in a row.
// `extra` goes between the body and the actions (CalendarConnected: the calendars found).
// `scene` shows the onboarding scene, 132 px, at rest, in place of the icon (artboard
// MailOnboard: an empty mailbox): "mail" with its mail cards, "empty" as the empty box alone (no
// search results). The words then take the onboarding's type and spacing. Keep the icon for an
// error or a wait: the scene says that all is well.
// `room` is the height there is for it: in a low place, such as the list above the thread pane,
// the words and the actions stay and the picture goes.
T.Control {
    id: root

    property string icon: "check"
    property string scene: ""
    // The color of the scene box's opening: the page's ground, also on a list (artboard
    // MailOnboard: the canvas).
    property color ground: Theme.pageGround
    property string title
    property string body
    property var actions: []
    property Component extra: null
    property real room: Infinity
    readonly property bool low: room < (scene !== "" ? 380 : 280)

    signal actionClicked(int index)

    // .hb-empty__body: max-width 280px; with the scene, .ob-pane .ob__col: max-width 300px.
    readonly property int bodyMaxWidth: scene !== "" ? 300 : 280
    // CSS text-wrap: balance: the narrowest width that keeps the line count of a full-width wrap.
    // The scene's column wraps as usual.
    readonly property int bodyWidth: scene !== "" ? bodyMaxWidth : balancedWidth(body, bodyMetrics.font, bodyMaxWidth)

    implicitWidth: Math.round(Math.max(implicitBackgroundWidth + leftInset + rightInset, implicitContentWidth + leftPadding + rightPadding))
    implicitHeight: Math.round(Math.max(implicitBackgroundHeight + topInset + bottomInset, implicitContentHeight + topPadding + bottomPadding))
    // .hb-empty: padding 48px 24px, gap 8px.
    topPadding: 48
    bottomPadding: 48
    leftPadding: 24
    rightPadding: 24
    spacing: 8
    Accessible.role: Accessible.Grouping
    Accessible.name: title
    Accessible.description: body

    // The lines a greedy word wrap at `width` makes, as Text.WordWrap breaks them.
    function wrappedLines(words, width) {
        let lines = 1
        let line = ""
        for (const word of words) {
            const next = line === "" ? word : line + " " + word
            if (line !== "" && bodyMetrics.advanceWidth(next) > width) {
                lines += 1
                line = word
            } else {
                line = next
            }
        }
        return lines
    }
    // `font` is an argument so the binding follows font changes.
    function balancedWidth(text, font, maxWidth) {
        const words = text.split(" ").filter(w => w !== "")
        const lines = wrappedLines(words, maxWidth)
        if (lines < 2)
            return maxWidth
        let low = 0
        let high = maxWidth
        while (high - low > 1) {
            const mid = Math.floor((low + high) / 2)
            if (wrappedLines(words, mid) > lines)
                low = mid
            else
                high = mid
        }
        return high
    }

    FontMetrics {
        id: bodyMetrics
        font.family: Theme.text.row.font.family
        font.pixelSize: Theme.text.row.font.pixelSize
        font.weight: Theme.text.row.font.weight
        font.letterSpacing: Theme.text.row.font.letterSpacing
    }

    contentItem: ColumnLayout {
        // .ob-pane: the title 16 px under the scene, the body 6 px under the title.
        spacing: root.scene !== "" ? 6 : root.spacing

        Loader {
            active: root.scene !== "" && !root.low
            visible: active
            Layout.alignment: Qt.AlignHCenter
            Layout.bottomMargin: 10
            sourceComponent: OnboardScene {
                kind: "mail"
                mode: "rest"
                cards: root.scene === "mail"
                size: 132
                ground: root.ground
            }
        }
        Rectangle {
            // .hb-empty__icon: a 40 px tile, margin-bottom 6px.
            visible: root.scene === "" && !root.low
            Layout.alignment: Qt.AlignHCenter
            Layout.bottomMargin: 6
            implicitWidth: 40
            implicitHeight: 40
            radius: Theme.radiusLg
            color: Theme.surfaceSelected
            Icon {
                anchors.centerIn: parent
                name: root.icon
                size: 20
            }
        }
        Label {
            Layout.alignment: Qt.AlignHCenter
            Layout.fillWidth: true
            Layout.maximumWidth: Math.ceil(implicitWidth)
            style: root.scene !== "" ? Theme.text.title : Theme.text.heading
            wrapMode: Text.WordWrap
            horizontalAlignment: Text.AlignHCenter
            text: root.title
        }
        Label {
            visible: root.body !== ""
            Layout.alignment: Qt.AlignHCenter
            Layout.fillWidth: true
            Layout.maximumWidth: root.bodyWidth
            style: root.scene !== "" ? Theme.text.body : Theme.text.row
            color: Theme.fgMuted
            wrapMode: Text.WordWrap
            horizontalAlignment: Text.AlignHCenter
            text: root.body
        }
        Loader {
            active: root.extra !== null
            visible: active
            Layout.alignment: Qt.AlignHCenter
            sourceComponent: root.extra
        }
        Grid {
            // .hb-empty__actions: gap 8px, margin-top 10px; with the scene, .ob__cta: 20px.
            visible: root.actions.length > 0
            Layout.alignment: Qt.AlignHCenter
            Layout.topMargin: root.scene !== "" ? 14 : 10
            spacing: 8
            columns: rowWidth <= root.availableWidth ? Math.max(1, actionButtons.count) : 1
            horizontalItemAlignment: Grid.AlignHCenter
            readonly property real rowWidth: {
                let width = 8 * (actionButtons.count - 1)
                for (let i = 0; i < actionButtons.count; i++) width += actionButtons.itemAt(i)?.implicitWidth ?? 0
                return width
            }
            Repeater {
                id: actionButtons
                model: root.actions
                Button {
                    required property var modelData
                    required property int index
                    variant: modelData.primary ? "primary" : modelData.ghost ? "ghost" : "secondary"
                    icon.name: modelData.icon ?? ""
                    text: modelData.label
                    kbd: modelData.kbd ?? ""
                    onClicked: root.actionClicked(index)
                }
            }
        }
    }
}
