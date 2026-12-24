// env: HYPERBOX_DEMO_STATE=busy
import QtQuick
import QtTest
import Hyperbox
import Hyperbox.Ui
import "../../../ui/tests/support"

// Run by crates/app/tests/qml.rs. The demo's first sync gets Gmail's quota answer (wait
// 60 s): no banner (a server wait is not a failure, triage.md H8); the footer says the server asks
// to wait (not "Offline"), the list says no mail is here yet and the reader says why (artboard
// Offline; LoadingEmptyKit). When the wait ends the mail comes and the newest thread opens.
Item {
    id: test
    readonly property bool busy: driver.busy

    readonly property var list: shell.listPane

    function check(ok, what) {
        if (!ok) console.error("FAIL: " + what)
    }
    function button(item, text) {
        for (const c of item.children) {
            if (c.text === text && c.clicked !== undefined) return c
            const found = button(c, text)
            if (found) return found
        }
        return null
    }
    function emptyState() {
        const loader = list.listView.children.find(c => c.item && c.item.title !== undefined)
        return loader ? loader.item : null
    }
    TestEvent { id: events }

    Item {
        width: 1280
        height: 800
        AppShell { id: shell; anchors.fill: parent }
    }

    StepDriver {
        id: driver
        timeout: 3000
        steps: [
            { what: "the footer says the server asks to wait", until: () => /^Gmail asks us to wait\. Syncing goes on at \S+\.$/.test(test.list.footerStart),
              then: () => {
                  check(!shell.banner.visible, "no banner during a server wait")
                  check(test.list.footerTone === "", "a wait is no warning")
                  check(test.list.footerEnd === "0 threads", "the footer counts 0 threads, got " + test.list.footerEnd)
                  const empty = test.emptyState()
                  check(empty && empty.title === "No mail here yet" && empty.body === "Mail shows up here when Gmail answers.",
                      "the list says no mail is here yet")
                  check(!test.list.showsSkeleton, "no skeleton while nothing downloads")
                  const reader = Array.from(shell.pickPane.children).find(c => c.title !== undefined)
                  check(shell.pickPane.visible && !shell.readerPane.visible && reader.title === "Waiting for Gmail",
                      "the reader says it waits for Gmail")
                  // The wait ends (the demo's 60 s, shortened).
                  MailService.retry()
              } },
            { what: "the mail comes after the wait", until: () => shell.threads.threadCount === 16 && MailService.status === "Synced just now",
              then: () => {} },
            { what: "the newest thread opens", until: () => shell.thread !== null,
              then: () => check(!shell.pickPane.visible && shell.readerPane.visible, "the reader shows the thread") },
        ]
    }
}
