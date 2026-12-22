import QtQuick
import Hyperbox.Ui

// Run by crates/app/tests/qml.rs. Checks each control's colors per variant and state against the
// rules in the Hyperbox UI bundle.css, in every theme.
Item {
    id: root

    function check(ok, what) {
        if (!ok) console.error("FAIL: " + what)
    }
    function same(a, b) {
        return Qt.colorEqual(a, b)
    }
    function make(qml) {
        return Qt.createQmlObject("import Hyperbox.Ui; " + qml, root)
    }
    // The fill colors of the brand mark in a button: the Icon's Shapes (under its Loader), one
    // ShapePath each.
    function markFills(button) {
        const icon = button.contentItem.children[0].children[0].item
        return icon.children[0].item.children.filter(c => c.data.length > 0 && c.data[0].fillColor !== undefined)
            .map(c => String(c.data[0].fillColor))
    }

    Component.onCompleted: {
        for (const id of Theme.themes) {
            Theme.current = id
            // .hb-btn--<variant>: text color at rest, on hover (CSS :hover), when pressed (:active only), disabled.
            const fg = { primary: Theme.fgOnPrimary, secondary: Theme.fg, ghost: Theme.fgMuted, danger: Theme.danger }
            const fgHover = { primary: Theme.fgOnPrimary, secondary: Theme.fg, ghost: Theme.fg, danger: Theme.danger }
            for (const v of ["primary", "secondary", "ghost", "danger"]) {
                const rest = make(`Button { variant: "${v}"; text: "A" }`)
                check(same(rest.foreground, fg[v]), `${id} ${v} rest text`)
                const hover = make(`Button { variant: "${v}"; text: "A"; forceState: "hover" }`)
                check(same(hover.foreground, fgHover[v]), `${id} ${v} hover text`)
                const active = make(`Button { variant: "${v}"; text: "A"; forceState: "active" }`)
                check(same(active.foreground, fg[v]), `${id} ${v} pressed text keeps the rest color`)
                const off = make(`Button { variant: "${v}"; text: "A"; enabled: false }`)
                check(same(off.foreground, Theme.fgDisabled), `${id} ${v} disabled text`)
                for (const b of [rest, hover, active, off]) b.destroy()
            }
            // Brand marks in a sign-in button: Microsoft's four squares fill in the button's text
            // color (a null color in bundle.js); Google's G keeps its own four colors.
            for (const v of ["secondary", "primary"]) {
                const ms = make(`Button { variant: "${v}"; icon.name: "microsoft"; text: "Continue with Microsoft" }`)
                const fills = markFills(ms)
                check(fills.length === 4 && fills.every(f => same(f, ms.foreground)),
                      `${id} ${v} Microsoft mark in the text color, got ${fills}`)
                ms.destroy()
            }
            const g = make(`Button { icon.name: "google"; text: "Continue with Google" }`)
            check(String(markFills(g)) === String(["#4285f4", "#34a853", "#fbbc05", "#ea4335"]),
                  `${id} Google's G in its own colors, got ${markFills(g)}`)
            g.destroy()
            // .hb-iconbtn: fg-muted; fg on hover and when toggled on; pressing changes only the fill.
            const cases = [["", false, Theme.fgMuted], ["hover", false, Theme.fg], ["active", false, Theme.fgMuted], ["", true, Theme.fg]]
            for (const [state, on, want] of cases) {
                const b = make(`IconButton { icon.name: "star"; text: "Star"; forceState: "${state}"; active: ${on} }`)
                check(same(b.foreground, want), `${id} icon button "${state}" active=${on} icon color`)
                b.destroy()
            }
        }
        // A Label that changes one font part keeps the others from its style.
        const bold = make(`Label { style: Theme.text.row; font.weight: 600; font.features: { "tnum": 1 } }`)
        check(bold.font.family === Theme.fontSans && bold.font.pixelSize === 13 && bold.font.weight === 600,
              "a Label with font.weight keeps its style's family and size, got " + bold.font.family + " " + bold.font.pixelSize)
        bold.destroy()
        // Attachment actions: in at 0 ms when focus is within the chip (CSS :focus-within).
        const chip = make(`Attachment { name: "brief.pdf"; size: "84 KB" }`)
        const actions = chip.contentItem.children.find(c => c.opacity !== undefined && c.children.length === 2 && c.children[0].icon && c.children[0].icon.name === "eye")
        check(actions && actions.opacity === 0, "attachment actions are hidden at rest")
        actions.children[0].forceActiveFocus(Qt.TabFocusReason)
        check(chip.focusWithin, "focus on Open is focus within the chip")
        // Check after a frame, so a wrong fade-in would still be at its start.
        focusCheck.chip = chip
        focusCheck.actions = actions
        focusCheck.start()
        const icon = make(`Icon { name: "star" }`)
        check(same(icon.color, Theme.fgMuted) && icon.width === 16, "an icon is fg-muted and 16 px by default")
        icon.destroy()
        Theme.current = "dark"
    }

    Timer {
        id: focusCheck
        property var chip
        property var actions
        interval: 50
        onTriggered: {
            check(actions.opacity === 1, "focus on Open shows the actions at once, opacity " + actions.opacity)
            chip.destroy()
        }
    }
}
