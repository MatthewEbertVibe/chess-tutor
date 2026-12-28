//! Judging moves: how good each one was, and which pieces are hanging. Stockfish supplies the scores.

use cozy_chess::{Board, Color, Move, Piece};

use crate::{
    chess::{self, Game, Outcome},
    engine::uci::Analysis,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grade {
    Book,
    Best,
    Good,
    Inaccuracy,
    Mistake,
    Blunder,
}

#[derive(Clone, Copy, Debug)]
pub struct Verdict {
    pub grade: Grade,
    /// Winning chances the move gave away, in percentage points.
    pub loss: f64,
    pub best: Option<Move>,
}

impl Grade {
    /// The mark written after a move, as in annotated games.
    pub fn mark(self) -> &'static str {
        match self {
            Self::Inaccuracy => "?!",
            Self::Mistake => "?",
            Self::Blunder => "??",
            _ => "",
        }
    }

    pub fn is_error(self) -> bool {
        matches!(self, Self::Inaccuracy | Self::Mistake | Self::Blunder)
    }

    /// Bad enough to stop and look at.
    pub fn is_serious(self) -> bool {
        matches!(self, Self::Mistake | Self::Blunder)
    }
}

/// Winning chances from 0 to 100 for the side a centipawn score belongs to.
pub fn chances(cp: i32) -> f64 {
    100.0 / (1.0 + (-0.003_682_08 * f64::from(cp.clamp(-3000, 3000))).exp())
}

/// What a position is worth to its side to move. A finished game has no engine line.
pub fn worth(board: &Board, found: &Analysis) -> i32 {
    match chess::outcome(board) {
        Outcome::Checkmate => -100_000,
        Outcome::Playing => found.lines.first().map_or(0, |l| l.score.cp()),
        _ => 0,
    }
}

/// Grades `mv`, played from `board`, given analyses of the positions before and after it.
pub fn judge(board: &Board, mv: Move, before: &Analysis, after: &Analysis, in_book: bool) -> Verdict {
    let best = before.best().and_then(|m| chess::from_uci(board, m));
    let had = worth(board, before);
    let kept = -worth(&chess::after(board, mv), after);
    let loss = (chances(had) - chances(kept)).max(0.0);
    let same = best == Some(mv);
    let grade = match loss {
        _ if same || had - kept <= 5 => Grade::Best,
        30.0.. => Grade::Blunder,
        20.0.. => Grade::Mistake,
        10.0.. => Grade::Inaccuracy,
        _ => Grade::Good,
    };
    let grade = if in_book && !grade.is_serious() { Grade::Book } else { grade };
    Verdict { grade, loss: if same { 0.0 } else { loss }, best }
}

/// One move's accuracy from 0 to 100, by Lichess's published curve.
pub fn accuracy(loss: f64) -> f64 {
    (103.1668 * (-0.04354 * loss).exp() - 3.1669).clamp(0.0, 100.0)
}

pub fn value(piece: Piece) -> u32 {
    match piece {
        Piece::Pawn => 1,
        Piece::Knight | Piece::Bishop => 3,
        Piece::Rook => 5,
        Piece::Queen => 9,
        Piece::King => 100,
    }
}

pub fn piece_name(piece: Piece) -> &'static str {
    match piece {
        Piece::Pawn => "pawn",
        Piece::Knight => "knight",
        Piece::Bishop => "bishop",
        Piece::Rook => "rook",
        Piece::Queen => "queen",
        Piece::King => "king",
    }
}

pub fn side_name(side: Color) -> &'static str {
    if side == Color::Black { "Black" } else { "White" }
}

/// Pieces that are attacked while undefended, or attacked by something cheaper. A static check that
/// ignores pins and tactics.
pub fn hanging(board: &Board) -> Vec<String> {
    let danger = |sq| {
        let (piece, side) = (board.piece_on(sq)?, board.color_on(sq)?);
        let foes = chess::attackers(board, sq, !side);
        let cheapest = foes.into_iter().filter_map(|s| board.piece_on(s)).map(value).min()?;
        let who = format!("{} {} on {sq}", side_name(side), piece_name(piece));
        if chess::attackers(board, sq, side).is_empty() {
            Some(format!("{who} is attacked and undefended"))
        } else if cheapest < value(piece) {
            Some(format!("{who} is attacked by a cheaper piece"))
        } else {
            None
        }
    };
    (board.occupied() - board.pieces(Piece::King)).into_iter().filter_map(danger).collect()
}

/// An engine line as numbered SAN, at most `max` moves long.
pub fn line_text(board: &Board, moves: &[String], max: usize) -> String {
    let mut game = Game::from_board(board.clone());
    for text in moves.iter().take(max) {
        let Some(mv) = chess::from_uci(game.current(), text) else { break };
        game.push(mv);
    }
    game.text(0, game.at)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::uci::{Line, Score};

    fn scored(cp: i32, best: &str) -> Analysis {
        Analysis { depth: 14, lines: vec![Line { score: Score::Cp(cp), moves: vec![best.to_owned()] }] }
    }

    #[test]
    fn moves_are_graded_by_the_winning_chances_they_lose() {
        let start = Board::default();
        let grade = |san: &str, before, after, in_book| {
            let mv = chess::from_san(&start, san).unwrap();
            judge(&start, mv, &scored(before, "e2e4"), &scored(after, "e7e5"), in_book).grade
        };
        assert_eq!(grade("f3", 30, 80, false), Grade::Inaccuracy);
        assert_eq!(grade("f3", 30, 500, false), Grade::Blunder);
        assert_eq!(grade("e4", 30, -20, false), Grade::Best);
        assert_eq!(grade("e4", 30, -20, true), Grade::Book);
        assert_eq!(grade("f3", 30, 500, true), Grade::Blunder);
    }

    #[test]
    fn delivering_mate_is_best_even_with_no_engine_line_after_it() {
        let game = Game::from_pgn("1. f3 e5 2. g4 Qh4#").unwrap();
        let verdict = judge(game.position_at(3), game.plies[3].mv, &scored(100, "b8c6"), &Analysis::default(), false);
        assert_eq!(verdict.grade, Grade::Best);
        assert!(accuracy(0.0) > 99.0 && accuracy(60.0) < 10.0);
    }
}
