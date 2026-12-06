use gpui::prelude::*;
use gpui::{
    App, Context, Entity, MouseButton, Subscription, Task, Timer, Window, div, px, rgb, rgba,
};
use std::time::Duration;

use crate::config::{parse_color, Config};
use crate::winapi::local_time_hhmm;
use crate::AppState;

/// Full-screen, always-on-top, translucent reminder overlay.
/// Shows a centered `HH:MM` clock. Dismissed by any key, any mouse click,
/// or automatically after `fade_duration` seconds.
/// Minimum time the reminder stays on screen, during which input is ignored.
const MIN_VISIBLE_SECS: u64 = 3;

pub struct OverlayView {
    app: Entity<AppState>,
    /// Snapshot of the settings to draw with. `AppState` is mutably borrowed
    /// while this window is being opened, so `render` must not read it; the
    /// snapshot is refreshed by `AppState::apply_config` instead.
    config: Config,
    /// Localized break message shown next to the clock (break reminders only).
    label: String,
    /// Break reminders call `leave` when the overlay times out; message
    /// reminders simply close.
    leave_on_timeout: bool,
    /// False during the first [`MIN_VISIBLE_SECS`]; input is ignored until then.
    interactive: bool,
    _keys: Subscription,
    _clock: Task<()>,
    _arm: Task<()>,
    _timeout: Task<()>,
}

impl OverlayView {
    pub fn new(
        app: Entity<AppState>,
        config: Config,
        label: String,
        leave_on_timeout: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        // Close on any keystroke while this window is focused, but only once
        // the reminder has been on screen long enough to be noticed.
        let app_k = app.clone();
        let _keys = cx.observe_keystrokes(move |view, _event, _window, cx| {
            if view.interactive {
                app_k.update(cx, |s, cx| s.close_overlay(cx));
            }
        });

        // Tick the clock once per second while the view is alive.
        let this = cx.entity().downgrade();
        let _clock = App::spawn(&*cx, async move |cx| loop {
            Timer::after(Duration::from_secs(1)).await;
            let Some(view) = this.upgrade() else { break };
            let _ = cx.update(|cx| {
                view.update(cx, |_view, cx| cx.notify());
            });
        });

        // Ignore mouse and keyboard input for the first seconds so the break
        // cannot be dismissed by a stray click or keystroke.
        let this = cx.entity().downgrade();
        let _arm = App::spawn(&*cx, async move |cx| {
            Timer::after(Duration::from_secs(MIN_VISIBLE_SECS)).await;
            let Some(view) = this.upgrade() else { return };
            let _ = cx.update(|cx| {
                view.update(cx, |view, cx| {
                    view.interactive = true;
                    cx.notify();
                });
            });
        });

        // When the break ends without any input, break reminders go straight to
        // Leave; message reminders just disappear.
        let app_t = app.clone();
        let dur = Duration::from_secs(config.fade_duration.max(MIN_VISIBLE_SECS as u32) as u64);
        let _timeout = App::spawn(&*cx, async move |cx| {
            Timer::after(dur).await;
            let _ = cx.update(|cx| {
                app_t.update(cx, |s, cx| {
                    s.close_overlay(cx);
                    if leave_on_timeout {
                        s.leave(cx);
                    }
                });
            });
        });

        Self {
            app,
            config,
            label,
            leave_on_timeout,
            interactive: false,
            _keys,
            _clock,
            _arm,
            _timeout,
        }
    }

    /// Refresh the settings used by a reminder that is currently on screen.
    /// The break label is only applied to break reminders; a message reminder
    /// keeps the text it was opened with.
    pub fn set_config(&mut self, config: Config, break_label: String, cx: &mut Context<Self>) {
        self.config = config;
        if !self.leave_on_timeout {
            cx.notify();
            return;
        }
        self.label = break_label;
        cx.notify();
    }

    fn bg_rgba(config: &Config) -> u32 {
        let (r, g, b) = parse_color(&config.bg_color);
        let a = ((config.max_opacity as u32 * 255) / 100).min(255) as u8;
        ((r as u32) << 24) | ((g as u32) << 16) | ((b as u32) << 8) | (a as u32)
    }

    fn fg_rgb(config: &Config) -> u32 {
        let (r, g, b) = parse_color(&config.fg_color);
        ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
    }
}

impl Render for OverlayView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let app = self.app.clone();
        // Draw from the view's own snapshot; reading `AppState` here would
        // re-borrow it while the reminder window is being opened.
        let config = &self.config;
        let text_size = config.text_size;
        let bg = Self::bg_rgba(config);
        let fg = Self::fg_rgb(config);
        let time = local_time_hhmm();
        let text = format!("{}  {}", time, self.label);

        div()
            .size_full()
            .flex()
            .justify_center()
            .items_center()
            .bg(rgba(bg))
            .on_mouse_down(MouseButton::Left, cx.listener(move |view, _event, _window, cx| {
                if view.interactive {
                    app.update(cx, |s, cx| s.close_overlay(cx));
                }
            }))
            .child(div().text_color(rgb(fg)).text_size(px(text_size)).child(text))
    }
}
