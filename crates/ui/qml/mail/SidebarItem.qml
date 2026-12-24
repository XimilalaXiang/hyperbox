import QtQuick
import QtQuick.Layouts
import QtQuick.Templates as T
import Hyperbox.Ui

// One row of the Sidebar (Hyperbox UI Sidebar): a mailbox, a folder, an account, or
// a menu row. SidebarItem { icon.name: "inbox"; text: qsTr("Unified Inbox"); count: 3; current: true }
// An account row shows its mark: SidebarItem { tone: 2; text: "Work"; scope: true; depth: 1 }.
T.Button {
    id: control

    // Shown when above 0, over 999 in short ("1.2k+", Format.count).
    property int count: 0
    // The count is unread threads, not new mail: its words say so.
    property bool countUnread: false
    // The Outbox has a message that was not sent: the count is `danger`.
    property bool countDanger: false
    // The mailbox on screen (aria-current="page"): fill, fg, weight 600.
    property bool current: false
    // The account you are in: fg and weight 600, no fill.
    property bool scope: false
    // A folder with unread mail (.hb-side__item--unread): the name in fg and weight 600.
    property bool unread: false
    // 0: 10 px from the left; 1: 30 px (a mailbox under its account, or the account row next to
    // its chevron); 2: 50 px (a sub-folder).
    property int depth: 0
    // An account's color: its mark takes the icon's place.
    property int tone: 0
    // An account problem in place of the count: signIn | offline | cert | failed | syncing.
    // Sign-in and certificate problems are danger, offline is warning (.hb-side__health).
    property string health: ""
    // The words of the health icon (its tooltip and screen-reader name).
    property string healthText
    property string trailingIcon
    // Keys at the end, shown on hover and focus only (.hb-sidebar__foot): Settings "Ctrl ,".
    property string kbd
    // The tooltip: the name and its key ("Work", "G 2").
    property string tip
    property string tipKbd
    // Draws a state without input, for the gallery and the state matrix: hover | active | focus.
    property string forceState: ""
    // On the panel island (sidebar.md direction B): the island's surface fills, not the chrome's.
    property bool onIsland: false

    // The tooltip has the exact number when the row shows a short one.
    readonly property string exactCount: count < 1000 || health !== "" ? ""
        : (countDanger ? qsTr("%1 waiting") : countUnread ? qsTr("%1 unread") : qsTr("%1 new")).arg(Format.exactCount(count))
    readonly property bool showHover: hovered || forceState === "hover"
    readonly property bool showActive: down || forceState === "active"
    readonly property bool strong: current || scope
    readonly property color foreground: strong || showHover ? Theme.fg : Theme.fgMuted

    implicitWidth: Math.round(Math.max(implicitBackgroundWidth + leftInset + rightInset, implicitContentWidth + leftPadding + rightPadding))
    implicitHeight: Math.round(Math.max(implicitBackgroundHeight + topInset + bottomInset, implicitContentHeight + topPadding + bottomPadding))
    // .hb-folders__item: height 30, padding 0 10px, gap 10px; .hb-side__item--d1/d2: 30/50 px.
    leftPadding: [10, 30, 50][Math.min(depth, 2)]
    rightPadding: 10
    topPadding: 0
    bottomPadding: 0
    spacing: 10
    hoverEnabled: true
    focusPolicy: Qt.TabFocus
    icon.name: "folder"
    Accessible.role: Accessible.Button
    Accessible.name: text + (count > 0 ? ", " + (countDanger ? qsTr("%n waiting", "", count)
            : countUnread ? qsTr("%n unread", "", count) : qsTr("%n new", "", count)) : "")
        + (health !== "" ? ", " + healthText : "") + (current ? ", " + qsTr("current") : "")
    Accessible.description: tipKbd

    contentItem: RowLayout {
        spacing: control.spacing
        // .hb-side__mark: 15 px wide, the mark centered.
        Item {
            implicitWidth: 15
            implicitHeight: 15
            Icon {
                visible: control.tone === 0
                anchors.centerIn: parent
                name: control.icon.name
                size: 15
                color: control.foreground
            }
            AccountMark {
                visible: control.tone > 0
                anchors.centerIn: parent
                tone: Math.max(1, control.tone)
            }
        }
        Label {
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            style: Theme.text.control
            font.weight: control.strong || control.unread ? 600 : 400
            color: control.unread ? Theme.fg : control.foreground
            elide: Text.ElideRight
            text: control.text
        }
        // .hb-folders__count: 400 12px/16px, tabular, fg-subtle; danger for a failed Outbox.
        RollingNumber {
            visible: control.count > 0 && control.health === ""
            style: Theme.text.caption
            color: control.countDanger ? Theme.danger : Theme.fgSubtle
            value: control.count
        }
        // .hb-side__health: a 14 px icon.
        Icon {
            visible: control.health !== "" && control.health !== "syncing"
            name: control.health === "offline" ? "wifi-off" : control.health === "cert" ? "shield-off" : "alert"
            size: 14
            color: control.health === "offline" ? Theme.warning : control.health === "signIn" || control.health === "cert" ? Theme.danger : Theme.fgMuted
        }
        // First sync: a quiet spinner after delay-spinner.
        Spinner {
            id: spinner
            visible: control.health === "syncing" && shown
            property bool shown: false
            size: 12
            decorative: true
            Timer {
                running: control.health === "syncing"
                interval: Theme.timing.delaySpinner
                onRunningChanged: if (!running) spinner.shown = false
                onTriggered: spinner.shown = true
            }
        }
        Icon {
            visible: control.trailingIcon !== ""
            name: control.trailingIcon
            size: 12
            color: control.foreground
        }
        Kbd {
            visible: control.kbd !== ""
            opacity: control.showHover || control.visualFocus ? 1 : 0
            keys: control.kbd
        }
    }

    // Pressed over current over hover, as the CSS rules are ordered. Instant in, faded out (S6).
    background: Rectangle {
        implicitHeight: 30
        radius: Theme.radiusMd
        color: control.showActive ? (control.onIsland ? Theme.surfacePressed : Theme.navPressed)
            : control.current ? (control.onIsland ? Theme.surfaceSelected : Theme.navSelected)
            : control.showHover ? (control.onIsland ? Theme.surfaceHover : Theme.navHover) : "transparent"
        StateFade on color { instant: () => control.showHover || control.showActive || control.current }
        FocusRing {
            visible: control.visualFocus || control.forceState === "focus"
            radius: Theme.radiusMd
        }
    }

    Tooltip {
        // The sidebar is at the window edge: open to the right, centered on the row.
        x: control.width + Theme.space2
        y: Math.round((control.height - height) / 2)
        visible: (control.tip !== "" || control.exactCount !== "") && (control.hovered || control.visualFocus)
        text: [control.tip || control.text, control.health !== "" ? control.healthText : control.exactCount].filter(part => part !== "").join(" · ")
        kbd: control.tipKbd
    }
}
