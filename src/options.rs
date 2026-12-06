use gpui::prelude::*;
use gpui::{
    App, Context, Div, Entity, FocusHandle, KeystrokeEvent, MouseButton, SharedString,
    Subscription, Task, Timer, Window, deferred, div, px, rgb,
};
use std::time::Duration;

use crate::config::{parse_color, Config};
use crate::i18n::{I18n, Lang};
use crate::AppState;

/// gpui centres a text line box in its container, but Segoe UI's glyph ink
/// (cap height) sits about one pixel below the line-box centre. Nudge value
/// text up by that amount so its horizontal centre line matches the caret's.
const VALUE_TEXT_NUDGE: f32 = 1.0;

/// A value label sized exactly to the 16px caret line box and optically
/// centred on it, so text and caret share the same horizontal centre line.
fn value_text(text: impl Into<SharedString>) -> Div {
    let text: SharedString = text.into();
    div()
        .h(px(16.0))
        .line_height(px(16.0))
        .relative()
        .top(px(-VALUE_TEXT_NUDGE))
        .child(text)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Activity,
    Fade,
    Opacity,
    Size,
    Shortcut,
    // Controls that can take focus but hold no editable text.
    Bg,
    Fg,
    Block,
    Autostart,
    Lang,
}

pub struct OptionsView {
    app: Entity<AppState>,
    i18n: I18n,

    activity_timeout: String,
    fade_duration: String,
    max_opacity: String,
    bg_color: String,
    fg_color: String,
    text_size: String,
    shortcut: String,
    lang: Lang,
    lang_open: bool,
    block_fullscreen: bool,
    autostart: bool,

    focused: Option<Field>,
    capturing: bool,
    caret_on: bool,
    focus_handle: FocusHandle,
    _keys: Subscription,
    _caret: Task<()>,
}

impl OptionsView {
    pub fn new(
        app: Entity<AppState>,
        cfg: Config,
        lang: Lang,
        i18n: I18n,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        let _keys = cx.observe_keystrokes(|view, event, _window, cx| view.handle_key(event, cx));
        // Blink the caret while a text field is focused.
        let caret = {
            let this = cx.entity().downgrade();
            App::spawn(&*cx, async move |cx| loop {
                Timer::after(Duration::from_millis(530)).await;
                let Some(view) = this.upgrade() else { break };
                let _ = cx.update(|cx| {
                    view.update(cx, |v, cx| {
                        if v.focused.is_some_and(Self::is_text_field) {
                            v.caret_on = !v.caret_on;
                            cx.notify();
                        }
                    });
                });
            })
        };
        Self {
            app,
            i18n,
            activity_timeout: cfg.activity_timeout.to_string(),
            fade_duration: cfg.fade_duration.to_string(),
            max_opacity: cfg.max_opacity.to_string(),
            bg_color: cfg.bg_color.clone(),
            fg_color: cfg.fg_color.clone(),
            text_size: cfg.text_size.to_string(),
            shortcut: cfg.leave_shortcut.clone(),
            lang,
            lang_open: false,
            block_fullscreen: cfg.block_fullscreen,
            autostart: cfg.autostart,
            focused: None,
            capturing: false,
            caret_on: true,
            focus_handle,
            _keys,
            _caret: caret,
        }
    }

    fn field(&self, id: Field) -> &str {
        match id {
            Field::Activity => &self.activity_timeout,
            Field::Fade => &self.fade_duration,
            Field::Opacity => &self.max_opacity,
            Field::Size => &self.text_size,
            Field::Shortcut => &self.shortcut,
            _ => "",
        }
    }

    fn field_mut(&mut self, id: Field) -> &mut String {
        match id {
            Field::Activity => &mut self.activity_timeout,
            Field::Fade => &mut self.fade_duration,
            Field::Opacity => &mut self.max_opacity,
            Field::Size => &mut self.text_size,
            Field::Shortcut => &mut self.shortcut,
            _ => unreachable!("not a text field"),
        }
    }

    /// Whether `id` is a text field that owns the typing caret.
    fn is_text_field(id: Field) -> bool {
        matches!(
            id,
            Field::Activity | Field::Fade | Field::Opacity | Field::Size | Field::Shortcut
        )
    }

    fn accept_char(id: Field, c: char) -> bool {
        match id {
            Field::Activity | Field::Fade | Field::Opacity => c.is_ascii_digit(),
            Field::Size => c.is_ascii_digit() || c == '.',
            _ => false, // shortcut is captured, not typed; other controls take no text
        }
    }

    fn handle_key(&mut self, event: &KeystrokeEvent, cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        if self.capturing {
            self.shortcut = ks.unparse();
            self.capturing = false;
            cx.notify();
            return;
        }
        let Some(id) = self.focused else { return };
        if !Self::is_text_field(id) {
            return;
        }

        if ks.key.to_ascii_lowercase() == "backspace" {
            self.field_mut(id).pop();
            cx.notify();
            return;
        }
        // Ignore combos (ctrl/alt/platform) so menu shortcuts don't insert text.
        if ks.modifiers.control || ks.modifiers.alt || ks.modifiers.platform {
            return;
        }
        let Some(text) = ks.key_char.as_ref() else { return };
        for c in text.chars() {
            if Self::accept_char(id, c) {
                self.field_mut(id).push(c);
            }
        }
        cx.notify();
    }

    fn reset_form(&mut self) {
        let d = Config::default();
        self.activity_timeout = d.activity_timeout.to_string();
        self.fade_duration = d.fade_duration.to_string();
        self.max_opacity = d.max_opacity.to_string();
        self.bg_color = d.bg_color;
        self.fg_color = d.fg_color;
        self.text_size = d.text_size.to_string();
        self.shortcut = d.leave_shortcut;
        self.block_fullscreen = d.block_fullscreen;
        self.autostart = d.autostart;
    }

    fn build_config(&self) -> Config {
        let mut cfg = Config::default();
        cfg.activity_timeout = self.activity_timeout.parse().unwrap_or(45).max(1);
        cfg.fade_duration = self.fade_duration.parse().unwrap_or(60).max(10);
        cfg.max_opacity = self.max_opacity.parse().unwrap_or(50).clamp(0, 100);
        cfg.bg_color = normalize_color(&self.bg_color, &cfg.bg_color);
        cfg.fg_color = normalize_color(&self.fg_color, &cfg.fg_color);
        cfg.text_size = self.text_size.parse::<f32>().unwrap_or(56.0).clamp(12.0, 256.0);
        cfg.leave_shortcut = self.shortcut.clone();
        cfg.block_fullscreen = self.block_fullscreen;
        cfg.autostart = self.autostart;
        cfg.language = self.lang.code().to_string();
        cfg
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let cfg = self.build_config();
        let lang = self.lang;
        self.app
            .update(cx, |s, cx| s.apply_config(cfg, lang, cx));
        self.app.update(cx, |s, _cx| s.options = None);
        window.remove_window();
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.app.update(cx, |s, _cx| s.options = None);
        window.remove_window();
    }

    fn text_row(&self, id: Field, label: String, cx: &mut Context<Self>) -> Div {
        let focused = self.focused == Some(id);
        let capturing = self.capturing && id == Field::Shortcut;
        let value = if capturing {
            "...".to_string()
        } else {
            self.field(id).to_string()
        };
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .px_2()
            .py_0p5()
            .child(div().w(px(210.0)).text_sm().child(label))
            .child(
                div()
                    .w(px(190.0))
                    .h(px(24.0))
                    .px_2()
                    .flex()
                    .items_center()
                    .border_1()
                    .border_color(if focused { rgb(0x2b6cb0) } else { rgb(0xcccccc) })
                    .bg(rgb(0xffffff))
                    .on_mouse_down(MouseButton::Left, cx.listener(move |view, _e, _w, cx| {
                        view.focused = Some(id);
                        view.capturing = id == Field::Shortcut;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .h(px(16.0))
                            .child(value_text(value))
                            .child(
                                // Blinking caret: a dark bar when focused & on, else an
                                // invisible slot matching the white field background.
                                div()
                                    .w(px(2.0))
                                    .h(px(16.0))
                                    .bg(if focused && self.caret_on {
                                        rgb(0x1a1a1a)
                                    } else {
                                        rgb(0xffffff)
                                    }),
                            ),
                    ),
            )
    }

    /// Open the native color picker for `is_bg`.
    ///
    /// `ChooseColorW` runs its own modal Windows message loop. gpui pumps its
    /// foreground tasks from inside its window procedure (a posted
    /// `WM_GPUI_TASK_*` message), so invoking the dialog from an event handler
    /// — or even a deferred task — nests that loop inside gpui's dispatch and
    /// crashes the Windows backend with an access violation (0xC0000005).
    ///
    /// To keep gpui entirely off the call stack while the dialog is open, run
    /// `pick_color` on the background executor (a Windows thread-pool thread
    /// with its own message pump), then apply the result on the main thread.
    /// The apply step is only a field update + `notify`, which is safe even
    /// inside the window procedure because it does not pump messages.
    fn open_color_picker(&mut self, is_bg: bool, cx: &mut Context<Self>) {
        let current = parse_color(if is_bg { &self.bg_color } else { &self.fg_color });
        let this = cx.entity().downgrade();
        App::spawn(&*cx, async move |cx| {
            // Run the modal dialog on the background executor (a Windows
            // thread-pool thread with its own message pump) so gpui's window
            // procedure is never on the call stack while ChooseColorW pumps.
            let picked = cx
                .background_executor()
                .spawn(async move { crate::winapi::pick_color(current) })
                .await;
            let Some(view) = this.upgrade() else { return };
            // Back on the main thread: a plain field update + notify pumps no
            // messages, so it is safe even inside gpui's window procedure.
            let _ = cx.update(|cx| {
                view.update(cx, |view, cx| {
                    if let Some((r, g, b)) = picked {
                        let hex = format!("#{:02x}{:02x}{:02x}", r, g, b);
                        if is_bg {
                            view.bg_color = hex;
                        } else {
                            view.fg_color = hex;
                        }
                        cx.notify();
                    }
                });
            });
        })
        .detach();
    }

    /// A color swatch row: shows the current color, click opens the native
    /// Windows color picker and updates the swatch on OK.
    fn color_row(&self, label: String, is_bg: bool, cx: &mut Context<Self>) -> Div {
        let hex = if is_bg {
            self.bg_color.clone()
        } else {
            self.fg_color.clone()
        };
        let (r, g, b) = parse_color(&hex);
        let swatch = rgb(((r as u32) << 16) | ((g as u32) << 8) | b as u32);
        let focus_id = if is_bg { Field::Bg } else { Field::Fg };
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .px_2()
            .py_0p5()
            .child(div().w(px(210.0)).text_sm().child(label))
            .child(
                div()
                    .w(px(190.0))
                    .h(px(24.0))
                    .border_1()
                    .border_color(if self.focused == Some(focus_id) {
                        rgb(0x2b6cb0)
                    } else {
                        rgb(0xcccccc)
                    })
                    .bg(swatch)
                    .on_mouse_down(MouseButton::Left, cx.listener(move |view, _e, _w, cx| {
                        // Move the caret out of any text field onto this swatch.
                        view.focused = Some(focus_id);
                        view.capturing = false;
                        cx.notify();
                        view.open_color_picker(is_bg, cx);
                    })),
            )
    }

    fn toggle_row(&self, label: String, on: bool, cx: &mut Context<Self>, id: Field) -> Div {
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .px_2()
            .py_0p5()
            .child(div().w(px(210.0)).text_sm().child(label))
            .child(
                div()
                    .w(px(190.0))
                    .h(px(24.0))
                    .px_2()
                    .flex()
                    .items_center()
                    .border_1()
                    .border_color(if self.focused == Some(id) {
                        rgb(0x2b6cb0)
                    } else {
                        rgb(0xcccccc)
                    })
                    .bg(rgb(0xffffff))
                    .on_mouse_down(MouseButton::Left, cx.listener(move |view, _e, _w, cx| {
                        view.focused = Some(id);
                        view.capturing = false;
                        match id {
                            Field::Block => view.block_fullscreen = !view.block_fullscreen,
                            Field::Autostart => view.autostart = !view.autostart,
                            _ => {}
                        }
                        cx.notify();
                    }))
                    .child(value_text(if on { "[x]" } else { "[  ]" })),
            )
    }

    fn lang_row(&self, label: String, cx: &mut Context<Self>) -> Div {
        let current = self.lang;

        // The closed field: current language plus a dropdown arrow.
        let field = div()
            .w_full()
            .h(px(24.0))
            .px_2()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .border_1()
            .border_color(if self.lang_open || self.focused == Some(Field::Lang) {
                rgb(0x2b6cb0)
            } else {
                rgb(0xcccccc)
            })
            .bg(rgb(0xffffff))
            .on_mouse_down(MouseButton::Left, cx.listener(|view, _e, _w, cx| {
                view.focused = Some(Field::Lang);
                view.capturing = false;
                view.lang_open = !view.lang_open;
                // Keep this click from reaching the root's click-outside handler.
                cx.stop_propagation();
                cx.notify();
            }))
            .child(value_text(current.display()))
            .child(value_text("▾").text_color(rgb(0x666666)));

        // The open list, rendered as a deferred overlay so it paints above the
        // rows below it. It is absolutely positioned from the wrapper's
        // top-left corner at exactly the field's height, so it sits flush
        // against the field's bottom edge. Being a sibling of the field (not a
        // child) also keeps clicks on the items out of the field's toggle
        // handler.
        let mut wrapper = div().w(px(190.0)).child(field);
        if self.lang_open {
            let mut menu = div()
                .w(px(190.0))
                .border_1()
                .border_color(rgb(0xcccccc))
                .bg(rgb(0xffffff));
            for lang in Lang::all() {
                let selected = lang == current;
                menu = menu.child(
                    div()
                        .px_2()
                        .py_1()
                        .line_height(px(18.0))
                        .bg(if selected { rgb(0xe8f0fb) } else { rgb(0xffffff) })
                        // Match the native ComboBox: items highlight on hover.
                        .hover(|s| s.bg(rgb(0x1a6fd4)).text_color(rgb(0xffffff)))
                        .on_mouse_down(MouseButton::Left, cx.listener(move |view, _e, _w, cx| {
                            view.lang = lang;
                            view.lang_open = false;
                            view.focused = Some(Field::Lang);
                            cx.notify();
                        }))
                        .child(lang.display()),
                );
            }
            wrapper = wrapper.child(
                deferred(
                    div()
                        .absolute()
                        .left(px(0.0))
                        .top(px(24.0))
                        .child(menu),
                )
                .with_priority(2),
            );
        }

        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .px_2()
            .py_0p5()
            .child(div().w(px(210.0)).text_sm().child(label))
            .child(wrapper)
    }
}

impl Render for OptionsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = |k: &str| self.i18n.t(k).to_string();

        let save = self.text_row(Field::Activity, t("options.activity_timeout"), cx);
        let fade = self.text_row(Field::Fade, t("options.fade_duration"), cx);
        let opacity = self.text_row(Field::Opacity, t("options.max_opacity"), cx);
        let bg = self.color_row(t("options.bg_color"), true, cx);
        let fg = self.color_row(t("options.fg_color"), false, cx);
        let size = self.text_row(Field::Size, t("options.text_size"), cx);
        let shortcut = self.text_row(Field::Shortcut, t("options.leave_shortcut"), cx);
        let lang_row = self.lang_row(t("options.language"), cx);
        let block = self.toggle_row(
            t("options.block_fullscreen"),
            self.block_fullscreen,
            cx,
            Field::Block,
        );
        let autostart =
            self.toggle_row(t("options.autostart"), self.autostart, cx, Field::Autostart);

        div()
            .size_full()
            .track_focus(&self.focus_handle)
            .flex()
            .flex_col()
            .p_3()
            .gap_0p5()
            .bg(rgb(0xf5f5f7))
            // Clicking anywhere outside the language dropdown closes it.
            .on_mouse_down(MouseButton::Left, cx.listener(|view, _e, _w, cx| {
                if view.lang_open {
                    view.lang_open = false;
                    cx.notify();
                }
            }))
            .child(save)
            .child(fade)
            .child(opacity)
            .child(bg)
            .child(fg)
            .child(size)
            .child(shortcut)
            .child(lang_row)
            .child(block)
            .child(autostart)
            .child(div().h(px(6.0)))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_end()
                    .gap_2()
                    .child(
                        div()
                            .px_3()
                            .py_1()
                            .rounded(px(4.0))
                            .border_1()
                            .border_color(rgb(0xcccccc))
                            .bg(rgb(0xffffff))
                            .on_mouse_down(MouseButton::Left, cx.listener(|view, _e, _w, cx| {
                                view.reset_form();
                                cx.notify();
                            }))
                            .child(t("options.reset")),
                    )
                    .child(
                        div()
                            .px_3()
                            .py_1()
                            .rounded(px(4.0))
                            .border_1()
                            .border_color(rgb(0xcccccc))
                            .bg(rgb(0xffffff))
                            .on_mouse_down(MouseButton::Left, cx.listener(|view, _e, w, cx| {
                                view.close(w, cx);
                            }))
                            .child(t("options.cancel")),
                    )
                    .child(
                        div()
                            .px_3()
                            .py_1()
                            .rounded(px(4.0))
                            .bg(rgb(0x2b6cb0))
                            .text_color(rgb(0xffffff))
                            .on_mouse_down(MouseButton::Left, cx.listener(|view, _e, w, cx| {
                                view.save(w, cx);
                            }))
                            .child(t("options.save")),
                    ),
            )
    }
}

fn normalize_color(input: &str, fallback: &str) -> String {
    let s = input.trim();
    let s = s.strip_prefix('#').unwrap_or(s);
    if s.len() == 6 && s.chars().all(|c| c.is_ascii_hexdigit()) {
        format!("#{}", s.to_ascii_lowercase())
    } else {
        fallback.to_string()
    }
}

