# 0002: GPU rendering and shader shadows

Date: 2026-11-10. Status: accepted.

## Decision
- All UI renders on the GPU through Qt's RHI (OpenGL on Linux by default), with the threaded render loop. No software rendering, and no `layer.enabled` or `ShaderEffectSource` on items that appear in lists.
  - Exception: when Qt cannot start the graphics, Hyperbox starts again and draws with the processor (`crates/app/src/graphics.rs`), which draws no shader. A part whose content goes through a shader draws it without one when `Graphics.shaders` is false: `layer.enabled: Graphics.shaders`. Shadows and transitions are left out.
- Animations run at the display refresh rate. Use render-thread animators (`OpacityAnimator`, `ScaleAnimator`, `XAnimator`, `YAnimator`, `RotationAnimator`) for overlays, transforms and fades. Use property animations only for values that animators cannot drive (height, color).
- Shadows are drawn the way the CSS tokens define them, by `Surface.qml` in `Hyperbox.Ui`:
  - each blur layer is a `BoxShadow` `ShaderEffect`: an exact Gaussian of a rounded rectangle (sigma = blur / 2, like Chrome), one quad per layer;
  - sharp rings are `Rectangle` borders, and the inset top highlight is a `Shape` crescent.
- `hyperbox-capture` forces the RHI OpenGL backend, so test captures use the same renderer as the app.
- Text uses `Text.CurveRendering` (GPU vector glyphs), set in `Label.qml`. `Label` also moves the glyphs down by half the leading, as CSS does. **Replaced by 0004:** text uses `Text.NativeRendering`; the half-leading shift stays. 0004 also makes sure the threaded render loop is used.

## Why
- 9-slice shadow images were tried first. They fail when the blur is wider than the image's element (the popover shadow, sigma 16 px), and on small items such as tooltips: 3.4% of pixels were off by more than 4/255.
- Qt's `RectangularShadow` is not a Gaussian: at its best scale it was still off by about 7/255 on the dark popover.
- The shader matches the CSS reference within 4/255 on all but the anti-aliased corner edge pixels (at most 0.05% of pixels, see `design/review/qml_diff.py`). It is exact at any size and scale, and it costs one draw call per layer with no offscreen pass.
- The offscreen Qt platform falls back to the software renderer, which cannot draw shaders. A capture that uses it does not show what the app shows.
- Text renderers, measured on all 13 type styles against Chrome (`TypeStyles` case): the default `QtRendering` (distance fields) draws subpixel-tinted edges, up to (247, 238, 198) on white text; `NativeRendering` and `CurveRendering` are grayscale and put the ink in the same box. `CurveRendering` is closer to Chrome (mean difference 2.3 against 3.05 of 255) and stays sharp under scale animations and fractional display scales. Its cost in long lists is measured in HB-021.
- Qt `FixedHeight` puts glyphs at the top of the line, and CSS centers them. Without the half-leading shift, text sat 1–2 px too high.
