import QtQuick
import QtQuick.Layouts
import Hyperbox.Ui

// "Wrap lines" with its switch at the end of a bar of the View original window. The label is part
// of the control: a press on it turns the switch too.
//     WrapSwitch { on: frame.wrap; onToggled: on => frame.wrap = on }
RowLayout {
    id: root
    property bool on: true
    signal toggled(bool on)
    spacing: 8
    Label {
        style: Theme.text.caption
        color: Theme.fgMuted
        text: control.text
        Accessible.ignored: true
        TapHandler { onTapped: control.click() }
    }
    Switch {
        id: control
        objectName: "wrapLines"
        hideLabel: true
        text: qsTr("Wrap lines")
        checked: root.on
        onToggled: root.toggled(checked)
    }
}
