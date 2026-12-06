use gpui::prelude::*;
use gpui::{Context, Entity, MouseButton, Window, div, px, rgb};

use crate::i18n::I18n;
use crate::AppState;

pub struct AboutView {
    app: Entity<AppState>,
    i18n: I18n,
}

impl AboutView {
    pub fn new(app: Entity<AppState>, i18n: I18n, _cx: &mut Context<Self>) -> Self {
        Self { app, i18n }
    }
}

impl Render for AboutView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let name = self.i18n.t("app.name").to_string();
        let version = self.i18n.t("app.version").to_string();
        let ok = self.i18n.t("about.ok").to_string();
        let app = self.app.clone();

        div()
            .size_full()
            .flex()
            .flex_col()
            .justify_center()
            .items_center()
            .gap_4()
            .bg(rgb(0xf5f5f7))
            .child(
                div()
                    .text_xl()
                    .font_weight(gpui::FontWeight::BOLD)
                    .child(name),
            )
            .child(div().text_sm().text_color(rgb(0x666666)).child(version))
            .child(
                div()
                    .px_4()
                    .py_1()
                    .rounded(px(4.0))
                    .bg(rgb(0x2b6cb0))
                    .text_color(rgb(0xffffff))
                    .on_mouse_down(MouseButton::Left, cx.listener(move |_view, _event, window, cx| {
                        app.update(cx, |s, _cx| s.about = None);
                        window.remove_window();
                    }))
                    .child(ok),
            )
    }
}
