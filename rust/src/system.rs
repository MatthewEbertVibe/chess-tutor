//! Files, programs and downloads.

use std::{
    collections::BTreeMap,
    env, fs,
    io::Read,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use ureq::{
    Agent,
    tls::{RootCerts, TlsConfig, TlsProvider},
};

use crate::openings::{branch::Filters, memory::Memory};

/// What is kept between runs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub engine: String,
    pub user: String,
    pub level: usize,
    pub explain_mistakes: bool,
    pub help: usize,
    pub board_3d: bool,
    /// What is on show while playing on from an opening.
    pub filters: Filters,
    /// How well each opening line is known.
    pub lines: BTreeMap<String, Memory>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            engine: String::new(),
            user: String::new(),
            level: 3,
            explain_mistakes: true,
            help: 2,
            board_3d: false,
            filters: Filters::default(),
            lines: BTreeMap::new(),
        }
    }
}

impl Settings {
    /// Missing or damaged settings give the defaults.
    pub fn load(dir: &Path) -> Self {
        let text = fs::read_to_string(dir.join("settings.json")).unwrap_or_default();
        serde_json::from_str(&text).unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) {
        // Losing a preference is not worth interrupting anyone for.
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let _ = fs::write(dir.join("settings.json"), text);
        }
    }
}

/// Days since 1970.
pub fn today() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() / 86_400)
}

/// The folder this app may write in. The Blood version has one of its own, so the two can be compared
/// side by side.
pub fn data_dir() -> PathBuf {
    let base = if cfg!(windows) {
        env::var_os("APPDATA").map(PathBuf::from)
    } else {
        env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| Some(env::home_dir()?.join(".config")))
    };
    let dir = base.unwrap_or_default().join("chess-tutor-rust");
    let _ = fs::create_dir_all(&dir);
    dir
}

/// A program to run without opening a console window for it.
pub fn command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    #[allow(unused_mut, reason = "only Windows needs a flag")]
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// The first of `names` on `PATH`.
pub fn which(names: &[&str]) -> Option<PathBuf> {
    let path = env::var_os("PATH")?;
    let places: Vec<PathBuf> = env::split_paths(&path).collect();
    names.iter().find_map(|name| places.iter().map(|p| p.join(name)).find(|p| p.is_file()))
}

/// An HTTPS client that trusts what the operating system trusts.
pub fn web(limit: Duration) -> Agent {
    let tls = TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build();
    Agent::config_builder()
        .https_only(true)
        .tls_config(tls)
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_global(Some(limit))
        .user_agent("chess-tutor")
        .http_status_as_error(false)
        .build()
        .into()
}

/// The status and body of a page.
pub fn get(url: &str) -> Result<(u16, String), String> {
    let reply = web(Duration::from_secs(60)).get(url).call().map_err(|e| format!("The download failed: {e}."))?;
    let status = reply.status().as_u16();
    let mut body = String::new();
    let mut reader = reply.into_body().into_with_config().limit(64_000_000).reader();
    reader.read_to_string(&mut body).map_err(|e| format!("The download failed: {e}."))?;
    Ok((status, body))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_survive_a_save_and_old_ones_still_load() {
        let settings =
            Settings { engine: r"C:\sf\stockfish.exe".to_owned(), explain_mistakes: false, ..Settings::default() };
        let text = serde_json::to_string(&settings).unwrap();
        assert_eq!(serde_json::from_str::<Settings>(&text).unwrap(), settings);
        let old: Settings = serde_json::from_str(r#"{"user":"ann","level":4}"#).unwrap();
        assert_eq!((old.level, old.help, old.explain_mistakes), (4, 2, true));
    }
}
