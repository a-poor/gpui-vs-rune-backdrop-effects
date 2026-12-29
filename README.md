# UI as a shader input: gpui vs. Rune

A small comparison of two Rust GPU UI frameworks on one task: effects whose shader
takes the *already-rendered UI* as its input. This is roughly the idea behind the web's
"HTML in canvas" proposals.

Two effects were built in each framework:

1. **Liquid-Glass-style panels** that blur and refract whatever is behind them.
2. **A color ripple** that distorts the whole window when a modal closes.

The frameworks:

- [gpui](https://github.com/zed-industries/gpui) 0.3.0, the framework behind Zed.
- [Rune](https://github.com/anomalyco/rune), the pre-release framework from Anomaly
  (the OpenCode team), pinned to commit `64f2b7c`.

| | gpui 0.3.0 | Rune `64f2b7c` |
|---|---|---|
| Glass | ![](docs/images/gpui-glass.png) | ![](docs/images/rune-glass.png) |
| Modal | ![](docs/images/gpui-modal.png) | ![](docs/images/rune-modal.png) |
| Ripple | ![](docs/images/gpui-ripple.png) | ![](docs/images/rune-ripple.png) |

The two demos are not pixel-matched. They use different layouts and parameters, so
compare what each framework makes possible, not how the screenshots look.

## Summary

| | gpui 0.3.0 | Rune `64f2b7c` |
|---|---|---|
| Possible out of the box? | No | Yes |
| What it took | A 620-line patch to gpui, plus a 390-line demo | A 390-line demo, no framework changes |
| Glass | Written from scratch as a Metal shader inside gpui | Built in (`rune_fx::Fx::lens`) |
| Ripple | Written from scratch, same shader | Custom WGSL shader in the app; a built-in shockwave also exists |
| App-supplied shaders | No. A new effect means editing gpui | Yes, through a compositor hook |
| Platforms for the effect | macOS (Metal) only | Whatever Rune's renderer supports |
| Framework maturity | Released on crates.io, used in production | Pre-release, git dependency, API still changing |

In short: Rune already has the machinery this task needs, and gpui does not. Rune is the
shorter path to the effect, and gpui is the more established framework to build an app on.

## gpui

Stock gpui can't do this. Its renderers draw a frame in a single pass and never read it
back, the set of drawable primitives is a closed enum in the core crate, and there is
no hook for app-supplied shaders. Native views don't help either: they sit *beneath*
gpui's rendered content, so a system glass view can't see gpui's own pixels.

So this repo carries a patch, [`patches/gpui-0.3.0-backdrop-filter.patch`](patches/gpui-0.3.0-backdrop-filter.patch),
which adds one scene primitive and one method:

```rust
window.paint_backdrop_filter(bounds, corner_radii, BackdropFilter::Glass(Glass { .. }));
window.paint_backdrop_filter(bounds, corner_radii, BackdropFilter::Ripple(Ripple { .. }));
```

It fills a rounded rectangle with a filtered copy of everything painted *before* it in
the same frame. What is painted afterwards is drawn on top, unfiltered, which is how
text sits on a glass pane. Filters stack.

How it works, in the Metal renderer:

1. The scene orders a backdrop effect after everything it overlaps and splits layers
   around it, the way gpui already does for native views.
2. When the renderer reaches an effect it ends the render pass, copies the frame into a
   mipmapped texture, and starts a new pass that keeps the frame's contents.
3. A fragment shader fills the shape by sampling that texture: a 24-tap blur read from a
   coarse mip level, displaced along the slope of the shape's distance field for
   refraction, with the color channels split for chromatic aberration.
4. gpui draws opaque quads up front with a depth buffer. Each pass draws only the opaque
   quads that come before its effect, so an effect never sees what is painted above it.

Where the 620 lines go:

| Part | Lines added |
|---|---|
| Metal renderer: pass splitting, frame snapshot, pipeline | ~250 |
| Metal shader: glass and ripple | ~150 |
| Public types: `Glass`, `Ripple`, `BackdropFilter` | ~95 |
| Scene: the primitive and its draw ordering | ~90 |
| Window: `paint_backdrop_filter` | ~60 |

Limits of the patch:

- Metal only. The wgpu and Direct3D renderers skip the primitive.
- Each effect copies the full frame and rebuilds a mipmap chain, however small the effect.
- The window's drawable is no longer `framebufferOnly`, even when no effect is on screen.
- The shape is always a rounded rectangle, and it filters what is behind an element,
  not the element's own children.
- The filter set is fixed at glass and ripple.
- Any crate that depends on gpui has to build against the patched copy.

## Rune

Rune's renderer already supports this. Three pieces do the work:

- `El::effect(mark)` turns an element into a compositor slot, and `.effect_backdrop(true)`
  asks Rune to split the pass there and copy everything drawn so far into a texture.
- `App::compositor(..)` installs your own `Compositor`, which Rune calls at each slot
  with that backdrop texture and the open render pass. Any WGSL pipeline can run there.
- The `rune-fx` crate ships effects built on the same hook, including a refracting lens
  (`Fx::lens`) with frost, dispersion and a specular rim, and a shockwave distortion.

In the demo the glass panel is the built-in lens, the modal uses `El::backdrop_blur`, and
the ripple is a custom WGSL shader in [`rune-demo/src/gfx.rs`](rune-demo/src/gfx.rs)
that samples the backdrop directly.

Caveats:

- Rune is pre-release: a git dependency with no published versions, and the API changes.
- The compositor path is low-level. The demo scans Rune's paint instances by hand to find
  its slots, and some of the types involved are marked `#[doc(hidden)]`.
- A slot inside a faded, rotated or blurred ancestor sees only that layer as its backdrop.
- Each backdrop slot costs a pass split and a copy of the target, unless bounded copies
  are enabled.

## Running the demos

Both were built and run on macOS (Apple Silicon) with Rust 1.100.

```sh
# gpui: fetch gpui v0.3.0 into vendor/ and apply the patch, then run
./scripts/setup-gpui.sh
cd gpui-demo && cargo run

# Rune
cd rune-demo && cargo run
```

In either window: scroll the cards, open the modal, and close it to fire the ripple. In
the gpui demo the round lens follows the mouse.

To regenerate the screenshots:

```sh
cd gpui-demo
cargo build --features screenshot
GLASS_SHOT=../docs/images ./target/debug/gpui-demo

cd rune-demo
cargo run -- --snap ../docs/images/rune-glass.png --scene glass --at 1.0
cargo run -- --snap ../docs/images/rune-modal.png --at 1.0
cargo run -- --snap ../docs/images/rune-ripple.png --scene ripple --at 0.3
```

## What was and wasn't checked

- The screenshots above are offscreen renders produced by each demo.
- The gpui demo's live window ran with Metal API and shader validation enabled and
  reported no errors.
- gpui's own scene and bounds-tree tests pass with the patch applied. The patch adds no
  tests of its own.
- Neither demo was driven by hand while writing this, so mouse interaction and the
  click-to-ripple path are untested.
- Nothing was benchmarked. The performance notes above come from reading the code.

## Layout

- `patches/`: the gpui patch, a diff against the `v0.3.0` tag.
- `scripts/setup-gpui.sh`: clones gpui and applies the patch into `vendor/` (not committed).
- `gpui-demo/`: the gpui demo.
- `rune-demo/`: the Rune demo.
- `docs/images/`: the screenshots.

gpui is licensed under Apache-2.0 and Rune under MIT. The patch is a modification of gpui.
