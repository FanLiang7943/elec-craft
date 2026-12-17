//! User settings remembered between sessions: the connection choice of the
//! start page. Passwords are never stored.

use std::path::PathBuf;

use crate::store::DEFAULT_DB;

pub const DEFAULT_SERVER: &str = "http://127.0.0.1:7878";

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Mode {
    #[default]
    Local,
    Server,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Settings {
    pub mode: Mode,
    /// SQLite file, or `mysql`.
    pub db: String,
    pub server: String,
    pub user: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            mode: Mode::Local,
            db: DEFAULT_DB.to_owned(),
            server: DEFAULT_SERVER.to_owned(),
            user: String::new(),
        }
    }
}

impl Settings {
    /// Parses `key=value` lines; unknown keys and malformed lines are ignored.
    pub fn parse(text: &str) -> Self {
        let mut settings = Self::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim().to_owned();
            match key.trim() {
                "mode" => {
                    settings.mode = match value.as_str() {
                        "server" => Mode::Server,
                        _ => Mode::Local,
                    }
                }
                "db" if !value.is_empty() => settings.db = value,
                "server" if !value.is_empty() => settings.server = value,
                "user" => settings.user = value,
                _ => {}
            }
        }
        settings
    }

    pub fn to_text(&self) -> String {
        let mode = match self.mode {
            Mode::Local => "local",
            Mode::Server => "server",
        };
        let clean = |s: &str| s.replace(['\r', '\n'], "");
        format!(
            "mode={mode}\ndb={}\nserver={}\nuser={}\n",
            clean(&self.db),
            clean(&self.server),
            clean(&self.user)
        )
    }

    pub fn load() -> Self {
        path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map(|text| Self::parse(&text))
            .unwrap_or_default()
    }

    /// Saves the settings; failures are ignored (settings are a convenience).
    pub fn save(&self) {
        if let Some(path) = path() {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(path, self.to_text());
        }
    }
}

/// `%APPDATA%\elec-craft\settings.txt`, or `$XDG_CONFIG_HOME` / `~/.config`.
fn path() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("elec-craft").join("settings.txt"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip() {
        let settings = Settings {
            mode: Mode::Server,
            db: r"D:\data\plant.ecdb".into(),
            server: "http://srv:7878".into(),
            user: "anna".into(),
        };
        assert_eq!(Settings::parse(&settings.to_text()), settings);
    }

    #[test]
    fn missing_or_unknown_entries_use_defaults() {
        let settings = Settings::parse("mode=other\nserver=\npassword=secret\nnonsense\nuser=ben");
        assert_eq!(settings.mode, Mode::Local);
        assert_eq!(settings.server, DEFAULT_SERVER);
        assert_eq!(settings.db, DEFAULT_DB);
        assert_eq!(settings.user, "ben");
        assert!(!settings.to_text().contains("secret"));
    }
}
