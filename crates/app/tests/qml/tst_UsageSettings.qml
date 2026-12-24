import QtQuick
import QtCore
import Hyperbox
import Hyperbox.Ui
import "../../../ui/tests/support"

// Run by crates/app/tests/qml.rs. UsageSettings reads every setting from the settings file: the
// pages' defaults when nothing was changed, the stored value when it was, and only a choice, a
// switch or a count where the file holds text (a domain, a theme's id, a backend's model).
Item {
    id: test
    readonly property bool busy: driver.busy

    function check(ok, what) {
        if (!ok) console.error("FAIL: " + what)
    }

    Settings { id: compose; location: AppInfo.settingsFile; category: "compose" }
    Settings { id: appearance; location: AppInfo.settingsFile; category: "appearance" }
    Settings { id: privacy; location: AppInfo.settingsFile; category: "privacy" }
    Settings { id: ai; location: AppInfo.settingsFile; category: "ai" }

    UsageSettings { id: usage }

    property var first: ({})

    StepDriver {
        id: driver
        steps: [
            { what: "the defaults", then: () => {
                  for (const key of ["internalDomains", "undoSend", "snippets", "spelling"]) compose.setValue(key, undefined)
                  test.first = usage.read()
                  const s = test.first
                  check(s.density === "compact" && s.layout === "classic" && s.reading_pane === "right" && s.mode === "system", "the look's defaults")
                  check(s.undo_send === Theme.timing.durationUndoSend / 1000 && s.default_reply === "reply" && s.plain_text === false, "compose's defaults")
                  check(s.remote_images === false && s.check_updates === true && s.prepared_pages === 2, "the other defaults")
                  check(s.search_on_server === true, "server search defaults on")
                  usage.advanced.setValue("searchOnServer", false)
                  check(usage.read().search_on_server === false, "server search is off")
                  check(s.ai === false && s.ai_backend === "auto", "AI is off by default, got " + s.ai + " " + s.ai_backend)
                  check(s.ai_model === "default", "the backend's own model by default, got " + s.ai_model)
                  // A switch is a bool and a count a number: never a stored string.
                  for (const [k, v] of Object.entries(s))
                      check(typeof v === "boolean" || typeof v === "number" || /^[a-z0-9_]+$/.test(v), k + " is a choice, got " + v)
                  // Changes, as Settings pages and agents write them.
                  compose.setValue("internalDomains", "example.com, example.org")
                  compose.setValue("undoSend", 30)
                  compose.setValue("defaultReply", "replyAll")
                  compose.setValue("snippets", JSON.stringify([{ name: "Hi", text: "Hello {first_name}" }, { name: "Bye", text: "Bye" }]))
                  compose.setValue("spelling", "de")
                  appearance.setValue("theme", "custom:3f2a")
                  appearance.setValue("density", "comfortable")
                  privacy.setValue("blockRemoteImages", false)
                  privacy.setValue("senderFaces", "pixel-art-neutral")
                  ai.setValue("model", "claude-opus-5-5")
              } },
            { what: "a change reaches the next reading, as a choice, a switch or a count", then: () => {
                  const s = usage.read()
                  check(s.my_domains === true, "my domains is a switch, got " + s.my_domains)
                  check(!JSON.stringify(s).includes("example"), "no domain in the reading")
                  // The reading gives the stored id; Analytics (`Setting::AiModel`) sends one it
                  // does not list as "other".
                  check(s.ai_model === "claude-opus-5-5", "the model as stored, got " + s.ai_model)
                  check(s.undo_send === 30, "undo send, got " + s.undo_send)
                  check(s.default_reply === "reply_all", "default reply, got " + s.default_reply)
                  check(s.snippets === 2, "two snippets, got " + s.snippets)
                  check(s.spelling === "chosen", "a chosen language, never its code, got " + s.spelling)
                  check(s.theme === "custom", "the theme's kind, never its id, got " + s.theme)
                  check(s.density === "comfortable" && s.remote_images === true, "the look and privacy changes")
                  check(s.sender_faces === "pixel_art", "the face style, got " + s.sender_faces)
                  for (const key of ["internalDomains", "undoSend", "defaultReply", "snippets", "spelling"]) compose.setValue(key, undefined)
                  appearance.setValue("theme", undefined)
                  appearance.setValue("density", undefined)
                  privacy.setValue("blockRemoteImages", undefined)
                  privacy.setValue("senderFaces", undefined)
                  ai.setValue("model", undefined)
              } }
        ]
    }
}
