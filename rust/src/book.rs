//! The opening book: every position on every named line, indexed by position so transpositions are
//! recognised.

use std::{cmp::Reverse, collections::HashMap};

use cozy_chess::{Board, Move};

use crate::chess::{self, Game};

/// Lichess chess-openings (CC0): `eco`, `name` and `pgn` separated by tabs.
const VOLUMES: [&str; 5] = [
    include_str!("../../data/openings/a.tsv"),
    include_str!("../../data/openings/b.tsv"),
    include_str!("../../data/openings/c.tsv"),
    include_str!("../../data/openings/d.tsv"),
    include_str!("../../data/openings/e.tsv"),
];

/// Well-known openings to start from, by exact name.
const STARTERS: [&str; 14] = [
    "Italian Game",
    "Ruy Lopez",
    "Scotch Game",
    "Vienna Game",
    "King's Gambit",
    "Sicilian Defense",
    "French Defense",
    "Caro-Kann Defense",
    "Scandinavian Defense",
    "Queen's Gambit",
    "Queen's Gambit Declined",
    "Slav Defense",
    "King's Indian Defense",
    "English Opening",
];

pub struct Opening {
    pub eco: &'static str,
    pub name: &'static str,
    pub pgn: &'static str,
}

#[derive(Clone)]
pub struct BookMove {
    pub mv: Move,
    pub san: &'static str,
    /// How many named lines pass through this move: a rough measure of how main it is.
    pub weight: u32,
}

#[derive(Default)]
pub struct Book {
    pub openings: Vec<Opening>,
    /// Moves from a position, main line first.
    next: HashMap<u64, Vec<BookMove>>,
    /// Position to the opening it is named after.
    named: HashMap<u64, usize>,
}

impl Book {
    pub fn load() -> Self {
        let mut book = Self::default();
        for line in VOLUMES.iter().flat_map(|v| v.lines()) {
            let mut cols = line.split('\t');
            if let (Some(eco), Some(name), Some(pgn)) = (cols.next(), cols.next(), cols.next())
                && eco != "eco"
            {
                book.add(Opening { eco, name, pgn: pgn.trim() });
            }
        }
        for moves in book.next.values_mut() {
            moves.sort_by_key(|m| Reverse(m.weight));
        }
        book
    }

    fn add(&mut self, opening: Opening) {
        let mut board = Board::default();
        for san in opening.pgn.split(' ').filter(|w| !w.is_empty() && !w.ends_with('.')) {
            let Some(mv) = chess::from_san(&board, san) else { return };
            let moves = self.next.entry(chess::key(&board)).or_default();
            match moves.iter_mut().find(|m| m.mv == mv) {
                Some(known) => known.weight += 1,
                None => moves.push(BookMove { mv, san, weight: 1 }),
            }
            board.play(mv);
        }
        // Several lines can reach one position; the shortest gives it its plainest name.
        let id = self.openings.len();
        let named = self.named.entry(chess::key(&board)).or_insert(id);
        if self.openings.get(*named).is_some_and(|old| opening.pgn.len() < old.pgn.len()) {
            *named = id;
        }
        self.openings.push(opening);
    }

    /// Book moves from a position, main line first.
    pub fn moves(&self, board: &Board) -> &[BookMove] {
        self.next.get(&chess::key(board)).map_or(&[], Vec::as_slice)
    }

    pub fn name_of(&self, board: &Board) -> Option<&Opening> {
        self.named.get(&chess::key(board)).map(|&id| &self.openings[id])
    }

    /// The deepest named opening a game has reached by its cursor.
    pub fn opening_of(&self, game: &Game) -> Option<&Opening> {
        (0..=game.at).rev().find_map(|n| self.name_of(game.position_at(n)))
    }

    /// Whether the move at `index` is a book move.
    pub fn has_move(&self, game: &Game, index: usize) -> bool {
        self.moves(game.position_at(index)).iter().any(|m| m.mv == game.plies[index].mv)
    }

    /// An opening as a playable line with its cursor at the end.
    pub fn line(&self, id: usize) -> Game {
        let mut game = Game::from_pgn(self.openings[id].pgn).unwrap_or_default();
        game.at = game.plies.len();
        game
    }

    /// The line to practise from an opening: its own moves, then the book's main line up to `max` plies.
    pub fn study_line(&self, id: usize, max: usize) -> Game {
        let mut game = self.line(id);
        while game.at < max
            && let Some(next) = self.moves(game.current()).first()
        {
            game.push(next.mv);
        }
        game.at = 0;
        game
    }

    /// Openings whose name or ECO code contains every word of `query`, shortest names first.
    pub fn search(&self, query: &str, limit: usize) -> Vec<usize> {
        let query = query.to_lowercase();
        let hit = |o: &Opening| {
            let hay = format!("{} {}", o.eco, o.name).to_lowercase();
            query.split_whitespace().all(|w| hay.contains(w))
        };
        let mut hits: Vec<usize> = (0..self.openings.len()).filter(|&i| hit(&self.openings[i])).collect();
        hits.sort_by_key(|&i| self.openings[i].name.len());
        hits.truncate(limit);
        hits
    }

    pub fn starters(&self) -> Vec<usize> {
        let shortest = |name: &&str| {
            let named = (0..self.openings.len()).filter(|&i| self.openings[i].name == *name);
            named.min_by_key(|&i| self.openings[i].pgn.len())
        };
        STARTERS.iter().filter_map(shortest).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn played(pgn: &str) -> Game {
        let mut game = Game::from_pgn(pgn).unwrap();
        game.at = game.plies.len();
        game
    }

    #[test]
    fn the_whole_table_loads_and_names_positions() {
        let book = Book::load();
        // A line that could not be read would be dropped.
        let rows: usize = VOLUMES.iter().map(|v| v.lines().count() - 1).sum();
        assert_eq!(book.openings.len(), rows);
        let najdorf = "Sicilian Defense: Najdorf Variation";
        let game = played("1. e4 c5 2. Nf3 d6 3. d4 cxd4 4. Nxd4 Nf6 5. Nc3 a6");
        assert_eq!(book.opening_of(&game).unwrap().name, najdorf);
        // The same position by another move order.
        let other = played("1. Nf3 c5 2. e4 d6 3. d4 Nf6 4. Nc3 cxd4 5. Nxd4 a6");
        assert_eq!(book.opening_of(&other).unwrap().name, najdorf);
        assert_eq!(book.moves(&Board::default())[0].san, "e4");
    }

    #[test]
    fn openings_can_be_found_and_practised() {
        let book = Book::load();
        assert_eq!(book.starters().len(), STARTERS.len());
        let hits = book.search("najdorf english", 5);
        assert!(!hits.is_empty() && hits.iter().all(|&i| book.openings[i].name.contains("English Attack")));
        let line = book.study_line(book.starters()[0], 14);
        assert_eq!(line.text(0, 5), "1. e4 e5 2. Nf3 Nc6 3. Bc4");
        assert!(line.plies.len() > 6);
    }
}
