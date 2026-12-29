//! Demo of the backdrop-filter primitive added to the vendored gpui fork:
//! Liquid-Glass-style panels and a color ripple when a modal closes.

use std::time::{Duration, Instant};

use gpui::{
    App, AppContext, BackdropFilter, Bounds, Context, Corners, Glass, Hsla, InteractiveElement,
    IntoElement, MouseMoveEvent, ParentElement, Pixels, Point, QuitMode, Render, Ripple,
    StatefulInteractiveElement, Styled, Window, WindowBounds, WindowOptions, canvas, div, hsla,
    point, px, size,
};

const RIPPLE_DURATION: Duration = Duration::from_millis(1300);

struct RippleRun {
    started: Instant,
    center: Point<Pixels>,
    hue: f32,
}

struct Demo {
    modal_open: bool,
    ripple: Option<RippleRun>,
    /// Fixes the ripple's progress, for screenshots.
    ripple_progress: Option<f32>,
    lens_position: Point<Pixels>,
    ripple_count: u32,
}

impl Demo {
    fn new() -> Self {
        Self {
            modal_open: false,
            ripple: None,
            ripple_progress: None,
            lens_position: point(px(330.), px(250.)),
            ripple_count: 0,
        }
    }

    fn close_modal(&mut self, center: Point<Pixels>, cx: &mut Context<Self>) {
        self.modal_open = false;
        self.ripple = Some(RippleRun {
            started: Instant::now(),
            center,
            hue: (0.58 + 0.17 * self.ripple_count as f32).fract(),
        });
        self.ripple_count += 1;
        cx.notify();
    }
}

/// Fills its parent with a backdrop filter. Put it first in a `relative`
/// parent, so that the parent's other children are painted over it.
fn backdrop(filter: BackdropFilter, corner_radius: Pixels) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            window.paint_backdrop_filter(bounds, Corners::all(corner_radius), filter);
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

fn white(alpha: f32) -> Hsla {
    hsla(0., 0., 1., alpha)
}

fn cards() -> impl IntoElement {
    let labels = [
        "Refraction",
        "Backdrop",
        "Liquid",
        "Glass",
        "Ripple",
        "Shader",
        "Metal",
        "gpui",
    ];
    div()
        .id("cards")
        .size_full()
        .overflow_y_scroll()
        .p_6()
        .flex()
        .flex_wrap()
        .gap_4()
        .children((0..48).map(|index| {
            let hue = (index as f32 * 0.071).fract();
            div()
                .w(px(224.))
                .h(px(132.))
                .rounded_xl()
                .p_4()
                .bg(hsla(hue, 0.78, 0.56, 1.))
                .border_4()
                .border_color(hsla((hue + 0.5).fract(), 0.9, 0.7, 1.))
                .flex()
                .flex_col()
                .justify_between()
                .child(
                    div()
                        .text_2xl()
                        .text_color(white(1.))
                        .child(labels[index % labels.len()]),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(hsla(0., 0., 0.1, 0.9))
                        .child(format!("card {:02} · scroll me under the glass", index + 1)),
                )
        }))
}

impl Render for Demo {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = window.viewport_size();

        let toolbar = div()
            .absolute()
            .bottom(px(28.))
            .left_0()
            .w_full()
            .flex()
            .justify_center()
            .child(
                div()
                    .relative()
                    .rounded(px(34.))
                    .shadow_lg()
                    .child(backdrop(
                        BackdropFilter::Glass(Glass {
                            blur_radius: px(3.),
                            refraction: px(34.),
                            bezel_width: px(26.),
                            ..Glass::default()
                        }),
                        px(34.),
                    ))
                    .child(
                        div()
                            .relative()
                            .h(px(68.))
                            .px_6()
                            .flex()
                            .items_center()
                            .gap_4()
                            .text_color(white(1.))
                            .child("Liquid glass on gpui")
                            .child(
                                div()
                                    .id("open-modal")
                                    .px_4()
                                    .py_2()
                                    .rounded_full()
                                    .bg(white(0.22))
                                    .hover(|style| style.bg(white(0.34)))
                                    .cursor_pointer()
                                    .child("Open modal")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.modal_open = true;
                                        cx.notify();
                                    })),
                            ),
                    ),
            );

        // A clear lens that follows the mouse: no blur, only refraction.
        let lens_size = px(170.);
        let lens = div()
            .absolute()
            .left(self.lens_position.x - lens_size / 2.)
            .top(self.lens_position.y - lens_size / 2.)
            .size(lens_size)
            .rounded_full()
            .shadow_lg()
            .child(backdrop(
                BackdropFilter::Glass(Glass {
                    blur_radius: px(0.),
                    refraction: px(60.),
                    bezel_width: px(58.),
                    chromatic_aberration: 0.2,
                    saturation: 1.15,
                    tint: white(0.03),
                    highlight: 0.7,
                }),
                lens_size / 2.,
            ));

        let modal = self.modal_open.then(|| {
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                // Swallow clicks meant for what is under the modal.
                .occlude()
                .child(
                    div()
                        .relative()
                        .w(px(440.))
                        .rounded(px(30.))
                        .shadow_xl()
                        .child(backdrop(
                            BackdropFilter::Glass(Glass {
                                blur_radius: px(14.),
                                refraction: px(40.),
                                bezel_width: px(28.),
                                saturation: 1.6,
                                tint: hsla(0.62, 0.3, 0.16, 0.38),
                                ..Glass::default()
                            }),
                            px(30.),
                        ))
                        .child(
                            div()
                                .relative()
                                .p_8()
                                .flex()
                                .flex_col()
                                .gap_4()
                                .text_color(white(1.))
                                .child(div().text_2xl().child("A frosted modal"))
                                .child(div().text_color(white(0.8)).child(
                                    "This panel blurs and bends everything painted before it, \
                                     in the same frame. Closing it sends a ripple through \
                                     the window.",
                                ))
                                .child(
                                    div().flex().justify_end().child(
                                        div()
                                            .id("close-modal")
                                            .px_5()
                                            .py_2()
                                            .rounded_full()
                                            .bg(white(0.25))
                                            .hover(|style| style.bg(white(0.4)))
                                            .cursor_pointer()
                                            .child("Close")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.close_modal(window.mouse_position(), cx);
                                            })),
                                    ),
                                ),
                        ),
                )
        });

        let ripple = self.ripple.as_ref().and_then(|run| {
            let progress = self.ripple_progress.unwrap_or_else(|| {
                run.started.elapsed().as_secs_f32() / RIPPLE_DURATION.as_secs_f32()
            });
            if progress >= 1. {
                return None;
            }
            window.request_animation_frame();

            // Far enough to carry the whole band past the furthest corner.
            let width = px(110.);
            let reach = {
                let dx = f32::from(run.center.x.max(viewport.width - run.center.x));
                let dy = f32::from(run.center.y.max(viewport.height - run.center.y));
                px(dx.hypot(dy)) + width
            };
            let eased = 1. - (1. - progress).powi(3);
            let fade = (1. - progress).powf(1.5);
            let filter = BackdropFilter::Ripple(Ripple {
                center: run.center,
                radius: reach * eased,
                width,
                amplitude: px(32.) * fade,
                chromatic_aberration: 0.22,
                color: hsla(run.hue, 0.95, 0.62, 0.55 * fade),
                fill: 0.5 * fade * fade,
            });
            Some(backdrop(filter, px(0.)))
        });
        if ripple.is_none() {
            self.ripple = None;
        }

        div()
            .relative()
            .size_full()
            .bg(hsla(0.66, 0.35, 0.1, 1.))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                this.lens_position = event.position;
                cx.notify();
            }))
            .child(cards())
            .child(lens)
            .child(toolbar)
            .children(modal)
            .children(ripple)
    }
}

fn main() {
    let shot_dir = std::env::var_os("GLASS_SHOT").map(std::path::PathBuf::from);
    let app = gpui_platform::application().with_quit_mode(QuitMode::LastWindowClosed);
    app.run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1040.), px(720.)), cx);
        let window = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |_, cx| cx.new(|_| Demo::new()),
        );
        cx.spawn(async move |cx| {
            let window = window.await?;
            if let Some(dir) = shot_dir {
                screenshots::run(window, dir, cx).await?;
            }
            anyhow::Ok(())
        })
        .detach();
        cx.activate(true);
    });
}

#[cfg(feature = "screenshot")]
mod screenshots {
    use super::*;
    use gpui::{AsyncApp, WindowHandle};
    use std::path::PathBuf;

    /// Walks the demo through its states, saving a PNG of each, then quits.
    pub async fn run(
        window: WindowHandle<Demo>,
        dir: PathBuf,
        cx: &mut AsyncApp,
    ) -> anyhow::Result<()> {
        std::fs::create_dir_all(&dir)?;
        let steps: [(&str, fn(&mut Demo)); 3] = [
            ("gpui-glass.png", |_| {}),
            ("gpui-modal.png", |demo| demo.modal_open = true),
            ("gpui-ripple.png", |demo| {
                demo.modal_open = false;
                demo.ripple = Some(RippleRun {
                    started: Instant::now(),
                    center: point(px(690.), px(430.)),
                    hue: 0.58,
                });
                demo.ripple_progress = Some(0.3);
            }),
        ];
        for (name, step) in steps {
            window.update(cx, |demo, _, cx| {
                step(demo);
                cx.notify();
            })?;
            cx.background_executor()
                .timer(Duration::from_millis(700))
                .await;
            // The window may be hidden, where no frames are driven, so draw one here.
            let image = cx.update_window(window.into(), |_, window, cx| {
                window.draw(cx).clear(cx);
                window.render_to_image()
            })??;
            image.save(dir.join(name))?;
            println!("saved {}", dir.join(name).display());
        }
        cx.update(|cx| cx.quit());
        Ok(())
    }
}

#[cfg(not(feature = "screenshot"))]
mod screenshots {
    use super::Demo;

    pub async fn run(
        _: gpui::WindowHandle<Demo>,
        _: std::path::PathBuf,
        _: &mut gpui::AsyncApp,
    ) -> anyhow::Result<()> {
        anyhow::bail!("GLASS_SHOT needs the demo built with `--features screenshot`")
    }
}
