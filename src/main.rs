#![windows_subsystem = "windows"]

mod about;
mod config;
mod i18n;
mod messages;
mod options;
mod overlay;
mod text_input;
mod winapi;

use std::time::Duration;

use gpui::prelude::*;
use gpui::single_instance::{SingleInstance, send_activate_to_existing};
use gpui::{
    App, Application, Bounds, Context, KeyBinding, Keystroke, QuitMode, SharedString,
    SystemPowerEvent, Task, Timer, TitlebarOptions, TrayMenuItem, WindowBackgroundAppearance,
    WindowBounds, WindowHandle, WindowKind, WindowOptions, px, size,
};

use crate::about::AboutView;
use crate::config::{Config, Message, MsgKind};
use crate::i18n::{I18n, Lang};
use crate::messages::MessagesView;
use crate::options::OptionsView;
use crate::overlay::OverlayView;

const APP_ID: &str = "reminder.app";
const HOTKEY_ID: u32 = 1;
const ICON_ACTIVE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/faders_active.ico"));
const ICON_INACTIVE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/faders_inactive.ico"));

/// Write panics to `reminder-error.log` next to the executable, since a release
/// GUI build has no console to show them on.
fn install_panic_log() {
    std::panic::set_hook(Box::new(|info| {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                if let Ok(mut file) = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(dir.join("reminder-error.log"))
                {
                    use std::io::Write;
                    let _ = writeln!(file, "panic: {info}");
                }
            }
        }
    }));
}

fn main() {
    install_panic_log();
    let _instance = match SingleInstance::acquire(APP_ID) {
        Ok(instance) => instance,
        Err(_) => {
            let _ = send_activate_to_existing(APP_ID);
            return;
        }
    };

    Application::new().run(|cx: &mut App| {
        cx.set_quit_mode(QuitMode::Explicit);

        let mut config = Config::load();
        // One-time reminders that already passed while the app was not running
        // are considered expired and never fire.
        config.expire_past_once();
        let lang = if config.language.is_empty() {
            Lang::from_str(&winapi::system_language())
        } else {
            Lang::from_str(&config.language)
        };
        let i18n = I18n::new(lang);

        let state = cx.new(|_cx| AppState {
            config,
            i18n,
            lang,
            active: true,
            paused_by_user: false,
            overlay: None,
            options: None,
            about: None,
            messages_window: None,
            tick: None,
            tick_generation: 0,
            break_elapsed_secs: 0,
        });

        // Persisted autostart preference.
        if state.read(cx).config.autostart {
            let _ = cx.set_auto_launch(APP_ID, true);
        }

        cx.set_tray_tooltip(state.read(cx).i18n.t("tray.tooltip"));
        state.update(cx, |s, cx| s.rebuild_menu(cx));

        // Tray menu actions.
        let st = state.clone();
        cx.on_tray_menu_action(move |id, cx| {
            st.update(cx, |s, cx| s.handle_menu(id.as_ref(), cx));
        });

        // Global hotkey -> Leave. Callback has no cx, so hop back via AsyncApp.
        let st_hk = state.clone();
        let async_app = cx.to_async();
        cx.on_global_hotkey(move |id| {
            if id == HOTKEY_ID {
                let st = st_hk.clone();
                let _ = async_app.update(|cx| {
                    st.update(cx, |s, cx| s.leave(cx));
                });
            }
        });
        state.update(cx, |s, cx| s.register_hotkey(cx));

        // Resume the timing cycle when the screen is unlocked.
        let st_pw = state.clone();
        cx.on_system_power_event(move |event, cx| {
            if event == SystemPowerEvent::UnlockScreen {
                st_pw.update(cx, |s, cx| s.resume_timing(cx));
            }
        });

        // Text editing keys used by the message editor's input fields.
        cx.bind_keys([
            KeyBinding::new("backspace", crate::text_input::Backspace, None),
            KeyBinding::new("delete", crate::text_input::Delete, None),
            KeyBinding::new("left", crate::text_input::Left, None),
            KeyBinding::new("right", crate::text_input::Right, None),
            KeyBinding::new("shift-left", crate::text_input::SelectLeft, None),
            KeyBinding::new("shift-right", crate::text_input::SelectRight, None),
            KeyBinding::new("ctrl-a", crate::text_input::SelectAll, None),
            KeyBinding::new("home", crate::text_input::Home, None),
            KeyBinding::new("end", crate::text_input::End, None),
            KeyBinding::new("ctrl-v", crate::text_input::Paste, None),
            KeyBinding::new("ctrl-c", crate::text_input::Copy, None),
            KeyBinding::new("ctrl-x", crate::text_input::Cut, None),
        ]);

        // Single global 2-second scheduler (active by default).
        state.update(cx, |s, cx| s.start_clock(cx));
    });
}

/// Shared application state, held in an `Entity` and shared with every window.
pub struct AppState {
    pub config: Config,
    pub i18n: I18n,
    pub lang: Lang,
    pub active: bool,
    /// True when the user turned Active off manually (as opposed to the timer
    /// having fired). Unlocking must not resume timing in that case.
    pub paused_by_user: bool,
    pub overlay: Option<WindowHandle<OverlayView>>,
    pub options: Option<WindowHandle<OptionsView>>,
    pub about: Option<WindowHandle<AboutView>>,
    pub messages_window: Option<WindowHandle<MessagesView>>,
    /// The single global scheduler; stopped while a reminder window is on
    /// screen and while the workstation is locked.
    pub tick: Option<Task<()>>,
    /// Incremented whenever the scheduler is stopped/replaced, so a stale
    /// wake-up can detect that it no longer owns the clock.
    pub tick_generation: u64,
    /// Seconds accumulated toward the next break reminder. Only advances while
    /// the scheduler runs, so time spent in reminders/lock does not count.
    pub break_elapsed_secs: u32,
}

impl AppState {
    fn t(&self, key: &str) -> SharedString {
        SharedString::from(self.i18n.t(key).to_string())
    }

    fn rebuild_menu(&mut self, cx: &mut Context<AppState>) {
        // Active -> pause glyph; inactive -> play glyph.
        cx.set_tray_icon(Some(if self.active {
            ICON_ACTIVE
        } else {
            ICON_INACTIVE
        }));
        cx.set_tray_menu(vec![
            TrayMenuItem::Toggle {
                label: self.t("tray.active"),
                checked: self.active,
                id: "active".into(),
            },
            TrayMenuItem::Action {
                label: self.t("tray.messages"),
                id: "messages".into(),
            },
            TrayMenuItem::Separator,
            TrayMenuItem::Action {
                label: self.t("tray.options"),
                id: "options".into(),
            },
            TrayMenuItem::Action {
                label: self.t("tray.about"),
                id: "about".into(),
            },
            TrayMenuItem::Separator,
            TrayMenuItem::Action {
                label: self.t("tray.leave"),
                id: "leave".into(),
            },
            TrayMenuItem::Action {
                label: self.t("tray.exit"),
                id: "exit".into(),
            },
            TrayMenuItem::Separator,
            TrayMenuItem::Action {
                label: self.t("tray.shutdown"),
                id: "shutdown".into(),
            },
        ]);
    }

    fn handle_menu(&mut self, id: &str, cx: &mut Context<AppState>) {
        match id {
            "active" => self.toggle_active(cx),
            "messages" => self.open_messages(cx),
            "options" => self.open_options(cx),
            "about" => self.open_about(cx),
            "leave" => self.leave(cx),
            "shutdown" => crate::winapi::shutdown_poweroff(),
            "exit" => {
                crate::winapi::remove_tray_icon();
                cx.quit();
            }
            _ => {}
        }
    }

    fn toggle_active(&mut self, cx: &mut Context<AppState>) {
        if self.active {
            self.active = false;
            self.paused_by_user = true;
            self.break_elapsed_secs = 0;
        } else {
            self.active = true;
            self.paused_by_user = false;
            self.break_elapsed_secs = 0;
            // Re-enabling Active dismisses a reminder that is currently shown.
            self.close_overlay(cx);
            self.start_clock(cx);
        }
        self.rebuild_menu(cx);
    }

    /// Start the single global scheduler. Any previous scheduler is cancelled
    /// through the generation bump, so only one timer is ever live.
    fn start_clock(&mut self, cx: &mut Context<AppState>) {
        self.tick = None;
        self.tick_generation = self.tick_generation.wrapping_add(1);
        let generation = self.tick_generation;
        let this = cx.entity().downgrade();
        let task = App::spawn(&*cx, async move |cx| {
            loop {
                Timer::after(Duration::from_secs(2)).await;
                let Some(this) = this.upgrade() else { break };
                let keep_running = match cx.update(|cx| {
                    this.update(cx, |s, cx| {
                        if s.tick_generation != generation {
                            return false;
                        }
                        s.on_tick(cx)
                    })
                }) {
                    Ok(keep) => keep,
                    Err(_) => break,
                };
                if !keep_running {
                    break;
                }
            }
        });
        self.tick = Some(task);
    }

    /// Stop the scheduler (reminder shown, or leaving/locking).
    fn stop_clock(&mut self) {
        self.tick = None;
        self.tick_generation = self.tick_generation.wrapping_add(1);
    }

    /// One 2-second check. At most one message fires per check; the scheduler
    /// stops whenever a reminder window is on screen or while locked.
    fn on_tick(&mut self, cx: &mut Context<AppState>) -> bool {
        // A reminder is still on screen (normally the clock was already
        // stopped when it opened; this also covers a stale handle).
        if let Some(handle) = self.overlay {
            if handle.read(&*cx).is_ok() {
                return false;
            }
            self.overlay = None;
        }

        if self.fire_due_message(cx) {
            return false;
        }

        // Message reminders ignore the Active switch; break reminders do not.
        if !self.active {
            return true;
        }

        self.break_elapsed_secs = self.break_elapsed_secs.saturating_add(2);
        let interval = self.config.activity_timeout.saturating_mul(60).max(1);
        if self.break_elapsed_secs < interval {
            return true;
        }
        if self.config.block_fullscreen && winapi::is_foreground_fullscreen() {
            // Don't interrupt a full-screen app; wait another full interval.
            self.break_elapsed_secs = 0;
            return true;
        }
        // Break reminder: checkmark disappears, overlay appears.
        self.active = false;
        self.paused_by_user = false;
        self.break_elapsed_secs = 0;
        self.rebuild_menu(cx);
        let label = self.i18n.t("overlay.break").to_string();
        self.open_overlay(cx, label, true);
        false
    }

    /// Fire at most one due message. Returns true when one was shown.
    fn fire_due_message(&mut self, cx: &mut Context<AppState>) -> bool {
        let now = winapi::now();
        let mut due: Option<usize> = None;
        for (index, message) in self.config.messages.iter().enumerate() {
            let is_due = match message.kind {
                MsgKind::Once => message.state != "1" && now.datetime >= message.at,
                kind => {
                    kind.matches_weekday(now.weekday)
                        && message.state != now.date
                        && now.time >= message.at
                }
            };
            if is_due {
                due = Some(index);
                break;
            }
        }
        let Some(index) = due else { return false };
        let label = self.config.messages[index].text.clone();
        match self.config.messages[index].kind {
            MsgKind::Once => self.config.messages[index].state = "1".into(),
            _ => self.config.messages[index].state = now.date,
        }
        let _ = self.config.save();
        self.open_overlay(cx, label, false);
        true
    }

    /// Called on unlock: restart the scheduler for messages, and resume break
    /// timing unless the user turned Active off manually.
    fn resume_timing(&mut self, cx: &mut Context<AppState>) {
        if !self.paused_by_user {
            self.active = true;
            self.break_elapsed_secs = 0;
            self.rebuild_menu(cx);
        }
        self.start_clock(cx);
    }

    fn open_overlay(&mut self, cx: &mut Context<AppState>, label: String, leave_on_timeout: bool) {
        if let Some(handle) = self.overlay {
            if handle.read(&*cx).is_ok() {
                return;
            }
            self.overlay = None;
        }
        let app = cx.entity().clone();
        let cfg = self.config.clone();
        // Cover only the work area so the Windows taskbar stays visible and on
        // top of the reminder.
        let bounds = cx
            .primary_display()
            .map(|d| d.visible_bounds())
            .unwrap_or_default();
        match cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                // `WindowKind::Overlay` crashes in fc-gpui's Windows backend when
                // the window is created; `PopUp` is the same topmost tool window
                // without that defect.
                kind: WindowKind::PopUp,
                titlebar: None,
                focus: true,
                show: true,
                window_background: WindowBackgroundAppearance::Transparent,
                ..Default::default()
            },
            move |_w, cx| cx.new(|cx| OverlayView::new(app, cfg, label, leave_on_timeout, cx)),
        ) {
            Ok(handle) => self.overlay = Some(handle),
            Err(e) => log_open_error("overlay", &e),
        }
    }

    fn close_overlay(&mut self, cx: &mut Context<AppState>) {
        if let Some(handle) = self.overlay.take() {
            // The overlay can ask to close itself from inside its own event
            // handlers, where removing the window is not allowed. Defer the
            // removal until the current update has finished.
            App::spawn(&*cx, async move |cx| {
                let _ = cx.update(|cx| {
                    let _ = handle.update(cx, |_view, window, _cx| window.remove_window());
                });
            })
            .detach();
        }
        // The scheduler is paused while a reminder is shown; resume it now.
        self.start_clock(cx);
    }

    fn open_options(&mut self, cx: &mut Context<AppState>) {
        // `Some` may hold a stale handle if the window was closed via the titlebar X,
        // which bypasses our OK/Cancel handlers. `read` fails once the window is gone.
        if let Some(h) = self.options {
            if h.read(&*cx).is_ok() {
                return;
            }
            self.options = None;
        }
        let app = cx.entity().clone();
        let cfg = self.config.clone();
        let lang = self.lang;
        let i18n = self.i18n.clone();
        let bounds = Bounds::centered(None, size(px(460.0), px(407.0)), cx);
        match cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                kind: WindowKind::Normal,
                titlebar: Some(TitlebarOptions {
                    title: Some(self.i18n.t("options.title").to_string().into()),
                    ..Default::default()
                }),
                focus: true,
                show: true,
                ..Default::default()
            },
            move |_w, cx| cx.new(|cx| OptionsView::new(app, cfg, lang, i18n, cx)),
        ) {
            Ok(handle) => self.options = Some(handle),
            Err(e) => log_open_error("options", &e),
        }
    }

    fn open_about(&mut self, cx: &mut Context<AppState>) {
        if let Some(h) = self.about {
            if h.read(&*cx).is_ok() {
                return;
            }
            self.about = None;
        }
        let app = cx.entity().clone();
        let i18n = self.i18n.clone();
        let bounds = Bounds::centered(None, size(px(360.0), px(220.0)), cx);
        match cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                kind: WindowKind::Normal,
                titlebar: Some(TitlebarOptions {
                    title: Some(self.i18n.t("about.title").to_string().into()),
                    ..Default::default()
                }),
                focus: true,
                show: true,
                ..Default::default()
            },
            move |_w, cx| cx.new(|cx| AboutView::new(app, i18n, cx)),
        ) {
            Ok(handle) => self.about = Some(handle),
            Err(e) => log_open_error("about", &e),
        }
    }

    fn open_messages(&mut self, cx: &mut Context<AppState>) {
        if let Some(h) = self.messages_window {
            if h.read(&*cx).is_ok() {
                return;
            }
            self.messages_window = None;
        }
        let app = cx.entity().clone();
        let messages = self.config.messages.clone();
        let i18n = self.i18n.clone();
        let bounds = Bounds::centered(None, size(px(720.0), px(460.0)), cx);
        match cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                kind: WindowKind::Normal,
                titlebar: Some(TitlebarOptions {
                    title: Some(self.i18n.t("messages.title").to_string().into()),
                    ..Default::default()
                }),
                focus: true,
                show: true,
                ..Default::default()
            },
            move |_w, cx| cx.new(|cx| MessagesView::new(app, messages, i18n, cx)),
        ) {
            Ok(handle) => self.messages_window = Some(handle),
            Err(e) => log_open_error("messages", &e),
        }
    }

    fn leave(&mut self, _cx: &mut Context<AppState>) {
        // No scheduling while the workstation is locked.
        self.stop_clock();
        winapi::lock_workstation();
        winapi::turn_off_display();
        // UnlockScreen will fire and restart the scheduler.
    }

    fn register_hotkey(&mut self, cx: &mut Context<AppState>) {
        cx.unregister_global_hotkey(HOTKEY_ID);
        if let Ok(ks) = Keystroke::parse(&self.config.leave_shortcut) {
            let _ = cx.register_global_hotkey(HOTKEY_ID, &ks);
        }
    }

    /// Apply a new config coming from the Options dialog.
    pub fn apply_config(&mut self, mut cfg: Config, lang: Lang, cx: &mut Context<AppState>) {
        let interval_changed = self.config.activity_timeout != cfg.activity_timeout;
        // The Options dialog never edits messages; keep the current list.
        cfg.messages = self.config.messages.clone();
        self.config = cfg;
        self.lang = lang;
        self.i18n = I18n::new(lang);
        let _ = self.config.save();
        let _ = cx.set_auto_launch(APP_ID, self.config.autostart);
        self.register_hotkey(cx);
        self.rebuild_menu(cx);
        cx.set_tray_tooltip(self.i18n.t("tray.tooltip"));
        // Push the new settings to a reminder that is currently on screen.
        if let Some(handle) = self.overlay {
            let cfg = self.config.clone();
            let label = self.i18n.t("overlay.break").to_string();
            let _ = handle.update(cx, |view, _window, cx| view.set_config(cfg, label, cx));
        }
        // A changed activity interval restarts the countdown from zero, but
        // only while monitoring is on and only when the interval actually changed.
        if self.active && interval_changed {
            self.break_elapsed_secs = 0;
        }
    }

    /// Apply the message list coming from the Messages window.
    pub fn apply_messages(&mut self, messages: Vec<Message>, _cx: &mut Context<AppState>) {
        self.config.messages = messages;
        let _ = self.config.save();
    }
}

/// Diagnostic: record why a window failed to open, next to the exe.
fn log_open_error(which: &str, err: &dyn std::fmt::Debug) {
    use std::io::Write;
    let dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_default();
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("reminder-error.log"))
    {
        let _ = writeln!(f, "{}: {:?}", which, err);
    }
}
