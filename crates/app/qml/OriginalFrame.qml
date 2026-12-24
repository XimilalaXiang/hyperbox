import QtCore
import QtQuick
import QtQuick.Dialogs
import QtQuick.Layouts
import Hyperbox
import Hyperbox.Ui

// The content of the View original window (artboards ViewOriginal*): a message as it was sent. Four
// tabs: Source (the text with the theme's code colors, find, folds), Parts, Authentication and
// Delivery path. The bytes come from the server when it opens, so it has a wait, an offline and a
// gone state.
FocusScope {
    id: root

    required property real messageId
    // The thread can go to Spam from here (a failed check): the account has a Spam folder, and the
    // thread is not in it.
    property bool canMarkSpam: false
    signal spamRequested()
    signal accountsRequested(real account)

    readonly property OriginalMessage message: original
    readonly property var head: original.headJson ? JSON.parse(original.headJson) : null
    readonly property var info: original.infoJson ? JSON.parse(original.infoJson) : null
    property string phase: original.state
    readonly property bool ready: phase === "ready" && info !== null
    readonly property bool narrow: width < 760
    property string tab: "source"
    property bool wrap: true
    // The find row under the tabs of a narrow window.
    property bool finding: false
    readonly property string subject: (head?.subject ?? "").trim() || qsTr("No subject")
    readonly property alias source: source
    readonly property alias lines: lines
    readonly property alias toast: toast
    readonly property alias previewer: previewer
    readonly property alias saveDialog: saveDialog
    readonly property bool popupOpen: previewer.visible || source.menu.visible
    readonly property SearchField findField: narrow ? narrowFind.field : wideFind.field

    readonly property string colors: JSON.stringify({
        name: String(Theme.codeName), attr: String(Theme.codeAttr), value: String(Theme.codeValue), mark: String(Theme.codeMark),
        dim: String(Theme.fgSubtle), found: String(Theme.highlight), onFound: String(Theme.fg),
        current: String(Theme.accentSolid), onCurrent: String(Theme.fgOnPrimary)
    })

    function find() {
        if (!ready) return
        tab = "source"
        if (narrow) finding = true
        findField.input.forceActiveFocus(Qt.ShortcutFocusReason)
        findField.input.selectAll()
    }
    function step(by) {
        if (!ready || lines.query === "") return find()
        tab = "source"
        lines.step(by)
        source.showMatch()
    }
    function closeFind() {
        lines.query = ""
        finding = false
        source.forceActiveFocus(Qt.OtherFocusReason)
    }
    function showInSource(at) {
        tab = "source"
        source.showRow(lines.rowAt(at))
        source.forceActiveFocus(Qt.OtherFocusReason)
    }
    function notify(text) { say({ message: text, tone: "error" }) }
    function say(options, action) {
        toast.perform = action ?? null
        toast.message = options.message
        toast.tone = options.tone ?? ""
        toast.action = options.action ?? ""
        toast.show()
    }
    function save(part) {
        if (!ready) return
        saveDialog.part = part
        const name = part < 0 ? head.file : files.safeName(info.parts[part].name || defaultName(info.parts[part]))
        saveDialog.selectedFile = saveDialog.currentFolder + "/" + encodeURIComponent(name)
        saveDialog.open()
    }
    function defaultName(p) {
        return { "text/plain": "message.txt", "text/html": "message.html", "text/calendar": "event.ics", "message/rfc822": "message.eml" }[p.mime]
            ?? "part." + p.mime.split("/").pop().replace(/[^a-z0-9]/g, "")
    }
    function copySource() { if (ready) original.copySource() }

    Component.onCompleted: original.open(messageId)

    OriginalMessage {
        id: original
        onCopied: root.say({ message: qsTr("Source copied") })
        onSaved: (name, file) => root.say({ message: qsTr("Saved %1").arg(name), action: qsTr("Show in folder") }, () => files.showInFolder(file))
        onSaveFailed: error => root.notify(error)
        onPrepared: (part, file) => previewer.show(part, file)
        onStateChanged: if (state === "ready") {
            lines.show(key, -1, false)
            source.forceActiveFocus(Qt.OtherFocusReason)
        }
    }
    SourceLines {
        id: lines
        colors: root.colors
        onSearched: if (query !== "") source.showMatch()
    }
    AttachmentFiles {
        id: files
        onLaunchFailed: (file, folder) => Qt.openUrlExternally(folder ? String(file).replace(/\/[^/]*$/, "") : file)
    }

    KeyAction { action: "original.find"; enabled: root.ready && !root.popupOpen; onActivated: root.find() }
    KeyAction { action: "original.findNext"; enabled: root.ready && !root.popupOpen; onActivated: root.step(1) }
    KeyAction { action: "original.findPrevious"; enabled: root.ready && !root.popupOpen; onActivated: root.step(-1) }
    KeyAction { action: "original.save"; enabled: root.ready && !root.popupOpen; onActivated: root.save(-1) }
    KeyAction { action: "original.copySource"; enabled: root.ready && !root.popupOpen; onActivated: root.copySource() }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        Rectangle {
            Layout.fillWidth: true
            implicitHeight: bar.implicitHeight
            color: Theme.surface
            ColumnLayout {
                id: bar
                anchors { left: parent.left; right: parent.right }
                spacing: 0
                RowLayout {
                    Layout.fillWidth: true
                    Layout.topMargin: 14
                    Layout.bottomMargin: 6
                    Layout.leftMargin: root.narrow ? 16 : 20
                    Layout.rightMargin: 16
                    spacing: 8
                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 0
                        Label { Layout.fillWidth: true; style: Theme.text.heading; elide: Text.ElideRight; text: root.head ? root.subject : ""; Accessible.role: Accessible.Heading }
                        Label {
                            Layout.fillWidth: true
                            style: Theme.text.caption
                            color: Theme.fgSubtle
                            elide: Text.ElideRight
                            text: !root.head ? "" : [qsTr("From %1").arg(root.head.from), root.head.date ? root.dateText(root.head.date) : ""].filter(Boolean).join(" · ")
                        }
                    }
                    Button { objectName: "copySource"; visible: !root.narrow; enabled: root.ready; variant: "ghost"; icon.name: "copy"; text: qsTr("Copy source"); kbd: Keymap.hint("original.copySource"); onClicked: root.copySource() }
                    Button { objectName: "saveEml"; visible: !root.narrow; enabled: root.ready; icon.name: "download"; text: qsTr("Save as .eml"); kbd: Keymap.hint("original.save"); onClicked: root.save(-1) }
                    IconButton { visible: root.narrow; enabled: root.ready; icon.name: "copy"; text: qsTr("Copy source"); kbd: Keymap.hint("original.copySource"); onClicked: root.copySource() }
                    IconButton { visible: root.narrow; enabled: root.ready; icon.name: "download"; text: qsTr("Save as .eml"); kbd: Keymap.hint("original.save"); onClicked: root.save(-1) }
                }
                RowLayout {
                    Layout.fillWidth: true
                    Layout.leftMargin: root.narrow ? 6 : 10
                    Layout.rightMargin: 16
                    Layout.minimumHeight: 42
                    spacing: 8
                    Tabs {
                        id: tabs
                        objectName: "originalTabs"
                        Layout.alignment: Qt.AlignBottom
                        label: qsTr("View original")
                        options: [{ value: "source", label: qsTr("Source") }, { value: "parts", label: qsTr("Parts") },
                                  { value: "checks", label: qsTr("Authentication"), error: root.info?.checks.verdict === "failed" },
                                  { value: "path", label: root.narrow ? qsTr("Delivery") : qsTr("Delivery path") }]
                        value: root.tab
                        onActivated: v => root.tab = v
                    }
                    Item { Layout.fillWidth: true }
                    FindBar { id: wideFind; visible: !root.narrow && root.ready && root.tab === "source"; Layout.maximumWidth: implicitWidth }
                    IconButton { visible: root.narrow && root.ready && root.tab === "source"; active: root.finding; icon.name: "search"; text: qsTr("Find in source"); kbd: Keymap.hint("original.find"); onClicked: root.finding ? root.closeFind() : root.find() }
                }
                FindBar {
                    id: narrowFind
                    visible: root.narrow && root.finding && root.ready && root.tab === "source"
                    fill: true
                    Layout.fillWidth: true
                    Layout.leftMargin: 16
                    Layout.rightMargin: 16
                    Layout.topMargin: 6
                    Layout.bottomMargin: 8
                }
                Separator {}
            }
        }

        Item {
            Layout.fillWidth: true
            Layout.fillHeight: true

            SourceView {
                id: source
                objectName: "originalSource"
                anchors.fill: parent
                visible: root.ready && root.tab === "source"
                lines: lines
                wrap: root.wrap
                narrow: root.narrow
                name: qsTr("The source of the message")
            }
            // A tab is made when it is first opened, and kept.
            Loader {
                id: parts
                objectName: "originalParts"
                anchors.fill: parent
                visible: root.ready && root.tab === "parts"
                property bool made: false
                onVisibleChanged: if (visible) made = true
                active: made && root.ready
                sourceComponent: OriginalParts {
                    message: original
                    parts: root.info?.parts ?? []
                    colors: root.colors
                    narrow: root.narrow
                    wrap: root.wrap
                    onWrapToggled: on => root.wrap = on
                    onSourceRequested: at => root.showInSource(at)
                    onPreviewRequested: part => original.prepare(part)
                    onSaveRequested: part => root.save(part)
                }
            }
            Loader {
                id: checks
                objectName: "originalChecks"
                anchors.fill: parent
                visible: root.ready && root.tab === "checks"
                property bool made: false
                onVisibleChanged: if (visible) made = true
                active: made && root.ready
                sourceComponent: OriginalChecks {
                    checks: root.info?.checks ?? ({ verdict: "none" })
                    canMarkSpam: root.canMarkSpam
                    onSpamRequested: root.spamRequested()
                    onHeadersRequested: root.showInSource(0)
                }
            }
            Loader {
                id: path
                objectName: "originalPath"
                anchors.fill: parent
                visible: root.ready && root.tab === "path"
                property bool made: false
                onVisibleChanged: if (visible) made = true
                active: made && root.ready
                sourceComponent: OriginalPath {
                    path: root.info?.path ?? ({ nodes: [] })
                    checks: root.info?.checks ?? null
                    provider: root.head?.provider ?? ""
                    address: root.head?.address ?? ""
                    sender: (root.info?.checks.fromName ?? "").split(" ")[0]
                    onHeadersRequested: root.showInSource(0)
                }
            }

            Skeleton {
                objectName: "originalSkeleton"
                anchors { left: parent.left; right: parent.right; top: parent.top; margins: 20; topMargin: 16 }
                visible: pending
                pending: root.phase === "loading"
                spacing: 12
                lines: [28, 62, 54, 58, 40, 24, 66, 60, 48, 30, 34, 30, 44, 38, 40]
                label: qsTr("Downloading the original")
            }
            EmptyState {
                objectName: "originalProblem"
                anchors.centerIn: parent
                width: Math.min(parent.width, implicitWidth)
                readonly property string provider: root.head?.provider || qsTr("the server")
                readonly property var problem: ({
                    offline: { icon: "wifi-off", title: qsTr("You are offline"), button: qsTr("Try again"),
                               body: qsTr("Hyperbox downloads the original from %1 when you open it. Connect to the internet, then try again.").arg(provider) },
                    auth: { icon: "lock", title: qsTr("Sign in again"), button: qsTr("Open account settings"),
                            body: qsTr("This account needs a new sign-in before Hyperbox can download the original.") },
                    gone: { icon: "alert", title: root.head?.provider ? qsTr("%1 no longer has this message").arg(provider) : qsTr("The server no longer has this message"),
                            body: qsTr("It was deleted or moved on another device, so Hyperbox cannot show the original."), button: "" },
                    failed: { icon: "alert", title: qsTr("Hyperbox could not get the original"), button: qsTr("Try again"),
                              body: qsTr("The server did not answer as expected. Try again in a moment.") }
                })[root.phase] ?? null
                visible: problem !== null
                icon: problem?.icon ?? "alert"
                title: problem?.title ?? ""
                body: problem?.body ?? ""
                actions: problem?.button ? [{ label: problem.button }] : []
                onActionClicked: root.phase === "auth" ? root.accountsRequested(root.head.account) : original.open(root.messageId)
            }
        }

        Rectangle {
            visible: footText.text !== ""
            Layout.fillWidth: true
            implicitHeight: 36
            color: Theme.surface
            Separator { anchors { left: parent.left; right: parent.right; top: parent.top } }
            RowLayout {
                anchors { fill: parent; leftMargin: root.narrow ? 16 : 20; rightMargin: 16 }
                spacing: 16
                Label {
                    id: footText
                    Layout.fillWidth: true
                    style: Theme.text.caption
                    color: Theme.fgSubtle
                    elide: Text.ElideRight
                    font.features: { "tnum": 1 }
                    text: {
                        if (root.phase === "loading") return root.head?.size > 0 ? qsTr("Downloading the original · %1").arg(Format.size(root.head.size)) : qsTr("Downloading the original")
                        if (!root.ready) return ""
                        const files = root.info.parts.filter(p => !p.multipart)
                        switch (root.tab) {
                        case "source": return qsTr("%1 lines · %2").arg(Format.exactCount(root.info.lines)).arg(Format.size(root.info.bytes))
                        case "parts": return qsTr("%1 decoded").arg((files.length === 1 ? qsTr("1 part") : qsTr("%1 parts").arg(Format.exactCount(files.length))) + " · " + Format.size(files.reduce((sum, p) => sum + p.size, 0)))
                        case "checks": return root.info.checks.verdict === "none" ? "" : root.info.checks.server
                            ? qsTr("Checked by %1 when the message arrived").arg(root.info.checks.server) : qsTr("Checked by your server when the message arrived")
                        default: return root.info.path.nodes.length ? qsTr("Times are in your time zone") : ""
                        }
                    }
                }
                WrapSwitch { visible: root.ready && root.tab === "source"; on: root.wrap; onToggled: on => root.wrap = on }
                Button {
                    objectName: "headerInSource"
                    visible: root.ready && ["checks", "path"].includes(root.tab)
                    variant: "ghost"
                    size: "sm"
                    icon.name: "code"
                    text: qsTr("Show in source")
                    onClicked: root.showInSource((root.tab === "checks" ? root.info.checks.at : root.info.path.at) ?? 0)
                }
            }
        }
    }

    function dateText(seconds) {
        const date = new Date(seconds * 1000)
        return qsTr("%1 at %2").arg(date.toLocaleDateString(Format.locale, Locale.LongFormat)).arg(date.toLocaleTimeString(Format.locale, Locale.ShortFormat))
    }

    // The find field, its count and its steps.
    component FindBar: RowLayout {
        id: findBar
        property bool fill: false
        readonly property alias field: field
        spacing: 2
        SearchField {
            id: field
            Layout.preferredWidth: 240
            Layout.fillWidth: findBar.fill
            Layout.preferredHeight: 30
            placeholderText: qsTr("Find in source")
            kbd: Keymap.hint("original.find")
            clearable: true
            onTextChanged: if (visible && lines.query !== text) lines.query = text
            onCleared: root.closeFind()
            keyFilter: event => {
                if (event.key === Qt.Key_Escape && !hasQuery) { root.closeFind(); return true }
                if (event.key !== Qt.Key_Return && event.key !== Qt.Key_Enter) return false
                root.step(event.modifiers & Qt.ShiftModifier ? -1 : 1)
                return true
            }
            Binding on text { value: lines.query; restoreMode: Binding.RestoreNone }
        }
        Label {
            visible: lines.query !== ""
            Layout.leftMargin: 6
            Layout.rightMargin: 6
            style: Theme.text.caption
            color: Theme.fgMuted
            font.features: { "tnum": 1 }
            text: lines.matches ? qsTr("%1 of %2").arg(Format.exactCount(lines.current)).arg(Format.exactCount(lines.matches)) : qsTr("No matches")
            Accessible.role: Accessible.StaticText
            Accessible.name: text
        }
        IconButton { visible: lines.query !== ""; enabled: lines.matches > 0; size: "sm"; icon.name: "chevron-down"; iconRotation: 180; text: qsTr("Previous match"); kbd: Keymap.hint("original.findPrevious"); onClicked: root.step(-1) }
        IconButton { visible: lines.query !== ""; enabled: lines.matches > 0; size: "sm"; icon.name: "chevron-down"; text: qsTr("Next match"); kbd: Keymap.hint("original.findNext"); onClicked: root.step(1) }
    }

    FileDialog {
        id: saveDialog
        property int part: -1
        fileMode: FileDialog.SaveFile
        currentFolder: StandardPaths.writableLocation(StandardPaths.DownloadLocation)
        onAccepted: part < 0 ? original.save(selectedFile) : original.savePart(part, selectedFile)
    }
    DraftAttachmentPreview {
        id: previewer
        // The part is in a private file already (OriginalMessage.prepare): its local copy.
        function show(part, file) {
            const p = root.info?.parts[part]
            if (!p) return
            if (String(file) === "") return root.notify(qsTr("Hyperbox could not open this part"))
            const item = { draftId: "original", fileId: String(part), name: p.name || root.defaultName(p), mimeType: p.mime, size: p.size }
            localCopies = { [key(item)]: { path: Format.filePath(file), url: file } }
            showFiles([item], 0, null)
        }
        onNotification: (message, error) => root.say({ message, tone: error ? "error" : "" })
    }
    Toast {
        id: toast
        property var perform: null
        onActionClicked: perform?.()
    }
}
