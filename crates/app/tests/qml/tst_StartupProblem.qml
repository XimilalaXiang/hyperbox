import QtQuick
import QtTest
import Hyperbox
import Hyperbox.Ui
import "../../../ui/tests/support"

// Run by crates/app/tests/qml.rs. Each kind of store problem (Startup.problem) shows its own words
// and the file, and the real buttons work: Try again asks Startup once and waits with a spinner,
// Open the data folder opens the folder, Copy details puts the problem, the file and the error on
// the clipboard.
Item {
    id: test
    width: 1280
    height: 800
    readonly property bool busy: driver.busy

    readonly property var expected: ({
        corrupt: { title: "The mail store is damaged", text: "Hyperbox could not read the mail store", tone: "danger" },
        tooNew: { title: "A newer Hyperbox made this mail store", text: "Install the newer version", tone: "danger" },
        migrationFailed: { title: "Hyperbox could not update the mail store", text: "the update stopped", tone: "danger" },
        locked: { title: "Another program is using the mail store", text: "another program holds a lock", tone: "warning" },
        other: { title: "Hyperbox could not open the mail store", text: "free space", tone: "danger" }
    })
    property int retries: 0
    property var opened: []
    property string copied: ""

    function check(ok, what) { if (!ok) console.error("FAIL: " + what) }
    function click(item) {
        check(item !== null && item.visible && item.enabled, "clickable: " + (item ? item.text : "null"))
        if (item) events.mouseClick(item, item.width / 2, item.height / 2, Qt.LeftButton, Qt.NoModifier, -1)
    }
    function show(kind) {
        retries = 0
        opened = []
        copied = ""
        screen.busy = false
        screen.file = "/home/example/.local/share/hyperbox/" + kind + "/mail.sqlite"
        screen.folder = "file:///home/example/.local/share/hyperbox/" + kind
        screen.detail = "the " + kind + " error"
        screen.problem = kind
    }
    // The steps for one kind: its words, then each button.
    function stepsFor(kind) {
        const want = expected[kind]
        return [
            { what: kind + ": the words and the file", then: () => show(kind) },
            { what: kind + ": shown", until: () => screen.card.title === want.title, then: () => {
                check(screen.card.text.includes(want.text), kind + ": the text says " + want.text + ": " + screen.card.text)
                check(screen.card.tone === want.tone, kind + ": the tone is " + want.tone)
                check(screen.card.facts[0].value === screen.file, kind + ": the file shows")
                check(!screen.card.text.includes("'"), kind + ": no contractions")
                click(screen.retryButton())
            } },
            { what: kind + ": Try again asks Startup", until: () => test.retries === 1, then: () => {
                // Startup empties its problem while the retry runs: the words stay, with a spinner.
                screen.problem = ""
                screen.busy = true
            } },
            { what: kind + ": the retry waits", until: () => screen.retryButton().loading, then: () => {
                check(screen.card.title === want.title, kind + ": the words stay while the retry runs")
                click(screen.retryButton())
            } },
            { what: kind + ": the retry answers", then: () => {
                check(test.retries === 1, kind + ": a second click during the retry asked again")
                screen.problem = kind
                screen.busy = false
                click(screen.folderButton())
            } },
            { what: kind + ": the data folder opens", until: () => test.opened.length === 1, then: () => {
                check(String(test.opened[0]) === "file:///home/example/.local/share/hyperbox/" + kind, kind + ": the folder: " + test.opened[0])
                click(screen.copyButton())
            } },
            { what: kind + ": the details are copied", until: () => test.copied !== "", then: () => {
                check(test.copied.includes("Problem: " + kind), kind + ": the details name the problem")
                check(test.copied.includes("File: " + screen.file), kind + ": the details name the file")
                check(test.copied.includes("Error: the " + kind + " error"), kind + ": the details hold the error")
                check(screen.copied, kind + ": the screen says the details are copied")
            } }
        ]
    }

    TestEvent { id: events }

    StartupProblem {
        id: screen
        anchors.fill: parent
        openFolder: url => test.opened = test.opened.concat([url])
        copyText: text => test.copied = text
        onRetryRequested: test.retries++
    }

    StepDriver {
        id: driver
        steps: [
            { what: "Try again has the keys", until: () => screen.retryButton()?.activeFocus ?? false },
            ...["corrupt", "tooNew", "migrationFailed", "locked", "other"].reduce((all, kind) => all.concat(test.stepsFor(kind)), []),
            { what: "an unknown kind shows the general words", then: () => test.show("someday") },
            { what: "the general words", until: () => screen.card.title === test.expected.other.title }
        ]
    }
}
