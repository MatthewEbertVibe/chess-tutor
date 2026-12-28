//! What Claude is told. Every chess fact comes from the rules, the opening book or Stockfish, so
//! Claude explains instead of calculating.

use std::fmt::Write;

use cozy_chess::{Board, Color};

use super::review::{Grade, Verdict, hanging, line_text, side_name};
use crate::{
    chess::{self, Game, Outcome, san},
    engine::uci::Analysis,
};

pub const SYSTEM: &str = "You are a friendly chess coach sitting beside a student in a desktop app. The message gives facts checked by a chess engine and an opening book. Treat them as the truth and never invent evaluations, moves or lines that they do not support. Explain ideas in plain words: threats, piece safety, king safety, development, pawn structure and plans. Name squares and moves in standard notation. Be concrete about this position. Write two to four short sentences of plain text with no headings, lists or markdown, unless the student asks for more. Never use any tools.";

/// The position facts behind one explanation.
pub struct Facts<'a> {
    pub game: &'a Game,
    /// The side the student plays, or `None` when they are looking at both.
    pub student: Option<Color>,
    pub opening: String,
    pub book_moves: Vec<&'static str>,
    /// Analysis of the position on the board.
    pub now: Option<&'a Analysis>,
    /// Analysis of the position before the last move.
    pub before: Option<&'a Analysis>,
    pub verdict: Option<Verdict>,
}

impl Facts<'_> {
    pub fn text(&self, ask: &str) -> String {
        let game = self.game;
        let board = game.current();
        let mut out = format!("Position (FEN): {board}\nSide to move: {}\n", side_name(board.side_to_move()));
        let mut add = |line: String| {
            out.push_str(&line);
            out.push('\n');
        };
        if let Some(side) = self.student {
            add(format!("The student plays {}.", side_name(side)));
        }
        if !self.opening.is_empty() {
            add(format!("Opening: {}", self.opening));
        }
        if !self.book_moves.is_empty() {
            add(format!("Book moves here: {}", self.book_moves.join(", ")));
        }
        if let Some(last) = game.at.checked_sub(1) {
            let from = game.at.saturating_sub(16);
            let some = if from > 0 { " (last 16)" } else { "" };
            add(format!("Moves so far{some}: {}", game.text(from, game.at)));
            let was = game.position_at(last);
            let mut line = format!("Last move: {} by {}", game.move_name(last), side_name(was.side_to_move()));
            if let Some(verdict) = &self.verdict {
                let _ = write!(line, ", graded {:?}", verdict.grade);
                if verdict.loss >= 1.0 {
                    let _ = write!(line, ", giving away {:.0} percentage points of winning chances", verdict.loss);
                }
                if let Some(best) = verdict.best.filter(|_| verdict.grade != Grade::Best) {
                    let _ = write!(line, ". The engine preferred {}", san(was, best));
                }
            }
            add(line + ".");
            add_lines(&mut add, "Best play before the last move", was, self.before, 1);
        }
        add_lines(&mut add, "Best play from here", board, self.now, 3);
        let loose = hanging(board);
        if !loose.is_empty() {
            add(format!("Loose pieces: {}.", loose.join("; ")));
        }
        match chess::outcome(board) {
            Outcome::Checkmate => add("The game is over by checkmate.".to_owned()),
            Outcome::Stalemate => add("The game is over by stalemate.".to_owned()),
            _ => {}
        }
        out + "\n" + ask
    }
}

fn add_lines(add: &mut impl FnMut(String), title: &str, board: &Board, found: Option<&Analysis>, max: usize) {
    let Some(found) = found.filter(|f| !f.lines.is_empty()) else { return };
    add(format!("{title} (Stockfish depth {}, scores from White's side):", found.depth));
    for line in found.lines.iter().take(max) {
        add(format!("  {}  {}", line.score.text(board.side_to_move()), line_text(board, &line.moves, 8)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::uci::{Line, Score};

    #[test]
    fn claude_is_given_the_facts_and_the_question() {
        let mut game = Game::from_pgn("1. e4 e5 2. Qh5 Nf6").unwrap();
        game.at = 4;
        let now = Analysis { depth: 12, lines: vec![Line { score: Score::Cp(-40), moves: vec!["h5e5".to_owned()] }] };
        let facts = Facts {
            game: &game,
            student: Some(Color::White),
            opening: "C20 King's Pawn Game".to_owned(),
            book_moves: vec![],
            now: Some(&now),
            before: None,
            verdict: None,
        };
        let text = facts.text("What now?");
        assert!(text.contains("Last move: 2... Nf6 by Black."));
        assert!(text.contains("White queen on h5 is attacked and undefended"));
        assert!(text.contains("-0.40  3. Qxe5+"));
        assert!(text.ends_with("What now?"));
    }
}
