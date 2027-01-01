mod components;
mod icons;
mod navigation;
mod shell;
mod theme;
mod ui_state;
mod views;
mod widgets;

use gpui::{
    App, AppContext, Bounds, KeyBinding, QuitMode, SharedString, TitlebarOptions, WindowBounds,
    WindowOptions, px, size,
};
use gpui_platform::application;
use shell::{FocusNext, FocusPrev, GoConversation, GoOverview, GoSettings, PondShell, Quit};
use theme::{
    APP_ID, WINDOW_DEFAULT_HEIGHT, WINDOW_DEFAULT_WIDTH, WINDOW_MIN_HEIGHT, WINDOW_MIN_WIDTH,
};

const WINDOW_TITLE: &str = "Pond";

fn main() {
    application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(|cx: &mut App| {
            cx.bind_keys([
                KeyBinding::new("tab", FocusNext, None),
                KeyBinding::new("shift-tab", FocusPrev, None),
                KeyBinding::new("ctrl-1", GoOverview, None),
                KeyBinding::new("ctrl-2", GoConversation, None),
                KeyBinding::new("ctrl-3", GoSettings, None),
                KeyBinding::new("ctrl-q", Quit, None),
            ]);

            let bounds = Bounds::centered(
                None,
                size(px(WINDOW_DEFAULT_WIDTH), px(WINDOW_DEFAULT_HEIGHT)),
                cx,
            );
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(WINDOW_MIN_WIDTH), px(WINDOW_MIN_HEIGHT))),
                is_resizable: true,
                app_id: Some(APP_ID.to_string()),
                titlebar: Some(TitlebarOptions {
                    title: Some(SharedString::from(WINDOW_TITLE)),
                    ..Default::default()
                }),
                ..Default::default()
            };

            let open_task = cx.open_window(options, |window, cx| {
                let shell = cx.new(PondShell::new);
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
                    eprintln!("pond: failed to open native window: {err:#}");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
        });
}
