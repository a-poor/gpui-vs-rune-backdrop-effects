//! Rune "html-in-canvas" evaluation demo.
//!
//! * Busy, scrollable, animated content (a grid of coloured cards + text).
//! * A floating **liquid glass** panel: `El::effect(..).effect_backdrop(true)` slot painted by
//!   rune-fx's lens (refraction + dispersion + frost blur + specular rim) in `gfx.rs`.
//! * A modal (frosted with Rune's built-in `El::backdrop_blur`). Closing it fires a full-window
//!   **colour ripple**: a custom WGSL shader of ours that samples the backdrop copy Rune hands
//!   the compositor and displaces/tints it along an expanding ring.
//!
//! `cargo run` opens the window. Debug builds also get Rune's headless CLI, e.g.
//! `cargo run -- --snap shot.png --scene ripple --at 0.45 --scale 2`.

mod gfx;

use rune::{App, AppSpec, Color, Cx, El, Key, KeyEvent, ScrollSpec, TextStyle, Tx, col, el, oklch, oklcha, row, text};

pub const GLASS: u32 = 1;
pub const RIPPLE: u32 = 2;

pub struct State {
    /// Rune's clock (virtual when headless), copied in by `poll`.
    pub t: f64,
    pub modal: bool,
    /// Ripple origin (window points), start time, and hue.
    pub ripple: Option<([f32; 2], f64, f32)>,
    pub closes: u32,
}

impl Default for State {
    fn default() -> Self {
        State { t: 0.0, modal: true, ripple: None, closes: 0 }
    }
}

fn label(s: impl rune::IntoTextStr, size: f32, weight: f32, color: Color) -> El {
    text(s).font(TextStyle::new(size, weight)).color(color)
}

fn card(i: usize, t: f32) -> El {
    let hue = (i as f32 * 37.0 + t * 12.0) % 360.0;
    let bob = (t * 1.3 + i as f32 * 0.7).sin();
    let dot = el().size(26.0, 26.0).radius(13.0).fill(oklch(0.92, 0.08, (hue + 180.0) % 360.0))
        .absolute(70.0 + 50.0 * bob, 62.0);
    col().w(168.0).h(104.0).radius(16.0).padding(12.0).gap(4.0)
        .fill(oklch(0.66, 0.19, hue))
        .border(1.0, Color::WHITE.alpha(0.25))
        .child(label(format!("Card {:02}", i + 1), 17.0, 700.0, Color::WHITE))
        .child(label(format!("hue {hue:.0}° · busy text"), 11.0, 500.0, Color::WHITE.alpha(0.85)))
        .child(dot)
}

fn button(key: &'static str, name: &'static str, fill: Color) -> El {
    row().key(key).role("button").label(name).hit().focusable(true)
        .h(36.0).px(18.0).radius(18.0).center()
        .fill(fill).hover_fill(fill.alpha(0.8)).press_scale(0.96)
        .child(label(name, 13.0, 650.0, Color::WHITE))
}

fn close_modal(s: &mut State, tx: &mut Tx) {
    if !s.modal {
        return;
    }
    s.modal = false;
    s.closes += 1;
    let at = tx.press_point().map(|p| [p.window_x, p.window_y]).unwrap_or([430.0, 400.0]);
    s.ripple = Some((at, s.t, (s.closes as f32 * 0.21) % 1.0));
}

fn view(s: &State, _: &mut Cx<State>) -> El {
    let t = s.t as f32;

    // ---- busy content: a wrapped grid in a real scroll container; hues and dots animate.
    let mut grid = col().w_full().padding(20.0).gap(14.0)
        .child(label("Rune backdrop-effects demo", 26.0, 700.0, Color::WHITE))
        .child(label("Scroll me. The glass panel refracts whatever is under it; closing the modal ripples the whole window.", 13.0, 450.0, Color::WHITE.alpha(0.7)).wrap());
    for r in 0..14 {
        grid = grid.child(row().gap(14.0).children((0..5).map(|c| card(r * 5 + c, t))));
    }
    let content = col().key("content").w_full().h_full().scroll(ScrollSpec { stick_bottom: false }).child(grid);

    // ---- liquid glass: an effect slot (the compositor paints the lens) and its label on top.
    let (gw, gh) = (340.0, 150.0);
    let gx = 250.0 + 170.0 * (t * 0.45).sin();
    let gy = 250.0 + 60.0 * (t * 0.6).cos();
    let glass = rune::effect(GLASS).key("glass").effect_data([0.12, 0.0, 0.0, 0.0]).effect_backdrop(true).effect_bleed(24.0)
        .absolute(gx, gy).size(gw, gh).radius(34.0);
    let glass_ui = col().absolute(gx, gy).size(gw, gh).center().gap(10.0)
        .child(label("Liquid glass (rune-fx lens)", 16.0, 700.0, Color::WHITE))
        .child(label("refraction · dispersion · frost · rim", 11.0, 500.0, Color::WHITE.alpha(0.85)))
        .child(button("open", "Open modal", oklcha(0.3, 0.02, 265.0, 0.55)).on_press(|s: &mut State| s.modal = true));

    let mut root = el().w_full().h_full().fill(oklch(0.16, 0.02, 265.0)).child(content).child(glass).child(glass_ui);

    // ---- modal: scrim + a card frosted with Rune's built-in backdrop blur.
    if s.modal {
        let panel = col().key("modal").w(380.0).padding(24.0).gap(12.0).radius(22.0)
            .backdrop_blur(18.0).fill(oklcha(0.22, 0.02, 265.0, 0.55)).border(1.0, Color::WHITE.alpha(0.22))
            .child(label("A modal", 20.0, 700.0, Color::WHITE))
            .child(label("This card uses El::backdrop_blur. Close it to send a colour ripple through the whole window (a custom WGSL pass that samples the backdrop).", 13.0, 450.0, Color::WHITE.alpha(0.85)).wrap())
            .child(row().w_full().pt(6.0).child(rune::spacer())
                .child(button("close", "Close", oklch(0.58, 0.2, 265.0)).on_press(close_modal)));
        root = root.child(col().key("scrim").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).hit().center().fill(Color::BLACK.alpha(0.35)).child(panel));
    }

    // ---- ripple slot: always in the tree, on top of everything, full window. Idle = draws nothing.
    let (at, t0, hue) = s.ripple.unwrap_or(([0.0, 0.0], -100.0, 0.0));
    root.child(rune::effect(RIPPLE).key("ripple").effect_data([at[0], at[1], t0 as f32, hue]).effect_backdrop(true)
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)))
}

fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.key == Key::Escape && s.modal {
        close_modal(s, tx);
        return true;
    }
    false
}

fn main() {
    App::new(AppSpec::<State> {
        scenes: &[
            ("glass", |s| s.modal = false),
            ("ripple", |s| {
                s.modal = false;
                s.ripple = Some(([430.0, 400.0], 0.0, 0.6));
            }),
        ],
        poll: Some(|s, t, _| {
            s.t = t;
            true
        }),
        on_key: Some(on_key),
        ..AppSpec::new("Rune glass + ripple demo", (920.0, 680.0), State::default, view)
    })
    .compositor(gfx::Gfx::default())
    .run();
}
