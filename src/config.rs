//! Read/write `reminder.ini` next to the executable. Minimal parser, no deps.
use std::fs;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MsgKind {
    /// Fires once at an absolute date and time.
    Once,
    /// Fires every day at a time of day.
    Daily,
    /// Fires Monday through Friday at a time of day.
    Workday,
    /// Fires every Monday at a time of day.
    Monday,
    /// Fires every Tuesday at a time of day.
    Tuesday,
    /// Fires every Wednesday at a time of day.
    Wednesday,
    /// Fires every Thursday at a time of day.
    Thursday,
    /// Fires every Friday at a time of day.
    Friday,
    /// Fires every Saturday at a time of day.
    Saturday,
    /// Fires every Sunday at a time of day.
    Sunday,
}

impl MsgKind {
    pub fn code(&self) -> &'static str {
        match self {
            MsgKind::Once => "once",
            MsgKind::Daily => "daily",
            MsgKind::Workday => "workday",
            MsgKind::Monday => "mon",
            MsgKind::Tuesday => "tue",
            MsgKind::Wednesday => "wed",
            MsgKind::Thursday => "thu",
            MsgKind::Friday => "fri",
            MsgKind::Saturday => "sat",
            MsgKind::Sunday => "sun",
        }
    }

    fn from_code(code: &str) -> Option<Self> {
        match code {
            "once" => Some(MsgKind::Once),
            "daily" => Some(MsgKind::Daily),
            "workday" => Some(MsgKind::Workday),
            "mon" => Some(MsgKind::Monday),
            "tue" => Some(MsgKind::Tuesday),
            "wed" => Some(MsgKind::Wednesday),
            "thu" => Some(MsgKind::Thursday),
            "fri" => Some(MsgKind::Friday),
            "sat" => Some(MsgKind::Saturday),
            "sun" => Some(MsgKind::Sunday),
            _ => None,
        }
    }

    /// Whether a reminder of this kind fires on the given weekday
    /// (0 = Sunday .. 6 = Saturday, matching `SYSTEMTIME::wDayOfWeek`).
    pub fn matches_weekday(&self, weekday: u16) -> bool {
        match self {
            MsgKind::Daily => true,
            MsgKind::Workday => (1..=5).contains(&weekday),
            MsgKind::Monday => weekday == 1,
            MsgKind::Tuesday => weekday == 2,
            MsgKind::Wednesday => weekday == 3,
            MsgKind::Thursday => weekday == 4,
            MsgKind::Friday => weekday == 5,
            MsgKind::Saturday => weekday == 6,
            MsgKind::Sunday => weekday == 0,
            MsgKind::Once => false,
        }
    }
}

/// A user-defined reminder.
#[derive(Clone, Debug)]
pub struct Message {
    pub kind: MsgKind,
    /// `Once`: "YYYY-MM-DD HH:MM:SS"; recurring: "HH:MM:SS".
    pub at: String,
    /// `Once`: "1" once fired, "0" otherwise; recurring: last fired date
    /// "YYYY-MM-DD", empty if never fired.
    pub state: String,
    pub text: String,
}

impl Message {
    fn parse(value: &str) -> Option<Self> {
        // The content is last so it may itself contain '|'.
        let mut parts = value.splitn(4, '|');
        let kind = MsgKind::from_code(parts.next()?.trim())?;
        let at = parts.next()?.trim().to_string();
        let state = parts.next()?.trim().to_string();
        let text = parts.next().unwrap_or("").to_string();
        Some(Self {
            kind,
            at,
            state,
            text,
        })
    }
}

#[derive(Clone, Debug)]
pub struct Config {
    pub activity_timeout: u32, // minutes between reminders
    pub fade_duration: u32,    // seconds the overlay stays visible
    pub max_opacity: u32,      // 0..100
    pub bg_color: String,      // "#rrggbb"
    pub fg_color: String,      // "#rrggbb"
    pub text_size: f32,        // clock font size in px
    pub block_fullscreen: bool,
    pub leave_shortcut: String, // keystroke string, e.g. "ctrl-l"
    pub language: String,       // "" = follow system, else "en"/"zh-Hans"/"zh-Hant"
    pub autostart: bool,
    pub messages: Vec<Message>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            activity_timeout: 45,
            fade_duration: 60,
            max_opacity: 50,
            bg_color: "#2c3e50".into(),
            fg_color: "#ecf0f1".into(),
            text_size: 56.0,
            block_fullscreen: true,
            leave_shortcut: "ctrl-l".into(),
            language: String::new(),
            autostart: false,
            messages: Vec::new(),
        }
    }
}

pub fn ini_path() -> PathBuf {
    let exe = std::env::current_exe().expect("current_exe");
    exe.parent().expect("exe parent").join("reminder.ini")
}

impl Config {
    pub fn load() -> Self {
        let path = ini_path();
        let mut cfg = Config::default();
        let mut messages: Vec<(usize, Message)> = Vec::new();
        match fs::read_to_string(&path) {
            Ok(text) => {
                for line in text.lines() {
                    let line = line.trim();
                    if line.is_empty() || line.starts_with('#') || line.starts_with('[') {
                        continue;
                    }
                    if let Some((k, v)) = line.split_once('=') {
                        let k = k.trim();
                        let v = v.trim();
                        if let Some(index) = k.strip_prefix("message.") {
                            if let (Ok(index), Some(message)) = (index.parse(), Message::parse(v)) {
                                messages.push((index, message));
                            }
                            continue;
                        }
                        match k {
                            "activity_timeout" => cfg.activity_timeout = v.parse().unwrap_or(cfg.activity_timeout),
                            "fade_duration" => cfg.fade_duration = v.parse().unwrap_or(cfg.fade_duration),
                            "max_opacity" => cfg.max_opacity = v.parse().unwrap_or(cfg.max_opacity),
                            "bg_color" => cfg.bg_color = v.into(),
                            "fg_color" => cfg.fg_color = v.into(),
                            "text_size" => cfg.text_size = v.parse().unwrap_or(cfg.text_size),
                            "block_fullscreen" => cfg.block_fullscreen = v == "true",
                            "leave_shortcut" => cfg.leave_shortcut = v.into(),
                            "language" => cfg.language = v.into(),
                            "autostart" => cfg.autostart = v == "true",
                            _ => {}
                        }
                    }
                }
            }
            Err(_) => {
                let _ = cfg.save();
            }
        }
        messages.sort_by_key(|(index, _)| *index);
        cfg.messages = messages.into_iter().map(|(_, message)| message).collect();
        cfg
    }

    pub fn save(&self) -> std::io::Result<()> {
        let mut text = format!(
            "activity_timeout={}\nfade_duration={}\nmax_opacity={}\nbg_color={}\nfg_color={}\ntext_size={}\nblock_fullscreen={}\nleave_shortcut={}\nlanguage={}\nautostart={}\n",
            self.activity_timeout,
            self.fade_duration,
            self.max_opacity,
            self.bg_color,
            self.fg_color,
            self.text_size,
            self.block_fullscreen,
            self.leave_shortcut,
            self.language,
            self.autostart,
        );
        for (index, message) in self.messages.iter().enumerate() {
            text.push_str(&format!(
                "message.{}={}|{}|{}|{}\n",
                index,
                message.kind.code(),
                message.at,
                message.state,
                message.text
            ));
        }
        fs::write(ini_path(), text)
    }

    /// Mark one-time messages whose time has already passed as fired, so they
    /// are shown with a strikethrough instead of firing after a late start.
    pub fn expire_past_once(&mut self) {
        let now = crate::winapi::now();
        let mut changed = false;
        for message in &mut self.messages {
            if message.kind == MsgKind::Once && message.state != "1" && message.at <= now.datetime {
                message.state = "1".into();
                changed = true;
            }
        }
        if changed {
            let _ = self.save();
        }
    }
}

/// Parse "#rrggbb" -> (r, g, b).
pub fn parse_color(s: &str) -> (u8, u8, u8) {
    let s = s.trim_start_matches('#');
    if s.len() == 6 {
        let r = u8::from_str_radix(&s[0..2], 16).unwrap_or(0);
        let g = u8::from_str_radix(&s[2..4], 16).unwrap_or(0);
        let b = u8::from_str_radix(&s[4..6], 16).unwrap_or(0);
        (r, g, b)
    } else {
        (0, 0, 0)
    }
}
