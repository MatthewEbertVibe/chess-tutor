//! What a whole game shows: its phases, the time spent on each move, how it ended, and where it turned.

use std::ops::Range;

use cozy_chess::{Board, Color, Piece, Rank};

use super::review::{Verdict, side_name};
use crate::chess::{Game, Outcome};

/// The game's plies split into opening, middlegame and endgame, by Lichess's rules of thumb: the opening
/// ends when a back rank empties or pieces come off, the middlegame when six or fewer are left.
pub fn phases(game: &Game) -> [(&'static str, Range<usize>); 3] {
    let pieces = |b: &Board| (b.occupied() - b.pieces(Piece::Pawn) - b.pieces(Piece::King)).len();
    let left_home = |b: &Board| {
        [Color::White, Color::Black].iter().any(|&c| (b.colors(c) & Rank::First.relative_to(c).bitboard()).len() < 4)
    };
    let count = game.plies.len();
    let first = |test: &dyn Fn(&Board) -> bool| (0..count).find(|&i| test(game.position_at(i))).unwrap_or(count);
    let end = first(&|b| pieces(b) <= 6);
    let middle = first(&|b| pieces(b) <= 10 || left_home(b)).min(end);
    [("Opening", 0..middle), ("Middlegame", middle..end), ("Endgame", end..count)]
}

/// Seconds in `0:09:58.1`.
fn seconds(clock: &str) -> Option<f32> {
    clock.split(':').try_fold(0.0, |sum, part| Some(sum * 60.0 + part.parse::<f32>().ok()?))
}

/// Seconds at the start and added each move, from `180+2`. Days-per-move games have neither.
fn time_control(game: &Game) -> Option<(f32, f32)> {
    let (base, extra) = game.tag("TimeControl").split_once('+').unwrap_or((game.tag("TimeControl"), "0"));
    Some((base.parse().ok()?, extra.parse().ok()?))
}

/// `10 min` or `3 min + 2 s`.
pub fn pace(game: &Game) -> Option<String> {
    let (base, extra) = time_control(game)?;
    let start = if base < 60.0 { format!("{base} s") } else { format!("{} min", base / 60.0) };
    Some(if extra > 0.0 { format!("{start} + {extra} s") } else { start })
}

/// Seconds spent on each move, when the game records its clocks.
pub fn times(game: &Game) -> Option<Vec<f32>> {
    let (base, extra) = time_control(game)?;
    let clocks: Vec<f32> = game.plies.iter().map(|p| seconds(&p.clock)).collect::<Option<_>>()?;
    let before = |i: usize| i.checked_sub(2).map_or(base, |j| clocks[j]);
    Some((0..clocks.len()).map(|i| (before(i) + extra - clocks[i]).max(0.0)).collect())
}

/// Who won: `None` for a draw or an unfinished game.
pub fn winner(game: &Game) -> Option<Color> {
    match game.tag("Result") {
        "1-0" => Some(Color::White),
        "0-1" => Some(Color::Black),
        _ => {
            let last = game.position_at(game.plies.len());
            (crate::chess::outcome(last) == Outcome::Checkmate).then(|| !last.side_to_move())
        }
    }
}

/// How the game ended, in chess.com's words where it gives them.
pub fn result(game: &Game) -> String {
    let told = game.tag("Termination");
    if told.contains(" won ") || told.contains("drawn") {
        return told.to_owned();
    }
    let mated = crate::chess::outcome(game.position_at(game.plies.len())) == Outcome::Checkmate;
    match winner(game) {
        Some(side) if mated => format!("{} won by checkmate", side_name(side)),
        Some(side) => format!("{} won", side_name(side)),
        None if game.tag("Result") == "1/2-1/2" => "Draw".to_owned(),
        None => "Game review".to_owned(),
    }
}

/// The error that gave away the most, if any was serious.
pub fn turning_point(verdicts: &[Option<Verdict>]) -> Option<usize> {
    let serious = |i: &usize| verdicts[*i].is_some_and(|v| v.grade.is_serious());
    let loss = |i: usize| verdicts[i].map_or(0.0, |v| v.loss);
    (0..verdicts.len()).filter(serious).max_by(|&a, &b| loss(a).total_cmp(&loss(b)))
}

/// Advice is written to the student. About the other player's move it names their side instead.
pub fn told_about(text: &str, side: Color, student: bool) -> String {
    if student {
        return text.to_owned();
    }
    let name = side_name(side);
    text.replace(" your ", &format!(" {name}'s ")).replace(" you ", &format!(" {name} "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_spent_counts_the_increment() {
        let pgn = "[TimeControl \"180+2\"]\n\n1. e4 {[%clk 0:03:01]} e5 {[%clk 0:02:52]} 2. Nf3 {[%clk 0:02:58.5]} *";
        let game = Game::from_pgn(pgn).unwrap();
        assert_eq!(times(&game).unwrap(), [1.0, 10.0, 4.5]);
        assert_eq!(pace(&game).unwrap(), "3 min + 2 s");
        let daily = Game::from_pgn(&pgn.replace("180+2", "1/86400")).unwrap();
        assert!(times(&daily).is_none() && pace(&daily).is_none());
        assert!(times(&Game::from_pgn("1. e4 e5").unwrap()).is_none());
    }

    #[test]
    fn a_game_splits_into_phases_that_cover_it() {
        let game = Game::from_pgn("1. e4 e5 2. Nf3 Nc6 3. Bb5 a6").unwrap();
        assert_eq!(phases(&game).map(|(_, r)| r), [0..6, 6..6, 6..6]);
        let late = "[FEN \"4k3/pppr4/8/8/8/8/PPPR4/4K3 w - - 0 1\"]\n\n1. Rxd7 Kxd7 *";
        assert_eq!(phases(&Game::from_pgn(late).unwrap()).map(|(_, r)| r), [0..0, 0..0, 0..2]);
    }

    #[test]
    fn results_come_from_the_tags_or_the_board() {
        let mate = Game::from_pgn("1. f3 e5 2. g4 Qh4#").unwrap();
        assert_eq!((winner(&mate), result(&mate).as_str()), (Some(Color::Black), "Black won by checkmate"));
        let told = "[Result \"1-0\"]\n[Termination \"ann won by resignation\"]\n\n1. e4 1-0";
        assert_eq!(result(&Game::from_pgn(told).unwrap()), "ann won by resignation");
        assert_eq!(result(&Game::from_pgn("[Result \"1/2-1/2\"]\n\n1. e4 1/2-1/2").unwrap()), "Draw");
    }

    #[test]
    fn the_other_players_moves_are_not_called_yours() {
        let text = "Black can play Bxg4 and win your queen on g4.";
        assert_eq!(told_about(text, Color::White, false), "Black can play Bxg4 and win White's queen on g4.");
        assert_eq!(told_about(text, Color::White, true), text);
    }
}
