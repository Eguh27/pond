mod state;

use std::time::{Duration, Instant};

use gpui::{
    App, AppContext, Bounds, Context, FocusHandle, InteractiveElement, IntoElement, KeyBinding,
    ParentElement, QuitMode, Render, Role, SharedString, StatefulInteractiveElement, Styled, Task,
    TitlebarOptions, Window, WindowBounds, WindowOptions, actions, div, px, rgb, size,
};
use gpui_platform::application;
use state::{NavSection, SpikeState};

actions!(pond_spike, [FocusNext, FocusPrev, Quit]);

const BG_SIDEBAR: u32 = 0x18181b;
const BG_CONTENT: u32 = 0x202024;
const BG_SURFACE: u32 = 0x2b2b31;
const BG_ACTIVE: u32 = 0x3b4252;
const BG_ERROR: u32 = 0x3f1d22;
const BORDER_SUBTLE: u32 = 0x34343c;
const BORDER_FOCUS: u32 = 0x7aa2f7;
const BORDER_ERROR: u32 = 0xa0404c;
const TEXT_PRIMARY: u32 = 0xececef;
const TEXT_MUTED: u32 = 0xa0a0aa;
const STATUS_READY: u32 = 0x6ea87a;

struct SpikeShell {
    state: SpikeState,
    started_at: Instant,
    first_render_logged: bool,
    root_focus: FocusHandle,
    _heartbeat_task: Task<()>,
    _autoclose_task: Option<Task<()>>,
}

impl SpikeShell {
    fn new(started_at: Instant, autoclose_ms: Option<u64>, cx: &mut Context<Self>) -> Self {
        let heartbeat_task = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                if this
                    .update(cx, |shell, cx| {
                        shell.state.tick();
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        });

        let autoclose_task = autoclose_ms.map(|ms| {
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(ms))
                    .await;
                let _ = this.update(cx, |shell, cx| {
                    println!(
                        "[spike-metric] final_ticks={} elapsed_ms={}",
                        shell.state.heartbeat_ticks,
                        shell.started_at.elapsed().as_millis()
                    );
                    cx.quit();
                });
            })
        });

        Self {
            state: SpikeState::default(),
            started_at,
            first_render_logged: false,
            root_focus: cx.focus_handle(),
            _heartbeat_task: heartbeat_task,
            _autoclose_task: autoclose_task,
        }
    }

    fn action_button(
        id: &'static str,
        label: &'static str,
        aria_label: &'static str,
        on_click: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .id(id)
            .focusable()
            .tab_stop(true)
            .role(Role::Button)
            .aria_label(aria_label)
            .px_3()
            .py_1p5()
            .rounded_md()
            .border_1()
            .border_color(rgb(BORDER_SUBTLE))
            .bg(rgb(BG_SURFACE))
            .hover(|style| style.bg(rgb(BG_ACTIVE)))
            .focus_visible(|style| style.border_color(rgb(BORDER_FOCUS)))
            .cursor_pointer()
            .text_sm()
            .text_color(rgb(TEXT_PRIMARY))
            .on_click(cx.listener(move |this, _, window, cx| {
                on_click(this, window, cx);
                cx.notify();
            }))
            .child(label)
    }

    fn render_sidebar(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let mut nav_list = div().flex().flex_col().gap_1();
        for section in NavSection::ALL {
            let is_active = self.state.active_section == section;
            nav_list = nav_list.child(
                div()
                    .id(section.id())
                    .focusable()
                    .tab_stop(true)
                    .role(Role::Button)
                    .aria_label(section.label())
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .border_1()
                    .border_color(if is_active {
                        rgb(BORDER_FOCUS)
                    } else {
                        rgb(BG_SIDEBAR)
                    })
                    .bg(if is_active {
                        rgb(BG_ACTIVE)
                    } else {
                        rgb(BG_SIDEBAR)
                    })
                    .hover(|style| style.bg(rgb(BG_SURFACE)))
                    .focus_visible(|style| style.border_color(rgb(BORDER_FOCUS)))
                    .cursor_pointer()
                    .text_sm()
                    .text_color(if is_active {
                        rgb(TEXT_PRIMARY)
                    } else {
                        rgb(TEXT_MUTED)
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.state.select_section(section);
                        cx.notify();
                    }))
                    .child(section.label()),
            );
        }

        div()
            .w(px(200.0))
            .h_full()
            .flex()
            .flex_col()
            .justify_between()
            .p_3()
            .bg(rgb(BG_SIDEBAR))
            .border_r_1()
            .border_color(rgb(BORDER_SUBTLE))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_base()
                                    .text_color(rgb(TEXT_PRIMARY))
                                    .child("Pond"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(TEXT_MUTED))
                                    .child("GPUI Spike A"),
                            ),
                    )
                    .child(nav_list),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .pt_3()
                    .border_t_1()
                    .border_color(rgb(BORDER_SUBTLE))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .w(px(8.0))
                                    .h(px(8.0))
                                    .rounded_full()
                                    .bg(rgb(STATUS_READY)),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(TEXT_PRIMARY))
                                    .child("Ready (Spike A)"),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(TEXT_MUTED))
                            .child(format!("Heartbeat: {}", self.state.heartbeat_ticks)),
                    ),
            )
    }

    fn render_content(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let viewport = window.viewport_size();
        let size_label = format!("{:.0} x {:.0} px", viewport.width, viewport.height);

        let body = match self.state.active_section {
            NavSection::Overview => div()
                .flex()
                .flex_col()
                .gap_4()
                .child(
                    div()
                        .text_xl()
                        .text_color(rgb(TEXT_PRIMARY))
                        .child("Overview"),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(rgb(TEXT_MUTED))
                        .child("Disposable GPUI native window spike. Validates windowing, layout, state updates, and non-blocking background ticks."),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .p_4()
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(BORDER_SUBTLE))
                        .bg(rgb(BG_SURFACE))
                        .child(
                            div()
                                .text_sm()
                                .text_color(rgb(TEXT_PRIMARY))
                                .child(format!("Counter: {}", self.state.counter)),
                        )
                        .child(
                            div()
                                .flex()
                                .gap_2()
                                .child(Self::action_button(
                                    "counter-dec",
                                    "-",
                                    "Decrement counter",
                                    |this, _, _| this.state.decrement(),
                                    cx,
                                ))
                                .child(Self::action_button(
                                    "counter-inc",
                                    "+",
                                    "Increment counter",
                                    |this, _, _| this.state.increment(),
                                    cx,
                                ))
                                .child(Self::action_button(
                                    "counter-reset",
                                    "Reset",
                                    "Reset counter",
                                    |this, _, _| this.state.reset_counter(),
                                    cx,
                                )),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .gap_4()
                        .text_xs()
                        .text_color(rgb(TEXT_MUTED))
                        .child(format!("Viewport: {size_label}"))
                        .child(format!("Ticks: {}", self.state.heartbeat_ticks)),
                ),
            NavSection::Conversation => div()
                .flex()
                .flex_col()
                .gap_3()
                .child(
                    div()
                        .text_xl()
                        .text_color(rgb(TEXT_PRIMARY))
                        .child("Conversation"),
                )
                .child(
                    div()
                        .p_4()
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(BORDER_SUBTLE))
                        .bg(rgb(BG_SURFACE))
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            div()
                                .text_sm()
                                .text_color(rgb(TEXT_PRIMARY))
                                .child("No agent engine connected (Spike A scope)."),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(TEXT_MUTED))
                                .child(format!(
                                    "Navigation state preserved. Shared counter: {}, ticks: {}.",
                                    self.state.counter, self.state.heartbeat_ticks
                                )),
                        ),
                ),
            NavSection::Settings => {
                let error_banner = self.state.simulated_error.clone().map(|msg| {
                    div()
                        .p_3()
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(BORDER_ERROR))
                        .bg(rgb(BG_ERROR))
                        .text_sm()
                        .text_color(rgb(TEXT_PRIMARY))
                        .child(msg)
                });

                div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(
                        div()
                            .text_xl()
                            .text_color(rgb(TEXT_PRIMARY))
                            .child("Settings"),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(TEXT_MUTED))
                            .child("Keys: Tab / Shift+Tab navigate focus, Enter/Space activate, Ctrl+Q quits."),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(Self::action_button(
                                "toggle-error",
                                if self.state.simulated_error.is_some() {
                                    "Clear Error"
                                } else {
                                    "Simulate Error"
                                },
                                "Toggle simulated error banner",
                                |this, _, _| this.state.toggle_simulated_error(),
                                cx,
                            )),
                    )
                    .children(error_banner)
            }
        };

        div()
            .flex_1()
            .h_full()
            .p_6()
            .bg(rgb(BG_CONTENT))
            .overflow_hidden()
            .child(body)
    }
}

impl Render for SpikeShell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.first_render_logged {
            self.first_render_logged = true;
            println!(
                "[spike-metric] first_render_ms={}",
                self.started_at.elapsed().as_millis()
            );
        }

        let sidebar = self.render_sidebar(cx);
        let content = self.render_content(window, cx);

        div()
            .id("spike-root")
            .track_focus(&self.root_focus)
            .size_full()
            .flex()
            .flex_row()
            .bg(rgb(BG_CONTENT))
            .text_color(rgb(TEXT_PRIMARY))
            .on_action(cx.listener(|_, _: &FocusNext, window, cx| {
                window.focus_next(cx);
            }))
            .on_action(cx.listener(|_, _: &FocusPrev, window, cx| {
                window.focus_prev(cx);
            }))
            .on_action(cx.listener(|_, _: &Quit, _, cx| {
                cx.quit();
            }))
            .child(sidebar)
            .child(content)
    }
}

fn parse_autoclose_ms() -> Option<u64> {
    std::env::var("POND_SPIKE_AUTOCLOSE_MS")
        .ok()
        .and_then(|raw| raw.parse::<u64>().ok())
        .filter(|ms| *ms > 0)
}

fn main() {
    let started_at = Instant::now();
    let autoclose_ms = parse_autoclose_ms();

    application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            cx.bind_keys([
                KeyBinding::new("tab", FocusNext, None),
                KeyBinding::new("shift-tab", FocusPrev, None),
                KeyBinding::new("ctrl-q", Quit, None),
            ]);

            let bounds = Bounds::centered(None, size(px(920.0), px(600.0)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(640.0), px(420.0))),
                is_resizable: true,
                titlebar: Some(TitlebarOptions {
                    title: Some(SharedString::from("Pond — GPUI Spike")),
                    ..Default::default()
                }),
                ..Default::default()
            };

            let open_task = cx.open_window(options, move |window, cx| {
                let shell = cx.new(|cx| SpikeShell::new(started_at, autoclose_ms, cx));
                shell.update(cx, |this, cx| {
                    this.root_focus.focus(window, cx);
                });
                shell
            });
            cx.spawn(async move |cx| match open_task.await {
                Ok(_) => {
                    cx.update(|cx| cx.activate(true));
                }
                Err(err) => {
                    eprintln!("[spike-error] failed to open GPUI window: {err:#}");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
        });
}
