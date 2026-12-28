//! What `cozy-chess` leaves out: games with a cursor, PGN, draws, and castling written the usual way.

use cozy_chess::{
    BitBoard, Board, Color, File, GameStatus, Move, Piece, Square, get_bishop_moves, get_king_moves, get_knight_moves,
    get_pawn_attacks, get_rook_moves,
    util::{display_san_move, parse_san_move, parse_uci_move},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Playing,
    Checkmate,
    Stalemate,
    Material,
    FiftyMoves,
    Repetition,
}

/// How a position stands on its own, without knowing the game that led to it.
pub fn outcome(board: &Board) -> Outcome {
    match board.status() {
        GameStatus::Won => Outcome::Checkmate,
        GameStatus::Drawn if board.halfmove_clock() >= 100 => Outcome::FiftyMoves,
        GameStatus::Drawn => Outcome::Stalemate,
        GameStatus::Ongoing if bare(board) => Outcome::Material,
        GameStatus::Ongoing => Outcome::Playing,
    }
}

/// Two kings and at most one minor piece.
fn bare(board: &Board) -> bool {
    let minors = board.pieces(Piece::Knight) | board.pieces(Piece::Bishop);
    (board.occupied() - minors).len() == 2 && minors.len() <= 1
}

pub fn after(board: &Board, mv: Move) -> Board {
    let mut next = board.clone();
    next.play(mv);
    next
}

/// Identifies a position for repetition and the opening book: an en passant square counts only when
/// a pawn can use it.
pub fn key(board: &Board) -> u64 {
    let Some(file) = board.en_passant() else { return board.hash_without_ep() };
    let to = Square::new(file, cozy_chess::Rank::Sixth.relative_to(board.side_to_move()));
    let pawns = board.colored_pieces(board.side_to_move(), Piece::Pawn);
    if board.generate_moves_for(pawns, |moves| moves.to.has(to)) { board.hash() } else { board.hash_without_ep() }
}

/// Where the moved piece ends up. `cozy-chess` writes castling as the king taking its own rook. The move
/// may be the other side's, as a threat is.
pub fn landing(board: &Board, mv: Move) -> Square {
    if board.color_on(mv.to) == board.color_on(mv.from) {
        let file = if mv.to.file() > mv.from.file() { File::G } else { File::C };
        Square::new(file, mv.from.rank())
    } else {
        mv.to
    }
}

pub fn moves_from(board: &Board, from: Square) -> Vec<Move> {
    let mut out = Vec::new();
    board.generate_moves_for(from.bitboard(), |moves| {
        out.extend(moves);
        false
    });
    out
}

pub fn san(board: &Board, mv: Move) -> String {
    display_san_move(board, mv).to_string()
}

/// The legal move a UCI string names.
pub fn from_uci(board: &Board, text: &str) -> Option<Move> {
    parse_uci_move(board, text).ok().filter(|mv| board.is_legal(*mv))
}

/// The legal move a SAN token names, allowing for `!`, `?` and castling written with zeros.
pub fn from_san(board: &Board, token: &str) -> Option<Move> {
    parse_san_move(board, &token.trim_end_matches(['!', '?']).replace('0', "O")).ok()
}

/// The pieces of `by` that attack `sq`, pins aside.
pub fn attackers(board: &Board, sq: Square, by: Color) -> BitBoard {
    let all = board.occupied();
    let queens = board.pieces(Piece::Queen);
    let hits = (get_pawn_attacks(sq, !by) & board.pieces(Piece::Pawn))
        | (get_knight_moves(sq) & board.pieces(Piece::Knight))
        | (get_king_moves(sq) & board.pieces(Piece::King))
        | (get_bishop_moves(sq, all) & (board.pieces(Piece::Bishop) | queens))
        | (get_rook_moves(sq, all) & (board.pieces(Piece::Rook) | queens));
    hits & board.colors(by)
}

pub fn parse_fen(fen: &str) -> Result<Board, String> {
    let fen = fen.trim();
    // The two move counters are often left off.
    let full = if fen.split(' ').count() == 4 { format!("{fen} 0 1") } else { fen.to_owned() };
    Board::from_fen(&full, false).map_err(|e| e.to_string())
}

/// One played move and the position it led to.
#[derive(Clone, Debug)]
pub struct Ply {
    pub mv: Move,
    pub san: String,
    pub after: Board,
    /// Clock left after the move, from a `[%clk]` comment.
    pub clock: String,
}

/// A played line with a cursor: `at` plies are on the board.
#[derive(Clone, Debug, Default)]
pub struct Game {
    pub start: Board,
    pub plies: Vec<Ply>,
    pub at: usize,
    pub tags: Vec<(String, String)>,
}

impl Game {
    pub fn from_board(start: Board) -> Self {
        Self { start, ..Self::default() }
    }

    /// The position after `n` plies.
    pub fn position_at(&self, n: usize) -> &Board {
        match n.min(self.plies.len()) {
            0 => &self.start,
            n => &self.plies[n - 1].after,
        }
    }

    pub fn current(&self) -> &Board {
        self.position_at(self.at)
    }

    pub fn at_end(&self) -> bool {
        self.at == self.plies.len()
    }

    /// Plays a legal move at the cursor, dropping any moves after it.
    pub fn push(&mut self, mv: Move) {
        let board = self.current();
        let ply = Ply { mv, san: san(board, mv), after: after(board, mv), clock: String::new() };
        self.plies.truncate(self.at);
        self.plies.push(ply);
        self.at += 1;
    }

    pub fn tag(&self, name: &str) -> &str {
        self.tags.iter().find(|(n, _)| n == name).map_or("", |(_, v)| v)
    }

    /// How the game stands at the cursor, repetition included.
    pub fn outcome(&self) -> Outcome {
        let now = outcome(self.current());
        if now != Outcome::Playing {
            return now;
        }
        let here = key(self.current());
        let seen = (0..=self.at).filter(|&n| key(self.position_at(n)) == here).count();
        if seen >= 3 { Outcome::Repetition } else { Outcome::Playing }
    }

    /// `12.` or `12...` for the ply at `index`.
    pub fn number(&self, index: usize) -> String {
        let board = self.position_at(index);
        let dots = if board.side_to_move() == Color::Black { "..." } else { "." };
        format!("{}{dots}", board.fullmove_number())
    }

    /// `12. Nf3` for the ply at `index`.
    pub fn move_name(&self, index: usize) -> String {
        format!("{} {}", self.number(index), self.plies[index].san)
    }

    /// Plies `from..to` as numbered SAN text.
    pub fn text(&self, from: usize, to: usize) -> String {
        let one = |i: usize| {
            if i == from || self.position_at(i).side_to_move() == Color::White {
                self.move_name(i)
            } else {
                self.plies[i].san.clone()
            }
        };
        (from..to.min(self.plies.len())).map(one).collect::<Vec<_>>().join(" ")
    }

    /// Reads the first game of a PGN: tags, mainline moves and clocks. Variations are skipped.
    pub fn from_pgn(pgn: &str) -> Result<Self, String> {
        let mut game = Self::default();
        let mut depth = 0_usize;
        let mut rest = pgn;
        loop {
            rest = rest.trim_start();
            let Some(first) = rest.chars().next() else { break };
            match first {
                '[' if depth == 0 => {
                    // A tag after the moves starts the next game.
                    if !game.plies.is_empty() {
                        break;
                    }
                    let (name, value, tail) = read_tag(rest);
                    if name == "FEN" {
                        game.start = parse_fen(&value)?;
                    }
                    game.tags.push((name, value));
                    rest = tail;
                }
                '{' => {
                    let (comment, tail) = rest.split_once('}').unwrap_or((rest, ""));
                    if depth == 0
                        && let Some(ply) = game.plies.last_mut()
                    {
                        read_clock(ply, comment);
                    }
                    rest = tail;
                }
                ';' => rest = rest.split_once('\n').map_or("", |(_, tail)| tail),
                '(' => {
                    depth += 1;
                    rest = &rest[1..];
                }
                ')' => {
                    depth = depth.saturating_sub(1);
                    rest = &rest[1..];
                }
                _ => {
                    let end = rest.find(|c: char| c.is_whitespace() || "{();".contains(c)).unwrap_or(rest.len());
                    let word = &rest[..end];
                    rest = &rest[end..];
                    if depth > 0 || word.starts_with('$') {
                        continue;
                    }
                    if matches!(word, "1-0" | "0-1" | "1/2-1/2" | "*") {
                        break;
                    }
                    // `12.e4` carries a number before the move, and `12...` no move at all.
                    let token = if word.starts_with("0-0") {
                        word
                    } else {
                        word.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.')
                    };
                    if token.is_empty() {
                        continue;
                    }
                    let mv = from_san(game.current(), token)
                        .ok_or_else(|| format!("move {} {token} is not legal", game.number(game.at)))?;
                    game.push(mv);
                }
            }
        }
        if game.plies.is_empty() {
            return Err("no moves found".to_owned());
        }
        game.at = 0;
        Ok(game)
    }
}

/// Splits `[Name "value"] rest` into its name, its value and the rest.
fn read_tag(text: &str) -> (String, String, &str) {
    let Some((name, tail)) = text[1..].split_once('"') else { return (String::new(), String::new(), "") };
    let mut value = String::new();
    let mut chars = tail.char_indices();
    let mut end = tail.len();
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => {
                end = i;
                break;
            }
            '\\' => value.extend(chars.next().map(|(_, c)| c)),
            _ => value.push(c),
        }
    }
    let rest = tail[end..].split_once(']').map_or("", |(_, rest)| rest);
    (name.trim().to_owned(), value, rest)
}

fn read_clock(ply: &mut Ply, comment: &str) {
    if let Some((_, tail)) = comment.split_once("[%clk ")
        && let Some((clock, _)) = tail.split_once(']')
    {
        ply.clock = clock.to_owned();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KIWI: &str = "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1";

    #[test]
    fn san_disambiguates_castles_promotes_and_mates() {
        let two = parse_fen("4k3/8/8/8/8/8/4K3/R6R w - - 0 1").unwrap();
        assert_eq!(san(&two, from_uci(&two, "a1d1").unwrap()), "Rad1");
        let castle = parse_fen("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1").unwrap();
        let mv = from_uci(&castle, "e1c1").unwrap();
        assert_eq!(san(&castle, mv), "O-O-O");
        assert_eq!(landing(&castle, mv), Square::C1);
        assert_eq!(from_san(&castle, "0-0-0"), Some(mv));
        // Black's threat to take on a1, drawn while White is to move.
        assert_eq!(landing(&castle, "a8a1".parse().unwrap()), Square::A1);
        let promo = parse_fen("7k/P7/8/8/8/8/8/K7 w - - 0 1").unwrap();
        assert_eq!(san(&promo, from_uci(&promo, "a7a8q").unwrap()), "a8=Q+");
        let mut game = Game::from_pgn("1. f3 e5 2. g4 Qh4# 0-1").unwrap();
        assert_eq!(game.plies[3].san, "Qh4#");
        game.at = 4;
        assert_eq!(game.outcome(), Outcome::Checkmate);
    }

    #[test]
    fn every_legal_san_reads_back_as_the_same_move() {
        let board = parse_fen(KIWI).unwrap();
        for from in board.colors(board.side_to_move()) {
            for mv in moves_from(&board, from) {
                assert_eq!(from_san(&board, &san(&board, mv)), Some(mv));
            }
        }
    }

    #[test]
    fn a_chess_com_pgn_keeps_tags_and_clocks_and_skips_variations() {
        let pgn = r#"[Event "Live \"Chess\""]
[White "ann"]
[Black "bob"]
[Result "1-0"]

1. e4 {[%clk 0:09:58.1]} 1... e5 {[%clk 0:09:55]} 2. Nf3! (2. f4 exf4 {no}) 2... Nc6 $1 3.Bb5 a6 1-0"#;
        let game = Game::from_pgn(pgn).unwrap();
        assert_eq!(game.tag("Event"), "Live \"Chess\"");
        assert_eq!(game.tag("White"), "ann");
        assert_eq!(game.plies[0].clock, "0:09:58.1");
        assert_eq!(game.text(0, 6), "1. e4 e5 2. Nf3 Nc6 3. Bb5 a6");
        assert_eq!(Game::from_pgn(&pgn.replace('\n', " ")).unwrap().plies.len(), 6);
    }

    #[test]
    fn broken_games_say_why_instead_of_panicking() {
        assert_eq!(Game::from_pgn("1. e4 e5 2. Ke3").unwrap_err(), "move 2. Ke3 is not legal");
        for bad in ["", "[", "[a", "[FEN \"x\\", "[FEN \"8/8 w\"] 1. e4", "{", "é", "1. é4", "(((", "\\", "0", "1. e4é"]
        {
            assert!(Game::from_pgn(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn draws_are_recognised() {
        let mut game = Game::from_pgn("1. Nf3 Nf6 2. Ng1 Ng8 3. Nf3 Nf6 4. Ng1 Ng8").unwrap();
        game.at = 8;
        assert_eq!(game.outcome(), Outcome::Repetition);
        assert_eq!(outcome(&parse_fen("4k3/8/8/8/8/8/8/4KB2 w - - 0 1").unwrap()), Outcome::Material);
        assert_eq!(outcome(&parse_fen("4k3/8/8/8/8/8/4P3/4K3 w - - 0 1").unwrap()), Outcome::Playing);
        assert_eq!(outcome(&parse_fen("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1").unwrap()), Outcome::Stalemate);
    }

    #[test]
    fn en_passant_counts_only_when_a_pawn_can_use_it() {
        let idle = Game::from_pgn("1. e4").unwrap();
        let plain = parse_fen("rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1").unwrap();
        assert_eq!(key(idle.position_at(1)), key(&plain));
        let live = Game::from_pgn("1. e4 a6 2. e5 d5").unwrap();
        assert_ne!(key(live.position_at(4)), live.position_at(4).hash_without_ep());
    }
}
