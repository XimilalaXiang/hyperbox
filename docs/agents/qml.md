# QML lessons

Each lesson cost an agent time once. The rule comes first, then the reason.

## Layouts
- A fixed CSS column in a RowLayout needs min = preferred = max; a nested layout fills by default (docs/adr/0003).
- A component that can sit in a RowLayout has its own `implicitWidth` and a `Layout.minimumWidth`. A drawing with neither gets what its neighbours leave.
- An item without `Layout.fillWidth` keeps its preferred width and never shrinks: its `Layout.minimumWidth` does nothing. A part that may give up width sets `fillWidth` with `maximumWidth` at its natural width.
- A part without `Layout.fillWidth` also sets its column's minimum: a row of three long chips widened a whole 320 px form. A row that must stay in its column fills it and wraps (a `Flow` with `Layout.fillWidth`).
- A `GridLayout` whose `columns` follows its own `width` keeps `Layout.maximumWidth: Number.POSITIVE_INFINITY`, or its parts' `maximumWidth` caps it and it stays in one column.
- A layout shares extra space by stretch factor only above each part's preferred size; CSS flex with basis 0 shares all of it. To match an artboard, set a spacer's height from the free space.
- A layout keeps the spacing before an item of no height, and a negative `Layout.topMargin` cannot take it back. Put an optional part outside the spacing (a column with `spacing: 0`, a top margin only when it has content). Never hide a layout by its own `implicitHeight`: a hidden layout stops updating it and stays hidden.
- An item in a layout gets its final width only after the window draws a frame with it (a card's `HtmlBody` is 200 px wide before its first polish). Work that depends on the width waits for the window's `frameSwapped` (`HtmlBody.placed`).
- A trailing icon (Select chevron, clear button, menu arrow) is pinned to the container's right padding, never placed after the text: the text fills the free width and elides. Test the icon's right edge for a short and a long value.
- Text wrap: never shorten a line that holds one word, and use `Text.WordWrap`, or Qt breaks inside long words and addresses.
- A `T.TextArea` sets `implicitHeight: contentHeight`, or it keeps the height of one line and draws only that line.
- A TextEdit updates its `contentHeight` in its own polish. Code that changes the document outside typing calls the TextEdit's `updateSize` at once (`RichTextFormatter::updateSize`), or a layout beside it makes a binding loop.
- `crates/ui/tests/support/LayoutAudit.qml` prints what is wrong in a window's layout.

## Bindings
- Never bind a part's size to the `truncated` of a text in the same row: the layout's polish loops on the GUI thread and the app freezes. Change such a count in steps, with room to spare (`SidebarGroup` `colors.fit`), and test it across the edge (`tst_SidebarGroupColors`).
- A binding that calls a function which walks the item tree re-runs the walk on every change of any `children` it read (a stall of up to 2 s). Find such an item once, in a handler. The same holds in tests.
- A change handler can run before the other bindings of the same change. A part that shows "what was on show" binds to the live value while its key is current (`CalendarSetup.shownWords`); a handler that changes a property such a binding reads waits with `Qt.callLater`.
- A Behavior with a direction-dependent duration races its own bindings. For "instant in, eased out", compute the duration from the Behavior's `targetValue` (`Switch.qml`), or use a State with a one-way Transition (`Attachment.qml`).
- A Popup is not an Item. A property that can hold a sheet or a dialog is a `QtObject`, not `Item`.
- In a Popup, `parent` is the window's overlay, so `anchor: parent` in a Popover places it off the screen. Anchor a Popover to the control that opens it.

## Making parts and keeping them
- A Popup (ToolTip, Menu, Drawer) makes its `contentItem` and `background` when the popup is made, not when it opens. A part that every control holds goes in a Loader with `active: control.visible`; a costly hidden part is made only while visible.
- A part made only while it shows (`active: visible`) is destroyed and made again each time its page hides and shows (100 to 450 ms per page change). Make it the first time it shows, then keep it (`Icon.shown`, `ListEnd.skeletonMade`). Keep `visible` last in a binding that does not need it.
- A part made before it shows costs its memory in every session (see `memory.md`). The owner decides each trade of memory for speed.
- A Repeater whose model is a JS array makes every delegate again when the array is built again. A delegate that animates gets a count model and reads its data by index (`Sidebar.qml` groups).
- An object made from a `Component` keeps the context it was made in, and `createObject(parent)` makes `parent` its QObject parent (a later `parent` change moves only the visual parent). An object that must outlive its host is made with a longer-lived owner.
- A QML singleton is made on first use. Touch it at load if it starts work (`tst_DesktopTheme.qml`).

## Lists
- Never give a ListView a Transition (`add`, `remove`, `displaced`), not even a disabled one, and never use `ListView.delayRemove` in a list whose model changes in batches: Qt 6.12 then shows rows of the wrong index. List motion is the delegate's own (`ListPane.qml`, `tst_ListPaneEdits`).
- Never bind a ListView's `section.property` to state that changes with the mailbox: Qt 6.12 walks freed rows and crashes. `ListPane` keeps `"group"`, and the model gives every row an empty group when the view has none.
- Lists set `reuseItems: true`. Text is `Text.NativeRendering` (through `Label`); `CurveRendering` costs 4 to 6 ms per frame in moving lists.
- The kit `Select` makes its list on the first open: `select.list` is null until then.

## Animations
- An animation in a hidden part still runs and makes the render loop sync on every vsync (the app idled at 24% CPU). Every animation's `running` includes the part's `visible` (as `Spinner` and `ProgressLine` do). Count running animations through each object's `data` (`tst_SkeletonHidden`).
- An item's `visible` stays true when its window is hidden or minimized, and an endless animation there wakes the GUI thread at the display's refresh rate (a sync spinner: 4% CPU in the tray). Every endless loop also binds `running` to `root.WindowExposure.exposed`, and `tst_LoopsInHiddenWindow` checks the kit's loops. Write an animator with `target:`, not `on x`: a test cannot reach a value source.
- A Loader that is the root of a component resolves a plain `source: "X.qml"` from the file that makes the instance. Use `Qt.resolvedUrl("X.qml")` there.
- A host that binds a kit `Spinner`'s `visible` replaces the spinner's own rule. A decorative spinner draws nothing at motion scale 0; a loading state shows a still icon there. Capture new states at reduced motion too.
- Never give a Behavior an `OpacityAnimator` with a zero duration: it never writes its end value back. Use a `NumberAnimation` for a fade that can be instant, and test the drawn `opacity` (`tst_ScrollBarReach`).
- A Shape whose dash pattern or offset changes re-strokes on the CPU and polishes on every frame.
- Never gate Send, Undo or archive on an animation: motion plays alongside. Use the app motion tokens.

## Scrolling and input
- Qt's Flickable turns each wheel notch into a kinetic flick. Use `WheelScroller` (Hyperbox.Ui foundation). Its WheelHandler needs `acceptedDevices: PointerDevice.Mouse | PointerDevice.TouchPad` (Wayland touchpad events are synthesized-by-system).
- A MouseArea overlay with `acceptedButtons: Qt.NoButton` still takes presses from the controls below; use an Item with a WheelHandler.
- Never sort wheel input by its scroll phase or by its deltas, and never let a gesture state wait for one end event. Qt's Wayland plugin stamps ScrollUpdate until an `axis_stop` it may never get, and macOS gives a mouse wheel a pixel delta too. A mouse notch is an event with `source == NotSynthesized` (`WheelSource`). The overscroll stretch springs back on a notch, a press, a pointer move or a pause, not only on ScrollEnd.
- Synthetic QML events can pass while real input fails (real touchpads send phases and pixel deltas). Test scrolling and pointer work through the platform path (QWindowSystemInterface) or a nested Wayland compositor. Never move the owner's real pointer.

## Settings and stored values
- QtCore `Settings` writes a changed property later, on a timer, and `sync()` does not write it. Code that sets values before it loads Main uses `setValue()`.
- `Settings.value()` in a property's initial binding runs before `location` is set and reads the default file. Read a stored value in `Component.onCompleted` (`SnippetSettings.qml`).

## Garbage collector
- Qt 6.12.0's incremental collector can drop the wrapper of a live non-visual object (an animation, a `QtObject`, a `Timer`) made while a collection ran (QTBUG-152364). Its QML properties then read undefined. Keep state that must stay on an item. To find such a case, run with `QV4_GC_TIMELIMIT=0` (the failure goes) and put a probe `QtObject { property var v: 1 }` beside the suspect.
- `Cannot find member data` on a QtObject: its JavaScript storage is gone while the QObject lives. Touch such state only while it is in use (`NavStack.stopSwipe`).

## Screens and pixels
- `Screen.devicePixelRatio` is not the ratio a window paints at: with a fractional desktop scale, Qt rounds the screen's ratio. Use `Window.window.devicePixelRatio`. QML tests run at ratio 1; test a scale with `// env: HYPERBOX_CAPTURE_SCALE=1.6`.
- The app rail (AppRail) is in `Main.qml`, not in AppShell or CalendarWeekPage. A test that drives AppShell without Main uses `crates/app/tests/qml/RailedShell.qml`.
