import QtQuick
import QtTest
import Hyperbox.Ui
import "support"

// Run by crates/app/tests/qml.rs. The sender card keeps a long name, a long address with no
// spaces and right-to-left text inside its 320 px, at the text sizes Default and Larger: each is
// cut with "…" and shows its whole text on hover, and "All mail from …" is cut inside its button.
// The card closes when the reader scrolls its sender away (the wheel, the keys), not on a wheel
// over the card itself, nor when the reader moves its content and keeps the sender in place.
Item {
    id: test
    readonly property bool busy: driver.busy
    width: 900
    height: 700

    function check(ok, what) {
        if (!ok) console.error("FAIL: " + what)
    }
    TestCase { id: input; when: false }

    // A reader with the sender's name near its top.
    Flickable {
        id: reader
        x: 40
        y: 40
        width: 600
        height: 600
        contentHeight: 4000
        WheelScroller { flickable: reader }
        Item {
            id: above
            width: 600
            height: 40
        }
        Button {
            id: sender
            y: above.height
            text: "Sender"
        }
    }
    SenderPopover {
        id: popover
        scroller: reader
    }
    readonly property Item card: popover.contentItem

    readonly property var senders: [
        { name: "Open-Data-Plattform Mobilität Schweiz und Liechtenstein", email: "opendata@in.mailing.sbb.ch" },
        { name: "Lina", email: "notifications-and-very-long-subscription-updates@mailing.example-provider-with-a-long-domain.example.com" },
        { name: "منصة البيانات المفتوحة للتنقل في سويسرا وليختنشتاين", email: "opendata@example.org" },
        { name: "Lina Haddad", email: "lina@example.com" },
        { name: "Bartholomew-Alexander-Maximilian-Wolfeschlegelsteinhausen Smith", email: "b@example.com" }
    ]
    property int at: 0

    function all(item, match, out) {
        out = out ?? []
        if (!item || item.visible === false) return out
        if (match(item)) out.push(item)
        // `data`, not `children`: a tooltip is a popup, not a child item. A Button's is its Loader's `item`.
        for (const c of item.data ?? []) all(c, match, out)
        if (item.sourceComponent && item.item?.delay !== undefined) all(item.item, match, out)
        return out
    }
    function labelWith(text) { return all(test.card, c => c.text === text && c.elide !== undefined)[0] }
    function allMail() { return all(test.card, c => c.labelTruncated !== undefined && c.clicked !== undefined && String(c.text).startsWith("All mail from"))[0] }
    // Every text and control of the card ends inside its padding.
    function inside(what) {
        const right = test.card.width - test.card.rightPadding + 0.5
        for (const c of all(test.card.contentItem, c => c.text !== undefined && c.width > 0)) {
            const r = c.mapToItem(test.card, 0, 0, c.width, c.height)
            check(r.x >= test.card.leftPadding - 0.5 && r.x + r.width <= right,
                  `${what}: "${c.text}" stays in the card: ${r.x}–${r.x + r.width} of ${right}`)
        }
    }
    function show() {
        const s = senders[at]
        popover.show(sender, { sender: { name: s.name, email: s.email }, account_name: "Gmail" })
    }

    StepDriver {
        id: driver
        timeout: 3000
        steps: {
            const steps = []
            for (const scale of [1, 1.125]) {
                for (let i = 0; i < test.senders.length; i++) {
                    const what = `${test.senders[i].name} <${test.senders[i].email}> at ${scale}`
                    steps.push({ what: "open " + what, until: () => !popover.visible, then: () => {
                        Theme.textScale = scale
                        test.at = i
                        test.show()
                    } })
                    steps.push({ what: "fits: " + what, until: () => popover.opened, then: () => {
                        check(test.card.width <= 320, `the card keeps 320 px: ${test.card.width}`)
                        test.inside(what)
                        const s = test.senders[i]
                        const name = test.labelWith(s.name)
                        const email = test.labelWith(s.email)
                        if (name.implicitWidth > name.width + 1) check(name.truncated, `${what}: the long name is cut with …`)
                        if (email.implicitWidth > email.width + 1) check(email.truncated, `${what}: the long address is cut with …`)
                        const button = test.allMail()
                        check(button.x + button.width <= button.parent.width + 0.5, `${what}: All mail stays in its row`)
                        if (button.implicitWidth > button.width + 1) check(button.labelTruncated, `${what}: the All mail label is cut inside its button`)
                        else check(!button.labelTruncated, `${what}: the All mail label is whole when it fits: ${button.width} of ${button.implicitWidth}`)
                        if (name.implicitWidth <= name.width) check(!name.truncated, `${what}: the name is whole when it fits`)
                        popover.close()
                    } })
                }
            }
            return steps.concat([
                // The longest name, cut: hovering it shows the whole name.
                { what: "the long name again", until: () => !popover.visible, then: () => { test.at = 0; test.show() } },
                { what: "hover the cut name", until: () => popover.opened, then: () => {
                    const name = test.labelWith(test.senders[0].name)
                    check(name.truncated, "the name is cut at Larger")
                    input.mouseMove(name, name.width / 2, name.height / 2)
                } },
                { what: "its whole text shows", until: () => test.all(test.card, c => c.opened && c.text === test.senders[0].name && c.kbd !== undefined).length > 0, timeout: 2000 },
                { what: "hover the cut button", then: () => {
                    const button = test.allMail()
                    check(button.labelTruncated, "the All mail label is cut")
                    input.mouseMove(button, button.width / 2, button.height / 2)
                } },
                { what: "its whole label shows", until: () => test.all(test.card, c => c.opened && c.text === test.allMail().text && c.kbd !== undefined).length > 0, timeout: 2000 },
                // A wheel over the card scrolls nothing and keeps it.
                { what: "a wheel over the card", then: () => input.mouseWheel(test.card, test.card.width / 2, test.card.height / 2, 0, -120) },
                { what: "the card stays", until: () => Date.now() > 0, then: () => {
                    check(reader.contentY === 0, `the reader did not scroll: ${reader.contentY}`)
                    check(popover.visible, "the card stays open")
                } },
                // The reader moves its content but keeps the sender in place (a page above it that
                // measured itself, and the reader keeps its place): the card stays.
                { what: "content above grows, the place is kept", then: () => {
                    above.height += 100
                    reader.contentY += 100
                } },
                { what: "the card stays with its sender", then: () => check(popover.visible, "the card stays when its sender did not move") },
                { what: "a wheel over the reader", then: () => input.mouseWheel(reader, 400, 500, 0, -120) },
                { what: "the card closes", until: () => !popover.visible },
                // A key scroll (the reader's arrows move contentY) closes it too.
                { what: "open again", until: () => reader.contentY > 100 && !reader.moving, then: () => test.show() },
                { what: "a key scrolls the reader", until: () => popover.opened, then: () => reader.contentY += 40 },
                { what: "the card closes on the key scroll", until: () => !popover.visible }
            ])
        }
    }
}
