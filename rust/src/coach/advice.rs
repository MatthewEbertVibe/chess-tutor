//! Coaching that needs no network: what is in danger, what a move is for, and why one was bad. The
//! rules of chess and Stockfish's lines supply every fact here.

use cozy_chess::{Board, File, GameStatus, Move, Piece, Rank, Square};

use super::review::{Verdict, piece_name, side_name, value};
use crate::{
    chess::{self, attackers, landing, moves_from, san},
    engine::uci::{Analysis, Line, Score},
};

/// What a move is for: `why` completes "it ...", and `nudge` points at the idea without naming the move.
pub struct Idea {
    pub why: String,
    pub nudge: String,
}

fn say(why: impl Into<String>, nudge: impl Into<String>) -> Idea {
    Idea { why: why.into(), nudge: nudge.into() }
}

/// What the side to move wins by starting a capture on `sq`, when both sides may stop at any point.
fn win_on(board: &Board, sq: Square) -> u32 {
    cheapest_capture(board, sq).map_or(0, |mv| capture_gain(board, mv))
}

/// What one capture wins once the other side has taken back as best it can.
fn capture_gain(board: &Board, mv: Move) -> u32 {
    let taken = board.piece_on(mv.to).map_or(0, value);
    taken.saturating_sub(win_on(&chess::after(board, mv), mv.to))
}

fn cheapest_capture(board: &Board, sq: Square) -> Option<Move> {
    let mut from: Vec<Square> = attackers(board, sq, board.side_to_move()).into_iter().collect();
    from.sort_by_key(|&s| board.piece_on(s).map(value));
    from.into_iter().find_map(|s| moves_from(board, s).into_iter().find(|m| m.to == sq))
}

/// Captures that would win material for the side to move, dearest first, one for each target.
fn wins(board: &Board) -> Vec<Move> {
    let targets = board.colors(!board.side_to_move());
    let captures = targets.into_iter().filter_map(|sq| cheapest_capture(board, sq));
    let mut out: Vec<(u32, Move)> = captures.map(|m| (capture_gain(board, m), m)).filter(|(g, _)| *g > 0).collect();
    out.sort_by_key(|(gain, _)| std::cmp::Reverse(*gain));
    out.into_iter().map(|(_, m)| m).collect()
}

/// Whether a move is a capture that simply wins something.
pub fn wins_material(board: &Board, mv: Move) -> bool {
    board.color_on(mv.to) == Some(!board.side_to_move()) && capture_gain(board, mv) > 0
}

/// The material a move offers and could not win straight back, in pawns.
pub fn sacrifice(board: &Board, mv: Move) -> u32 {
    let taken = if landing(board, mv) == mv.to { board.piece_on(mv.to).map_or(0, value) } else { 0 };
    let after = chess::after(board, mv);
    let lost = |reply: Move| {
        let next = chess::after(&after, reply);
        let regained = wins(&next).first().map_or(0, |&m| capture_gain(&next, m));
        after.piece_on(reply.to).map_or(0, value).saturating_sub(regained + taken)
    };
    wins(&after).into_iter().map(lost).max().unwrap_or(0)
}

/// What the side not to move is threatening to take.
pub fn threats(board: &Board) -> Vec<Move> {
    board.null_move().map_or_else(Vec::new, |passed| wins(&passed))
}

/// A move that would mate at once if the side to move did nothing, as text.
fn mate_threat(board: &Board) -> Option<String> {
    let passed = board.null_move()?;
    let mut mate = None;
    passed.generate_moves(|moves| {
        mate = moves.into_iter().find(|&m| chess::after(&passed, m).status() == GameStatus::Won);
        mate.is_some()
    });
    mate.map(|m| san(&passed, m))
}

/// `knight on f6`.
pub fn piece_on(board: &Board, sq: Square) -> String {
    format!("{} on {sq}", board.piece_on(sq).map_or("piece", piece_name))
}

/// `Black threatens to win your knight on f3 with Bxf3.`, for the side to move; empty when all is well.
pub fn warning(board: &Board) -> String {
    let foe = side_name(!board.side_to_move());
    let Some(passed) = board.null_move() else { return "You are in check.".to_owned() };
    if let Some(mate) = mate_threat(board) {
        return format!("Careful: {foe} threatens checkmate with {mate}.");
    }
    match wins(&passed)[..] {
        [] => String::new(),
        [one] => format!("{foe} threatens to win your {} with {}.", piece_on(board, one.to), san(&passed, one)),
        [a, b, ..] => format!("{foe} threatens your {} and your {}.", piece_on(board, a.to), piece_on(board, b.to)),
    }
}

/// Enemy pieces that the piece now on `from` could win next.
fn attacked_from(after: &Board, from: Square) -> Vec<Square> {
    let me = !after.side_to_move();
    let mine = after.piece_on(from).map_or(0, value);
    let targets = after.colors(!me) - after.pieces(Piece::King);
    let hits = targets.into_iter().filter(|&sq| attackers(after, sq, me).has(from));
    match after.null_move() {
        Some(again) => {
            let wins =
                |&sq: &Square| moves_from(&again, from).iter().any(|&m| m.to == sq && capture_gain(&again, m) > 0);
            hits.filter(wins).collect()
        }
        // The other king is in check, so there is no legal position in which to try the capture.
        None => {
            let loose =
                |&sq: &Square| after.piece_on(sq).map_or(0, value) > mine || attackers(after, sq, !me).is_empty();
            hits.filter(loose).collect()
        }
    }
}

/// What `mv` is for, judged from the board; `score` is Stockfish's for the line that starts with it.
pub fn idea(board: &Board, mv: Move, score: Score, last: Option<Move>) -> Idea {
    let me = board.side_to_move();
    let foe = side_name(!me);
    let after = chess::after(board, mv);
    let Some(piece) = board.piece_on(mv.from) else { return say("is legal", "") };
    let name = piece_name(piece);
    let to = landing(board, mv);
    if after.status() == GameStatus::Won {
        return say("is checkmate", "You have checkmate in one. Look at every check.");
    }
    if let Score::Mate(n @ 1..) = score {
        return say(format!("forces checkmate in {n}"), "There is a forced checkmate here. Look at checks first.");
    }
    if let Some(new) = mv.promotion {
        let why = format!("promotes your pawn to a {}", piece_name(new));
        return say(why, "One of your pawns can become something bigger.");
    }
    if board.color_on(mv.to) == Some(!me) {
        let gain = capture_gain(board, mv);
        if gain == 0 {
            // A pawn is not a fair price for a knight.
            let uneven = value(piece) > board.piece_on(to).map_or(0, value) + 1;
            let verb = if uneven { "gives up" } else { "trades" };
            let why = format!("{verb} your {name} for the {}", piece_on(board, to));
            return say(why, "Look at the captures: a fair trade helps you here.");
        }
        if last.is_some_and(|l| l.to == to) {
            return say(format!("takes back on {to}"), format!("{foe} just moved to a square you attack."));
        }
        let whole = board.piece_on(to).is_some_and(|p| gain >= value(p));
        let what = if whole { format!("the {}", piece_on(board, to)) } else { format!("material on {to}") };
        let nudge = format!("You can win material. Which of {foe}'s pieces is not properly defended?");
        return say(format!("wins {what}"), nudge);
    }
    // Answering a threat comes before any plan.
    let still: Vec<Square> = wins(&after).iter().map(|m| m.to).collect();
    for danger in threats(board).iter().map(|m| m.to) {
        if danger == mv.from {
            if !still.contains(&to) {
                let nudge = format!("Your {} is in danger. Find it a safe square.", piece_on(board, danger));
                return say(format!("moves your {name} out of danger"), nudge);
            }
        } else if !still.contains(&danger) {
            let kept = piece_on(board, danger);
            return say(format!("protects your {kept}"), format!("Your {kept} needs help. How can you protect it?"));
        }
    }
    if mate_threat(board).is_some() {
        let nudge = format!("{foe} is threatening checkmate. Deal with that first.");
        return say("stops the checkmate threat", nudge);
    }
    if !board.checkers().is_empty() {
        return say("gets you out of check", "You are in check. Can you block, capture, or step away safely?");
    }
    let checks = !after.checkers().is_empty();
    let fork = "One move can attack two things at once. Can you find it?";
    match attacked_from(&after, to)[..] {
        [a, b, ..] => {
            let why = format!("attacks the {} and the {} at once", piece_on(&after, a), piece_on(&after, b));
            return say(why, fork);
        }
        [one] if after.piece_on(one) != Some(Piece::Pawn) => {
            let target = piece_on(&after, one);
            if checks {
                return say(format!("gives check and attacks the {target}"), fork);
            }
            return say(format!("attacks the {target}"), format!("Look at {foe}'s {target}. Can you attack it?"));
        }
        _ => {}
    }
    if to != mv.to {
        let why = "castles: your king gets safe and a rook joins the game";
        return say(why, "Think about your king's safety.");
    }
    let moves_played = board.fullmove_number();
    let home = Rank::First.relative_to(me);
    if matches!(piece, Piece::Knight | Piece::Bishop) && mv.from.rank() == home && moves_played <= 15 {
        return say(format!("brings your {name} into the game"), "Bring out a piece that has not moved yet.");
    }
    if piece == Piece::Pawn && (File::C..=File::F).contains(&to.file()) && moves_played <= 12 {
        let centre = matches!(to.file(), File::D | File::E);
        let why = if centre { "takes space in the centre" } else { "fights for the centre" };
        return say(why, "Which pawn move helps you control the centre?");
    }
    if checks {
        return say("gives check and keeps the pressure on", "Look at your checks.");
    }
    if piece == Piece::Rook && board.colored_pieces(me, Piece::Pawn).is_disjoint(to.file().bitboard()) {
        return say("puts your rook on a file with none of your pawns in its way", "Your rooks like open files.");
    }
    let nudge = format!("Nothing is hanging, so improve a piece. Look at your {}.", piece_on(board, mv.from));
    say(format!("puts your {name} on a better square"), nudge)
}

/// Why the move from `board` was bad, from the reply Stockfish would choose.
pub fn cost(board: &Board, mv: Move, verdict: &Verdict, found: &Analysis) -> String {
    let after = chess::after(board, mv);
    let foe = side_name(after.side_to_move());
    let price = format!("It costs you about {:.0}% of your winning chances.", verdict.loss);
    let Some(Line { score, .. }) = found.lines.first() else { return price };
    match score {
        Score::Mate(1) => return format!("It lets {foe} checkmate you next move."),
        Score::Mate(n @ 2..) => return format!("It lets {foe} force checkmate in {n} moves."),
        _ => {}
    }
    let Some(reply) = found.best().and_then(|m| chess::from_uci(&after, m)) else { return price };
    let takes = after.color_on(reply.to) == Some(!after.side_to_move()) && capture_gain(&after, reply) > 0;
    if takes {
        return format!("{foe} can play {} and win your {}.", san(&after, reply), piece_on(&after, reply.to));
    }
    format!("{foe}'s strong answer is {}. {price}", san(&after, reply))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{chess::parse_fen, coach::review::Grade};

    fn why(fen: &str, uci: &str) -> String {
        let board = parse_fen(fen).unwrap();
        idea(&board, chess::from_uci(&board, uci).unwrap(), Score::Cp(20), None).why
    }

    #[test]
    fn a_defended_piece_is_safe_from_a_dearer_attacker_and_an_undefended_one_is_not() {
        let guarded = parse_fen("4k3/8/2p5/3p4/8/8/8/3QK3 w - - 0 1").unwrap();
        assert_eq!(win_on(&guarded, Square::D5), 0);
        let loose = parse_fen("4k3/8/8/3p4/8/8/8/3QK3 w - - 0 1").unwrap();
        assert_eq!(win_on(&loose, Square::D5), 1);
    }

    #[test]
    fn warnings_name_the_piece_in_danger_and_the_move_that_takes_it() {
        let warn = |fen| warning(&parse_fen(fen).unwrap());
        assert_eq!(warn("4k3/8/8/6b1/8/4N3/4K3/8 w - - 0 1"), "");
        assert_eq!(warn("4k3/8/8/6b1/8/4N3/8/6K1 w - - 0 1"), "Black threatens to win your knight on e3 with Bxe3+.");
        assert_eq!(
            warn("rnbqkbnr/pppp1ppp/8/4p2Q/2B1P3/8/PPPP1PPP/RNB1K1NR b KQkq - 3 3"),
            "Careful: White threatens checkmate with Qxf7#."
        );
        assert_eq!(warning(&Board::default()), "");
    }

    #[test]
    fn moves_are_explained_by_what_they_do() {
        for (fen, uci, reason) in [
            (
                "rnbqkbnr/pppp1ppp/8/4p3/4P3/8/PPPP1PPP/RNBQKBNR w KQkq - 0 2",
                "f1c4",
                "brings your bishop into the game",
            ),
            ("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1", "e2e4", "takes space in the centre"),
            (
                "rnbqk2r/pppp1ppp/5n2/2b1p3/2B1P3/5N2/PPPP1PPP/RNBQK2R w KQkq - 4 4",
                "e1g1",
                "castles: your king gets safe and a rook joins the game",
            ),
            ("4k3/8/8/3q4/8/4N3/8/4K3 w - - 0 1", "e3d5", "wins the queen on d5"),
            (
                "rn2kb1r/p3qppp/2p2n2/1p2p1B1/2B1P3/1QN5/PPP2PPP/R3K2R w KQkq - 0 10",
                "c3b5",
                "gives up your knight for the pawn on b5",
            ),
            ("r3k3/8/8/1N6/8/8/8/4K3 w - - 0 1", "b5c7", "gives check and attacks the rook on a8"),
            ("4k3/8/8/6b1/8/4N3/8/6K1 w - - 0 1", "g1f2", "protects your knight on e3"),
            ("4k3/8/8/6b1/8/4N3/8/6K1 w - - 0 1", "e3c4", "moves your knight out of danger"),
        ] {
            assert_eq!(why(fen, uci), reason);
        }
    }

    #[test]
    fn a_blunder_is_explained_by_the_reply_that_punishes_it() {
        let board = parse_fen("rnbqkbnr/ppp1pppp/3p4/8/4P3/8/PPPP1PPP/RNBQKBNR w KQkq - 0 2").unwrap();
        let mv = chess::from_uci(&board, "d1g4").unwrap();
        let found = Analysis { depth: 14, lines: vec![Line { score: Score::Cp(800), moves: vec!["c8g4".to_owned()] }] };
        let verdict = Verdict { grade: Grade::Blunder, loss: 45.0, best: None };
        assert_eq!(cost(&board, mv, &verdict, &found), "Black can play Bxg4 and win your queen on g4.");
    }
}
