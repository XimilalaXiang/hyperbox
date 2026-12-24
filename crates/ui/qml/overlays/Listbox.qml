import QtQuick
import QtQuick.Templates as T
import Hyperbox.Ui

// The list under a Select or a field (.hb-listbox): a raised card, 280 px wide by default, at
// most 320 px high, then it scrolls.
//     Listbox { options: [{ value: "14", label: "14 days" }, …]; value: "14"; onChosen: v => … }
// An option is a string or { value, label, hint, detail, icon, account, disabled, reason }: `detail`
// is a second line in the list only. Up, Down, Home
// and End move the keyboard's current option and skip disabled ones; letters move to the next
// option that starts with them; Enter or a click chooses; Esc and Tab close with no change
// (`dismissed(move)`). The opener places it and gives focus back.
T.Popup {
    id: control

    property var options: []
    // The chosen value; it gets the check. Undefined: no check column.
    property var value
    // An accessible name for the list.
    property string label
    property alias currentIndex: list.currentIndex
    // Taller lists scroll (.hb-listbox: 320 px; the time list of the booking hours: 244 px).
    property real maximumHeight: 320

    readonly property var items: options.map(o => typeof o === "string" ? { value: o, label: o } : o)

    signal chosen(var value)
    // Closed by Esc (`move` 0), Tab (1) or Shift Tab (-1): the opener moves focus on by `move`.
    signal dismissed(int move)

    function enabledAt(i) {
        return i >= 0 && i < items.length && !items[i].disabled
    }
    // The next option from `from`, `step` at a time, that is not disabled; `from` when none.
    function step(from, by) {
        for (let i = from + by; i >= 0 && i < items.length; i += by)
            if (enabledAt(i)) return i
        return from
    }
    function choose(i) {
        if (!enabledAt(i)) return
        chosen(items[i].value)
        close()
    }

    // Typed letters within this time are one prefix.
    property string typed
    Timer {
        id: typing
        interval: 600
        onTriggered: control.typed = ""
    }
    function typeAhead(text) {
        typed += text.toLowerCase()
        typing.restart()
        const n = items.length
        // A new prefix starts after the current option; a longer one may stay on it.
        const start = typed.length === 1 ? list.currentIndex + 1 : list.currentIndex
        for (let k = 0; k < n; k++) {
            const i = (start + k + n) % n
            if (enabledAt(i) && String(items[i].label).toLowerCase().startsWith(typed)) {
                list.currentIndex = i
                return
            }
        }
    }

    // On open, the keyboard is on the chosen value, else on the first option it can choose.
    onAboutToShow: {
        typed = ""
        const at = items.findIndex(o => o.value === value)
        list.currentIndex = enabledAt(at) ? at : step(-1, 1)
        list.positionViewAtIndex(list.currentIndex, ListView.Contain)
        list.forceActiveFocus()
    }

    // .hb-listbox: width 280px at the default text size, max-height 320px, padding 4px, radius-lg.
    implicitWidth: Theme.px(280)
    implicitHeight: Math.round(Math.max(implicitBackgroundHeight + topInset + bottomInset, implicitContentHeight + topPadding + bottomPadding))
    padding: 4
    margins: Theme.space2
    focus: true
    // CloseOnEscape keeps the window's own Esc off while the list is open (in Settings it goes back).
    closePolicy: T.Popup.CloseOnEscape | T.Popup.CloseOnPressOutside | T.Popup.CloseOnPressOutsideParent

    contentItem: ListView {
        id: list
        implicitHeight: Math.min(contentHeight, control.maximumHeight - control.topPadding - control.bottomPadding)
        model: control.items
        interactive: contentHeight > height
        clip: interactive
        boundsBehavior: Flickable.StopAtBounds
        reuseItems: true
        keyNavigationEnabled: false
        focus: true
        transformOrigin: Item.TopLeft
        Accessible.role: Accessible.List
        Accessible.name: control.label

        WheelScroller { id: scroller; flickable: list }
        T.ScrollBar.vertical: ScrollBar { scrolling: scroller.scrolling }

        delegate: ListOption {
            required property var modelData
            required property int index
            width: ListView.view.width
            text: modelData.label
            hint: modelData.hint ?? ""
            detail: modelData.detail ?? ""
            iconName: modelData.icon ?? ""
            account: modelData.account ?? 0
            mark: modelData.color ?? "transparent"
            disabled: modelData.disabled ?? false
            reason: modelData.reason ?? ""
            current: index === ListView.view.currentIndex
            showCheck: control.value !== undefined
            checked: control.value !== undefined && modelData.value === control.value
            onClicked: control.choose(index)
        }

        Keys.onPressed: event => {
            const last = control.items.length - 1
            switch (event.key) {
            case Qt.Key_Down: list.currentIndex = control.step(list.currentIndex, 1); break
            case Qt.Key_Up: list.currentIndex = control.step(list.currentIndex, -1); break
            case Qt.Key_Home: list.currentIndex = control.step(-1, 1); break
            case Qt.Key_End: list.currentIndex = control.step(last + 1, -1); break
            case Qt.Key_Return:
            case Qt.Key_Enter: control.choose(list.currentIndex); break
            case Qt.Key_Escape:
                control.close()
                control.dismissed(0)
                break
            case Qt.Key_Tab:
            case Qt.Key_Backtab:
                control.close()
                control.dismissed(event.key === Qt.Key_Tab ? 1 : -1)
                break
            default:
                if (event.text === "" || event.text.trim() === "" || event.modifiers & (Qt.ControlModifier | Qt.AltModifier))
                    return
                control.typeAhead(event.text)
            }
            event.accepted = true
            list.positionViewAtIndex(list.currentIndex, ListView.Contain)
        }
    }

    background: Surface {
        level: Theme.shadow.popover
        radius: Theme.radiusLg
        color: Theme.surfaceRaised
        transformOrigin: Item.TopLeft
    }

    // The menu motion: the card and the list move as one.
    enter: Transition {
        PopIn { target: control.background }
        PopIn { target: control.contentItem; restY: control.topPadding }
    }
    exit: Transition {
        PopOut { target: control.background }
        PopOut { target: control.contentItem }
    }
}
