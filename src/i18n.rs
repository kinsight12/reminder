//! Compiled-in translations. Three text files embedded via include_str!.
use std::collections::HashMap;

const EN: &str = include_str!("../assets/en.txt");
const ZH_HANS: &str = include_str!("../assets/zh-Hans.txt");
const ZH_HANT: &str = include_str!("../assets/zh-Hant.txt");

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En,
    ZhHans,
    ZhHant,
}

impl Lang {
    pub fn from_str(s: &str) -> Self {
        match s {
            "zh-Hans" => Lang::ZhHans,
            "zh-Hant" => Lang::ZhHant,
            _ => Lang::En,
        }
    }
    pub fn code(&self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::ZhHans => "zh-Hans",
            Lang::ZhHant => "zh-Hant",
        }
    }
    /// Display names shown in the Options language selector (never translated).
    pub fn display(&self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::ZhHans => "简体中文",
            Lang::ZhHant => "繁體中文",
        }
    }
    pub fn all() -> [Lang; 3] {
        [Lang::En, Lang::ZhHans, Lang::ZhHant]
    }
}

#[derive(Clone)]
pub struct I18n {
    map: HashMap<String, String>,
}

impl I18n {
    pub fn new(lang: Lang) -> Self {
        let text = match lang {
            Lang::En => EN,
            Lang::ZhHans => ZH_HANS,
            Lang::ZhHant => ZH_HANT,
        };
        let mut map = HashMap::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                map.insert(k.trim().to_string(), v.trim().to_string());
            }
        }
        Self { map }
    }
    pub fn t<'a>(&'a self, key: &'a str) -> &'a str {
        self.map.get(key).map(|s| s.as_str()).unwrap_or(key)
    }
}
