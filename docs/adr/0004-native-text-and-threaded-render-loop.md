# 0004: Native text, the threaded render loop, and reused list rows

Date: 2026-11-11. Status: accepted. Replaces the text line of 0002. Task: HB-021.

## Decision
- Text uses `Text.NativeRendering` (FreeType glyphs in a GPU texture atlas), set in `Label.qml` and `SearchField.qml`. The half-leading shift of 0002 stays.
- The app asks Qt for the threaded render loop: `hyperbox::configure_rendering()` sets `QSG_RENDER_LOOP=threaded` before Qt starts, unless the user set a loop or the software backend (which crashed on a render thread). The backend stays OpenGL (Qt's Linux default).
- `ListPane`'s list view reuses its row delegates (`reuseItems: true`).
- `hyperbox-bench` and `design/review/bench.py` measure frame intervals on the real display. Run them after a change to text, lists, or the render path.

## Why
Measured with `hyperbox-bench` on a 240 Hz display (budget 4.17 ms per frame), NVIDIA RTX 5080, Wayland (Hyprland), 10,000 rows. Reports: `design/review/out/bench/`.

- **Render loop.** Qt's Wayland EGL plugin turns off threaded OpenGL when the driver vendor is NVIDIA (an old driver blocklist), so Qt chose the basic loop. The basic loop advances animations on a 16 ms timer: every animation ran at 62.5 FPS on the 240 Hz display. With the threaded loop, animations advance once per refresh: 240 FPS. Vulkan (threaded by default) gave the same numbers as threaded OpenGL; OpenGL stays, as it is the default and `hyperbox-capture` uses it. `QSG_RENDER_LOOP=basic` turns it back if a driver misbehaves.
- **Text renderer.** `CurveRendering` costs 4–6 ms per frame on the render thread while text moves, so scrolling ran at 123 FPS (610 of 623 frames missed a refresh) and list resizing at 90 FPS. `NativeRendering` and `QtRendering` (distance fields) cost under 1 ms: 240 FPS, 1–5 missed frames in 1,200. Native text is also closer to the Chrome reference than curve text on every case measured (mean difference against the reference, of 255):

  | Case | Curve | Native |
  | --- | ---: | ---: |
  | ThreadRows dark / light | 2.53 / 2.47 | 2.12 / 2.01 |
  | TypeStyles dark / light | 1.60 / 1.66 | 1.34 / 1.31 |
  | ScreenInbox dark / light | 1.26 / 1.29 | 1.08 / 1.08 |

  (0002 measured curve as closer before the half-leading fix; with it, native is closer.) Distance-field text is not used: it draws subpixel-tinted edges (0002).
- **Row reuse.** A jump to a far row (End, a search result) builds a full screen of rows at once. Reuse cut the worst jump frame from 17.9 ms to 6.8 ms, and flicks went from 2 to 0 missed frames.

## Costs and limits
- Native glyphs are bitmaps: during a scale animation (an overlay that scales in) they scale with the item and are slightly soft until it ends. The design has two scale-ins (`scale(0.98)` and `scale(0.985)` to 1), short and small.
- Forcing the threaded loop lifts Qt's NVIDIA blocklist. Driver 595 on Wayland ran all bench runs and the app without a fault. If a user reports a hang at start on NVIDIA, `QSG_RENDER_LOOP=basic` is the workaround, and the default may need a driver check.
- A far jump can still miss one refresh (6–7 ms against 4.17 ms): creating the rows of a new screen. Lighter `ThreadRow` items would help; not needed for the go/no-go.
