// motion: a hidden window runs no animation (the idle CPU bug); it needs motion on to see one run
// serial
import QtQuick
import Hyperbox.Ui
import "support"

// Each endless loop of the kit stops while its window is hidden (the app in the tray), and runs
// again when the window shows. An item's `visible` stays true in a hidden window: a sync spinner
// there woke the GUI thread at the display's refresh rate, with nothing to draw.
Item {
    id: test
    readonly property bool busy: driver.busy

    Window {
        id: win
        width: 400
        height: 400
        visible: true
        Column {
            spacing: 8
            Spinner { }
            Skeleton { width: 280; delay: 0 }
            ProgressLine { width: 280 }
            ThreadRowSkeleton { width: 280 }
            SendEdge { width: 280; height: 40; mode: "sending" }
        }
    }
    readonly property var parts: win.contentItem.children[0].children

    // Every endless animation under an item (or the group it is in: a group runs its parts, and
    // only the group is `running`), through each object's data: an animator runs on the render
    // thread and dirties no item.
    function endless(animation) {
        if (animation.loops < 0) return true
        const inner = animation.animations ?? []
        for (let i = 0; i < inner.length; i++) if (endless(inner[i])) return true
        return false
    }
    function loops(item) {
        const found = []
        for (let i = 0; i < item.data.length; i++) {
            const part = item.data[i]
            if (part instanceof Animation && endless(part)) found.push(part)
            else if (part instanceof Item) found.push(...loops(part))
        }
        return found
    }
    // The parts with a loop that runs.
    function moving() {
        const found = []
        for (let i = 0; i < parts.length; i++)
            if (loops(parts[i]).some(a => a.running)) found.push(parts[i])
        return found
    }

    StepDriver {
        id: driver
        windows: [win]
        steps: [
            { what: "motion on", then: () => Theme.motionScale = 1 },
            { what: "shown: each loop runs", layout: false, until: () => test.moving().length === test.parts.length,
              then: () => win.visible = false },
            { what: "hidden: no loop runs", layout: false, until: () => test.moving().length === 0,
              then: () => win.visible = true },
            { what: "shown again: each loop runs", layout: false, until: () => test.moving().length === test.parts.length },
        ]
    }
}
