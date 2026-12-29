//! Playing on from a position of an opening, with what either side may do next, and going back to the
//! opening as it was left.

use cozy_chess::{Color, Move};
use serde::{Deserialize, Serialize};

use super::study::{Drill, Page};
use crate::{
    app::{App, Mode, Order, verdict_text},
    chess::{self, Game, Outcome, san},
    coach::review::{Grade, line_text},
};

/// Stockfish's choices shown for a position.
const ENGINE_MOVES: usize = 3;
/// Book moves shown for a position.
const BOOK_MOVES: usize = 6;
/// How far ahead each choice is followed.
const LINE_MOVES: usize = 8;

/// What the student wants to see while playing on. Kept between runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Filters {
    /// Choices when the other side is to move.
    pub theirs: bool,
    /// Choices when the student is to move.
    pub mine: bool,
    pub engine: bool,
    pub book: bool,
    pub arrows: bool,
    /// Stockfish answers without being asked.
    pub auto: bool,
}

impl Default for Filters {
    fn default() -> Self {
        Self { theirs: true, mine: true, engine: true, book: true, arrows: true, auto: false }
    }
}

/// The page that was left to play on, exactly as it was.
struct Left {
    page: Page,
    game: Game,
    drill: Option<Drill>,
    map_from: Option<(Page, usize)>,
    flipped: bool,
}

pub struct Branch {
    /// The student's side.
    pub side: Color,
    /// The plies that belong to the opening.
    pub from: usize,
    left: Left,
}

impl Branch {
    pub fn left_page(&self) -> Page {
        self.left.page
    }
}

/// A move that may come next, and how play may go on from it.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub mv: Move,
    pub san: String,
    /// The opening it leads to, where that has a name of its own.
    pub name: &'static str,
    /// The moves after it.
    pub line: String,
    /// Stockfish's score, where it is one of Stockfish's choices.
    pub score: Option<String>,
    pub book: bool,
}

impl App {
    /// Leaves the opening to play on from the position on the board.
    pub fn start_branch(&mut self) {
        if self.mode != Mode::Study || self.openings.branch.is_some() {
            return;
        }
        // Where no side is being learned, the student plays from the near side of the board.
        let near = if self.flipped { Color::Black } else { Color::White };
        let side = self.openings.side().unwrap_or(near);
        let mut game = self.study.clone();
        game.plies.truncate(game.at);
        let left = Left {
            page: self.openings.page,
            game: std::mem::replace(&mut self.study, game),
            drill: self.openings.drill.take(),
            map_from: self.openings.left.take(),
            flipped: self.flipped,
        };
        self.openings.remark.clear();
        self.openings.branch = Some(Branch { side, from: self.study.at, left });
        self.openings.page = Page::Branch;
        self.flipped = side == Color::Black;
        self.refresh();
        self.ask_reply();
    }

    /// Goes back to the opening as it was left.
    pub fn leave_branch(&mut self) {
        let Some(Branch { left, .. }) = self.openings.branch.take() else { return };
        self.stop_reply();
        self.openings.page = left.page;
        self.openings.drill = left.drill;
        self.openings.left = left.map_from;
        self.study = left.game;
        self.flipped = left.flipped;
        self.refresh();
    }

    /// Takes back everything played since leaving the opening.
    pub fn restart_branch(&mut self) {
        let Some(from) = self.openings.branch.as_ref().map(|b| b.from) else { return };
        self.stop_reply();
        self.study.at = from;
        self.study.plies.truncate(from);
        self.refresh();
        self.ask_reply();
    }

    /// Whether the other side is to move while playing on.
    pub fn rival_to_move(&self) -> bool {
        self.openings.branch.as_ref().is_some_and(|b| self.study.current().side_to_move() != b.side)
    }

    /// Whether Stockfish, or the book in its place, can move for the other side now.
    pub fn can_answer(&self) -> bool {
        let able = self.engine_ready() || !self.book.moves(self.board()).is_empty();
        able && self.rival_to_move() && !self.thinking && self.study.outcome() == Outcome::Playing
    }

    /// Has the other side's move played, in place of any that followed.
    pub fn let_answer(&mut self) {
        if self.can_answer() {
            let at = self.study.at;
            self.study.plies.truncate(at);
            self.answer();
        }
    }

    pub fn change_filters(&mut self, change: impl FnOnce(&mut Filters)) {
        let auto = self.settings.filters.auto;
        change(&mut self.settings.filters);
        self.orders.push(Order::Save);
        if auto && !self.settings.filters.auto {
            self.stop_reply();
        }
        self.ask_reply();
    }

    /// What may be played next, as far as the filters let it be seen: Stockfish's choices, best first,
    /// then the book's others.
    pub fn choices(&self) -> Vec<Choice> {
        let see = self.settings.filters;
        let turn = if self.rival_to_move() { see.theirs } else { see.mine };
        if !turn || self.openings.branch.is_none() || self.study.outcome() != Outcome::Playing {
            return Vec::new();
        }
        let board = self.board();
        let known = if see.book { self.book.moves(board) } else { &[] };
        let mut found = Vec::new();
        let lines = self.now().filter(|_| see.engine).map_or(&[][..], |now| &now.lines);
        for line in lines.iter().take(ENGINE_MOVES) {
            let Some(mv) = line.moves.first().and_then(|m| chess::from_uci(board, m)) else { continue };
            let next = chess::after(board, mv);
            let book = known.iter().any(|m| m.mv == mv);
            found.push(Choice {
                mv,
                san: san(board, mv),
                name: if book { self.road_name(mv) } else { "" },
                line: line_text(&next, &line.moves[1..], LINE_MOVES),
                score: Some(line.score.text(board.side_to_move())),
                book,
            });
        }
        for m in known.iter().take(BOOK_MOVES) {
            if found.iter().any(|c| c.mv == m.mv) {
                continue;
            }
            let mut game = Game::from_board(chess::after(board, m.mv));
            while game.at < LINE_MOVES
                && let Some(next) = self.book.moves(game.current()).first()
            {
                game.push(next.mv);
            }
            let line = game.text(0, game.at);
            let (san, name) = (m.san.to_owned(), self.road_name(m.mv));
            found.push(Choice { mv: m.mv, san, name, line, score: None, book: true });
        }
        found
    }

    /// What Stockfish thinks of the last move, if it was played after leaving the opening.
    pub fn branch_verdict(&self) -> Option<(String, Grade)> {
        let from = self.openings.branch.as_ref()?.from;
        let last = self.study.at.checked_sub(1).filter(|&i| i >= from)?;
        let verdict = (*self.verdicts.get(last)?)?;
        Some((verdict_text(&self.study, last, &verdict), verdict.grade))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        app::Tab,
        book::Book,
        engine::{
            host::{Job, News},
            uci::{Analysis, Line, Score},
        },
        openings::study::Topic,
        system::Settings,
    };

    const LINE: Topic = Topic::Line { course: 0, line: 0 };

    /// The Italian course's first line, `at` plies in.
    fn lesson(at: usize, engine: bool) -> App {
        let mut app = App::new(Book::load(), Settings::default(), None, 7);
        if engine {
            app.on_engine(News::Ready("Stockfish".to_owned()));
        }
        app.show_tab(Tab::Openings);
        app.open_lesson(LINE);
        app.go(at);
        app
    }

    fn play(app: &mut App, san: &str) {
        let mv = chess::from_san(app.board(), san).unwrap();
        app.make(mv);
    }

    /// The number of the latest search of a kind.
    fn latest(app: &App, reply: bool) -> u64 {
        let seq = |o: &Order| match o {
            Order::Engine(Job::Live(s)) if !reply => Some(s.seq),
            Order::Engine(Job::Reply(s)) if reply => Some(s.seq),
            _ => None,
        };
        app.orders.iter().rev().find_map(seq).unwrap()
    }

    fn analysis(lines: &[(i32, &str)]) -> Analysis {
        let line = |&(cp, moves): &(i32, &str)| Line {
            score: Score::Cp(cp),
            moves: moves.split(' ').map(str::to_owned).collect(),
        };
        Analysis { depth: 18, lines: lines.iter().map(line).collect() }
    }

    #[test]
    fn playing_on_leads_back_to_the_same_place_in_the_lesson() {
        let mut app = lesson(3, false);
        let length = app.study.plies.len();
        app.start_branch();
        assert!(app.openings.page == Page::Branch && app.study.plies.len() == 3);
        play(&mut app, "a6");
        play(&mut app, "h3");
        assert_eq!(app.study.plies.len(), 5);
        app.restart_branch();
        assert_eq!(app.study.plies.len(), 3);
        play(&mut app, "h6");
        // Another tab in between changes nothing.
        app.show_tab(Tab::Play);
        app.show_tab(Tab::Openings);
        assert_eq!(app.study.plies.len(), 4);
        app.leave_branch();
        assert!(app.openings.page == Page::Lesson && app.openings.topic == Some(LINE));
        assert_eq!((app.study.at, app.study.plies.len()), (3, length));
        assert!(app.choices().is_empty());
    }

    #[test]
    fn playing_on_from_the_map_or_a_finished_line_leads_back_there() {
        let mut app = lesson(4, false);
        app.open_map();
        app.start_branch();
        play(&mut app, "a3");
        app.leave_branch();
        assert!(app.openings.page == Page::Map && app.study.at == 4 && app.openings.can_go_back());
        app.practise_line(0, 0);
        while let Some(due) = app.drill_due() {
            app.make(due);
        }
        let end = app.study.at;
        app.start_branch();
        app.go(0);
        app.leave_branch();
        assert!(app.openings.page == Page::Practice && app.openings.drill.is_some() && app.study.at == end);
    }

    #[test]
    fn the_other_sides_moves_come_from_stockfish_and_the_book_and_can_be_hidden() {
        // 1. e4 e5 2. Nf3, with Black to move.
        let mut app = lesson(3, true);
        app.start_branch();
        assert!(app.rival_to_move());
        let seq = latest(&app, false);
        let found = analysis(&[(-30, "b8c6 f1b5 a7a6"), (-60, "a7a6 f3e5")]);
        app.on_engine(News::Live { seq, found });
        let all = app.choices();
        assert_eq!((all[0].san.as_str(), all[0].line.as_str(), all[0].book), ("Nc6", "3. Bb5 a6", true));
        assert!(all[0].score.is_some());
        assert!(all[1].san == "a6" && !all[1].book);
        let petrov = all.iter().find(|c| c.san == "Nf6").unwrap();
        assert!(petrov.score.is_none() && petrov.name.contains("Petrov") && !petrov.line.is_empty());
        app.change_filters(|f| f.book = false);
        assert_eq!(app.choices().len(), 2);
        app.change_filters(|f| (f.book, f.engine) = (true, false));
        assert!(app.choices().iter().all(|c| c.book && c.score.is_none()));
        app.change_filters(|f| f.theirs = false);
        assert!(app.choices().is_empty());
        // The student's own moves have a filter of their own.
        play(&mut app, "Nc6");
        assert!(!app.choices().is_empty());
        app.change_filters(|f| f.mine = false);
        assert!(app.choices().is_empty());
        assert!(app.orders.iter().any(|o| matches!(o, Order::Save)));
    }

    #[test]
    fn stockfish_answers_when_asked_or_by_itself() {
        let mut app = lesson(3, true);
        app.start_branch();
        // Nothing moves until it is asked to, and then the book answers.
        assert!(app.study.plies.len() == 3 && app.can_answer());
        app.let_answer();
        assert!(app.study.plies.len() == 4 && !app.can_answer());
        // Out of the book, Stockfish does.
        app.change_filters(|f| f.auto = true);
        play(&mut app, "h4");
        play_out(&mut app);
        play(&mut app, "Rh3");
        assert!(app.thinking && !app.may_move());
        let seq = latest(&app, true);
        // Going back to the lesson drops the answer.
        app.leave_branch();
        let at = app.study.at;
        app.on_engine(News::Reply { seq, found: analysis(&[(0, "a7a6")]) });
        assert!(!app.thinking && app.study.at == at);
        assert!(app.play.plies.is_empty(), "the game on the Play page is another one");
    }

    /// Gives Stockfish's answer, if it has been asked for one.
    fn play_out(app: &mut App) {
        if app.thinking {
            let mv = chess::moves_from(app.board(), cozy_chess::Square::A7)[0].to_string();
            let seq = latest(app, true);
            app.on_engine(News::Reply { seq, found: analysis(&[(0, &mv)]) });
        }
        assert!(!app.rival_to_move());
    }

    #[test]
    fn moves_after_the_opening_are_graded() {
        let mut app = lesson(3, true);
        app.start_branch();
        assert!(app.branch_verdict().is_none());
        let seq = latest(&app, false);
        app.on_engine(News::Live { seq, found: analysis(&[(-30, "b8c6")]) });
        play(&mut app, "f6");
        let seq = latest(&app, false);
        app.on_engine(News::Live { seq, found: analysis(&[(400, "f3e5")]) });
        let (text, grade) = app.branch_verdict().unwrap();
        assert!(grade.is_serious() && text.contains("f6"), "{text}");
        app.leave_branch();
        assert!(app.verdicts.iter().all(Option::is_none));
    }
}
