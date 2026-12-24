import QtQuick
import QtQuick.Layouts
import Hyperbox.Ui

// The end of a thread list (Hyperbox UI ListEnd README, old-mail.md O2–O10): the
// skeleton rows while older mail loads, or a line that says why no more rows come.
// ListEnd { state: "error"; onRetryClicked: … }
// The skeleton rows and the line crossfade over duration-base; the height changes only by the
// difference.
ColumnLayout {
    id: root

    // loading | end | offline | error | busy | signin; "" shows nothing.
    property string state: ""
    // The list's name for the end line ("Inbox"); empty in the Unified Inbox ("No older mail.").
    property string mailbox
    // The account that stopped, in a list of several ("Older Work mail did not load.").
    property string account
    // The account to sign in to (signin), and who asked to wait (busy: "Gmail").
    property string signInAccount
    property string provider: "Gmail"
    // busy: when the older mail loads by itself (Unix ms).
    property real retryAt: 0
    property string density: "compact"
    property bool wide: false
    signal retryClicked()
    signal signInClicked()

    readonly property bool loading: state === "loading"
    readonly property string older: account ? qsTr("Older %1 mail").arg(account) : qsTr("Older mail")
    readonly property var line: ({
        end: ["", mailbox ? qsTr("No older mail in %1.").arg(mailbox) : qsTr("No older mail."), ""],
        offline: ["wifi-off", qsTr("%1 is on the server. Connect to the internet to load it.").arg(older), ""],
        error: ["alert", qsTr("%1 did not load.").arg(older), qsTr("Try again")],
        busy: ["clock", qsTr("%1 asked Hyperbox to wait. %2 loads at %3.").arg(provider).arg(older)
            .arg(new Date(retryAt).toLocaleTimeString(Format.locale, Locale.ShortFormat)), ""],
        signin: ["alert", qsTr("Sign in to %1 to load older mail.").arg(signInAccount), qsTr("Sign in")]
    })[state] ?? null
    // The last line shown, so it can fade out after the state moves on.
    property var shownLine: null
    onLineChanged: if (line) shownLine = line

    spacing: 0

    // The skeleton rows: 3, in the list's density, after delay-skeleton (each load waits its own
    // delay). The rows that arrive take their place. Made at the first load, off the GUI thread's
    // frame (they wait the delay anyway), and kept: made again for each page, they took ~100 ms
    // of the GUI thread at every page of older mail while the list scrolled.
    property bool skeletonMade: false
    onLoadingChanged: if (loading) skeletonMade = true
    Component.onCompleted: if (loading) skeletonMade = true
    Loader {
        objectName: "listEndSkeleton"
        Layout.fillWidth: true
        readonly property bool shown: item !== null && item.visible
        Layout.topMargin: shown ? 1 : 0 // the list's row spacing
        Layout.preferredHeight: shown ? item.implicitHeight : 0
        active: root.skeletonMade
        asynchronous: true
        sourceComponent: ThreadRowSkeleton {
            active: root.loading
            rows: 3
            density: root.density
            wide: root.wide
            Accessible.name: qsTr("Loading older mail")
        }
    }

    // .hb-listend: padding 14px 16px, centered 12/16; problem lines fg-muted with a 14 px icon.
    RowLayout {
        id: lineRow
        objectName: "listEndLine"
        readonly property bool shown: root.line !== null
        // Its own width, centered (a nested layout fills by default).
        Layout.fillWidth: false
        Layout.alignment: Qt.AlignHCenter
        Layout.topMargin: shown ? 14 : 0
        Layout.bottomMargin: shown ? 14 : 0
        Layout.preferredHeight: shown ? implicitHeight : 0
        spacing: 0
        opacity: shown ? 1 : 0
        Behavior on opacity { NumberAnimation { duration: Theme.fade(Theme.duration.base); easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.standard } }
        Accessible.role: Accessible.StatusBar
        Accessible.name: text.text

        Icon {
            Layout.alignment: Qt.AlignTop
            Layout.topMargin: 1
            Layout.rightMargin: 6
            visible: (root.shownLine?.[0] ?? "") !== ""
            name: root.shownLine?.[0] || "alert"
            size: 14
            color: Theme.fgMuted
        }
        BalancedLabel {
            id: text
            // The pane's width less the padding, the icon and the link. The link's own text, not
            // its `visible`: that turns false when the whole list hides (a compact page change),
            // and each change measures the text again.
            maximumWidth: Math.max(0, root.width - 32 - 20 - (link.text !== "" ? link.implicitWidth + 6 : 0))
            style: Theme.text.caption
            color: root.state === "end" ? Theme.fgSubtle : Theme.fgMuted
            maximumLineCount: 2
            font.features: { "tnum": 1 }
            text: root.shownLine?.[1] ?? ""
        }
        TextLink {
            id: link
            objectName: "listEndAction"
            Layout.alignment: Qt.AlignTop
            Layout.leftMargin: 6
            visible: text !== ""
            enabled: root.line !== null
            text: root.shownLine?.[2] ?? ""
            onClicked: root.state === "signin" ? root.signInClicked() : root.retryClicked()
        }
    }
}
