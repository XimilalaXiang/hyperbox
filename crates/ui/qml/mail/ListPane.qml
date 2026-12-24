import QtQuick
import QtQuick.Layouts
import QtQuick.Templates as T
import Hyperbox.Ui

// The mail list column: a title, a search field, the rows, and a status
// footer. ListPane { title: qsTr("Unified Inbox"); model: threads; footerStart: …; footerEnd: … }
// Each model entry has the ThreadRow properties (from, subject, snippet, time, account, unread…).
T.Control {
    id: root

    property string title
    // One account's mailbox: its mark and name above the title (.hb-listpane__scope).
    property string scopeName
    property int scopeTone: 0
    // How much of the account eyebrow's row shows, 0 to 1. The docked panel's header names the
    // account while it is open; as the panel closes, the name flies here (AppShell) and this row
    // opens under it, frame by frame, so the list below makes room as it lands.
    property real scopeReveal: 1
    // The eyebrow hides while its copy flies; its parts, for the flight's places.
    property bool scopeHidden: false
    readonly property Item scopeMark: eyebrowMark
    readonly property Item scopeLabel: eyebrowLabel
    property real contextThread: -1
    // Multi-select (ActionBar README): some rows are checked. Rows show their checkbox, the
    // current row is the keyboard cursor (an outline), and a click opens a row without a check.
    property bool selecting: false
    // Threads a bulk action takes out: they fade together over duration-exit, then fold over
    // duration-base while the rows below close the gap; then they can leave the model.
    property var leavingThreads: []
    signal threadMenuRequested(real thread, Item anchor, real x, real y, bool keyboard)
    // A checkbox click or Ctrl click: check or uncheck one row.
    signal toggleRequested(int index)
    // A Shift click: check the range from the anchor to `to` (`from`: the cursor).
    signal rangeRequested(int from, int to)
    // Hold and drag on the checkboxes: the drag starts at `index`, then reaches `index`.
    signal checkDragStarted(int index)
    signal checkDragMoved(int index)
    signal rowActivated(int index)
    // The pointer rests on the row at `index` (80 ms): it may open next, so its thread can be
    // prepared before the click.
    signal rowRested(int index)
    // A plain click or Enter on a thread row: a compact window pushes the reader page.
    signal threadOpened(int index, int previousIndex)
    // An arrow key moved the cursor to another row.
    signal cursorMoved()
    // Two-finger swipes on the thread rows show their actions (RowSwipe): the owner runs the
    // action ("archive", "delete" or "read") on the thread.
    property bool swipeActions: false
    signal rowSwipeAction(real thread, string action)
    // The list is the pane at the window's top-right corner (no reader beside it): the title
    // keeps the app's window buttons' room (WindowFrame.buttonsRoom) free at its end.
    property real cornerRoom: 0
    // The middle of the title row (its refresh and view buttons), from the pane's top: the window
    // buttons line up with it.
    readonly property real actionsCenter: topPadding + headTop + (eyebrowBox.visible ? eyebrowBox.height : 0) + titleRow.height / 2
    // From 720 px (artboards LayoutFull, LayoutBottom): the search sits in the title's line, and the
    // rows have a wider sender column.
    readonly property bool wide: width >= 720
    readonly property int headTop: wide ? 10 : 14
    // A compact window's list page: a back button before the title, named by `back`
    // ("Mailboxes"); `backIcon` changes its icon (design-system ListPane `back`, `backIcon`).
    property string back: ""
    // Islands: a rounded island with no edge line; the gap to the reader divides them.
    property bool island: false
    // The list's ground: the island color on islands (one color for every island).
    readonly property color ground: island ? Theme.island : Theme.surface
    property string backIcon: "chevron-left"
    signal backClicked()
    property bool refreshAvailable: false
    property bool refreshing: false
    signal refreshClicked()
    property var replyDraftThreads: ({})
    // Your replies on their way, by thread: { status: countdown | sending | queued | notSent,
    // seconds, live } (ThreadRow). A row's send status comes before its draft line.
    property var sendRows: ({})
    // The next model change slides every row whose place it changed, from its old place to its new
    // one, both ways; a row that moves up passes over the others. It is one change: the list turns
    // it off when that change has placed its rows, or after 1 s when no row moved.
    property bool rowMotion: false
    onRowMotionChanged: if (rowMotion) rowMotionEnd.restart()
    Timer {
        id: rowMotionEnd
        interval: 1000
        onTriggered: root.rowMotion = false
    }
    function rowsMoved() { Qt.callLater(root.endRowMotion) }
    function endRowMotion() {
        rowMotionEnd.stop()
        rowMotion = false
    }
    // A skeleton row at the top of the list, for a row that is on its way (View, before your sent
    // mail is listed). The list shows its top with it, and again when it goes while it showed.
    property bool pendingTop: false
    onPendingTopChanged: Qt.callLater(rows.showTop)
    // Rows that are not threads (Drafts, Outbox): no multi-select; a click or Enter activates the
    // row (`rowActivated`).
    property bool plainRows: false
    // Optional resolver with accountId, email and a read-only photo source. Pooled rows release it.
    property Component photoResolver
    property alias model: rows.model
    property alias currentIndex: rows.currentIndex
    // compact | comfortable: the rows' density (the Appearance setting). A change keeps the
    // current row and the row at the top of the list.
    property string density: "compact"
    property bool dimReadThreads: true
    // How the rows show their account (ThreadRow `accountStyle`): bar | dot | icon. `markAccounts`:
    // the list holds more than one account and is not grouped by account, so rows show a mark.
    property string accountStyle: "dot"
    property bool markAccounts: true
    // Each account's icon and letter by id: { 3: { iconPath, letter } }.
    property var accountMarks: ({})
    // The widest short time a row shows, so the Icon style's icons stand in one column.
    TextMetrics {
        id: widestTime
        font: Theme.text.caption.font
        text: Format.relativeTimestamps ? qsTr("59 min ago") : "Sep 30"
    }
    // The rows' density. It follows `density` only after the top row is noted: a ListView keeps
    // its pixel offset, so taller rows would scroll other threads into view.
    property string _rowDensity: "compact"
    onDensityChanged: {
        const top = topRow()
        _rowDensity = density
        rows.forceLayout()
        if (top >= 0) rows.positionViewAtIndex(top, ListView.Beginning)
    }
    Component.onCompleted: _rowDensity = density
    // The first row in view; -1 when the list is empty.
    function topRow() {
        const y = rows.contentY + rows.topMargin
        const i = rows.indexAt(0, y)
        return i >= 0 ? i : rows.indexAt(0, y + rows.spacing + 1)
    }
    // The second click of a double click: the first can open the reader, which moves the rows under
    // the pointer, so the second would open another thread.
    property point clickedAt
    property real clickedTime: 0
    function secondClick(row) {
        const at = row.mapToItem(null, row.pressX, row.pressY)
        const now = Date.now()
        const second = now - clickedTime < Application.styleHints.mouseDoubleClickInterval
            && Math.abs(at.x - clickedAt.x) < 4 && Math.abs(at.y - clickedAt.y) < 4
        clickedAt = at
        clickedTime = second ? 0 : now
        return second
    }
    onVisibleChanged: clickedTime = 0
    // Scrolls back to the first row, eased.
    function scrollToTop() { rowsScroller.scrollToStart() }
    // Where each part of the pane is now, in the pane, for the motion between two of its sizes
    // (ListMorph). `parts`: rects by name; a part that does not show has none. `rows`, `heads` (of
    // groups) and `tail`: what is in view, from the top of the rows' area.
    function places() {
        const parts = {}
        const items = { title: titleLabel, count: countLabel, search, refresh: refreshButton, view: viewButton,
                        chips: chipRow, afterHead, footStart, footEnd }
        for (const name in items) {
            const item = items[name]
            if (item.visible && item.width > 0 && item.height > 0) parts[name] = item.mapToItem(root, 0, 0, item.width, item.height)
        }
        // Its row is as wide as the pane; the name is not.
        if (eyebrowBox.visible && eyebrowBox.height > 0)
            parts.eyebrow = eyebrowBox.mapToItem(root, 0, 0, eyebrowLabel.x + Math.min(eyebrowLabel.width, Math.ceil(eyebrowLabel.implicitWidth)), eyebrowBox.height)
        const top = rows.mapToItem(root, 0, 0).y
        const shown = [], heads = []
        let textX = 0
        for (const item of rows.contentItem.children) {
            const y = item.y - rows.contentY
            if (!item.visible || y >= rows.height || y + item.height <= 0) continue
            if (item.metaX !== undefined && !item.pooled) {
                shown.push({ index: item.index, y, height: item.height, metaX: item.metaX() })
                textX = item.textX()
            } else if (item.section !== undefined) heads.push({ y, height: item.height })
        }
        // What ends the list: its words are in the middle of the line, a search's begin at its left.
        const end = rows.footerItem, endY = end ? end.y - rows.contentY : 0
        const tail = end && end.height > 0 && endY < rows.height ? [{ y: endY, height: end.height, centred: resultsFooter === null }] : []
        return { width, height, top, rowsHeight: rows.height, footTop: footLine.mapToItem(root, 0, 0).y, parts, rows: shown, heads, tail, textX,
                 kind: shown.length > 0 ? "rows" : skeleton.active ? "skeleton" : "middle" }
    }
    // The rows' ListView, for scrolling from outside: listView.positionViewAtIndex(i, ListView.Contain).
    readonly property alias listView: rows
    property alias search: search
    property bool searchVisible: true
    property string footerStart
    // An icon before footerStart (`wifi-off` offline), and a tooltip on it.
    property string footerIcon
    property string footerTip
    // [{ name, tone, detail }] for the work in this view.
    property var syncActivities: []
    property string footerEnd
    // warning | danger: colors the first footer text.
    property string footerTone: ""
    // A handle on the right border lets people drag the width (list-width-min … list-width-max).
    property bool resizable: false
    // The width people chose; the screen's layout may give less when the window is narrow.
    property real paneWidth: Theme.listWidth
    // paneWidth within its limits, so a stored value from an older version can never break the layout.
    readonly property real chosenWidth: Math.max(Theme.listWidthMin, Math.min(Theme.listWidthMax, paneWidth))
    // The reader is below the list: the pane fills its column's width, and the handle on its bottom
    // border changes its height (`paneHeight`, within `minimumHeight` … `maximumHeight`, which the
    // screen sets). The edge line then sits at the bottom.
    property bool readerBelow: false
    readonly property int defaultHeight: 330
    property real paneHeight: defaultHeight
    // The header, the footer and 4 rows.
    readonly property real minimumHeight: Math.ceil(implicitContentHeight - rows.implicitHeight
        + rows.topMargin + 4 * (_rowDensity === "comfortable" ? Theme.rowComfortable : Theme.rowCompact) + 3 * rows.spacing)
    property real maximumHeight: Number.POSITIVE_INFINITY
    readonly property real chosenHeight: Math.max(minimumHeight, Math.min(maximumHeight, paneHeight))
    // A short caption after the title, such as "6 results" (the design's `meta` slot).
    property string meta
    // The quiet count after the title ("1 unread"); hidden when empty. `meta` takes its place.
    property string count
    // View options (Hyperbox UI ViewOptions README): the button at the title's
    // right (`viewButton`, the popover's anchor), its dot when this mailbox's view is not the
    // default, and its active state while the popover is open.
    property bool viewOptions: false
    property bool viewModified: false
    property bool viewOpen: false
    readonly property alias viewButton: viewButton
    signal viewOptionsToggled()
    // The active "Show only" filters as chips under search: [{ name, label }]. A click removes one.
    property var filterChips: []
    signal filterToggled(string name, bool on)
    // The end line of a filtered list ("Only unread threads show."), with "Show all"; it is
    // also all a filtered list shows when nothing matches.
    property string filterEnd
    signal showAllRequested()
    // The snippet line (View options, Previews).
    property bool previews: true
    // A filter change runs (View options "Motion"): rows that leave fade, the rest close up.
    property bool filterMotion: false
    // Group by: the model's `group` role makes the sections; `groups` ([{ key, name, count }])
    // names and counts them. The header of the group at the top sticks.
    property bool grouped: false
    property var groups: []
    function groupHeader(key) {
        const dates = {
            today: qsTr("Today"), yesterday: qsTr("Yesterday"), week: qsTr("This week"),
            lastweek: qsTr("Last week"), earlier: qsTr("Earlier")
        }
        const group = root.groups.find(g => g.key === key)
        return { name: dates[key] ?? group?.name ?? "", count: group?.count ?? 0 }
    }
    // Shown in place of the rows while the list is empty, such as an EmptyState for no results.
    property bool serverGroup: false
    property Component resultsFooter
    // Under the last row: a ListEnd (older mail loading, or why no more rows come).
    property Component listEnd
    property Component emptyState
    // The first load of the list: while it has no rows, ThreadRowSkeleton rows show in their
    // place (after delay-skeleton), and the first real rows replace them with a crossfade.
    property bool loading: false
    // The wait before the skeleton shows; 0 when the rows can only come from the server.
    property int skeletonDelay: Theme.timing.delaySkeleton
    readonly property bool showsSkeleton: skeleton.item !== null && skeleton.item.visible
    // Content between the header and the rows, such as a banner or the sync progress.
    property alias afterHead: afterHead.data

    implicitWidth: Theme.listWidth
    implicitHeight: 800
    // In a screen's AppFrame: paneWidth wide (list-width by default), full height. It may shrink
    // (fillWidth) down to list-width-min when the window is narrow, but never grows past paneWidth.
    // ReaderPane gives nothing back, so the list gives way first.
    Layout.fillWidth: true
    Layout.preferredWidth: chosenWidth
    Layout.minimumWidth: Theme.listWidthMin
    Layout.maximumWidth: chosenWidth
    Layout.fillHeight: true
    // The resize handle reaches 4 px over the reader: draw the list above it.
    z: resizable ? 1 : 0
    padding: 0
    // .hb-listpane: border-right 1px; with the reader below, border-bottom.
    rightPadding: island || readerBelow ? 0 : 1
    bottomPadding: !island && readerBelow ? 1 : 0
    Accessible.role: Accessible.Pane
    Accessible.name: title

    background: Rectangle {
        color: root.ground
        radius: root.island ? Theme.radiusMd : 0
        Separator {
            visible: !root.island && !root.readerBelow
            vertical: true
            anchors { top: parent.top; bottom: parent.bottom; right: parent.right }
        }
        Separator {
            visible: !root.island && root.readerBelow
            anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
        }
    }

    // A direct child of the control (T.Control, not T.Pane, keeps it out of the content layout),
    // above the content so the list never takes its clicks.
    PaneResizer {
        z: 2
        visible: root.resizable && !root.readerBelow
        value: root.chosenWidth
        shownValue: root.width
        from: Theme.listWidthMin
        to: Theme.listWidthMax
        defaultValue: Theme.listWidth
        onMoved: v => root.paneWidth = v
    }
    PaneResizer {
        objectName: "listHeightResizer"
        z: 2
        horizontal: true
        visible: root.resizable && root.readerBelow
        value: root.chosenHeight
        shownValue: root.height
        from: root.minimumHeight
        to: root.maximumHeight
        defaultValue: root.defaultHeight
        widthText: qsTr("List height %1 pixels")
        onMoved: v => root.paneHeight = v
    }

    contentItem: ColumnLayout {
        spacing: 0

        // .hb-listpane__head: padding 14px 12px 10px, gap 10px; wide: 10px 12px 10px 20px.
        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: false
            Layout.topMargin: root.headTop
            Layout.bottomMargin: 10
            Layout.leftMargin: root.wide ? 20 : 12
            Layout.rightMargin: 12
            spacing: 10

            // The eyebrow and the title, as one block: the eyebrow sits 4 px above the title.
            ColumnLayout {
                Layout.fillWidth: true
                Layout.rightMargin: root.cornerRoom
                spacing: 0
                // .hb-listpane__scope: gap 6px, 500 12px/16px, fg-muted, 4 px above the title. Its
                // space grows from nothing to its full height as `scopeReveal` goes to 1, with no
                // negative margin, so the title and the list below move with it on every frame.
                Item {
                    id: eyebrowBox
                    visible: root.scopeName !== ""
                    Layout.fillWidth: true
                    Layout.preferredHeight: Math.round((eyebrow.implicitHeight + 4) * root.scopeReveal)
                    clip: root.scopeReveal < 1
                    RowLayout {
                        id: eyebrow
                        anchors { left: parent.left; right: parent.right; top: parent.top }
                        opacity: root.scopeHidden ? 0 : 1
                        spacing: 6
                        AccountMark { id: eyebrowMark; tone: Math.max(1, root.scopeTone) }
                        Label {
                            id: eyebrowLabel
                            Layout.fillWidth: true
                            Layout.minimumWidth: 0
                            style: Theme.text.labelSm
                            color: Theme.fgMuted
                            elide: Text.ElideRight
                            text: root.scopeName
                        }
                    }
                }

                // .hb-listpane__title: space-between, min-height 20px.
                RowLayout {
                    id: titleRow
                    Layout.fillWidth: true
                    Layout.fillHeight: false
                    Layout.minimumHeight: 20
                    spacing: 12
                    // .hb-listpane__back: margin -4px 0 -4px -6px.
                    IconButton {
                        visible: root.back !== ""
                        Layout.topMargin: -4
                        Layout.bottomMargin: -4
                        Layout.leftMargin: -6
                        size: "sm"
                        icon.name: root.backIcon
                        text: root.back || qsTr("Back")
                        kbd: "Esc"
                        onClicked: root.backClicked()
                    }
                    // In a narrow row the count gives up its width first: the title keeps at least
                    // 64 px, never one letter (a 360 px window with the window buttons has room for 72).
                    Label {
                        id: titleLabel
                        Layout.fillWidth: true
                        Layout.minimumWidth: Math.min(Math.ceil(implicitWidth), 64)
                        Layout.maximumWidth: Math.ceil(implicitWidth)
                        style: Theme.text.heading
                        elide: Text.ElideRight
                        text: root.title
                        Accessible.role: Accessible.Heading
                    }
                    // .hb-listpane__count: 12/16, fg-subtle, tabular figures, after the title.
                    Label {
                        id: countLabel
                        readonly property string shown: root.meta !== "" ? root.meta : root.count
                        visible: shown !== ""
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        Layout.maximumWidth: Math.ceil(implicitWidth)
                        elide: Text.ElideRight
                        style: Theme.text.caption
                        color: Theme.fgSubtle
                        font.features: { "tnum": 1 }
                        text: shown
                    }
                    Item { Layout.fillWidth: true }
                    Item {
                        id: searchBeside
                        visible: root.wide && root.searchVisible
                        Layout.fillWidth: true
                        Layout.minimumWidth: 160
                        Layout.preferredWidth: 360
                        Layout.maximumWidth: 360
                        implicitHeight: search.implicitHeight
                    }
                    IconButton {
                        id: refreshButton
                        objectName: "refreshMailButton"
                        visible: root.refreshAvailable
                        // Disabled until the icon's last turn ends, not only while the sync runs.
                        enabled: !busy
                        size: "sm"
                        icon.name: "refresh"
                        text: busy ? qsTr("Syncing…") : qsTr("Check for new mail")
                        tooltip: busy ? qsTr("Syncing…") : ""
                        property bool turning: false
                        readonly property bool busy: root.refreshing || turning
                        readonly property bool motionAllowed: visible && Theme.motionScale > 0
                        readonly property bool syncing: root.refreshing
                        function startTurn() {
                            if (motionAllowed) turning = true
                        }
                        onSyncingChanged: if (syncing) startTurn()
                        onMotionAllowedChanged: {
                            if (!motionAllowed) turning = false
                            else if (syncing) startTurn()
                        }
                        onClicked: {
                            startTurn()
                            root.refreshClicked()
                        }
                        contentItem: Item {
                            Icon {
                                id: refreshIcon
                                objectName: "refreshMailIcon"
                                anchors.centerIn: parent
                                name: refreshButton.icon.name
                                size: refreshButton.iconSize
                                color: refreshButton.foreground
                                // A finite turn finishes even if sync ends before the next frame.
                                NumberAnimation on rotation {
                                    running: refreshButton.visible && Theme.motionScale > 0 && refreshButton.turning
                                    from: 0
                                    to: 360
                                    duration: Theme.duration.spin
                                    onFinished: {
                                        refreshButton.turning = false
                                        if (root.refreshing) refreshButton.startTurn()
                                    }
                                }
                            }
                        }
                    }
                    // .hb-listpane__viewbtn: margin -4px -6px -4px 0.
                    IconButton {
                        id: viewButton
                        objectName: "viewOptionsButton"
                        visible: root.viewOptions
                        Layout.topMargin: -4
                        Layout.bottomMargin: -4
                        Layout.rightMargin: root.wide ? 0 : -6
                        size: "sm"
                        icon.name: "sliders"
                        text: root.viewModified ? qsTr("View options, changed") : qsTr("View options")
                        tooltip: qsTr("View options")
                        kbd: Keymap.hint("mail.viewOptions")
                        active: root.viewOpen
                        onClicked: root.viewOptionsToggled()
                        // .hb-listpane__viewdot: 6 px accent-solid at the top right, in a 2 px ring
                        // of the button's own fill (rest, hover, open).
                        Rectangle {
                            visible: root.viewModified
                            anchors { top: parent.top; right: parent.right; topMargin: 1; rightMargin: 1 }
                            width: 10
                            height: 10
                            radius: Theme.radiusFull
                            color: viewButton.showActive ? viewButton.pressedFill : viewButton.showHover ? viewButton.hoverFill
                                : viewButton.active ? Theme.surfaceSelected : root.ground
                            Rectangle {
                                anchors.centerIn: parent
                                width: 6
                                height: 6
                                radius: Theme.radiusFull
                                color: Theme.accentSolid
                            }
                        }
                    }
                }
            }

            // The search field's place under the title. One field moves between its two places, so
            // a resize keeps its words and the focus.
            Item {
                id: searchUnder
                visible: !root.wide && root.searchVisible
                Layout.fillWidth: true
                implicitHeight: search.implicitHeight
                SearchField {
                    id: search
                    parent: root.wide ? searchBeside : searchUnder
                    anchors.fill: parent
                    kbd: Keymap.hint("workspace.search")
                }
            }
            // .hb-listpane__chips: the active "Show only" filters; a click removes one.
            Flow {
                id: chipRow
                visible: root.filterChips.length > 0
                Layout.fillWidth: true
                spacing: 6
                Repeater {
                    model: root.filterChips
                    T.AbstractButton {
                        id: chip
                        required property var modelData
                        objectName: "filterChip-" + modelData.name
                        implicitWidth: Math.round(implicitContentWidth + leftPadding + rightPadding)
                        implicitHeight: 24
                        leftPadding: 10
                        rightPadding: 6
                        hoverEnabled: true
                        text: modelData.label
                        Accessible.role: Accessible.Button
                        Accessible.name: qsTr("Remove the %1 filter").arg(modelData.label)
                        onClicked: root.filterToggled(modelData.name, false)
                        contentItem: RowLayout {
                            spacing: 4
                            Label { style: Theme.text.labelSm; text: chip.text }
                            Icon { name: "x"; size: 12; color: Theme.fgMuted }
                        }
                        background: Rectangle {
                            radius: Theme.radiusFull
                            color: chip.down || chip.hovered ? Theme.surfacePressed : Theme.surfaceSelected
                            StateFade on color { instant: () => chip.hovered || chip.down }
                            FocusRing {
                                visible: chip.visualFocus
                                radius: parent.radius
                            }
                        }
                    }
                }
            }
        }

        ColumnLayout {
            id: afterHead
            Layout.fillWidth: true
            Layout.fillHeight: false
            // When its last item hides (a Banner's `shown: false`), the column's implicit height
            // drops to 0 but the pane kept the old height (seen in Qt 6.11). The explicit
            // hint makes the pane lay out again.
            Layout.preferredHeight: implicitHeight
            spacing: 0
        }

        Separator {}

        // .hb-listpane__rows: padding-top 6px, gap 1px.
        ListView {
            id: rows
            function keyboardMenu(event) {
                if (root.plainRows && currentIndex >= 0 && (event.key === Qt.Key_Return || event.key === Qt.Key_Enter)) {
                    event.accepted = true
                    root.rowActivated(currentIndex)
                    return
                }
                if (!root.plainRows && currentIndex >= 0 && (event.key === Qt.Key_Return || event.key === Qt.Key_Enter)) {
                    event.accepted = true
                    root.threadOpened(currentIndex, currentIndex)
                    return
                }
                if (root.plainRows || !currentItem || !(event.key === Qt.Key_Menu || (event.key === Qt.Key_F10 && event.modifiers & Qt.ShiftModifier))) return
                const row = currentItem
                if (row.model.threadId === undefined) return
                event.accepted = true
                root.threadMenuRequested(row.model.threadId, row, row.leftInset, row.height, true)
            }
            Keys.onPressed: event => {
                if (event.key === Qt.Key_Escape && rowSwipe.open) {
                    event.accepted = true
                    rowSwipe.close()
                    return
                }
                keyboardMenu(event)
                if (!event.accepted) moveCursor(event)
            }
            // As ListView's own arrow keys, which do not say that a person moved the cursor.
            function moveCursor(event) {
                const from = currentIndex
                if (event.key === Qt.Key_Up) decrementCurrentIndex()
                else if (event.key === Qt.Key_Down) incrementCurrentIndex()
                if (currentIndex === from) return
                event.accepted = true
                root.cursorMoved()
            }
            Gestures.swipe: root.swipeActions && !root.plainRows ? Qt.Horizontal : 0
            Gestures.canSwipe: (dx, dy) => rowSwipe.canStart(rows.Gestures.startPosition)
            Gestures.onSwipeBegan: (dx, dy) => rowSwipe.begin(dx)
            Gestures.onSwipeMoved: (dx, dy) => rowSwipe.move(dx)
            Gestures.onSwipeEnded: (vx, vy) => rowSwipe.end(vx)
            Layout.fillWidth: true
            Layout.fillHeight: true
            topMargin: 6
            spacing: 1
            clip: true
            // The view gets shorter or its header taller (a pane opens): the current row, if it was in
            // view, stays in view.
            property real shownHeight: 0
            onHeightChanged: {
                const was = shownHeight
                shownHeight = height
                if (!currentItem || height >= was) return
                const top = currentItem.y - contentY
                if (top > -currentItem.height && top < was && top + currentItem.height > height) positionViewAtIndex(currentIndex, ListView.Contain)
            }
            boundsBehavior: Flickable.StopAtBounds
            // A desktop list does not move when the mouse drags it (touch still does); the
            // wheel and the touchpad scroll it natively (WheelScroller, docs/adr/0008).
            acceptedButtons: Qt.NoButton
            keyNavigationEnabled: true
            highlightMoveDuration: 0
            reuseItems: true
            Accessible.role: Accessible.List
            Accessible.name: root.title

            header: root.pendingTop ? pendingRow : null
            function showTop() {
                forceLayout()
                if (root.pendingTop || contentY < originY - topMargin) contentY = originY - topMargin
            }
            footer: Component {
                ColumnLayout {
                    width: rows.width
                    spacing: 0
                    Loader {
                        Layout.fillWidth: true
                        sourceComponent: root.listEnd
                    }
                    Loader {
                        Layout.fillWidth: true
                        sourceComponent: root.resultsFooter
                    }
                    // .hb-listend: padding 14px 16px, centered; the link is .hb-selall__link.
                    RowLayout {
                        visible: root.filterEnd !== ""
                        Layout.alignment: Qt.AlignHCenter
                        Layout.topMargin: 14
                        Layout.bottomMargin: 14
                        spacing: 6
                        Label {
                            style: Theme.text.caption
                            color: Theme.fgSubtle
                            text: root.filterEnd
                        }
                        T.AbstractButton {
                            id: showAll
                            objectName: "filterShowAll"
                            text: qsTr("Show all")
                            hoverEnabled: true
                            padding: 0
                            implicitWidth: contentItem.implicitWidth
                            implicitHeight: contentItem.implicitHeight
                            Accessible.role: Accessible.Button
                            Accessible.name: text
                            onClicked: root.showAllRequested()
                            contentItem: Label {
                                style: Theme.text.labelSm
                                color: Theme.accent
                                font.underline: true
                                text: showAll.text
                            }
                            background: FocusRing {
                                visible: showAll.visualFocus
                                radius: 2
                            }
                        }
                    }
                }
            }
            // Always "group", also with no grouping (every row's group is then empty, so no header
            // shows): a change of section.property makes Qt 6.12 walk its visible rows at once, in
            // the middle of a mailbox change, and one of them can be freed already. Fast account
            // switches (grouped and ungrouped mailboxes) crashed the app in updateSections.
            section.property: root.serverGroup ? "searchGroup" : "group"
            // The header of the group at the top stays there while its rows scroll under it.
            section.labelPositioning: root.grouped && !root.serverGroup
                ? ViewSection.InlineLabels | ViewSection.CurrentLabelAtStart : ViewSection.InlineLabels
            section.delegate: Component {
                Item {
                    id: sectionHead
                    required property string section
                    readonly property bool server: root.serverGroup
                    // Never null: when the server groups end, Accessible.name can read it before it changes.
                    readonly property var info: root.groupHeader(server ? "" : section)
                    // At the top of a scrolled list: the header is stuck over the rows (the next
                    // header pushes it up as it comes).
                    readonly property bool stuck: !server && !rows.atYBeginning && y <= rows.contentY + 0.5 && y > rows.contentY - height
                    width: rows.width
                    height: !server || section === "server" ? 28 : 0
                    // In the list's top margin, the view puts its copy of the current header above
                    // the first header, as if that one pushed it up, and its last pixels (a
                    // descender, the stuck line) showed as a streak over the list's top. Opacity,
                    // not visible: the view sets its copy's `visible` itself.
                    opacity: y > rows.originY - height ? 1 : 0
                    clip: true
                    z: 2
                    // Not focusable: J and K move from row to row. A screen reader hears the group.
                    Accessible.role: Accessible.StaticText
                    Accessible.name: server ? qsTr("On the server") : info.count === 1
                        ? qsTr("%1, 1 thread").arg(info.name) : qsTr("%1, %2 threads").arg(info.name).arg(info.count)
                    Label {
                        visible: sectionHead.server
                        anchors { left: parent.left; leftMargin: 16; verticalCenter: parent.verticalCenter }
                        style: Theme.text.labelSm
                        color: Theme.fgMuted
                        text: sectionHead.section === "server" ? qsTr("On the server") : ""
                    }
                    // .hb-group: 28 px, padding 10px 16px 0; the name (12/16, 600) and its count.
                    Rectangle {
                        visible: !sectionHead.server
                        anchors.fill: parent
                        color: root.ground
                        RowLayout {
                            anchors { left: parent.left; right: parent.right; top: parent.top }
                            anchors { leftMargin: 16; rightMargin: 16; topMargin: 10 }
                            spacing: 8
                            Label {
                                Layout.fillWidth: true
                                Layout.maximumWidth: Math.ceil(implicitWidth)
                                style: Theme.text.labelSm
                                font.weight: 600
                                color: Theme.fgMuted
                                elide: Text.ElideRight
                                text: sectionHead.info.name
                            }
                            Label {
                                style: Theme.text.caption
                                color: Theme.fgSubtle
                                font.features: { "tnum": 1 }
                                text: sectionHead.info.count.toLocaleString(Format.locale, "f", 0)
                            }
                            Item { Layout.fillWidth: true }
                        }
                        // While stuck: a 1 px line under it, in at once, out over duration-fast.
                        Separator {
                            anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
                            opacity: sectionHead.stuck ? 1 : 0
                            Behavior on opacity {
                                id: lineFade
                                NumberAnimation { duration: lineFade.targetValue > 0 ? 0 : Theme.duration.fast * Theme.motionScale }
                            }
                        }
                    }
                }
            }

            WheelScroller {
                id: rowsScroller
                flickable: rows
                overscroll: true
            }
            RowSwipe {
                id: rowSwipe
                view: rows
                onActionRequested: (row, action) => root.rowSwipeAction(row.model.threadId, action)
            }
            T.ScrollBar.vertical: ScrollBar {
                scrolling: rowsScroller.scrolling
            }

            // Hold and drag on the checkboxes, as in Linear: the rows the pointer passes take the
            // state the first row gets, and rows it leaves get their state back. Only a press in
            // the checkbox area starts it, so a drag on the rest of a row stays free. Near the top
            // and bottom edges the list scrolls. The handler only watches (a passive grab): the
            // rows still get their presses, hover and clicks.
            Item {
                id: checkDrag
                parent: rows
                anchors.fill: parent

                property int from: -1
                property int last: -1
                property bool dragged: false
                property real pointerY: 0
                // px: the band at each edge that scrolls, and the speed per px into it.
                readonly property real edge: 32
                readonly property real pull: pointerY < edge ? pointerY - edge
                    : pointerY > height - edge ? pointerY - (height - edge) : 0

                // The row at `y` (in the view). Over a section heading the next row counts, and
                // past the last row the last row.
                function rowAt(y) {
                    const x = rows.contentX + rows.width / 2
                    const cy = rows.contentY + Math.max(0, Math.min(rows.height - 1, y))
                    const end = rows.footerItem ? rows.footerItem.y : rows.originY + rows.contentHeight
                    if (rows.count > 0 && cy >= end) return rows.count - 1
                    for (let d = 0; d <= 64; d += 8) {
                        const i = rows.indexAt(x, cy + d)
                        if (i >= 0) return i
                    }
                    return -1
                }
                function press(position) {
                    from = -1
                    dragged = false
                    if (root.plainRows) return
                    const i = rowAt(position.y)
                    const row = rows.itemAtIndex(i)
                    if (row && row.inCheckArea(checkDrag, position.x, position.y)) {
                        from = i
                        last = i
                    }
                }
                function move(y) {
                    pointerY = y
                    if (from < 0) return
                    const i = rowAt(y)
                    if (i < 0 || i === last) return
                    if (!dragged) {
                        dragged = true
                        root.checkDragStarted(from)
                    }
                    last = i
                    root.checkDragMoved(i)
                }

                PointHandler {
                    id: checkPointer
                    acceptedButtons: Qt.LeftButton
                    acceptedDevices: PointerDevice.Mouse | PointerDevice.TouchPad
                    acceptedModifiers: Qt.NoModifier
                    onActiveChanged: if (active) checkDrag.press(point.position)
                    onPointChanged: if (active) checkDrag.move(point.position.y)
                }
                FrameAnimation {
                    running: checkPointer.active && checkDrag.dragged && checkDrag.pull !== 0
                    onTriggered: {
                        // Up to 2400 px/s, 25 px/s for each px into the band.
                        const speed = Math.max(-2400, Math.min(2400, checkDrag.pull * 25))
                        const top = rows.originY - rows.topMargin
                        const bottom = Math.max(top, rows.originY + rows.contentHeight + rows.bottomMargin - rows.height)
                        rows.contentY = Math.max(top, Math.min(bottom, rows.contentY + speed * frameTime))
                        checkDrag.move(checkDrag.pointerY)
                    }
                }
            }

            // The empty state sits at its own size a little above the middle of the list area (2
            // parts of the free space around its content above it, 3 below, as the onboarding
            // pages; its padding is part of the free space), and does not scroll (a child of the
            // view, not of its content).
            Loader {
                parent: rows
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                anchors.verticalCenterOffset: -0.1 * Math.max(0, parent.height - height + padding)
                property real padding: 0
                onLoaded: {
                    if (item.room !== undefined) item.room = Qt.binding(() => rows.height)
                    padding = (item.topPadding ?? 0) + (item.bottomPadding ?? 0)
                }
                active: root.emptyState !== null && rows.count === 0 && !root.loading && !skeleton.active
                sourceComponent: root.emptyState
            }

            // The first load's skeleton rows, from the top of the rows area. When rows arrive
            // after the skeleton showed, the two crossfade over duration-base (Hyperbox UI
            // README "List choreography"); before delay-skeleton, the rows simply appear.
            readonly property bool waiting: root.loading && count === 0
            onWaitingChanged: follow()
            onCountChanged: if (count > 0 && settle.running) follow()
            Component.onCompleted: follow()
            function follow() {
                settle.stop()
                if (waiting) {
                    handover.stop()
                    skeleton.opacity = 1
                    contentItem.opacity = 1
                    skeleton.active = true
                } else if (!root.showsSkeleton) {
                    skeleton.active = false
                } else if (count === 0) {
                    settle.restart()
                } else if (Theme.motionScale > 0) {
                    handover.restart()
                } else {
                    skeleton.active = false
                }
            }
            // A sync can end before its rows reach the model (the app reads the store after the
            // engine reports, later on a busy computer): the skeleton waits up to 1 s for them,
            // then gives way to the empty state.
            Timer {
                id: settle
                interval: 1000
                onTriggered: skeleton.active = false
            }
            Loader {
                id: skeleton
                parent: rows
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.topMargin: rows.topMargin
                active: false
                sourceComponent: ThreadRowSkeleton {
                    delay: root.skeletonDelay
                    // Enough rows to fill the pane; the view clips the last one.
                    density: root._rowDensity
                    wide: root.wide
                    spacing: root.listView.spacing
                    rows: Math.max(1, Math.ceil((skeleton.parent.height - root.listView.topMargin) / (rowHeight + spacing)))
                }
            }
            Component {
                id: pendingRow
                Item {
                    objectName: "pendingTopRow"
                    width: rows.width
                    // The row and the 1 px gap to the first row.
                    height: pendingSkeleton.implicitHeight + rows.spacing
                    ThreadRowSkeleton {
                        id: pendingSkeleton
                        width: parent.width
                        rows: 1
                        delay: 0
                        density: root._rowDensity
                        wide: root.wide
                    }
                }
            }
            ParallelAnimation {
                id: handover
                OpacityAnimator { target: skeleton; from: 1; to: 0; duration: Theme.duration.base * Theme.motionScale; easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.standard }
                OpacityAnimator { target: rows.contentItem; from: 0; to: 1; duration: Theme.duration.base * Theme.motionScale; easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.standard }
                onFinished: {
                    skeleton.active = false
                    skeleton.opacity = 1
                }
            }

            delegate: ThreadRow {
                required property var model
                required property int index
                width: ListView.view.width
                // A short rest, so a pointer that passes over the rows prepares none of them.
                Timer {
                    interval: 80
                    running: threadRow.hovered
                    onTriggered: root.rowRested(threadRow.index)
                }
                density: root._rowDensity
                wide: root.wide
                // A row that a model change takes away can read its roles once more before the view
                // lets it go.
                from: model.from ?? ""
                subject: model.subject ?? ""
                snippet: root.previews ? model.snippet ?? "" : ""
                // A model gives a Unix `date` (formatted here, in the locale) or a ready `time`.
                time: model.date !== undefined ? Format.displayTime(model.date) : (model.time ?? "")
                exactTime: model.date !== undefined ? Format.exactTime(model.date) : ""
                account: model.account ?? 1
                accountStyle: root.accountStyle
                oneAccount: !root.markAccounts
                accountIconPath: root.accountMarks[model.accountId]?.iconPath ?? ""
                accountLetter: root.accountMarks[model.accountId]?.letter ?? ""
                accountAvatar: root.accountMarks[model.accountId]?.avatar ?? ""
                timeColumnWidth: Math.ceil(widestTime.advanceWidth)
                count: model.count ?? 1
                unread: model.unread ?? false
                readonly property var sendRow: root.sendRows[model.threadId] ?? null
                status: model.status ?? sendRow?.status ?? (root.replyDraftThreads[model.threadId] ? "draft" : model.noReply ? "noReply" : "")
                seconds: sendRow?.seconds ?? -1
                live: sendRow?.live ?? true
                statusMotion: !root.plainRows
                dimReadThreads: root.dimReadThreads
                automated: model.automated ?? false
                attachment: model.attachment ?? false
                starred: model.starred ?? false
                id: threadRow
                property bool pooled: false
                ListView.onPooled: {
                    pooled = true
                    stopSlide()
                    if (rowSwipe.row === threadRow) rowSwipe.release()
                }
                ListView.onReused: {
                    pooled = false
                    leave.stop()
                    enter.stop()
                    slide.stop()
                    stopSlide()
                    opacity = 1
                    fold = 1
                    shift.y = 0
                    placedY = NaN
                    movedFrom = NaN
                    Qt.callLater(notePlace)
                }
                Component.onCompleted: Qt.callLater(notePlace)
                photoSource: resolver.item?.source ?? ""
                Loader {
                    id: resolver
                    active: !threadRow.pooled && !!root.photoResolver && !!threadRow.model.senderEmail
                    sourceComponent: root.photoResolver
                    onLoaded: {
                        item.accountId = Qt.binding(() => threadRow.model.accountId ?? -1)
                        item.email = Qt.binding(() => threadRow.model.senderEmail ?? "")
                    }
                }
                multiselect: root.selecting
                checked: root.selecting && (model.checked ?? false)
                focused: (root.selecting && ListView.isCurrentItem)
                    || (root.contextThread >= 0 && model.threadId === root.contextThread)
                highlighted: ListView.isCurrentItem && !root.selecting
                // A drag over the checkboxes ends with no click: the drag set the rows.
                onCheckClicked: if (!checkDrag.dragged) root.toggleRequested(index)
                // The list's motion is the rows' own, never a ListView transition or delayRemove:
                // with either, Qt 6.12 parks rows that an insert pushes out and can take one back
                // for another index, so a new search answer showed rows of the last one on top of
                // it (QQuickItemViewPrivate::createItem).
                // A bulk action's rows fade together, then fold to no height while the rows below
                // close the gap; then they leave the model. A reused row starts whole.
                readonly property bool leaving: root.leavingThreads.includes(model.threadId)
                onLeavingChanged: if (leaving) leave.restart()
                property real fold: 1
                height: implicitHeight * fold
                SequentialAnimation {
                    id: leave
                    NumberAnimation {
                        target: threadRow
                        property: "opacity"
                        to: 0
                        duration: Theme.fade(Theme.duration.exit)
                        easing.type: Easing.BezierSpline
                        easing.bezierCurve: Theme.easing.exit
                    }
                    NumberAnimation {
                        target: threadRow
                        property: "fold"
                        to: 0
                        duration: Theme.duration.base * Theme.motionScale
                        easing.type: Easing.BezierSpline
                        easing.bezierCurve: Theme.easing.standard
                    }
                }
                // A filter turned off: the rows that come back fade in in their places.
                ListView.onAdd: if (root.filterMotion) enter.restart()
                NumberAnimation {
                    id: enter
                    target: threadRow
                    property: "opacity"
                    from: 0
                    to: 1
                    duration: Theme.fade(Theme.duration.base)
                    easing.type: Easing.BezierSpline
                    easing.bezierCurve: Theme.easing.standard
                }
                // Where the view placed the row, for the moves that follow. A row placed where it
                // was made (the first row, at 0) has no change to note it: it is noted after.
                property real placedY: NaN
                function notePlace() { if (isNaN(placedY)) placedY = y }
                // rowMotion: where the row was before the change. The view can place a row more
                // than once while it lays the change out; the row slides once, from there to
                // where the layout leaves it.
                property real movedFrom: NaN
                function flip() {
                    const dy = movedFrom - y
                    movedFrom = NaN
                    if (dy !== 0) slideFrom(dy)
                }
                // A filter turned on: the rows that stay slide up into place. The view has put
                // them there; the shift only draws them from where they were.
                onYChanged: {
                    if (root.filterMotion && y < placedY) {
                        shift.y += placedY - y
                        slide.restart()
                    } else if (root.rowMotion && !isNaN(placedY) && isNaN(movedFrom)) {
                        movedFrom = placedY
                        Qt.callLater(flip)
                        root.rowsMoved()
                    }
                    placedY = y
                }
                transform: Translate { id: shift }
                NumberAnimation {
                    id: slide
                    target: shift
                    property: "y"
                    to: 0
                    duration: Theme.duration.base * Theme.motionScale
                    easing.type: Easing.BezierSpline
                    easing.bezierCurve: Theme.easing.standard
                }
                TapHandler {
                    acceptedButtons: Qt.RightButton
                    onTapped: point => {
                        if (threadRow.model.threadId !== undefined)
                            root.threadMenuRequested(threadRow.model.threadId, threadRow, point.position.x, point.position.y, false)
                    }
                }
                // A click selects the row and moves the keyboard focus to the list (out of search).
                // Ctrl click toggles one row; Shift click checks a range from the anchor.
                onClicked: {
                    // A click on the list while a row is aside closes it, and does nothing else.
                    if (rowSwipe.busy) {
                        rowSwipe.close()
                        return
                    }
                    if (!root.plainRows && pressInCheck && !(clickModifiers & (Qt.ControlModifier | Qt.ShiftModifier))) {
                        if (!checkDrag.dragged) root.toggleRequested(index)
                        ListView.view.forceActiveFocus()
                        return
                    }
                    if (!root.plainRows && clickModifiers & (Qt.ControlModifier | Qt.ShiftModifier)) {
                        if (clickModifiers & Qt.ShiftModifier) root.rangeRequested(ListView.view.currentIndex, index)
                        else root.toggleRequested(index)
                        ListView.view.forceActiveFocus()
                        return
                    }
                    if (root.plainRows) {
                        if (root.secondClick(threadRow)) return
                        ListView.view.currentIndex = index
                        ListView.view.forceActiveFocus()
                        root.rowActivated(index)
                        return
                    }
                    if (root.secondClick(threadRow)) return
                    const previousIndex = ListView.view.currentIndex
                    ListView.view.currentIndex = index
                    ListView.view.forceActiveFocus()
                    root.threadOpened(index, previousIndex)
                }
            }
        }

        Separator { id: footLine }

        // .hb-listpane__foot: space-between, padding 8px 12px.
        RowLayout {
            Layout.fillWidth: true
            Layout.fillHeight: false
            Layout.margins: 12
            Layout.topMargin: 8
            Layout.bottomMargin: 8
            spacing: 12
            // .hb-listpane__footstart: the icon and the text, gap 6px.
            RowLayout {
                id: footStart
                Layout.alignment: Qt.AlignTop
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                Layout.maximumWidth: implicitWidth
                spacing: 6
                Icon {
                    Layout.alignment: Qt.AlignTop
                    Layout.topMargin: 1
                    visible: root.footerIcon !== ""
                    name: root.footerIcon || "alert"
                    size: 14
                    color: activity.textColor
                }
                SyncActivity {
                    id: activity
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    Layout.maximumWidth: implicitWidth
                    activities: root.syncActivities
                    textColor: root.footerTone === "warning" ? Theme.warning : root.footerTone === "danger" ? Theme.danger : Theme.fgSubtle
                    text: root.footerStart
                    Accessible.description: root.footerTip
                }
                HoverHandler { id: footHover; enabled: root.footerTip !== "" }
                Tooltip {
                    delay: TooltipState.open > 0 ? 0 : Theme.timing.delayTooltip
                    visible: root.footerTip !== "" && footHover.hovered
                    text: root.footerTip
                    y: -height - Theme.space2
                }
            }
            Item { Layout.fillWidth: true }
            Label {
                id: footEnd
                Layout.alignment: Qt.AlignTop
                style: Theme.text.caption
                color: Theme.fgSubtle
                font.features: { "tnum": 1 }
                text: root.footerEnd
            }
        }
    }
}
