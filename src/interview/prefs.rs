//! How the person likes the interview window; what others agree to isn't here.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::Lang;
use super::voice::Say;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub lang: Lang,
    /// Their own words too, from the microphone.
    pub mic: bool,
    /// How much of the window's height the conversation takes, if they dragged
    /// it.
    pub talk: Option<f32>,
    /// How a practice's questions are said.
    pub say: Say,
}

impl Prefs {
    pub fn path() -> PathBuf {
        crate::settings::Settings::path().with_file_name("interview.json")
    }

    /// As it comes if there is none or it can't be read: nothing is lost.
    pub fn load(path: &Path) -> Prefs {
        std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) {
        let r = serde_json::to_vec_pretty(self).map_err(Into::into).and_then(|b| super::budget::write_private(path, &b));
        if let Err(e) = r {
            eprintln!("rec: interview: {e:#}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_older_versions_saved_still_counts() {
        let p: Prefs = serde_json::from_str(r#"{"lang":"English","mic":true}"#).unwrap();
        assert_eq!(p, Prefs { lang: Lang::English, mic: true, talk: None, say: Say::default() });
    }

    #[test]
    fn the_voice_is_remembered() {
        use super::super::voice::{Pace, Tone};
        let path = std::env::temp_dir().join(format!("openwhy-prefs-{}.json", std::process::id()));
        let mut p = Prefs { say: Say { pace: Pace::Slower, tone: Tone::Low, ..Say::default() }, ..Prefs::default() };
        *p.say.picked(Lang::English) = Some("com.apple.voice.premium.en-US.Ava".into());
        p.save(&path);
        assert_eq!(Prefs::load(&path), p);
        std::fs::remove_file(path).unwrap();
    }
}
