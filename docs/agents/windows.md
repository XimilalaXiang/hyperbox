# Windows (docs/adr/0028)

## Build and run
- Windows builds on Linux (agent-env: `packaging/windows/cross-setup.sh`, `cargo xwin`, `docs/release.md` › Windows). The Windows VM (`ssh win-vm`, libvirt `win11`) only installs and runs it.
- Qt for Windows has no zstd: the cross `rcc` runs with `--no-zstd`, or a resource does not link (`qResourceFeatureZstd`).
- A program started over SSH has no desktop. Start a GUI app, a test that needs the person's session (the Credential Manager, toasts) or a window check with a one-time scheduled task (`schtasks /create /tn X /tr <cmd> /sc once /st 23:59 /it /ru <user>`, then `schtasks /run /tn X`; put the command in a `.cmd` file). Write its output to a file, and look at the screen with `virsh -c qemu:///system screenshot win11 out.ppm` (it shows only the top 944 px of the 1050 px screen).
- To drive the pointer, start `wscript.exe` with a hidden PowerShell from the scheduled task (a `.cmd` task opens a console window that takes the click and the focus). Check `WindowFromPoint` and the foreground window first.
- Windows does not draw a menu of a process that is not in the foreground: only a real click checks the tray menu.
- A debug build is a console program. For a screenshot, set a copy's PE subsystem byte to 2 (GUI).

## The cloud machine (`hb-win`)
- `hb-win up` on agent-env makes a Windows Server 2025 server (1920 x 1080, user `hb` signed in, PowerShell over SSH) from the golden snapshot; `ssh win-cloud` reaches it. `hb-win down` at the end, always.
- Copy a build with `scp -r <folder> win-cloud:C:/Users/hb/` (or a `.tgz` and `tar -xzf` there: faster).
- The image has helpers in `C:\hb`. `insession.ps1 <script.ps1> [args]` runs a script in the desktop session with no window (a scheduled task, as above) and waits: `powershell -File C:\hb\insession.ps1 C:\hb\start.ps1 C:\Users\hb\hyperbox\hyperbox.exe --demo` starts the app, `... C:\hb\shot.ps1 C:\Users\hb\shot.png` takes a screenshot (then `scp` it back and look at it), `... C:\hb\resolution.ps1 1280 800` changes the screen size.
- The server is not activated (Windows Server with no key): it works, with a watermark after a while.

## Title bar
- With "Hide the title bar" on, the app draws the window buttons (`WindowButtons.qml`) at the window's top-right corner, on the line of that header's actions; each header keeps `WindowFrame.buttonsRoom` free. `WindowButtonsApp.qml` prints `under:` for any control under the buttons.
- `cpp/window_chrome_windows.cpp` answers the hit test itself (Qt's own answer has no Snap Layouts): the resize edges, `HTMAXBUTTON` over the QML maximize button, else the client. Windows 11 keeps a press on `HTMAXBUTTON` for itself, so the hit test says client while a button is held. The hook hides Qt's `_q_titlebar` window.
- Qt's Alt+Space menu greys Minimize and Maximize unless the QML window's flags name those buttons.
- A `TapHandler` beside a `DragHandler` in the same item never saw a press: `WindowChrome` reads a double click from the DragHandler's passive grab.
