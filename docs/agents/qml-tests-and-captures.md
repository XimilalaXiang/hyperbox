# QML tests and captures

## Tests
- QML tests (`tst_*.qml` in `crates/ui/tests` and `crates/app/tests/qml`) pass when they print nothing. Break a new test once to see it fail.
- A test with steps uses `StepDriver` (`crates/ui/tests/support`), never its own step Timer. It runs each step once, waits for the layout polish before each step, and at the end waits for popups that close (a teardown mid-fade crashes Qt); one that rests open does not hold the end. A step during a Shape's dash motion sets `layout: false` (it polishes on every frame). A hidden window runs no exit transition: show it again before a popup in it closes.
- A test that closes Main and makes it again waits until the old window is gone (`until: () => test.closed === null`): `destroy()` is deferred, and Settings writes 500 ms later.
- A test checks no motion: the host runs it at reduced motion and checks only the end state (`docs/ci.md`, "No motion in QML tests"). Only `// motion: <why>` tests may turn motion on.
- A behavior that runs on an animation (a toast's lifetime on a `NumberAnimation`) runs ahead of the wall clock in the offscreen window, which has no vsync. Such a test puts the animation on the wall clock with `// env: QSG_USE_SIMPLE_ANIMATION_DRIVER=1` (`tst_SendToast`). A test takes several `// env:` lines.
- QML tests and captures start on a private D-Bus (`tools/dbus/session.conf`). Never run a test copy of the app on the desktop's session bus: a running Hyperbox owns the bus name, and the copy waits.
- A test fixture that names a real font reads differently on a platform that ships it: name a font no platform has.
- A step waits (`until`) for the state it checks, not for the signal or label that comes before it: a record, a drawn page or the demo's own answer from another thread can come a turn later, and the test then fails only on a loaded machine.
- A test that needs a file before the app starts (a damaged store) runs with `// env: HYPERBOX_DATA_DIR=.` (the test's own TMPDIR, offline) and `// env: QML_XHR_ALLOW_FILE_WRITE=1`, writes the file with an asynchronous `XMLHttpRequest` PUT to `StandardPaths.TempLocation` (a synchronous PUT left the file empty), then loads Main when it is done (`tst_StartupProblemMain`). Nothing may touch `Startup` before the write: its first touch opens the store.
- To find a flaky test, run it 20 or more times with 10 at once under one `xvfb-run`. Several `xvfb-run -a` started together can take the same display, and the first to end kills the others.
- A test of a double click sends the second click in a later step, after the first one changed the screen. Two clicks in one step both land on the old rows, and the test cannot fail.

## Captures
- Tests can pass while the screen is broken (a stretched empty state, panes that shift). After any UI change, capture the real screen in the states you touched and look at it. Capture every page and state, not only the ones with an artboard, at several window sizes and in both themes.
- `BookingApp.qml`, `SettingsApp.qml` and `WindowButtonsApp.qml` in `crates/app/tests/capture/` open every page at any window size and print `layout:` (or `under:`) lines for problems.
- A capture of an overlay can catch its enter animation mid-fade, more often under CPU load. A driver waits for the overlay's `opened` or animation end; run a failing case again alone before you call it a regression.
- A still capture shows the GUI thread's values: an `OpacityAnimator` runs on the render thread. Check an animator's look once with a static value, and its motion in the running app (25+ fps recordings, never still strips).
- The offscreen window's animation clock runs ahead of the wall clock: a still "at 1750 ms" can show a later frame.
- `hyperbox-capture` keeps its home in `$TMPDIR/hyperbox-capture-home`, shared by every capture. A driver that makes data runs with its own `TMPDIR`.
- `hb.py capture` starts the capture tool in its own session: a `timeout` around `hb.py` ends only `hb.py`. After a capture you stopped, find `target/debug/hyperbox-capture` with `pgrep -x` and end it by its PID. A driver that runs longer than 15 s sets its own `timeout` (ms).
- A driver that saves its own picture keeps `busy: true` and ends with `Qt.exit(0)` after its save (on macOS, Main refuses `Qt.quit()` and the process waits for the host's 15 s cap).
- A test or capture that ends with `Qt.quit()` lets its compose windows go first (`releaseWindow`).
- A debug binary reads QML from the source tree it was built in (`CARGO_MANIFEST_DIR`): a slot's `hyperbox-capture` tests that slot's QML. A new singleton needs a build (the qmldir comes from the build); a new plain type in the same folder loads from source.
- A capture of real mail runs with `HYPERBOX_DATA_DIR=<store copy>` and a driver that opens a row. Only on a scratch copy, never in the PR.
- For GPU-only problems, run the capture in a headless Weston: `weston --backend=headless --renderer=gl --idle-time=0 --socket=hbrepro`, then `WAYLAND_DISPLAY=hbrepro HYPERBOX_CAPTURE_PLATFORM=wayland hb.py capture …`.
- If a window test finds no GL (`xvfb-run` has one), run `xvfb-run -a -s "-screen 0 1920x1200x24" python3 tools/hb.py qmltest …`: it also keeps the windows off the desktop.
- `hb.py run` passes an argument it does not know, `--help` too, to the app and starts it on the Devel profile. Use only the arguments in `tools/hb.py`.
- To see the drawing without a GPU (what a start with failed graphics shows), set `HYPERBOX_CAPTURE_BACKEND=software`. No shader or layer effect draws there: check a part that uses one.
- To measure motion at 240 Hz, run Weston as above with `--refresh-rate=240000` and the capture with `QSG_RENDER_TIMING=1`, on a machine with no other GPU work.
- To record motion, run the capture under Xvfb with `HYPERBOX_CAPTURE_PLATFORM=xcb` and record that display with ffmpeg. The capture is offscreen by default, so the video is black without it.
