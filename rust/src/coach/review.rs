//! Judging moves: how good each one was, and which pieces are hanging. Stockfish supplies the scores.

use cozy_chess::{Board, Color, Move, Piece, Square};

use super::advice;
use crate::{
    chess::{self, Game, Outcome},
    engine::uci::Analysis,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grade {
    /// Gives up material and is right to.
    Brilliant,
    /// The only good move.
    Great,
    Best,
    Excellent,
    Good,
    Book,
    Inaccuracy,
    Mistake,
    /// Lets the other side off after their error.
    Miss,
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
    /// Every grade, in the order a review lists them.
    pub const ALL: [Self; 10] = [
        Self::Brilliant,
        Self::Great,
        Self::Best,
        Self::Excellent,
        Self::Good,
        Self::Book,
        Self::Inaccuracy,
        Self::Mistake,
        Self::Miss,
        Self::Blunder,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Brilliant => "Brilliant",
            Self::Great => "Great",
            Self::Best => "Best",
            Self::Excellent => "Excellent",
            Self::Good => "Good",
            Self::Book => "Book",
            Self::Inaccuracy => "Inaccuracy",
            Self::Mistake => "Mistake",
            Self::Miss => "Miss",
            Self::Blunder => "Blunder",
        }
    }

    /// Completes a sentence that starts with the move.
    pub fn phrase(self) -> &'static str {
        match self {
            Self::Brilliant => "is brilliant",
            Self::Great => "is a great move",
            Self::Best => "is the best move",
            Self::Excellent => "is excellent",
            Self::Good => "is good",
            Self::Book => "is a book move",
            Self::Inaccuracy => "is an inaccuracy",
            Self::Mistake => "is a mistake",
            Self::Miss => "misses a chance",
            Self::Blunder => "is a blunder",
        }
    }

    /// The mark written after a move, as in annotated games.
    pub fn mark(self) -> &'static str {
        match self {
            Self::Brilliant => "!!",
            Self::Great => "!",
            Self::Inaccuracy => "?!",
            Self::Mistake | Self::Miss => "?",
            Self::Blunder => "??",
            _ => "",
        }
    }

    pub fn is_error(self) -> bool {
        self == Self::Inaccuracy || self.is_serious()
    }

    /// Bad enough to stop and look at.
    pub fn is_serious(self) -> bool {
        matches!(self, Self::Mistake | Self::Miss | Self::Blunder)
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
        ..3.0 => Grade::Excellent,
        _ => Grade::Good,
    };
    let grade = if in_book && !grade.is_serious() { Grade::Book } else { grade };
    Verdict { grade, loss: if same { 0.0 } else { loss }, best }
}

/// Picks out the moves that deserve more than a plain grade. `gift` is what the other side's last move
/// gave away, and `last` is where it landed.
pub fn refine(
    verdict: Verdict,
    board: &Board,
    mv: Move,
    before: &Analysis,
    gift: f64,
    last: Option<Square>,
) -> Verdict {
    let had = chances(worth(board, before));
    let kept = had - verdict.loss;
    let grade = match verdict.grade {
        // Still in the game, but the chance has gone.
        Grade::Mistake | Grade::Blunder if gift >= 10.0 && kept >= 40.0 => Grade::Miss,
        Grade::Best => match before.lines.get(1).map(|l| chances(l.score.cp())) {
            // Winning anyway makes no move special, and neither does having no choice.
            Some(second) if second < 95.0 => {
                let mates = chess::outcome(&chess::after(board, mv)) == Outcome::Checkmate;
                let easy =
                    mates || last == Some(mv.to) || !board.checkers().is_empty() || advice::wins_material(board, mv);
                if kept >= 45.0 && advice::sacrifice(board, mv) >= 2 {
                    Grade::Brilliant
                } else if !easy && kept >= 40.0 && had - second >= 15.0 {
                    Grade::Great
                } else {
                    Grade::Best
                }
            }
            _ => Grade::Best,
        },
        plain => plain,
    };
    Verdict { grade, ..verdict }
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

    /// The grade of a first choice, when the second scores `second`.
    fn refined(fen: &str, uci: &str, cp: i32, second: i32, last: Option<Square>) -> Grade {
        let board = chess::parse_fen(fen).unwrap();
        let mut before = scored(cp, uci);
        before.lines.push(Line { score: Score::Cp(second), moves: vec!["a2a3".to_owned()] });
        let mv = chess::from_uci(&board, uci).unwrap();
        refine(judge(&board, mv, &before, &scored(-cp, "a7a6"), false), &board, mv, &before, 0.0, last).grade
    }

    #[test]
    fn giving_up_a_piece_well_is_brilliant_and_an_only_move_is_great() {
        // The Greek gift: the bishop goes for a pawn.
        let gift = "r1bq1rk1/pppn1ppp/4p3/3pP3/1b1P4/2NB1N2/PPP2PPP/R1BQK2R w KQ - 0 1";
        assert_eq!(refined(gift, "d3h7", 250, 40, None), Grade::Brilliant);
        assert_eq!(refined(gift, "d3h7", 2500, 2000, None), Grade::Best);
        assert_eq!(refined(gift, "e1g1", 30, 20, None), Grade::Best);
        assert_eq!(refined(gift, "e1g1", 30, -300, None), Grade::Great);
        // Taking a loose queen, or taking back, is the obvious thing to do.
        let loose = "4k3/8/8/3q4/8/4N3/P7/4K3 w - - 0 1";
        assert_eq!(refined(loose, "e3d5", 500, -600, None), Grade::Best);
    }

    #[test]
    fn failing_to_punish_an_error_is_a_miss() {
        let start = Board::default();
        let mv = chess::from_san(&start, "a3").unwrap();
        let before = scored(700, "e2e4");
        let grade = |after, gift| {
            let plain = judge(&start, mv, &before, &scored(after, "e7e5"), false);
            refine(plain, &start, mv, &before, gift, None).grade
        };
        assert_eq!(grade(0, 40.0), Grade::Miss);
        assert_eq!(grade(0, 0.0), Grade::Blunder);
        assert_eq!(grade(600, 40.0), Grade::Blunder);
    }

    #[test]
    fn delivering_mate_is_best_even_with_no_engine_line_after_it() {
        let game = Game::from_pgn("1. f3 e5 2. g4 Qh4#").unwrap();
        let verdict = judge(game.position_at(3), game.plies[3].mv, &scored(100, "b8c6"), &Analysis::default(), false);
        assert_eq!(verdict.grade, Grade::Best);
        assert!(accuracy(0.0) > 99.0 && accuracy(60.0) < 10.0);
    }
}
