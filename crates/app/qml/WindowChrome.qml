import QtQuick
import Hyperbox

// The title bar's work, where the window's content runs in the system's title bar's place
// (Platform.contentUnderTitleBar): the room the macOS window buttons keep at the top of the app
// rail, and the top edge that moves the window and answers a double click. On Windows and Linux
// the app draws the window buttons (WindowButtons) at the top-right corner instead. Main
// puts it under the app, so it takes only the presses that no control takes. Where the desktop
// decorates the window, it does nothing.
Item {
    id: root

    // The window's content item: the controls under a press are found in it.
    required property Item content
    // The content runs under the title bar: Main sets the window's flags from it.
    property bool active: Platform.contentUnderTitleBar
    // The app draws the window buttons (Windows, Linux): Main shows WindowButtons while `active`.
    property bool appButtons: Platform.appWindowButtons
    // The system's window buttons' room at the top of the rail: their safe area. 0 where the
    // desktop draws the title bar, where the app draws the buttons, and in full screen, where
    // macOS hides them.
    readonly property real buttonsInset: active && !appButtons ? SafeArea.margins.top : 0

    // True when a control (a button, a field) is under the window point (x, y): its press stays
    // its own. Runs once per press, never per frame.
    function controlAt(x, y, item = content) {
        const kids = Array.from(item.children).filter(c => c.visible && c.opacity > 0 && c !== root)
        for (const child of kids.sort((a, b) => b.z - a.z)) {
            const inside = child.contains(child.mapFromItem(content, x, y))
            if (!inside && child.clip) continue
            if (inside && (child.clicked !== undefined || child.cursorPosition !== undefined)) return true
            if (controlAt(x, y, child)) return true
        }
        return false
    }

    // A double click on the top edge where no control is: the system's choice (Platform).
    function doubleClicked() {
        const window = root.Window.window
        const action = Platform.titleBarDoubleClick()
        if (action === "minimize") window.showMinimized()
        else if (action === "zoom") window.visibility === Window.Maximized ? window.showNormal() : window.showMaximized()
    }

    anchors.fill: parent
    // The native title text follows the window's new flags, once Main has set them.
    onActiveChanged: Qt.callLater(() => Platform.titleBarChanged())

    // The top edge, down to the end of the headers' first row.
    Item {
        anchors { left: parent.left; right: parent.right; top: parent.top }
        height: 50
        enabled: root.active

        // One handler for both: a TapHandler beside it never saw the presses (only the first
        // handler's passive grab did), so a double click did nothing.
        DragHandler {
            target: null
            // The last press on an empty part, for a double click: its time and place.
            property real pressedAt: 0
            property point pressedHere
            onActiveChanged: {
                const at = centroid.pressPosition
                if (active && !root.controlAt(at.x, at.y)) root.Window.window.startSystemMove()
            }
            onGrabChanged: (transition, point) => {
                if (transition !== PointerDevice.GrabPassive) return
                const at = point.scenePressPosition
                if (root.controlAt(at.x, at.y)) return
                const now = Date.now()
                const again = now - pressedAt <= Qt.styleHints.mouseDoubleClickInterval
                    && Math.abs(at.x - pressedHere.x) <= Qt.styleHints.mouseDoubleClickDistance
                    && Math.abs(at.y - pressedHere.y) <= Qt.styleHints.mouseDoubleClickDistance
                pressedAt = again ? 0 : now
                pressedHere = at
                if (again) root.doubleClicked()
            }
        }
        // A right click where no control is opens the window's menu on the release, as on a title
        // bar (Windows and Wayland; nothing elsewhere). A drag with the right button opens nothing.
        DragHandler {
            target: null
            acceptedButtons: Qt.RightButton
            onGrabChanged: (transition, point) => {
                if (transition !== PointerDevice.UngrabPassive || point.state !== EventPoint.Released) return
                const at = point.scenePressPosition
                const still = Math.abs(point.scenePosition.x - at.x) <= Qt.styleHints.startDragDistance
                    && Math.abs(point.scenePosition.y - at.y) <= Qt.styleHints.startDragDistance
                if (still && !root.controlAt(at.x, at.y)) Platform.showWindowMenu(point.scenePosition.x, point.scenePosition.y)
            }
        }
    }
}
