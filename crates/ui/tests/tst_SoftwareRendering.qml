// env: HYPERBOX_CAPTURE_BACKEND=software
import QtQuick
import QtTest
import Hyperbox.Ui
import "support"

// Without a working GPU Hyperbox draws with the processor, which draws no shader. The parts whose
// content goes through one show it still: an HTML message, an attachment's tile, a person's
// picture (their initials) and the send glyph.
Item {
    id: test
    readonly property bool busy: driver.busy
    width: 720
    height: 500

    // In no theme: only the body below draws it.
    readonly property color page: "#ff00ff"

    function check(ok, what) { if (!ok) console.error("FAIL: " + what) }
    // How many colors the item shows on the screen.
    function colors(item) {
        const image = result.grabImage(item)
        const seen = new Set()
        for (let y = 0; y < image.height; y++)
            for (let x = 0; x < image.width; x++) seen.add(String(image.pixel(x, y)))
        return seen.size
    }
    function find(item, match) {
        for (const c of item.children) {
            if (match(c)) return c
            const found = find(c, match)
            if (found) return found
        }
        return null
    }

    TestResult { id: result }
    Rectangle { anchors.fill: parent; color: Theme.canvas }
    Column {
        spacing: 12
        MessageCard {
            id: card
            width: 700
            from: "Lina Haddad"
            email: "lina@example.com"
            html: true
            bodyComponent: Rectangle { objectName: "page"; implicitHeight: 80; color: test.page }
        }
        AttachmentTile { id: tile; name: "itinerary.pdf"; size: "84 KB"; kind: "pdf" }
        Avatar { id: avatar; name: "Lina Haddad"; size: 40; photoSource: "../images/hyperbox-empty@2x.png" }
        SendGlyph { id: glyph; size: 24; color: Theme.fg }
    }

    StepDriver {
        id: driver
        steps: [
            { what: "the message's page is there", until: () => test.find(card, i => i.objectName === "page") !== null },
            { what: "each part draws", then: () => {
                  test.check(!Graphics.shaders, "the software backend draws no shaders")
                  const page = test.find(card, i => i.objectName === "page")
                  const at = page.mapToItem(test, page.width / 2, page.height / 2)
                  const drawn = result.grabImage(test).pixel(at.x, at.y)
                  test.check(Qt.colorEqual(drawn, test.page), "an HTML message shows, got " + drawn)
                  const icon = test.find(tile, i => i.name === "file-text" || i.name === tile.typeIcon)
                  test.check(test.colors(icon) > 1, "the tile shows its type")
                  test.check(test.colors(avatar) > 3, "the avatar shows initials")
                  test.check(test.colors(glyph) > 1, "the send glyph shows")
              } },
        ]
    }
}
