import QtQuick
import Hyperbox
import "../../../ui/tests/support"

// Run by crates/app/tests/qml.rs. A thread's own window keeps Hyperbox open when the main window
// closes, as a compose window does, and stays whole; "All mail from …" there shows the main window
// again. Closing the last window quits.
Item {
    id: test
    readonly property bool busy: driver.busy
    property var shell
    property real thread: -1
    property bool quitAsked: false
    readonly property var main: mainWindow.item
    readonly property var win: shell?.readerWindows[0] ?? null

    Loader { id: mainWindow; source: "qrc:/qt/qml/Hyperbox/qml/Main.qml" }

    function shellOf(item) {
        if (item.compose && item.listPane) return item
        for (const child of item.children) {
            const found = shellOf(child)
            if (found) return found
        }
        return null
    }
    function check(ok, what) { if (!ok) console.error("FAIL: " + what) }

    StepDriver {
        id: driver
        windows: [mainWindow.item].concat(test.shell?.readerWindows ?? [])
        steps: [
            { what: "a thread is open", until: () => main?.visible && (test.shell = test.shellOf(main.contentItem))?.thread, then: () => {
                check(!main.runsInBackground(), "the test runs with no tray and no background permission")
                test.thread = shell.currentThread
                shell.openThreadWindow(test.thread)
            } },
            { what: "its window opens", until: () => win?.pane.thread && win.actions.current, then: () => main.close() },
            { what: "the main window hides and the thread's window stays", until: () => !main.visible, then: () => {
                check(win.visible && win.pane.reader.shown === test.thread && !shell.compose.quitting, "Hyperbox stays open")
                win.actions.runCurrent("fromSender")
            } },
            { what: "the main window shows the sender's mail", until: () => main.visible && shell.threads.searching && shell.query.startsWith("from:"),
              then: () => main.close() },
            { what: "the main window hides again", until: () => !main.visible, then: () => {
                main.quitApp = () => { test.quitAsked = true }
                win.close()
            } },
            // The last step quits the app; the driver ends the test on that quit.
            { what: "closing the last window quits", until: () => test.quitAsked, then: () => {
                check(shell.compose.quitting && shell.readerWindows.length === 0, "the quit flow ran")
                Qt.quit()
            } },
        ]
    }
}
