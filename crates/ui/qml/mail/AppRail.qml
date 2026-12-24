import QtQuick
import QtQuick.Layouts
import QtQuick.Templates as T
import Hyperbox.Ui

// The app rail (artboards on the Sidebar page): Mail
// and Calendar, the account choice, then More, Settings and the sidebar button. Main.qml keeps
// one rail for both apps, so it never moves; the panel beside it shows the app on screen for the
// chosen account.
//     AppRail { calendar: false; mailCount: 3; accounts: [{ tone: 1, name: "Gmail", new: 0 }]; scopeIndex: -1 }
// A dev build sets `profile`: a "DEV" badge at the foot, so its window is never taken for the
// release app.
T.Pane {
    id: root

    // The app on screen: Calendar, else Mail.
    property bool calendar: false
    // The Unified Inbox's number, on the Mail button.
    property int mailCount: 0
    // The number and the marks count unread threads, not new mail (Sidebar.countUnread).
    property bool countUnread: false
    // One mark per account, in sidebar order: [{ tone, name, new, unread, health, healthText }].
    property var accounts: []
    // The account choice: -1 for all accounts, else an index in `accounts`.
    property int scopeIndex: -1
    // The panel shows: the sidebar button says "Collapse", else "Expand".
    property bool panelShown: true
    property bool showToggle: true
    property bool settingsCurrent: false
    // False while the screen behind the rail cannot take a choice (a dialog, a pending page).
    property bool contextEnabled: true
    // An update waits for the person (updates.md): a dot on More, and its words for the tooltip
    // ("update ready" or "update available"); "" for no dot.
    property string moreNote: ""
    // The dev profile's name ("Devel"); "" for the release app.
    property string profile: ""
    // The room at the rail's top that the window keeps for its own buttons (the macOS window
    // buttons); the first button starts below it.
    property real buttonsRoom: 0

    signal mailRequested(int reason)
    signal calendarRequested(int reason)
    signal scopeRequested(int index, int reason)
    signal moreRequested(Item button)
    signal settingsRequested(int reason)
    signal toggleRequested(int reason)

    // One account (S8): no account choice; the panel is that account.
    readonly property bool single: accounts.length < 2

    // "Work · 3 new", or "Work · 3 unread"; the name alone for 0.
    function counted(name, n) {
        return n > 0 ? (countUnread ? qsTr("%1 · %2 unread") : qsTr("%1 · %2 new")).arg(name).arg(Format.exactCount(n)) : name
    }
    function reasonOf(button) { return button.visualFocus ? Qt.TabFocusReason : Qt.MouseFocusReason }
    // Gives `item` the focus for `reason`, also when it has the focus already: a key after a click
    // shows the focus ring.
    function give(item, reason) {
        if (item.activeFocus) item.focus = false
        item.forceActiveFocus(reason)
    }
    function focusCurrent(reason = Qt.TabFocusReason) { give(calendar ? calendarButton : mailButton, reason) }
    function focusDestination(reason = Qt.TabFocusReason) { focusCurrent(reason) }
    function focusSettings(reason = Qt.TabFocusReason) { give(settings, reason) }
    function focusToggle(reason = Qt.TabFocusReason) {
        if (toggle.visible) give(toggle, reason)
        else focusCurrent(reason)
    }

    implicitWidth: Theme.railWidth
    Layout.preferredWidth: Theme.railWidth
    Layout.fillHeight: true
    topPadding: buttonsRoom > 0 ? buttonsRoom + 6 : 10
    bottomPadding: 10
    leftPadding: 0
    rightPadding: 0
    Accessible.role: Accessible.ToolBar
    Accessible.name: qsTr("Apps and accounts")

    background: Rectangle {
        color: Theme.navGround
        Separator {
            visible: !Theme.islands
            vertical: true
            anchors { top: parent.top; bottom: parent.bottom; right: parent.right }
        }
    }

    // The pill and the ring glide (S1, S2), but not into their first place.
    property bool glide: false
    Component.onCompleted: Qt.callLater(() => glide = true)

    // A 40 × 40 rail button: an icon, a fill on hover and press, the name in its tooltip.
    component RailButton: T.Button {
        id: button
        property string kbd
        property bool current: false
        // The new-mail dot of the account marks (S9) on this button, for an update (updates.md M1).
        property bool dot: false
        readonly property color fill: down ? Theme.navPressed : hovered && !current ? Theme.navHover : "transparent"
        Layout.alignment: Qt.AlignHCenter
        implicitWidth: 40
        implicitHeight: 40
        padding: 0
        hoverEnabled: true
        focusPolicy: Qt.TabFocus
        display: T.AbstractButton.IconOnly
        Accessible.role: Accessible.Button
        Accessible.name: current ? text + ", " + qsTr("current") : text
        Accessible.description: KeyLabel.text(kbd)
        contentItem: Item {
            Icon {
                anchors.centerIn: parent
                name: button.icon.name
                size: 20
                stroke: 1.5
                color: button.current || button.hovered ? Theme.fg : Theme.fgSubtle
            }
        }
        background: Rectangle {
            radius: Theme.radiusMd
            color: button.fill
            StateFade on color { instant: () => button.hovered || button.down }
            FocusRing { visible: button.visualFocus; radius: Theme.radiusMd }
        }
        // Its 2 px ring takes the button's fill, so it never shows a halo on hover or press. In:
        // scale 0 → 1 (duration-pop, ease-enter); out (M1x): fades and shrinks to 0.6
        // (duration-exit, ease-exit). Reduced motion: fades only.
        Rectangle {
            id: dotRing
            anchors { top: parent.top; right: parent.right; topMargin: 5; rightMargin: 5 }
            width: 12
            height: 12
            radius: 6
            visible: opacity > 0
            color: button.fill.a > 0 ? button.fill : Theme.navGround
            opacity: 0
            scale: 0.6
            Rectangle { anchors.centerIn: parent; width: 8; height: 8; radius: 4; color: Theme.fg }
            states: State {
                name: "shown"
                when: button.dot
                PropertyChanges { dotRing.opacity: 1; dotRing.scale: 1 }
            }
            transitions: [
                Transition {
                    to: "shown"
                    SequentialAnimation {
                        PropertyAction { target: dotRing; property: "scale"; value: Theme.motionScale > 0 ? 0 : 1 }
                        PropertyAction { target: dotRing; property: "opacity"; value: Theme.motionScale > 0 ? 1 : 0 }
                        ParallelAnimation {
                            NumberAnimation { target: dotRing; property: "scale"; duration: Theme.duration.pop * Theme.motionScale; easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.enter }
                            NumberAnimation { target: dotRing; property: "opacity"; duration: Theme.motionScale > 0 ? 0 : Theme.duration.exit }
                        }
                    }
                },
                Transition {
                    from: "shown"
                    ParallelAnimation {
                        NumberAnimation { target: dotRing; property: "opacity"; duration: Theme.duration.exit; easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.exit }
                        NumberAnimation { target: dotRing; property: "scale"; to: Theme.motionScale > 0 ? 0.6 : 1; duration: Theme.duration.exit * Theme.motionScale; easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.exit }
                    }
                }
            ]
        }
        Tooltip {
            x: button.width + Theme.space2
            y: Math.round((button.height - height) / 2)
            visible: button.hovered || button.visualFocus
            text: button.text
            kbd: button.kbd
        }
    }

    // A button's number: a pill at its top right that pops in (S9) and rolls (S8). It grows over the
    // button's right edge into the rail's free side, and only then to the left over the icon. `gap`
    // is the 2 px of chrome around it that lifts it off a mark.
    component CountPill: Rectangle {
        id: pill
        property int count: 0
        property bool gap: false
        // Where a one-digit pill starts; the rail has 14 px beside the button for a long one.
        property real start: 24
        readonly property alias text: figure.text
        anchors { top: parent.top; left: parent.left; leftMargin: Math.min(start, parent.width + 14 - width) }
        implicitWidth: Math.max(16, Math.ceil(figure.implicitWidth) + 8)
        implicitHeight: 16
        radius: 8
        color: Theme.fg
        visible: false
        scale: 0
        Rectangle {
            visible: pill.gap
            z: -1
            anchors { fill: parent; margins: -2 }
            radius: 10
            color: Theme.navGround
        }
        RollingNumber {
            id: figure
            anchors.centerIn: parent
            value: pill.count
            style: Theme.text.micro
            color: Theme.navGround
        }
        states: State {
            name: "shown"
            when: pill.count > 0
            PropertyChanges { pill.visible: true; pill.scale: 1 }
        }
        transitions: Transition {
            to: "shown"
            NumberAnimation { target: pill; property: "scale"; duration: Theme.duration.pop * Theme.motionScale; easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.enter }
        }
    }

    // An account's mark: a 28 px disc in its color with its icon, else its first letter
    // (AccountMark README); at its corners its count, or in place of it a problem's health icon.
    component AccountButton: T.Button {
        id: mark
        property int tone: 1
        property string iconPath
        property string letter
        property url avatar
        property int count: 0
        // The item over the ring that holds the count and the health icon: the ring would cut them.
        property Item corners
        readonly property alias pill: pill
        property string health: ""
        property string kbd
        property bool current: false
        property bool all: false
        readonly property color tint: Theme.accountColor(tone)
        Layout.alignment: Qt.AlignHCenter
        implicitWidth: 40
        implicitHeight: 40
        padding: 0
        hoverEnabled: true
        focusPolicy: Qt.TabFocus
        Accessible.role: Accessible.Button
        Accessible.name: current ? text + ", " + qsTr("current") : text
        Accessible.description: KeyLabel.text(kbd)
        contentItem: Item {
            Rectangle {
                id: disc
                anchors.centerIn: parent
                width: 28
                height: 28
                radius: 14
                color: mark.all ? Theme.navSelected : mark.avatar.toString().length > 0 ? "transparent" : mark.tint
                border.width: mark.all && !Theme.islands ? 1 : 0
                border.color: Theme.lineStrong
                Icon {
                    visible: mark.all
                    anchors.centerIn: parent
                    name: "layers"
                    size: 15
                    color: Theme.fg
                }
                Avatar {
                    objectName: "accountAvatar"
                    visible: !mark.all && mark.avatar.toString().length > 0
                    anchors.fill: parent
                    size: 28
                    name: mark.text
                    photoSource: mark.avatar
                }
                Icon {
                    objectName: "accountIcon"
                    visible: !mark.all && mark.avatar.toString().length === 0 && mark.iconPath !== ""
                    anchors.centerIn: parent
                    path: mark.iconPath
                    size: 15
                    stroke: 2
                    color: Theme.island
                }
                DiscLetter {
                    objectName: "accountLetter"
                    visible: !mark.all && mark.avatar.toString().length === 0 && mark.iconPath === ""
                    font.pixelSize: Theme.text.labelSm.font.pixelSize
                    color: Theme.island
                    text: mark.letter !== "" ? mark.letter : mark.text.charAt(0).toUpperCase()
                }
            }
            Item {
                parent: mark.corners
                x: mark.x
                y: mark.y
                width: mark.width
                height: mark.height
                CountPill {
                    id: pill
                    anchors.topMargin: -2
                    count: mark.health === "" ? mark.count : 0
                    gap: true
                }
                Rectangle {
                    visible: mark.health !== ""
                    anchors { bottom: parent.bottom; right: parent.right; bottomMargin: 4; rightMargin: 4 }
                    width: 14
                    height: 14
                    radius: 7
                    color: Theme.navGround
                    Icon {
                        anchors.centerIn: parent
                        name: mark.health === "offline" ? "wifi-off" : mark.health === "cert" ? "shield-off" : mark.health === "syncing" ? "refresh" : "alert"
                        size: 10
                        color: mark.health === "offline" ? Theme.warning : mark.health === "signIn" || mark.health === "cert" ? Theme.danger : Theme.fgMuted
                    }
                }
            }
        }
        background: Rectangle {
            radius: Theme.radiusMd
            color: mark.down ? Theme.navPressed : mark.hovered && !mark.current ? Theme.navHover : "transparent"
            StateFade on color { instant: () => mark.hovered || mark.down }
            FocusRing { visible: mark.visualFocus; radius: Theme.radiusMd }
        }
        Tooltip {
            x: mark.width + Theme.space2
            y: Math.round((mark.height - height) / 2)
            visible: mark.hovered || mark.visualFocus
            text: mark.text
            kbd: mark.kbd
        }
    }

    contentItem: Item {
        opacity: Theme.navOpacity

        // The current app's pill, under the buttons: it glides between them (S1).
        Rectangle {
            readonly property Item target: root.calendar ? calendarButton : mailButton
            x: column.x + target.x
            y: column.y + target.y
            width: 40
            height: 40
            radius: Theme.radiusMd
            color: Theme.navSelected
            Behavior on y {
                enabled: root.glide
                NumberAnimation { duration: Theme.duration.base * Theme.motionScale; easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.standard }
            }
        }

        ColumnLayout {
            id: column
            anchors.fill: parent
            spacing: 4

            RailButton {
                id: mailButton
                objectName: "railMail"
                // Always on: Mail cancels a Calendar that is still opening.
                icon.name: "mail"
                text: root.counted(qsTr("Mail"), root.mailCount)
                current: !root.calendar
                onClicked: root.mailRequested(root.reasonOf(this))
                // The Unified Inbox's number.
                CountPill {
                    objectName: "railMailCount"
                    anchors.topMargin: 3
                    start: 22
                    count: root.mailCount
                }
            }
            RailButton {
                id: calendarButton
                objectName: "railCalendar"
                icon.name: "calendar"
                text: qsTr("Calendar")
                current: root.calendar
                onClicked: root.calendarRequested(root.reasonOf(this))
            }

            // .hb-railbar__sep: 24 × 1 px.
            Rectangle {
                visible: !root.single
                Layout.alignment: Qt.AlignHCenter
                Layout.topMargin: 6
                Layout.bottomMargin: 6
                implicitWidth: 24
                implicitHeight: 1
                color: Theme.islands ? Theme.navSelected : Theme.line
            }

            // The account choice scrolls between the apps and the foot when it does not fit (S9).
            Flickable {
                id: scroll
                visible: !root.single
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.minimumHeight: 0
                implicitWidth: 40
                contentWidth: width
                contentHeight: marks.implicitHeight
                boundsBehavior: Flickable.StopAtBounds
                interactive: false
                clip: true
                WheelScroller { flickable: scroll }

                // The ring around the chosen account glides to it (S2).
                Rectangle {
                    objectName: "railRing"
                    // `count` makes the binding read again when the marks are made.
                    readonly property Item target: root.scopeIndex < 0 ? allButton
                        : accountRepeater.count > root.scopeIndex ? accountRepeater.itemAt(root.scopeIndex) : null
                    visible: target !== null
                    z: 2
                    x: marks.x + (target?.x ?? 0) + 2
                    y: marks.y + (target?.y ?? 0) + 2
                    width: 36
                    height: 36
                    radius: 18
                    color: "transparent"
                    border.width: 2
                    border.color: Theme.fg
                    Behavior on y {
                        enabled: root.glide
                        NumberAnimation { duration: Theme.duration.base * Theme.motionScale; easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.standard }
                    }
                }

                Item { id: overRing; z: 3; x: marks.x; y: marks.y }

                ColumnLayout {
                    id: marks
                    width: scroll.width
                    spacing: 4
                    AccountButton {
                        id: allButton
                        objectName: "railAllAccounts"
                        all: true
                        corners: overRing
                        enabled: root.contextEnabled
                        text: qsTr("All accounts")
                        current: root.scopeIndex < 0
                        onClicked: root.scopeRequested(-1, root.reasonOf(this))
                    }
                    Repeater {
                        id: accountRepeater
                        model: root.single ? [] : root.accounts
                        delegate: AccountButton {
                            required property var modelData
                            required property int index
                            enabled: root.contextEnabled
                            tone: modelData.tone
                            iconPath: modelData.iconPath ?? ""
                            avatar: modelData.avatar ?? ""
                            letter: modelData.letter ?? ""
                            readonly property int number: (root.countUnread ? modelData.unread : modelData.new) ?? 0
                            count: number
                            corners: overRing
                            health: modelData.health ?? ""
                            current: root.scopeIndex === index
                            // "Work · 3 new", or "Work · Sign-in expired": a problem replaces the count.
                            text: modelData.health ? modelData.name + " · " + modelData.healthText
                                : root.counted(modelData.name, number)
                            kbd: index < 9 ? Keymap.hint("workspace.account" + (index + 1)) : ""
                            onClicked: root.scopeRequested(index, root.reasonOf(this))
                        }
                    }
                }
            }
            Item { visible: root.single; Layout.fillHeight: true }

            RailButton {
                id: more
                objectName: "workspaceMore"
                enabled: root.contextEnabled
                icon.name: "more"
                text: root.moreNote !== "" ? qsTr("More · %1").arg(root.moreNote) : qsTr("More")
                Accessible.name: root.moreNote !== "" ? qsTr("More, %1").arg(root.moreNote) : qsTr("More")
                dot: root.moreNote !== ""
                onClicked: root.moreRequested(this)
            }
            RailButton {
                id: settings
                objectName: "workspaceSettings"
                icon.name: "settings"
                text: qsTr("Settings")
                kbd: Keymap.hint("app.settings")
                current: root.settingsCurrent
                onClicked: root.settingsRequested(root.reasonOf(this))
            }
            RailButton {
                id: toggle
                objectName: "workspaceToggle"
                visible: root.showToggle
                enabled: root.contextEnabled
                icon.name: "sidebar"
                text: root.panelShown ? qsTr("Collapse sidebar") : qsTr("Expand sidebar")
                kbd: Keymap.hint("workspace.toggleSidebar")
                onClicked: root.toggleRequested(root.reasonOf(this))
            }
            Badge {
                id: profileBadge
                objectName: "railProfile"
                visible: root.profile !== ""
                Layout.alignment: Qt.AlignHCenter
                Layout.topMargin: 4
                tone: "warning"
                text: qsTr("DEV")
                Accessible.name: qsTr("%1 profile").arg(root.profile)
                HoverHandler { id: profileHover }
                Tooltip {
                    x: profileBadge.width + Theme.space2
                    y: Math.round((profileBadge.height - height) / 2)
                    visible: profileHover.hovered
                    text: qsTr("%1 profile: a debug build, with its own data").arg(root.profile)
                }
            }
        }
    }
}
