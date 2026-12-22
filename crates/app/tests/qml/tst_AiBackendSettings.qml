import QtCore
import QtQuick
import QtTest
import Hyperbox
import Hyperbox.Ui
import "../../../ui/tests/support"

// Run by crates/app/tests/qml.rs. Settings › AI › AI in Hyperbox on the real window in the demo,
// each control clicked as a person does, with fake backends only (AiBackends.searchPath is a folder of
// fake `claude` and `codex` scripts, so a real backend is never found or started). Off at start and
// no look at app start; the switch turns it on and the look shows "Looking for AI tools…"; Claude
// Code is signed in and chosen, Codex is not signed in; choosing Codex shows how to sign in and
// its models; a model is stored, and another backend goes back to its default. "Advanced" takes a
// command for the tool: saved on Enter, checked, and wrong in three ways. With no backend on the
// computer: "No AI tool on this computer" and "How to install" opens the install page.
Item {
    id: test
    readonly property bool busy: driver.busy
    onBusyChanged: if (!busy) app.close()
    BookingHarness { id: app }
    TestEvent { id: input }
    function check(ok, what) { app.check(ok, what) }
    function pages() { return app.find(i => i.aiAgents !== undefined && i.openUrl !== undefined) }
    function folder(name) { return String(Qt.resolvedUrl("fake-ai/" + name)).replace(/^file:\/\//, "") }
    function text(t) { return !!app.find(i => i.text === t) }
    function option(select, label) { return app.findIn(select.list.contentItem, i => i.text === label) }
    // As the page shows a path: the home folder is `~`.
    function typed(name) {
        const home = String(StandardPaths.writableLocation(StandardPaths.HomeLocation)).replace(/^file:\/\//, "")
        const path = folder(name)
        return path.startsWith(home + "/") ? "~" + path.slice(home.length) : path
    }
    function status() { return app.named("aiCommandStatus")?.text ?? "" }
    function type(text) {
        const field = app.named("aiCommandField")
        field.input.forceActiveFocus()
        field.input.selectAll()
        if (text === "") app.key(Qt.Key_Backspace)
        else for (const c of text) input.keyClickChar(c, Qt.NoModifier, -1)
    }
    property string opened

    StepDriver {
        id: driver
        windows: app.main ? [app.main] : []
        timeout: 10000
        steps: [
            { what: "the app is up", until: () => !!app.main && !!app.shell(),
              then: () => {
                  check(!AiBackends.looking && !AiBackends.looked, "no look at app start")
                  AiBackends.searchPath = test.folder("mixed")
                  app.main.openSettingsSection(qsTr("AI"))
              } },
            { what: "AI in Hyperbox is off", until: () => !!app.named("useAiSwitch") && app.settled(app.named("useAiSwitch")),
              then: () => {
                  pages().openUrl = url => test.opened = url
                  check(!pages().ai.enabled && !app.named("useAiSwitch").checked, "off by default")
                  check(text(qsTr("Off: Hyperbox sends nothing to an AI tool.")), "the off line")
                  check(!app.named("aiBackendRow") && !app.named("aiMissingRow"), "no backend rows while off")
                  check(!AiBackends.looking && !AiBackends.looked, "no look while off")
                  app.click(app.named("useAiSwitch"))
              } },
            { what: "it looks for the tools", until: () => !!app.named("aiLooking"),
              then: () => {
                  check(pages().ai.enabled, "the choice is stored")
                  check(AiBackends.looking, "a look runs")
                  check(!app.named("aiBackendSelect") && !app.named("aiModelSelect"), "no choice before the look")
              } },
            { what: "the backends are found", until: () => !!app.named("aiBackendSelect") && app.settled(app.named("aiBackendSelect")),
              then: () => {
                  const backend = app.named("aiBackendSelect")
                  check(backend.value === "claude", "the signed-in backend shows: " + backend.value)
                  check(backend.items.map(o => o.hint).join(",") === "Signed in,Not signed in,Not found", "the hints: " + backend.items.map(o => o.hint))
                  check(app.named("aiBackendRow").description === qsTr("It uses your own sign-in. Hyperbox has no AI account of its own."), "the ready line")
                  const model = app.named("aiModelSelect")
                  check(model.value === "" && model.items[0].label === "Default" && model.items.length === 4, "Claude Code's models, Default first")
                  app.click(backend)
              } },
            { what: "the backend list opens", until: () => app.named("aiBackendSelect").list?.opened,
              then: () => app.click(option(app.named("aiBackendSelect"), "Codex")) },
            { what: "Codex is chosen", until: () => pages().ai.backend === "codex" && !app.named("aiBackendSelect").list.visible,
              then: () => {
                  check(app.named("aiBackendRow").description === qsTr("Codex is not signed in. Sign in to it in a terminal: codex login"), "how to sign in: " + app.named("aiBackendRow").description)
                  const model = app.named("aiModelSelect")
                  check(model.items.some(o => o.value === "gpt-5.5"), "Codex's models")
                  app.click(model)
              } },
            { what: "the model list opens", until: () => app.named("aiModelSelect").list?.opened,
              then: () => app.click(option(app.named("aiModelSelect"), "GPT-5.5")) },
            { what: "the model is stored", until: () => pages().ai.model === "gpt-5.5" && !app.named("aiModelSelect").list.visible,
              then: () => {
                  check(app.named("aiModelSelect").value === "gpt-5.5", "the model shows")
                  app.click(app.named("aiBackendSelect"))
              } },
            { what: "the backend list opens again", until: () => app.named("aiBackendSelect").list.opened,
              then: () => app.click(option(app.named("aiBackendSelect"), "Claude Code")) },
            { what: "Claude Code with its default model", until: () => pages().ai.backend === "claude" && !app.named("aiBackendSelect").list.visible,
              then: () => {
                  check(pages().ai.model === "" && app.named("aiModelSelect").value === "", "another backend starts at its default")
                  check(!app.named("aiCommandField"), "Advanced is closed at first")
                  app.click(app.named("aiAdvancedToggle"))
              } },
            { what: "Advanced opens", until: () => !!app.named("aiCommandField") && app.settled(app.named("aiCommandField")),
              then: () => {
                  check(app.named("aiCommandField").text === "", "no command at first")
                  check(status() === qsTr("Found at %1").arg(typed("mixed/claude")), "where it is: " + status())
                  app.click(app.named("aiBackendSelect"))
              } },
            { what: "the backend list opens for the command", until: () => app.named("aiBackendSelect").list.opened,
              then: () => app.click(option(app.named("aiBackendSelect"), "Codex")) },
            { what: "Codex again", until: () => pages().ai.backend === "codex" && !app.named("aiBackendSelect").list.visible,
              then: () => {
                  type("FAKE_SIGN_IN=yes " + test.folder("custom/my-codex") + " run")
                  check(pages().ai.commands === "", "a command is not saved while the person types")
                  check(status() === qsTr("Hyperbox checks this command when you leave the field."), "typing: " + status())
                  app.key(Qt.Key_Return)
                  check(JSON.parse(pages().ai.commands).codex.startsWith("FAKE_SIGN_IN=yes "), "Enter saves it: " + pages().ai.commands)
              } },
            { what: "the command works", until: () => status().startsWith(qsTr("%1 %2 works with this command.").arg("Codex").arg("0.151.0")),
              then: () => {
                  check(status().endsWith(qsTr("Hyperbox saves it as plain text in its settings file.")), "a variable is plain text: " + status())
                  check(app.named("aiBackendSelect").items.find(o => o.value === "codex").hint === "Signed in", "its variable and argument reach the tool")
                  type(test.folder("custom/other"))
                  app.key(Qt.Key_Return)
              } },
            { what: "another program", until: () => status() === qsTr("This command does not answer as %1. Correct it, or clear the field.").arg("Codex"),
              then: () => {
                  check(app.named("aiBackendRow").description === qsTr("Hyperbox cannot start %1 with your command. Correct it under Advanced.").arg("Codex"), "the tool row says it")
                  type("'codex")
                  app.key(Qt.Key_Return)
              } },
            { what: "an open quote", until: () => status() === qsTr("Hyperbox could not read this command. Check its quotes."),
              then: () => {
                  type("~/no/such/codex")
                  app.click(app.named("aiAdvancedToggle"))
              } },
            { what: "a program that is not there opens Advanced again",
              until: () => !!app.named("aiCommandStatus") && status() === qsTr("There is no program %1. Correct the command, or clear the field.").arg("~/no/such/codex"),
              then: () => {
                  check(app.named("aiCommandField").invalid, "the field is marked")
                  check(!app.named("aiModelSelect"), "no model without a tool")
                  type("")
                  app.key(Qt.Key_Return)
              } },
            { what: "an empty field finds the tool", until: () => status() === qsTr("Found at %1").arg(typed("mixed/codex")),
              then: () => {
                  check(pages().ai.commands === "", "no command is kept")
                  app.click(app.named("aiAdvancedToggle"))
                  pages().ai.backend = ""
                  AiBackends.searchPath = test.folder("none")
                  app.click(app.named("useAiSwitch"))
              } },
            { what: "off again", until: () => !pages().ai.enabled && !app.named("aiBackendRow"),
              then: () => app.click(app.named("useAiSwitch")) },
            { what: "no backend on this computer", until: () => !!app.named("aiMissingRow") && app.settled(app.named("aiMissingRow")),
              then: () => {
                  check(!!app.named("aiBackendSelect") && !!app.named("aiAdvancedToggle"), "a tool can still be chosen and its command set")
                  check(!app.named("aiModelSelect") && !app.named("aiCommandField"), "no model; Advanced stays closed")
                  check(text(qsTr("Install Claude Code, Codex or OpenCode and sign in to it. Hyperbox finds it on its own.")), "what to do")
                  app.click(app.named("aiInstallButton"))
              } },
            { what: "the install page opens", until: () => test.opened !== "",
              then: () => check(test.opened === "https://code.claude.com/docs/en/setup", "Claude Code's install page: " + test.opened) },
        ]
    }
}
