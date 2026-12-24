import QtQuick
import QtQuick.Layouts
import QtQuick.Templates as T
import Hyperbox.Ui

// One account's group in the mail panel (Folders) and the calendar panel (Calendars): a quiet head
// and, while open, the account's rows under it (artboard "Account groups" on the Sidebar page,
// sidebar.md S11). Put the groups one after another in a ColumnLayout and chain them, so a group
// that opens or closes moves the groups below it:
//     Repeater { id: groups; model: accounts
//         delegate: SidebarGroup { required property int index
//             previous: index > 0 ? groups.itemAt(index - 1) : null
//             text: modelData.name; tone: modelData.tone; open: …; sourceComponent: … } }
//
// The head: the account's mark, its name, a chevron next to the name; closed, the unread total of
// its folders (`count`, the name in 600) or its calendars' colors (`swatches`).
//
// Motion (the message stack's fold, Disclosure): one eased value, `progress`, opens the group over
// duration-slow and closes it over duration-base, both ease-standard. It drives the clip over the
// rows, the chevron, the groups below (a Translate, `lift`) and a keyboard scroll. The layout
// changes once: an open takes the full height at its start, a close gives it back at its end. The
// rows fade as one block (in duration-base ease-enter, out duration-exit ease-exit). A new toggle
// turns every part from the value on the screen. Reduced motion: nothing moves, the fades run over
// duration-exit (Theme.fade).
ColumnLayout {
    id: root

    property string text
    property int tone: 1
    // The account's icon (path data) and first letter (AccountMark).
    property string iconPath
    property string letter
    property url avatar
    property bool open: false
    property bool animate: true
    // Mail: the unread mail in the folders under the head, shown while closed.
    property int count: 0
    // Calendar: [{ color, on }], one per calendar, shown while closed: filled when shown.
    property var swatches: []
    property bool onIsland: false
    property string tip
    property Component sourceComponent
    // The group above this one, or null: its motion moves this group.
    property Item previous: null
    // The panel's scroll: a keyboard open scrolls it until the rows show.
    property Flickable flickable: null

    // A click or Enter or Space: the group opens or closes; with Alt, every group (`all`).
    signal toggled(bool open, bool all)

    readonly property alias head: head
    readonly property alias item: content.item
    readonly property alias progress: motion.progress
    readonly property bool moving: glide.running || fade.running
    // How far this group's drawn edge is above its place in the layout, and how far the groups
    // below must move up.
    readonly property real gap: motion.held ? motion.full * (1 - motion.progress) : 0
    readonly property real lift: previous ? previous.lift + previous.gap : 0

    Layout.fillWidth: true
    spacing: 1
    transform: Translate { y: -root.lift }

    QtObject {
        id: motion
        property bool ready: false
        // The layout holds the rows' height: open, or closing.
        property bool held: false
        // 0 closed … 1 open, eased: the clip, the chevron, the groups below and the scroll.
        property real progress: 0
        property real fadeStartedAt: 0
        // A keyboard open scrolls from here by `scrollBy`, with the progress.
        property real scrollFrom: 0
        property real scrollBy: 0
        readonly property real full: content.item ? content.item.implicitHeight + 8 : 0
        readonly property bool smooth: root.animate && root.visible
        onProgressChanged: if (scrollBy !== 0 && root.flickable) root.flickable.contentY = scrollFrom + scrollBy * progress
    }

    // The rows' opacity on the screen (the fade runs on the render thread).
    function rowsOpacity() {
        if (!fade.running) return motion.held ? content.opacity : 0
        return Motion.value(fade.from, fade.to, fade.easing.bezierCurve, motion.fadeStartedAt, fade.duration)
    }
    function update(keyboard) {
        const target = open ? 1 : 0
        const opacity = rowsOpacity()
        glide.stop()
        fade.stop()
        motion.scrollBy = 0
        if (!motion.ready || !motion.smooth) {
            motion.held = open
            motion.progress = target
            content.opacity = 1
            return
        }
        motion.held = true
        if (open && keyboard) Qt.callLater(scrollToRows)
        const scale = Theme.motionScale
        glide.from = motion.progress
        glide.to = target
        glide.duration = Math.round((open ? Theme.duration.slow : Theme.duration.base) * scale * Math.abs(target - motion.progress))
        fade.from = opacity
        fade.to = target
        fade.duration = Math.max(1, Math.round(Theme.fade(open ? Theme.duration.base : Theme.duration.exit) * Math.abs(target - opacity)))
        fade.easing.bezierCurve = open ? Theme.easing.enter : Theme.easing.exit
        content.opacity = opacity
        motion.fadeStartedAt = Date.now()
        if (glide.duration > 0) glide.start()
        else motion.progress = target
        fade.start()
        if (!open && !glide.running) settle()
    }
    function settle() {
        if (!open && motion.progress === 0 && !fade.running) motion.held = false
    }
    // Until the rows (or the head, at the top) are in view, with the same eased value.
    function scrollToRows() {
        const f = flickable
        if (!f || !open) return
        const top = head.mapToItem(f.contentItem, 0, 0).y + root.lift
        const need = Math.min(top + head.height + motion.full - (f.contentY + f.height), top - f.contentY)
        if (need <= 0) return
        if (!glide.running) { f.contentY += need; return }
        motion.scrollFrom = f.contentY - need * motion.progress
        motion.scrollBy = need
    }

    onOpenChanged: update(head.keyboard)
    Component.onCompleted: {
        motion.held = open
        motion.progress = open ? 1 : 0
        motion.ready = true
    }

    NumberAnimation {
        id: glide
        target: motion
        property: "progress"
        easing.type: Easing.BezierSpline
        easing.bezierCurve: Theme.easing.standard
        onFinished: { motion.scrollBy = 0; root.settle() }
    }
    OpacityAnimator {
        id: fade
        target: content
        easing.type: Easing.BezierSpline
        onFinished: root.settle()
    }

    T.AbstractButton {
        id: head
        // The last toggle came from a key: an open then scrolls the panel.
        property bool keyboard: false
        // Alt was down at the press: the click does every group.
        property bool all: false
        readonly property bool showHover: hovered

        function toggle(all) {
            root.toggled(!root.open, all)
        }

        Layout.fillWidth: true
        implicitHeight: 28
        leftPadding: 10
        rightPadding: 10
        spacing: 10
        hoverEnabled: true
        focusPolicy: Qt.TabFocus
        Accessible.role: Accessible.Button
        Accessible.name: root.text + (root.count > 0 && !root.open ? ", " + qsTr("%n unread", "", root.count) : "")
        Accessible.checkable: true
        Accessible.checked: root.open
        onPressed: {
            keyboard = false
            all = (pointer.point.modifiers & Qt.AltModifier) !== 0
        }
        onClicked: toggle(all)
        // A button's press has no modifiers; this handler sees the press first and keeps them.
        PointHandler { id: pointer }
        TapHandler {
            acceptedButtons: Qt.RightButton
            onTapped: eventPoint => {
                menu.active = true
                menu.item.popup(head, eventPoint.position.x, eventPoint.position.y)
            }
        }
        // Made on the first right click or Menu key.
        Loader {
            id: menu
            active: false
            sourceComponent: Menu {
                onClosed: head.forceActiveFocus()
                MenuItem { text: qsTr("Open all groups"); icon.name: "chevron-down"; onTriggered: root.toggled(true, true) }
                MenuItem { text: qsTr("Close all groups"); icon.name: "chevron-right"; onTriggered: root.toggled(false, true) }
            }
        }
        Keys.onPressed: event => {
            const key = event.key
            if (key === Qt.Key_Menu || key === Qt.Key_F10 && event.modifiers & Qt.ShiftModifier) {
                menu.active = true
                menu.item.popupFromKeyboard(head)
                event.accepted = true
                return
            }
            if (key === Qt.Key_Left && root.open || key === Qt.Key_Right && !root.open
                    || key === Qt.Key_Return || key === Qt.Key_Enter || key === Qt.Key_Space) {
                keyboard = true
                toggle((event.modifiers & Qt.AltModifier) !== 0)
                event.accepted = true
            }
        }

        contentItem: RowLayout {
            spacing: head.spacing
            // .gh__mark: 15 px wide, the account's icon or letter centered.
            Item {
                implicitWidth: 15
                implicitHeight: 15
                AccountMark {
                    anchors.centerIn: parent
                    tone: root.tone
                    glyph: root.iconPath !== "" || root.letter !== ""
                    iconPath: root.iconPath
                    letter: root.letter
                    avatar: root.avatar
                }
            }
            // The name takes its own width (cut when the row is short); the chevron follows it.
            Label {
                id: name
                onTruncatedChanged: Qt.callLater(colors.fit)
                Layout.fillWidth: true
                // Whole pixels: the layout rounds a 32.2 px name down, and the name was cut.
                Layout.maximumWidth: Math.ceil(implicitWidth)
                Layout.minimumWidth: 0
                style: Theme.text.label
                font.weight: root.count > 0 && !root.open ? 600 : 500
                color: head.showHover || head.down || root.count > 0 && !root.open ? Theme.fg : Theme.fgMuted
                elide: Text.ElideRight
                text: root.text
            }
            Icon {
                Layout.leftMargin: -6
                name: "chevron-right"
                size: 12
                stroke: 2
                rotation: 90 * root.progress
                color: head.showHover || head.visualFocus ? Theme.fgMuted : Theme.fgSubtle
            }
            Item {
                id: spare
                Layout.fillWidth: true
                onWidthChanged: Qt.callLater(colors.fit)
            }
            // .gh__end: the count or the colors, gone while open.
            RowLayout {
                // A nested layout fills by default: this one keeps its own width.
                Layout.fillWidth: false
                spacing: 5
                opacity: root.open ? 0 : 1
                // Out over duration-fast, back over duration-base: from the target, which Qt sets
                // before the animation starts (a binding on `open` could update after it).
                Behavior on opacity {
                    id: endFade
                    OpacityAnimator {
                        duration: Theme.fade(endFade.targetValue === 0 ? Theme.duration.fast : Theme.duration.base)
                        easing.type: Easing.BezierSpline
                        easing.bezierCurve: endFade.targetValue === 0 ? Theme.easing.exit : Theme.easing.enter
                    }
                }
                RollingNumber {
                    visible: root.count > 0
                    style: Theme.text.caption
                    color: Theme.fgMuted
                    value: root.count
                }
                // Five colors at most (three when the name is cut), then "+N".
                Row {
                    id: colors
                    // Changes in steps, never bound to `truncated`: fewer colors widen the name,
                    // and a binding then showed five again, cut the name, and looped in the
                    // layout's polish (the app froze). Five again only when the two colors (2 ×
                    // 7 px and their 3 px gaps) fit in the free space.
                    property int most: 5
                    function fit() {
                        if (most === 5 && name.truncated) most = 3
                        else if (most === 3 && !name.truncated && spare.width >= 20) most = 5
                    }
                    visible: root.swatches.length > 0
                    spacing: 3
                    Repeater {
                        model: root.swatches.slice(0, colors.most)
                        Rectangle {
                            required property var modelData
                            anchors.verticalCenter: parent.verticalCenter
                            width: 7
                            height: 7
                            radius: 2
                            color: modelData.on ? modelData.color : "transparent"
                            border.width: modelData.on ? 0 : 1.5
                            border.color: modelData.color
                        }
                    }
                }
                Label {
                    visible: root.swatches.length > colors.most
                    style: Theme.text.caption
                    font.features: { "tnum": 1 }
                    color: Theme.fgSubtle
                    text: "+" + (root.swatches.length - colors.most)
                }
            }
        }

        background: Rectangle {
            radius: Theme.radiusMd
            color: head.down ? (root.onIsland ? Theme.surfacePressed : Theme.navPressed)
                : head.showHover ? (root.onIsland ? Theme.surfaceHover : Theme.navHover) : "transparent"
            StateFade on color { instant: () => head.showHover || head.down }
            FocusRing { visible: head.visualFocus; radius: Theme.radiusMd }
        }

        Tooltip {
            // The exact number when the head shows a short one.
            readonly property string exactCount: root.count < 1000 || root.open ? "" : qsTr("%1 unread").arg(Format.exactCount(root.count))
            x: head.width + Theme.space2
            y: Math.round((head.height - height) / 2)
            visible: head.hovered && (root.tip !== "" || name.truncated || exactCount !== "")
            text: (root.tip !== "" ? root.tip : root.text) + (exactCount !== "" ? " · " + exactCount : "")
        }
    }

    // The rows: the layout holds their height while open or closing; the clip shows the part
    // that the progress has reached.
    Item {
        Layout.fillWidth: true
        Layout.topMargin: -1
        Layout.preferredHeight: motion.held ? motion.full : 0
        implicitHeight: Layout.preferredHeight
        visible: motion.held
        Item {
            width: parent.width
            height: motion.full * motion.progress
            clip: motion.progress < 1
            Loader {
                id: content
                y: 2
                width: parent.width
                active: root.open || motion.held
                sourceComponent: root.sourceComponent
            }
        }
    }
}
