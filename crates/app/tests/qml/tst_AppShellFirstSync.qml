// env: HYPERBOX_DEMO_STATE=slow
import QtQuick
import Hyperbox
import Hyperbox.Ui
import "../../../ui/tests/support"

// Run by crates/app/tests/qml.rs. The first load: the demo's first sync answers after
// 1.5 s. The list shows skeleton rows after delay-skeleton and account progress in the footer, the reader says
// mail is on its way, then the rows replace the skeleton and the newest thread
// opens (artboards FirstSync, ImapFirstSync; LoadingEmptyKit).
Item {
    id: test
    readonly property bool busy: driver.busy

    readonly property var list: shell.listPane

    function check(ok, what) {
        if (!ok) console.error("FAIL: " + what)
    }

    Item {
        width: 1280
        height: 800
        AppShell { id: shell; anchors.fill: parent }
    }

    StepDriver {
        id: driver
        timeout: 4000
        steps: [
            { what: "skeleton rows show in a first load", until: () => test.list.showsSkeleton,
              then: () => {
                  check(shell.threads.threadCount === 0, "no thread yet")
                  check(test.list.syncActivities.some(a => a.name === "Gmail" && a.detail.length > 0), "footer names the working account and operation")
                  check(shell.banner.parent.height === 0, "no routine sync banner or empty strip below Search")
                  check(test.list.footerStart === "Syncing…", "the footer says Syncing…, got " + test.list.footerStart)
                  check(!shell.banner.visible, "no offline banner")
                  check(!test.list.listView.children.some(c => c.item && c.item.title !== undefined), "no empty state during the first load")
                  const pick = Array.from(shell.pickPane.children).find(c => c.title !== undefined)
                  check(shell.pickPane.visible && pick.title === "Pick a thread"
                      && pick.body === "Mail shows up in the list as it downloads, newest first.", "the reader says mail is on its way")
              } },
            { what: "the rows replace the skeleton", until: () => shell.threads.threadCount > 0 && !test.list.showsSkeleton && test.list.listView.contentItem.opacity === 1 },
            { what: "the newest thread opens after the sync", until: () => shell.thread !== null && MailService.status === "Synced just now",
              then: () => {
                  check(!test.list.syncActivities.length, "idle footer has no spinner or activity")
                  check(!shell.pickPane.visible, "the reader shows the thread")
              } },
        ]
    }
}
