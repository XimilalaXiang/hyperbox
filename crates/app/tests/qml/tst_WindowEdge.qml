import QtQuick
import QtTest
import Hyperbox
import "../../../ui/tests/support"

// Run by crates/app/tests/qml.rs. The window's frame where the app draws it (Linux, title bar
// hidden): its edges and corners take the press with the right cursor and leave the rest of the
// window alone, a window that fills the screen has none, and the round corners are see-through.
// The resize itself and the shadow are the desktop's (`cpp/window_chrome_linux.cpp`), checked on
// one.
Item {
    id: test
    readonly property bool busy: driver.busy

    Window {
        id: win
        width: 400
        height: 300
        visible: true
        color: "transparent"
        Rectangle {
            anchors.fill: parent
            color: "white"
            MouseArea { id: content; anchors.fill: parent; property int presses: 0; onPressed: presses++ }
        }
        WindowEdge { id: edge; window: win; active: true; radius: 12 }
    }

    function check(ok, what) {
        if (!ok) console.error("FAIL: " + what)
    }
    // The grip a press at the window point (x, y) reaches: the last shown one drawn there.
    function gripAt(x, y, item = edge) {
        if (!item.visible) return null
        for (const child of Array.from(item.children).reverse()) {
            const found = gripAt(x, y, child)
            if (found) return found
        }
        return item.edges !== undefined && item.contains(item.mapFromItem(null, x, y)) ? item : null
    }
    TestEvent { id: events }
    TestResult { id: grabber }
    // How much shows at the four corners, then on an edge and inside a corner.
    function alphas() {
        const image = grabber.grabImage(win.contentItem)
        return [[1, 1], [398, 1], [1, 298], [398, 298], [200, 1], [14, 14]].map(([x, y]) => image.alpha(x, y))
    }

    StepDriver {
        id: driver
        windows: [win]
        steps: [
            { what: "the window shows", until: () => win.visible && edge.width === 400, then: () => {
                const T = Qt.TopEdge, B = Qt.BottomEdge, L = Qt.LeftEdge, R = Qt.RightEdge
                for (const [x, y, edges, cursor] of [
                    [200, 2, T, Qt.SizeVerCursor], [200, 298, B, Qt.SizeVerCursor],
                    [2, 150, L, Qt.SizeHorCursor], [398, 150, R, Qt.SizeHorCursor],
                    [2, 2, T | L, Qt.SizeFDiagCursor], [398, 298, B | R, Qt.SizeFDiagCursor],
                    [398, 2, T | R, Qt.SizeBDiagCursor], [2, 298, B | L, Qt.SizeBDiagCursor],
                    [10, 2, T | L, Qt.SizeFDiagCursor], [398, 10, T | R, Qt.SizeBDiagCursor],
                ]) {
                    const grip = test.gripAt(x, y)
                    test.check(grip?.edges === edges && grip.cursorShape === cursor, `the edge at ${x},${y} resizes: ${grip?.edges}`)
                }
                test.check(test.gripAt(200, 8) === null && test.gripAt(10, 10) === null, "the window inside the edges is the app's")
                events.mousePress(win.contentItem, 10, 10, Qt.LeftButton, Qt.NoModifier, -1)
                events.mouseRelease(win.contentItem, 10, 10, Qt.LeftButton, Qt.NoModifier, -1)
                test.check(content.presses === 1, "a press beside an edge reaches the app")
                win.showMaximized()
            } },
            { what: "a maximized window has no edges", until: () => win.visibility === Window.Maximized, then: () => {
                test.check(test.gripAt(1, 150) === null, "no edge resizes a maximized window")
                win.showNormal()
            } },
            { what: "the app gives the frame back", until: () => win.visibility === Window.Windowed, then: () => {
                edge.active = false
                test.check(test.gripAt(2, 150) === null, "no edge while the desktop draws the frame")
                edge.active = true
                win.width = 400
                win.height = 300
            } },
            { what: "the window is back", until: () => edge.width === 400 && edge.height === 300, then: () => {
                const round = test.alphas()
                test.check(round.slice(0, 4).every(a => a === 0), "all four corners are see-through: " + round)
                test.check(round.slice(4).every(a => a === 255), "the rest stays: " + round)
                edge.radius = 0
                const square = test.alphas()
                test.check(square.every(a => a === 255), "square corners stay: " + square)
            } },
        ]
    }
}
