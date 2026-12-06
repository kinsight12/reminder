//! Tray "Messages" window: list, add, edit and delete user reminders, plus the
//! modal-like editor window opened for a single reminder.
use gpui::prelude::*;
use gpui::{
    App, Bounds, Context, Div, Entity, Focusable, MouseButton, TitlebarOptions, Window,
    WindowHandle, WindowOptions, deferred, div, px, rgb, size,
};

use crate::config::{Message, MsgKind};
use crate::i18n::I18n;
use crate::text_input::TextInput;
use crate::winapi;
use crate::AppState;

const ALL_KINDS: [MsgKind; 10] = [
    MsgKind::Once,
    MsgKind::Daily,
    MsgKind::Workday,
    MsgKind::Monday,
    MsgKind::Tuesday,
    MsgKind::Wednesday,
    MsgKind::Thursday,
    MsgKind::Friday,
    MsgKind::Saturday,
    MsgKind::Sunday,
];

fn kind_label(i18n: &I18n, kind: MsgKind) -> String {
    let key = match kind {
        MsgKind::Once => "messages.once",
        MsgKind::Daily => "messages.daily",
        MsgKind::Workday => "messages.workday",
        MsgKind::Monday => "messages.monday",
        MsgKind::Tuesday => "messages.tuesday",
        MsgKind::Wednesday => "messages.wednesday",
        MsgKind::Thursday => "messages.thursday",
        MsgKind::Friday => "messages.friday",
        MsgKind::Saturday => "messages.saturday",
        MsgKind::Sunday => "messages.sunday",
    };
    i18n.t(key).to_string()
}

pub struct MessagesView {
    app: Entity<AppState>,
    i18n: I18n,
    messages: Vec<Message>,
    selected: Option<usize>,
    edit: Option<WindowHandle<EditMessageView>>,
}

impl MessagesView {
    pub fn new(app: Entity<AppState>, messages: Vec<Message>, i18n: I18n, _cx: &mut Context<Self>) -> Self {
        Self {
            app,
            i18n,
            messages,
            selected: None,
            edit: None,
        }
    }

    fn persist(&mut self, cx: &mut Context<Self>) {
        let messages = self.messages.clone();
        self.app
            .update(cx, |state, cx| state.apply_messages(messages, cx));
    }

    /// Apply a message coming back from the editor window.
    pub fn commit_edit(&mut self, index: Option<usize>, mut message: Message, cx: &mut Context<Self>) {
        // A reminder created/edited with an already-past time should not fire
        // immediately: mark it fired (one-time) or as done for today
        // (recurring).
        let now = winapi::now();
        match message.kind {
            MsgKind::Once => {
                if now.datetime >= message.at {
                    message.state = "1".into();
                }
            }
            kind => {
                if kind.matches_weekday(now.weekday) && now.time >= message.at {
                    message.state = now.date;
                }
            }
        }
        let selected = match index {
            Some(i) if i < self.messages.len() => {
                self.messages[i] = message;
                i
            }
            _ => {
                self.messages.push(message);
                self.messages.len() - 1
            }
        };
        self.selected = Some(selected);
        self.persist(cx);
        cx.notify();
    }

    fn delete_selected(&mut self, cx: &mut Context<Self>) {
        let Some(index) = self.selected else { return };
        if index >= self.messages.len() {
            return;
        }
        self.messages.remove(index);
        self.selected = if self.messages.is_empty() {
            None
        } else {
            Some(index.min(self.messages.len() - 1))
        };
        self.persist(cx);
        cx.notify();
    }

    fn open_edit(&mut self, index: Option<usize>, cx: &mut Context<Self>) {
        if let Some(handle) = self.edit {
            if handle.read(&*cx).is_ok() {
                return;
            }
            self.edit = None;
        }
        let source = match index {
            Some(i) if i < self.messages.len() => self.messages[i].clone(),
            _ => Message {
                kind: MsgKind::Daily,
                at: "09:00:00".into(),
                state: String::new(),
                text: String::new(),
            },
        };
        let parent = cx.entity().clone();
        let i18n = self.i18n.clone();
        let title = if index.is_some() {
            self.i18n.t("message_edit.edit").to_string()
        } else {
            self.i18n.t("message_edit.new").to_string()
        };
        let bounds = Bounds::centered(None, size(px(440.0), px(368.0)), cx);
        match cx.open_window(
            WindowOptions {
                window_bounds: Some(gpui::WindowBounds::Windowed(bounds)),
                kind: gpui::WindowKind::Normal,
                titlebar: Some(TitlebarOptions {
                    title: Some(title.into()),
                    ..Default::default()
                }),
                focus: true,
                show: true,
                ..Default::default()
            },
            move |_w, cx| cx.new(|cx| EditMessageView::new(parent, index, source, i18n, cx)),
        ) {
            Ok(handle) => {
                let _ = handle.update(cx, |view, window, cx| {
                    let focus = view.content.read(cx).focus_handle(cx);
                    window.focus(&focus);
                });
                self.edit = Some(handle);
            }
            Err(_) => {}
        }
    }
}

fn cell(text: String, width: Option<f32>) -> Div {
    let base = div()
        .h_full()
        .flex()
        .items_center()
        .px_2()
        .text_sm()
        .overflow_hidden()
        .whitespace_nowrap();
    match width {
        Some(w) => base.w(px(w)).child(text),
        None => base.flex_1().child(text),
    }
}

impl Render for MessagesView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _ = window;
        let t = |k: &str| self.i18n.t(k).to_string();
        let now = winapi::now();

        let header = div()
            .flex()
            .flex_row()
            .h(px(28.0))
            .bg(rgb(0xeeeeee))
            .border_b_1()
            .border_color(rgb(0xd0d0d0))
            .child(cell(t("messages.index"), Some(56.0)))
            .child(cell(t("messages.time"), Some(200.0)))
            .child(cell(t("messages.type"), Some(110.0)))
            .child(cell(t("messages.content"), None));

        let mut list = div()
            .id("messages-table")
            .flex()
            .flex_col()
            .flex_1()
            .overflow_y_scroll()
            .border_1()
            .border_color(rgb(0xd0d0d0))
            .bg(rgb(0xffffff))
            .child(header);

        if self.messages.is_empty() {
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .py_6()
                    .text_sm()
                    .text_color(rgb(0x999999))
                    .child(t("messages.empty")),
            );
        }

        for (index, message) in self.messages.iter().enumerate() {
            let selected = self.selected == Some(index);
            let type_label = kind_label(&self.i18n, message.kind);
            let expired = message.kind == MsgKind::Once
                && (message.state == "1" || now.datetime > message.at);

            let type_text = div()
                .text_sm()
                .when(expired, |this| this.line_through())
                .child(type_label);
            let type_cell = div()
                .w(px(110.0))
                .h_full()
                .flex()
                .items_center()
                .px_2()
                .overflow_hidden()
                .whitespace_nowrap()
                .child(type_text);

            list = list.child(
                div()
                    .flex()
                    .flex_row()
                    .h(px(28.0))
                    .border_b_1()
                    .border_color(rgb(0xefefef))
                    .bg(if selected { rgb(0xdbe9ff) } else { rgb(0xffffff) })
                    .hover(|style| style.bg(rgb(0xf2f7ff)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |view, _e, _w, cx| {
                            view.selected = Some(index);
                            cx.notify();
                        }),
                    )
                    .child(cell((index + 1).to_string(), Some(56.0)))
                    .child(cell(message.at.clone(), Some(200.0)))
                    .child(type_cell)
                    .child(cell(message.text.clone(), None)),
            );
        }

        let button = |label: String| {
            div()
                .px_3()
                .py_1()
                .rounded(px(4.0))
                .border_1()
                .border_color(rgb(0xcccccc))
                .bg(rgb(0xffffff))
                .child(label)
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .bg(rgb(0xf5f5f7))
            .child(list)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_end()
                    .gap_2()
                    .child(
                        button(t("messages.add")).on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|view, _e, _w, cx| view.open_edit(None, cx)),
                        ),
                    )
                    .child(
                        button(t("messages.edit")).on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|view, _e, _w, cx| {
                                if let Some(index) = view.selected {
                                    view.open_edit(Some(index), cx);
                                }
                            }),
                        ),
                    )
                    .child(
                        button(t("messages.delete")).on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|view, _e, _w, cx| view.delete_selected(cx)),
                        ),
                    )
                    .child(
                        button(t("messages.close")).on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|view, _e, window, cx| {
                                view.app.update(cx, |state, _cx| state.messages_window = None);
                                window.remove_window();
                            }),
                        ),
                    ),
            )
    }
}

pub struct EditMessageView {
    parent: Entity<MessagesView>,
    index: Option<usize>,
    i18n: I18n,
    kind: MsgKind,
    kind_open: bool,
    date: Entity<TextInput>,
    time: Entity<TextInput>,
    content: Entity<TextInput>,
    error: bool,
}

impl EditMessageView {
    pub fn new(
        parent: Entity<MessagesView>,
        index: Option<usize>,
        message: Message,
        i18n: I18n,
        cx: &mut Context<Self>,
    ) -> Self {
        let today = winapi::now().date;
        let (date_text, time_text) = match message.kind {
            MsgKind::Once => message
                .at
                .split_once(' ')
                .map(|(date, time)| (date.to_string(), time.to_string()))
                .unwrap_or((today.clone(), "09:00:00".to_string())),
            _ => (today.clone(), message.at.clone()),
        };
        let date_hint = i18n.t("message_edit.hint_date").to_string();
        let time_hint = i18n.t("message_edit.hint_time").to_string();
        let date = cx.new(|cx| TextInput::new(date_text, date_hint, cx));
        let time = cx.new(|cx| TextInput::new(time_text, time_hint, cx));
        let content = cx.new(|cx| TextInput::new(message.text.clone(), String::new(), cx));
        Self {
            parent,
            index,
            i18n,
            kind: message.kind,
            kind_open: false,
            date,
            time,
            content,
            error: false,
        }
    }

    fn input_field(&self, input: &Entity<TextInput>, cx: &App, window: &Window) -> Div {
        let focused = input.read(cx).focus_handle(cx).is_focused(window);
        div()
            .flex_1()
            .h(px(24.0))
            .px_1()
            .border_1()
            .border_color(if focused { rgb(0x2b6cb0) } else { rgb(0xcccccc) })
            .bg(rgb(0xffffff))
            .child(input.clone())
    }

    fn row(label: String, control: Div) -> Div {
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(div().w(px(72.0)).text_sm().child(label))
            .child(control)
    }

    fn kind_row(&self, cx: &mut Context<Self>) -> Div {
        let t = |k: &str| self.i18n.t(k).to_string();
        let label = kind_label(&self.i18n, self.kind);
        let field = div()
            .w_full()
            .h(px(24.0))
            .px_2()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .border_1()
            .border_color(if self.kind_open { rgb(0x2b6cb0) } else { rgb(0xcccccc) })
            .bg(rgb(0xffffff))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|view, _e, _w, cx| {
                    view.kind_open = !view.kind_open;
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .child(div().text_sm().child(label))
            .child(div().text_sm().text_color(rgb(0x666666)).child("▾"));

        let mut wrapper = div().flex_1().child(field);
        if self.kind_open {
            let mut menu = div()
                .w_full()
                .border_1()
                .border_color(rgb(0xcccccc))
                .bg(rgb(0xffffff));
            for kind in ALL_KINDS {
                let selected = kind == self.kind;
                let label = kind_label(&self.i18n, kind);
                menu = menu.child(
                    div()
                        .px_2()
                        .py_1()
                        .text_sm()
                        .line_height(px(18.0))
                        .bg(if selected { rgb(0xe8f0fb) } else { rgb(0xffffff) })
                        .hover(|style| style.bg(rgb(0x1a6fd4)).text_color(rgb(0xffffff)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |view, _e, _w, cx| {
                                view.kind = kind;
                                view.kind_open = false;
                                cx.notify();
                            }),
                        )
                        .child(label),
                );
            }
            wrapper = wrapper.child(
                deferred(
                    div().absolute().left(px(0.0)).top(px(24.0)).w_full().child(menu),
                )
                .with_priority(2),
            );
        }

        Self::row(t("message_edit.type"), wrapper)
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(time) = parse_time(self.time.read(cx).content()) else {
            self.error = true;
            cx.notify();
            return;
        };
        let at = if self.kind == MsgKind::Once {
            let Some(date) = parse_date(self.date.read(cx).content()) else {
                self.error = true;
                cx.notify();
                return;
            };
            format!("{} {}", date, time)
        } else {
            time
        };
        let text = self.content.read(cx).content().to_string();
        let message = Message {
            kind: self.kind,
            at,
            state: String::new(),
            text,
        };
        let index = self.index;
        self.parent
            .update(cx, |view, cx| view.commit_edit(index, message, cx));
        window.remove_window();
    }
}

impl Render for EditMessageView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = |k: &str| self.i18n.t(k).to_string();
        let kind_row = self.kind_row(cx);
        let date_field = self.input_field(&self.date, cx, window);
        let time_field = self.input_field(&self.time, cx, window);
        let content_field = self.input_field(&self.content, cx, window);

        let button = |label: String| {
            div()
                .px_3()
                .py_1()
                .rounded(px(4.0))
                .border_1()
                .border_color(rgb(0xcccccc))
                .bg(rgb(0xffffff))
                .child(label)
        };

        let mut root = div()
            .size_full()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .bg(rgb(0xf5f5f7))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|view, _e, _w, cx| {
                    if view.kind_open {
                        view.kind_open = false;
                        cx.notify();
                    }
                }),
            )
            .child(kind_row);

        if self.kind == MsgKind::Once {
            root = root.child(Self::row(t("message_edit.date"), date_field));
        }
        root = root
            .child(Self::row(t("message_edit.time"), time_field))
            .child(Self::row(t("message_edit.content"), content_field));

        if self.error {
            root = root.child(
                div()
                    .text_sm()
                    .text_color(rgb(0xc0392b))
                    .child(t("message_edit.invalid")),
            );
        } else {
            root = root.child(div().h(px(16.0)));
        }

        root.child(
            div()
                .flex()
                .flex_row()
                .justify_end()
                .gap_2()
                .child(button(t("message_edit.cancel")).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|_view, _e, window, _cx| window.remove_window()),
                ))
                .child(
                    div()
                        .px_3()
                        .py_1()
                        .rounded(px(4.0))
                        .bg(rgb(0x2b6cb0))
                        .text_color(rgb(0xffffff))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|view, _e, window, cx| view.save(window, cx)),
                        )
                        .child(t("message_edit.ok")),
                ),
        )
    }
}

/// Parse "H[:M[:S]]" into a zero-padded "HH:MM:SS".
fn parse_time(input: &str) -> Option<String> {
    let parts: Vec<&str> = input.trim().split(':').collect();
    if parts.len() < 2 || parts.len() > 3 {
        return None;
    }
    let hour: u32 = parts[0].parse().ok()?;
    let minute: u32 = parts[1].parse().ok()?;
    let second: u32 = match parts.get(2) {
        Some(part) if !part.is_empty() => part.parse().ok()?,
        _ => 0,
    };
    if hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    Some(format!("{:02}:{:02}:{:02}", hour, minute, second))
}

/// Parse "Y-M-D" into a zero-padded "YYYY-MM-DD".
fn parse_date(input: &str) -> Option<String> {
    let parts: Vec<&str> = input.trim().split('-').collect();
    if parts.len() != 3 {
        return None;
    }
    let year: i32 = parts[0].parse().ok()?;
    let month: u32 = parts[1].parse().ok()?;
    let day: u32 = parts[2].parse().ok()?;
    if !(1970..=9999).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    Some(format!("{:04}-{:02}-{:02}", year, month, day))
}
