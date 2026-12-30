//! Interface language. Each string carries both versions where it is used:
//! `t!("English", "Tiếng Việt")` for text, `tf!("{n} files", "{n} tệp")` to format.
use crate::model::{CATEGORIES, ROOMS, ROSTER, Settings};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};

static VIETNAMESE: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Lang {
    #[default]
    English,
    Vietnamese,
}

pub fn vi() -> bool {
    VIETNAMESE.load(Ordering::Relaxed)
}

#[macro_export]
macro_rules! t {
    ($en:literal, $vi:literal $(,)?) => {
        if $crate::lang::vi() { $vi } else { $en }
    };
}
#[macro_export]
macro_rules! tf {
    ($en:literal, $vi:literal $(, $($arg:tt)*)?) => {
        if $crate::lang::vi() {
            format!($vi $(, $($arg)*)?)
        } else {
            format!($en $(, $($arg)*)?)
        }
    };
}

/// Switches the interface to the language in `cfg`.
pub fn apply(cfg: &mut Settings) {
    VIETNAMESE.store(cfg.language == Lang::Vietnamese, Ordering::Relaxed);
    translate_defaults(cfg);
}

/// Built-in names and instructions are saved in the profile. Translate the ones
/// the user has not edited and leave everything else alone.
fn translate_defaults(cfg: &mut Settings) {
    let to = usize::from(cfg.language == Lang::Vietnamese);
    let swap = |text: &mut String, pair: &[&str; 2]| {
        if text == pair[1 - to] {
            *text = pair[to].into();
        }
    };
    for (name, pair) in cfg.rooms.iter_mut().zip(&ROOMS) {
        swap(name, pair);
    }
    for note in &mut cfg.notes {
        if let Some(pair) = CATEGORIES.iter().find(|p| p.contains(&&*note.category)) {
            swap(&mut note.category, pair);
        }
    }
    for role in cfg.roles.iter_mut().chain(&mut cfg.disabled) {
        if let Some((_, _, pair, _)) = ROSTER.iter().find(|r| r.0 == role.name) {
            swap(&mut role.instructions, pair);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switching_translates_defaults_and_keeps_edits() {
        let mut cfg = Settings::default();
        let english = serde_json::to_value(&cfg).unwrap();
        cfg.rooms[1] = "My room".into();
        cfg.roles[1].instructions = "Mine".into();
        cfg.language = Lang::Vietnamese;
        translate_defaults(&mut cfg);
        assert_eq!(cfg.rooms[0], ROOMS[0][1]);
        assert_eq!(cfg.rooms[1], "My room");
        assert_eq!(cfg.roles[1].instructions, "Mine");
        assert_eq!(cfg.roles[2].instructions, ROSTER[2].2[1]);
        cfg.language = Lang::English;
        translate_defaults(&mut cfg);
        cfg.rooms[1] = ROOMS[1][0].into();
        cfg.roles[1].instructions = ROSTER[1].2[0].into();
        assert_eq!(serde_json::to_value(&cfg).unwrap(), english);
    }
}
