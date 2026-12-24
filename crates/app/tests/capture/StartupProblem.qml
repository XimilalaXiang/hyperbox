import QtQuick
import Hyperbox

// Capture driver for the screen that shows why the mail store did not open (Startup.problem), one
// kind at a time: the kind is the first word of the picture's file name ("tooNew-dark.png"); any
// other name shows "corrupt". Example paths only.
//   hb.py capture crates/app/tests/capture/StartupProblem.qml /tmp/p/tooNew-dark.png 1280 800 dark
Item {
    id: test
    width: 1280
    height: 800
    readonly property string named: (Qt.application.arguments.filter(a => !a.startsWith("-"))[2] ?? "")
        .split("/").pop().split(/[-.]/)[0]
    readonly property string kind: ["corrupt", "tooNew", "migrationFailed", "locked", "other"].includes(named) ? named : "corrupt"

    StartupProblem {
        anchors.fill: parent
        problem: test.kind
        file: test.kind === "locked" || test.kind === "other" ? "/home/example/.local/share/hyperbox"
            : "/home/example/.local/share/hyperbox/mail.sqlite"
        folder: "file:///home/example/.local/share/hyperbox"
        detail: "example error"
    }
}
