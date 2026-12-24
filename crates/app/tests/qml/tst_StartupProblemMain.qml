// env: HYPERBOX_DATA_DIR=.
// env: QML_XHR_ALLOW_FILE_WRITE=1
// env: QML_XHR_ALLOW_FILE_READ=1
// env: RUST_LOG=error,hyperbox::service=off
import QtCore
import QtQuick
import QtTest
import Hyperbox
import "../../../ui/tests/support"

// Run by crates/app/tests/qml.rs. A mail store that does not open shows why, never a blank
// window: the app starts on a real store folder (the test's own TMPDIR, offline) whose
// mail.sqlite is not a database (the service logs that error: off here). Main shows the problem screen; Try again opens the same file
// again and comes back to the screen. The file stays as it was.
Item {
    id: test
    readonly property bool busy: driver.busy
    readonly property url store: StandardPaths.writableLocation(StandardPaths.TempLocation) + "/mail.sqlite"
    readonly property string junk: "This is not a database. Hyperbox must not open it, and must not change it.\n"
    readonly property var main: mainWindow.item
    property bool written: false
    property string readBack: ""
    // Startup's problem empties when a retry starts and is set again when it fails.
    property int problemChanges: 0
    property int beforeRetry: 0
    Connections {
        // Not before the write: the first touch of Startup opens the store.
        target: test.written ? Startup : null
        function onProblemChanged() { test.problemChanges++ }
    }

    function check(ok, what) { if (!ok) console.error("FAIL: " + what) }
    function findBy(item, match) {
        for (const c of item.children) {
            if (match(c)) return c
            const found = findBy(c, match)
            if (found) return found
        }
        return null
    }
    function screen() {
        return main ? findBy(main.contentItem, c => c.objectName === "startupProblem")?.item ?? null : null
    }
    function click(item) {
        check(item !== null && item.visible && item.enabled, "clickable: " + (item ? item.text : "null"))
        if (item) events.mouseClick(item, item.width / 2, item.height / 2, Qt.LeftButton, Qt.NoModifier, -1)
    }
    // Asynchronous: a synchronous PUT to a file left it empty (Qt 6.12).
    function request(method, body, done) {
        const xhr = new XMLHttpRequest()
        xhr.onreadystatechange = () => { if (xhr.readyState === XMLHttpRequest.DONE) done(xhr) }
        xhr.open(method, store)
        xhr.send(body)
    }

    // The damaged file is in place before Main touches Startup: its first touch opens the store.
    Component.onCompleted: request("PUT", junk, () => {
        test.written = true
        mainWindow.active = true
    })

    TestEvent { id: events }
    Loader { id: mainWindow; active: false; source: "qrc:/qt/qml/Hyperbox/qml/Main.qml" }

    StepDriver {
        id: driver
        windows: [test.main]
        timeout: 15000
        steps: [
            { what: "the window says why the store did not open",
              until: () => test.written && test.main?.visible && Startup.problem !== "" && !!test.screen(),
              then: () => {
                  const screen = test.screen()
                  check(Startup.problem === "corrupt", "the problem is corrupt: " + Startup.problem)
                  check(screen.card.title === "The mail store is damaged", "the title: " + screen.card.title)
                  check(screen.file.endsWith("/mail.sqlite"), "the file shows: " + screen.file)
                  check(!test.main.mailOpen, "no mail opened")
                  test.beforeRetry = test.problemChanges
                  test.click(screen.retryButton())
              } },
            { what: "Try again opens the store again, and the screen comes back",
              until: () => test.problemChanges >= test.beforeRetry + 2 && !test.main.startupRetrying
                  && Startup.problem === "corrupt" && !!test.screen(),
              then: () => {
                  check(test.screen().card.title === "The mail store is damaged", "the words after the retry")
                  test.request("GET", null, xhr => test.readBack = xhr.responseText)
              } },
            { what: "the file is as it was", until: () => test.readBack !== "",
              then: () => check(test.readBack === test.junk, "the damaged file changed: " + test.readBack) }
        ]
    }
}
