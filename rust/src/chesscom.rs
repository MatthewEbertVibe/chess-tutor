//! Games from chess.com's public API, which needs no account or key.

use serde::Deserialize;

use crate::system;

const HOST: &str = "https://api.chess.com/";

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Player {
    pub username: String,
    pub rating: u32,
    result: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Entry {
    #[serde(default)]
    pub white: Player,
    #[serde(default)]
    pub black: Player,
    /// `rapid`, `blitz`, `bullet` or `daily`.
    #[serde(default, rename = "time_class")]
    pub speed: String,
    /// Seconds since 1970.
    #[serde(default, rename = "end_time")]
    pub ended: i64,
    #[serde(default)]
    rules: String,
    #[serde(default)]
    pub pgn: String,
}

impl Entry {
    /// The result as `user` sees it.
    pub fn outcome_for(&self, user: &str) -> &'static str {
        let (me, other) = if self.white.username.eq_ignore_ascii_case(user) {
            (&self.white, &self.black)
        } else {
            (&self.black, &self.white)
        };
        match (me.result.as_str(), other.result.as_str()) {
            ("win", _) => "Won",
            (_, "win") => "Lost",
            _ => "Draw",
        }
    }
}

fn valid_user(name: &str) -> bool {
    (1..=50).contains(&name.len()) && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}

/// Month pages, newest first.
fn read_archives(body: &str) -> Result<Vec<String>, String> {
    #[derive(Deserialize)]
    struct Archives {
        archives: Vec<String>,
    }
    let list: Archives =
        serde_json::from_str(body).map_err(|_| "chess.com sent a list this app cannot read.".to_owned())?;
    Ok(list.archives.into_iter().filter(|url| url.starts_with(HOST)).rev().collect())
}

/// The standard chess games of a month page, newest first.
fn read_games(body: &str) -> Result<Vec<Entry>, String> {
    #[derive(Deserialize)]
    struct Month {
        games: Vec<Entry>,
    }
    let month: Month =
        serde_json::from_str(body).map_err(|_| "chess.com sent games this app cannot read.".to_owned())?;
    // Variants such as chess960 share the format but not the rules.
    let standard = |g: &Entry| matches!(g.rules.as_str(), "chess" | "") && !g.pgn.is_empty();
    Ok(month.games.into_iter().filter(standard).rev().collect())
}

/// `2026/11` from a month page's address.
pub fn month_name(url: &str) -> String {
    let mut parts = url.rsplit('/');
    let (month, year) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
    format!("{year}/{month}")
}

/// The player's own month pages, newest first.
pub fn months(user: &str) -> Result<Vec<String>, String> {
    if !valid_user(user) {
        return Err(format!("\"{user}\" is not a chess.com username."));
    }
    let (status, body) = system::get(&format!("{HOST}pub/player/{}/games/archives", user.to_lowercase()))?;
    let months = match status {
        200 => read_archives(&body)?,
        404 => return Err(format!("chess.com has no player called {user}.")),
        _ => return Err(format!("chess.com answered {status}.")),
    };
    if months.is_empty() { Err(format!("{user} has no finished games on chess.com.")) } else { Ok(months) }
}

pub fn games(month: &str) -> Result<Vec<Entry>, String> {
    match system::get(month)? {
        (200, body) => read_games(&body),
        (status, _) => Err(format!("chess.com answered {status}.")),
    }
}

/// `2026-11-03` from seconds since 1970, in UTC.
pub fn day(seconds: i64) -> String {
    // Howard Hinnant's civil-from-days, for dates after 1970.
    let z = seconds / 86400 + 719_468;
    let (era, doe) = (z / 146_097, z % 146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y}-{m:02}-{d:02}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chess::{Game, Outcome};

    const MONTH: &str = r#"{"games":[
{"url":"https://www.chess.com/game/live/1","pgn":"[Event \"Live Chess\"]\n[White \"ann\"]\n[Black \"Bob\"]\n[Result \"1-0\"]\n\n1. e4 {[%clk 0:09:58.1]} 1... e5 {[%clk 0:09:57]} 2. Bc4 {[%clk 0:09:50]} 2... Nc6 {[%clk 0:09:40]} 3. Qh5 {[%clk 0:09:30]} 3... Nf6 {[%clk 0:09:20]} 4. Qxf7# {[%clk 0:09:10]} 1-0\n","end_time":1700000000,"time_class":"rapid","rules":"chess","white":{"rating":812,"result":"win","username":"ann"},"black":{"rating":790,"result":"checkmated","username":"Bob"}},
{"pgn":"1. d4 *","end_time":1700000100,"time_class":"blitz","rules":"chess960","white":{"rating":1,"result":"win","username":"ann"},"black":{"rating":1,"result":"resigned","username":"c"}},
{"pgn":"1. d4 d5 1/2-1/2","end_time":1700000200,"time_class":"daily","rules":"chess","white":{"rating":900,"result":"agreed","username":"dee"},"black":{"rating":905,"result":"agreed","username":"ann"}}
]}"#;

    #[test]
    fn a_month_of_games_lists_newest_first_and_leaves_out_variants() {
        let games = read_games(MONTH).unwrap();
        assert_eq!(games.len(), 2);
        assert_eq!((games[0].outcome_for("ann"), games[0].speed.as_str()), ("Draw", "daily"));
        assert_eq!((games[1].outcome_for("Ann"), games[1].outcome_for("bob")), ("Won", "Lost"));
        let mut played = Game::from_pgn(&games[1].pgn).unwrap();
        assert_eq!(played.plies[0].clock, "0:09:58.1");
        played.at = 7;
        assert_eq!(played.outcome(), Outcome::Checkmate);
    }

    #[test]
    fn archives_come_newest_first_and_stay_on_chess_com() {
        let body = r#"{"archives":["https://api.chess.com/pub/player/ann/games/2026/10","https://evil.example/x","https://api.chess.com/pub/player/ann/games/2026/11"]}"#;
        let months = read_archives(body).unwrap();
        assert_eq!(months.len(), 2);
        assert_eq!(month_name(&months[0]), "2026/11");
        assert!(read_archives("<html>").is_err());
    }

    #[test]
    fn only_a_plain_username_reaches_an_address() {
        assert!(valid_user("Magnus_Carlsen-1"));
        assert!(!valid_user("a/../b") && !valid_user(""));
    }

    #[test]
    fn days_are_written_as_dates() {
        assert_eq!(day(0), "1970-01-01");
        assert_eq!(day(951_782_400), "2000-02-29");
        assert_eq!(day(1_798_416_000), "2026-12-28");
    }
}
