//! Interface settings: a plain JSON file next to the vault. No secrets here.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Default, Serialize, Deserialize, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Auto,
    Light,
    Dark,
}

#[derive(Clone, Default, Serialize, Deserialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub theme: Theme,
    /// The app's colours while it is light and while it is dark.
    pub light_theme: String,
    pub dark_theme: String,
    /// Terminal font size; None means the platform's default.
    pub font_size: Option<u8>,
    /// Ids from the interface (src/lib/palette.ts, fonts.ts); empty means the default.
    pub terminal_theme: String,
    pub font: String,
    /// Host groups that are folded; "" is the hosts without a group.
    pub collapsed: Vec<String>,
    /// The order the user dragged groups (names) and hosts (ids) into.
    pub groups: Vec<String>,
    pub order: Vec<String>,
    pub host_rows: bool,
    pub show_hidden: bool,
}

/// A missing or damaged file gives the defaults: nothing here is worth
/// refusing to start for.
pub fn load(dir: &Path) -> Settings {
    fs::read(dir.join("settings.json")).ok().and_then(|raw| serde_json::from_slice(&raw).ok()).unwrap_or_default()
}

pub fn save(dir: &Path, settings: &Settings) -> Result<(), String> {
    let json = serde_json::to_vec_pretty(settings).map_err(|e| e.to_string())?;
    let tmp = dir.join("settings.tmp");
    fs::create_dir_all(dir)
        .and_then(|_| fs::write(&tmp, json))
        .and_then(|_| fs::rename(&tmp, dir.join("settings.json")))
        .map_err(|e| format!("Could not save settings: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_defaults() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load(dir.path()), Settings::default());
        let set = Settings { theme: Theme::Light, font_size: Some(16), terminal_theme: "nord".into(), collapsed: vec!["".into()], order: vec!["id".into()], ..Default::default() };
        save(dir.path(), &set).unwrap();
        save(dir.path(), &set).unwrap();
        assert_eq!(load(dir.path()), set);
        // A file from another version, then a damaged one.
        fs::write(dir.path().join("settings.json"), r#"{"theme":"dark","later":1}"#).unwrap();
        assert_eq!(load(dir.path()).theme, Theme::Dark);
        fs::write(dir.path().join("settings.json"), "{").unwrap();
        assert_eq!(load(dir.path()), Settings::default());
    }
}
