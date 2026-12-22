import QtQuick
import QtQuick.Layouts
import QtQuick.Templates as T
import Hyperbox.Ui

// A text button: Button { variant: "primary"; text: qsTr("Send"); icon.name: "send"; kbd: "Ctrl Enter" }
// primary: inverted mono, once per view. secondary: outlined (default). ghost: toolbars. danger: destructive.
// tonal: a filled quiet choice among many (a free time, a suggested link); `checked` turns it primary.
T.Button {
    id: control

    // primary | secondary | ghost | danger
    property string variant: "secondary"
    // sm | md | lg
    property string size: "md"
    // Space-separated keys, shown in the tooltip.
    property string kbd
    // The tooltip's text in place of the label: what the button does, or why it is disabled
    // ("Sends when uploads finish"). A disabled button shows it too.
    property string tooltip
    // Shows the tooltip at once, with no pointer or focus (SelectionBar: V on a blocked Move).
    property bool tooltipShown: false
    // The tooltip opens above the control, for a bar at the window's bottom (ActionBar).
    property bool tooltipAbove: false
    property real iconRotation: 0
    // An icon after the label (a disclosure's chevron, HelpCard Details), and its turn.
    property string trailingIcon
    property real trailingRotation: 0
    property bool loading: false
    property string loadingLabel: qsTr("Working…")
    // Draws a state without input, for the gallery and the state matrix: hover | active | focus.
    property string forceState: ""
    // On a card (message card, reply bar): hover and pressed use the card fills, as in CSS.
    property bool onCard: false
    // In the sidebar or the settings list: hover and pressed use the navigation colors (islands chrome).
    property bool onNav: false
    // On an inverted card (a call-to-action toast): primary flips to the surface fill and fg; the
    // other variants take fg-on-primary, with the pressed primary fill under the pointer.
    property bool onInverse: false
    // A button wider than its content starts it at the left (.hb-sidebar__compose), not centered.
    property bool leading: false
    // Joined to a button beside it (SendButton's two parts): "start" has square corners on the
    // right, "end" on the left.
    property string join: ""
    readonly property color hoverFill: onInverse ? Theme.primaryActive : onCard ? Theme.surfaceCardHover : onNav ? Theme.navHover : Theme.surfaceHover
    readonly property color pressedFill: onInverse ? Theme.primaryActive : onCard ? Theme.surfaceCardPressed : onNav ? Theme.navPressed : Theme.surfacePressed

    readonly property bool showHover: hovered || forceState === "hover"
    readonly property bool showActive: down || forceState === "active"
    readonly property bool filled: variant === "primary" || variant === "tonal" && checked
    readonly property color foreground: !enabled ? Theme.fgDisabled
        : filled ? (onInverse ? Theme.fg : Theme.fgOnPrimary)
        : onInverse ? Theme.fgOnPrimary
        : variant === "danger" ? Theme.danger
        : variant === "ghost" && !showHover ? Theme.fgMuted // as CSS: pressing changes the fill, hover the color
        : Theme.fg

    // .hb-btn padding: 0 12px (sm 8, lg 14, icon-only 8), inside a 1 px border.
    readonly property int padX: text === "" ? 8 : size === "sm" ? 8 : size === "lg" ? 14 : 12

    // A loading button fits its spinner too: with reduced motion that is the loading label.
    implicitWidth: Math.round(Math.max(implicitBackgroundWidth + leftInset + rightInset,
                                       Math.max(implicitContentWidth, loading ? spinner.implicitWidth : 0) + leftPadding + rightPadding))
    implicitHeight: Math.round(Math.max(implicitBackgroundHeight + topInset + bottomInset, implicitContentHeight + topPadding + bottomPadding))
    leftPadding: padX + 1
    rightPadding: padX + 1
    topPadding: 0
    bottomPadding: 0
    spacing: 6
    hoverEnabled: true
    readonly property int iconSize: size === "sm" ? 14 : 16
    icon.width: iconSize
    icon.height: iconSize
    // Set here so the contract holds and is testable; Qt fills these only while a screen reader runs.
    Accessible.role: Accessible.Button
    Accessible.name: text
    Accessible.description: KeyLabel.text(kbd)

    // The label is cut with "…" when a layout gives the button less than its width (a long name in
    // "All mail from …"); the tooltip then shows the whole label.
    readonly property bool labelTruncated: label.truncated
    // A layout gave the button less than its width. Up to a pixel less is not a cut: the label then
    // runs into the padding by less than a pixel, where "…" would hide a word for nothing (the button
    // also rounds its width, up to half a pixel under its content).
    readonly property bool cut: width + 1 < implicitWidth
    readonly property real labelWidth: text !== "" ? label.implicitWidth : 0

    // A Row, not a RowLayout: the button's width comes from this sequence, and a layout rounds its
    // implicit width up (68.16 px of content reported as 69). A button wider than its content (a
    // full-width button) centers it, as .hb-btn does. The implicit width is the sum of the parts at
    // their natural widths, not the Row's: the Row narrows with a cut label, and the button would
    // then ask its layout for less again.
    // The icons, the spinner and the tooltip are made when the button first needs them: most buttons
    // have none, and a page holds hundreds of buttons.
    contentItem: Item {
        // The icons and the gaps beside the label. From what the button shows, not the parts'
        // `visible`: that follows the button's own, and a hidden button would change its width.
        readonly property bool hasIcon: control.icon.name !== ""
        readonly property bool hasLabel: control.text !== ""
        readonly property bool hasTrailing: control.trailingIcon !== ""
        readonly property real iconsWidth: (hasIcon ? control.iconSize + (hasLabel ? row.spacing : 0) : 0)
            + (hasTrailing ? (hasLabel ? row.spacing : 0) + control.iconSize : 0)
            + (hasIcon && hasTrailing && !hasLabel ? row.spacing : 0)
        implicitWidth: iconsWidth + control.labelWidth
        implicitHeight: row.implicitHeight
        // The label and the spinner cross-fade over duration-fast (the Add account motion spec, T3a).
        opacity: 1 - control.spinnerShown

        Row {
            id: row
            anchors.verticalCenter: parent.verticalCenter
            anchors.horizontalCenter: control.leading ? undefined : parent.horizontalCenter
            anchors.left: control.leading ? parent.left : undefined
            spacing: control.spacing
            Loader {
                active: control.icon.name !== ""
                visible: active
                anchors.verticalCenter: parent.verticalCenter
                sourceComponent: Icon {
                    name: control.icon.name
                    rotation: control.iconRotation
                    size: control.iconSize
                    color: control.foreground
                }
            }
            Label {
                id: label
                visible: control.text !== ""
                anchors.verticalCenter: parent.verticalCenter
                // Cut, the label takes the room the icons leave and ends in "…"; else its own width.
                // Not from its implicitWidth: an elided Text lays out again when that is read, and the
                // binding then runs inside itself. The elide goes off with the cut: a Text whose
                // width is reset keeps its elided line.
                width: control.cut ? Math.max(0, row.parent.width - row.parent.iconsWidth) : undefined
                elide: control.cut ? Text.ElideRight : Text.ElideNone
                style: control.size === "sm" ? Theme.text.labelSm : Theme.text.label
                // bundle.css sets the large button to 14 px; there is no token for it.
                font.pixelSize: control.size === "lg" ? Theme.px(14) : style.font.pixelSize
                color: control.foreground
                text: control.text
            }
            Loader {
                active: control.trailingIcon !== ""
                visible: active
                anchors.verticalCenter: parent.verticalCenter
                sourceComponent: Icon {
                    name: control.trailingIcon
                    rotation: control.trailingRotation
                    size: control.iconSize
                    color: control.foreground
                    Behavior on rotation { NumberAnimation { duration: Theme.duration.fast * Theme.motionScale; easing.type: Easing.OutCubic } }
                }
            }
        }
    }

    background: Rectangle {
        implicitHeight: control.size === "sm" ? Theme.controlSm : control.size === "lg" ? 40 : Theme.controlMd
        radius: Theme.radiusMd
        topRightRadius: control.join === "start" ? 0 : radius
        bottomRightRadius: control.join === "start" ? 0 : radius
        topLeftRadius: control.join === "end" ? 0 : radius
        bottomLeftRadius: control.join === "end" ? 0 : radius
        // .hb-btn--loading keeps its fill: callers disable a loading button, and the disabled fill
        // would hide the on-primary spinner.
        color: control.filled
            ? (control.onInverse ? (control.showActive ? Theme.surfaceCardPressed : control.showHover ? Theme.surfaceCardHover : Theme.surfaceRaised)
               : !control.enabled && !control.loading ? Theme.surfaceSelected : control.showActive ? Theme.primaryActive : control.showHover ? Theme.primaryHover : Theme.primary)
            : control.variant === "tonal"
            ? (control.enabled && (control.showActive || control.showHover) ? Theme.surfacePressed : control.enabled ? Theme.surfaceSelected : "transparent")
            : (control.enabled && control.showActive ? control.pressedFill : control.enabled && control.showHover ? control.hoverFill : "transparent")
        border.width: 1
        border.color: control.variant === "secondary" || control.variant === "danger"
            ? (control.enabled || control.loading ? Theme.lineStrong : Theme.line)
            : control.variant === "tonal" && !control.enabled ? Theme.line : "transparent"
        StateFade on color { instant: () => control.showHover || control.showActive }

        FocusRing {
            visible: control.visualFocus || control.forceState === "focus"
            radius: Theme.radiusMd
        }
    }

    // How far the spinner has faded in over the label: 0 to 1.
    property real spinnerShown: loading ? 1 : 0
    Behavior on spinnerShown { NumberAnimation { duration: Theme.duration.fast * Theme.motionScale } }
    Loader {
        id: spinner
        active: control.loading || control.spinnerShown > 0
        opacity: control.spinnerShown
        anchors.centerIn: parent
        sourceComponent: Spinner {
            size: 14
            label: control.loadingLabel
            labelStyle: control.size === "sm" ? Theme.text.labelSm : Theme.text.label
            color: control.onInverse ? control.foreground : control.filled ? Theme.fgOnPrimary : control.variant === "danger" ? Theme.danger : Theme.fgMuted
        }
    }

    // A disabled button gets no hover of its own: its parent's pointer, inside this button. A
    // hidden button has none: the parent's pointer stays where the button was (a fold's Show all).
    HoverHandler {
        id: parentHover
        parent: control.parent
        // `visible` last: most buttons are enabled, so the binding never reads it, and a page that
        // hides does not run it on every button.
        enabled: !control.enabled && control.tooltip !== "" && control.visible
    }
    readonly property bool pointerOver: hovered
        || (parentHover.hovered && control.visible && control.contains(control.mapFromItem(control.parent, parentHover.point.position)))

    // Kept once made, so it can fade out (as in IconButton).
    readonly property bool tooltipWanted: tooltipShown || ((kbd !== "" || tooltip !== "" || labelTruncated) && (pointerOver || visualFocus))
    property bool tooltipMade: false
    onTooltipWantedChanged: if (tooltipWanted) tooltipMade = true
    Loader {
        active: control.tooltipMade || control.tooltipWanted
        sourceComponent: Tooltip {
            parent: control
            // Before `visible`: a tooltip shown from outside (tooltipShown) opens with no delay.
            delay: control.tooltipShown || TooltipState.open > 0 ? 0 : Theme.timing.delayTooltip
            visible: control.tooltipWanted
            text: control.tooltip !== "" ? control.tooltip : control.text
            kbd: control.enabled ? control.kbd : ""
            y: control.tooltipAbove ? -height - Theme.space2 : control.height + Theme.space2
        }
    }
}
