//! What the student is doing on the openings pages, and every rule about how it changes.

use std::collections::HashSet;

use cozy_chess::{Color, Move, Square};

use super::{
    branch::Branch,
    course::{self, Course, Note, Shelf},
    memory::{Memory, State},
};
use crate::{
    app::{App, Mode, Order},
    book::Book,
    chess::{self, Game, landing, san},
    coach::{advice::idea, review::piece_name},
    engine::uci::Score,
};

/// How far a line that has no course is followed.
const LINE_PLIES: usize = 14;
/// Roads drawn on the board.
pub const ROADS: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Library,
    Course,
    Lesson,
    Practice,
    Map,
    /// Playing on from a position of any of the others.
    Branch,
}

/// What a lesson or practice is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Topic {
    Line {
        course: usize,
        line: usize,
    },
    /// A named line from the book that has no course.
    Named(usize),
}

/// Playing a line from memory.
#[derive(Clone)]
pub struct Drill {
    pub line: Game,
    pub side: Color,
    pub slips: u32,
    /// Wrong tries at the move now due.
    pub tries: u32,
    pub remark: String,
    /// One of a course's lines, chosen at random.
    pub mixed: bool,
}

pub struct Openings {
    pub courses: Vec<Course>,
    pub page: Page,
    pub topic: Option<Topic>,
    pub shelf: Shelf,
    pub search: String,
    pub found: Vec<usize>,
    pub drill: Option<Drill>,
    /// About a move that the lesson does not have.
    pub remark: String,
    /// The page that the map was opened from, and its place in the line.
    pub(super) left: Option<(Page, usize)>,
    pub branch: Option<Branch>,
}

impl Openings {
    pub fn new() -> Self {
        Self {
            courses: course::load(),
            page: Page::Library,
            topic: None,
            shelf: Shelf::White,
            search: String::new(),
            found: Vec::new(),
            drill: None,
            remark: String::new(),
            left: None,
            branch: None,
        }
    }

    pub fn course(&self) -> Option<&Course> {
        match self.topic? {
            Topic::Line { course, .. } => self.courses.get(course),
            Topic::Named(_) => None,
        }
    }

    pub fn line(&self) -> Option<&course::Line> {
        match self.topic? {
            Topic::Line { course, line } => self.courses.get(course)?.lines.get(line),
            Topic::Named(_) => None,
        }
    }

    /// The side being learned, where there is one.
    pub fn side(&self) -> Option<Color> {
        match self.page {
            Page::Library | Page::Map => None,
            Page::Practice => self.drill.as_ref().map(|d| d.side),
            Page::Course | Page::Lesson => self.course().map(|c| c.side),
            Page::Branch => self.branch.as_ref().map(|b| b.side),
        }
    }

    pub fn can_go_back(&self) -> bool {
        self.left.is_some()
    }
}

/// Says what a move does when no lesson explains it.
fn describe(book: &Book, game: &Game, i: usize) -> String {
    let board = game.position_at(i);
    let last = i.checked_sub(1).map(|n| game.plies[n].mv);
    let why = idea(board, game.plies[i].mv, Score::Cp(0), last).why;
    // The coach speaks to the player whose move it is; here the student may be on either side.
    let why = why.replace("gets you ", "gets ").replace("your ", "the ");
    let mut text = format!("{} {why}.", game.plies[i].san);
    if let Some(named) = book.name_of(game.position_at(i + 1)) {
        text += &format!(" This is the {}.", named.name);
    }
    text
}

impl App {
    // Finding something to learn

    pub fn search_changed(&mut self) {
        let lab = &mut self.openings;
        lab.found = if lab.search.trim().is_empty() { Vec::new() } else { self.book.search(&lab.search, 60) };
    }

    fn turn_to(&mut self, page: Page, topic: Option<Topic>, game: Game) {
        self.openings.page = page;
        self.openings.topic = topic;
        self.openings.remark.clear();
        self.openings.left = None;
        self.openings.branch = None;
        if page != Page::Practice {
            self.openings.drill = None;
        }
        self.study = game;
        if let Some(side) = self.openings.side() {
            self.flipped = side == Color::Black;
        }
        self.refresh();
    }

    pub fn open_library(&mut self) {
        self.flipped = false;
        self.turn_to(Page::Library, None, Game::default());
    }

    pub fn open_course(&mut self, course: usize) {
        let found = &self.openings.courses[course];
        let mut game = found.lines[0].game.clone();
        game.at = found.trunk();
        self.turn_to(Page::Course, Some(Topic::Line { course, line: 0 }), game);
    }

    /// The whole line of a topic, with nothing played.
    fn line_of(&self, topic: Topic) -> Game {
        match topic {
            Topic::Line { course, line } => self.openings.courses[course].lines[line].game.clone(),
            Topic::Named(id) => self.book.study_line(id, LINE_PLIES),
        }
    }

    pub fn open_lesson(&mut self, topic: Topic) {
        let mut game = self.line_of(topic);
        game.at = match topic {
            // The student has seen the moves before this in an earlier line.
            Topic::Line { course, line } => self.openings.courses[course].lines[line].shared,
            Topic::Named(_) => 0,
        };
        self.turn_to(Page::Lesson, Some(topic), game);
    }

    /// The reason for the last move on the board.
    pub fn lesson_note(&self) -> Note {
        let Some(last) = self.study.at.checked_sub(1) else { return Note::default() };
        self.note_on(last)
    }

    /// The reason for one move of the game being studied.
    pub fn note_on(&self, i: usize) -> Note {
        let written = self.openings.line().and_then(|l| l.notes.get(i));
        written.cloned().unwrap_or_else(|| Note { text: describe(&self.book, &self.study, i), ..Note::default() })
    }

    /// What a book move from the position on the board does.
    pub fn why(&self, mv: Move) -> String {
        let mut game = self.study.clone();
        game.push(mv);
        describe(&self.book, &game, self.study.at)
    }

    // The map

    /// Opens the map at the position on the board.
    pub fn open_map(&mut self) {
        let lab = &self.openings;
        let left = (lab.page != Page::Library && lab.drill.is_none()).then_some((lab.page, self.study.at));
        let (topic, mut game) = (lab.topic, self.study.clone());
        game.plies.truncate(game.at);
        self.turn_to(Page::Map, topic, game);
        self.openings.left = left;
    }

    /// From the map back to the lesson it was opened from.
    pub fn leave_map(&mut self) {
        let (Some((page, at)), Some(topic)) = (self.openings.left, self.openings.topic) else {
            self.open_library();
            return;
        };
        let mut game = self.line_of(topic);
        game.at = at;
        self.turn_to(page, Some(topic), game);
    }

    /// The positions with a name that the game has passed, with the plies played by then.
    pub fn route(&self) -> Vec<(usize, &'static str)> {
        let mut stops: Vec<(usize, &'static str)> = Vec::new();
        for n in 1..=self.study.at {
            if let Some(opening) = self.book.name_of(self.study.position_at(n))
                && stops.last().is_none_or(|s| s.1 != opening.name)
            {
                stops.push((n, opening.name));
            }
        }
        stops
    }

    /// Where a book move leads, in as few words as tell it from the others.
    pub fn road_name(&self, mv: Move) -> &'static str {
        let next = chess::after(self.board(), mv);
        let Some(named) = self.book.name_of(&next) else { return "" };
        let here = self.book.opening_of(&self.study).map_or("", |o| o.name);
        let family = |name: &'static str| name.split(':').next().unwrap_or(name);
        if family(named.name) != here.split(':').next().unwrap_or(here) {
            return family(named.name);
        }
        named.name.rsplit([':', ',']).next().unwrap_or(named.name).trim()
    }

    /// Courses that pass through the position on the board, when it is far enough in to say.
    pub fn courses_here(&self) -> Vec<usize> {
        let here = chess::key(self.board());
        let at = self.study.at;
        let passes = |c: &Course| c.lines.iter().any(|l| chess::key(l.game.position_at(at)) == here);
        let courses = self.openings.courses.iter().enumerate();
        let found: Vec<usize> = courses.filter(|(_, c)| at > 1 && passes(c)).map(|(i, _)| i).collect();
        if found.len() > 2 { Vec::new() } else { found }
    }

    /// The road drawn on the board that ends on `sq`.
    pub fn road_to(&self, sq: Square) -> Option<Move> {
        if self.mode != Mode::Study || self.openings.page != Page::Map {
            return None;
        }
        let board = self.board();
        self.book.moves(board).iter().take(ROADS).map(|m| m.mv).find(|&m| landing(board, m) == sq)
    }

    // Practice

    /// Starts practising a line from its first move.
    pub fn practise(&mut self, topic: Topic, side: Color) {
        let line = self.line_of(topic);
        let drill = Drill { line, side, slips: 0, tries: 0, remark: String::new(), mixed: false };
        self.openings.drill = Some(drill);
        self.turn_to(Page::Practice, Some(topic), Game::default());
        self.drill_reply();
        self.refresh();
    }

    pub fn practise_line(&mut self, course: usize, line: usize) {
        self.practise(Topic::Line { course, line }, self.openings.courses[course].side);
    }

    /// Practises any line of a course, so that the student has to watch what the other side plays.
    pub fn practise_mixed(&mut self, course: usize) {
        let count = self.openings.courses[course].lines.len();
        let mut line = (self.roll() * count as f64) as usize % count;
        if self.openings.drill.is_some() && self.openings.topic == Some(Topic::Line { course, line }) {
            line = (line + 1) % count;
        }
        self.practise_line(course, line);
        if let Some(drill) = &mut self.openings.drill {
            drill.mixed = true;
        }
    }

    /// The move the line has next, or `None` at its end.
    pub fn drill_due(&self) -> Option<Move> {
        self.openings.drill.as_ref()?.line.plies.get(self.study.at).map(|p| p.mv)
    }

    /// Plays the other side's move of the line, if it is their turn.
    fn drill_reply(&mut self) {
        if let (Some(drill), Some(due)) = (&self.openings.drill, self.drill_due())
            && self.study.current().side_to_move() != drill.side
        {
            self.study.push(due);
        }
    }

    /// Deals with a move that the page has its own rules for, and says whether it did.
    pub fn study_move(&mut self, mv: Move) -> bool {
        if self.mode != Mode::Study {
            return false;
        }
        match self.openings.page {
            Page::Practice => {
                self.drill_move(mv);
                true
            }
            Page::Lesson => {
                let next = self.study.plies.get(self.study.at).map(|p| (p.mv, p.san.clone()));
                self.openings.remark.clear();
                match next {
                    Some((due, _)) if due == mv => false,
                    Some((_, name)) => {
                        let tried = san(self.board(), mv);
                        self.openings.remark = format!(
                            "The lesson goes on with {name}. To see where {tried} leads, start playing from here."
                        );
                        self.picked = None;
                        true
                    }
                    None => {
                        self.open_map();
                        false
                    }
                }
            }
            Page::Library | Page::Course => {
                self.open_map();
                false
            }
            Page::Map | Page::Branch => false,
        }
    }

    /// The name of another line of the course that plays `mv` here.
    fn other_line(&self, mv: Move) -> Option<&'static str> {
        let (here, at) = (chess::key(self.board()), self.study.at);
        let plays = |l: &&course::Line| {
            chess::key(l.game.position_at(at)) == here && l.game.plies.get(at).is_some_and(|p| p.mv == mv)
        };
        self.openings.course()?.lines.iter().find(plays).map(|l| l.name)
    }

    fn drill_move(&mut self, mv: Move) {
        self.picked = None;
        let Some(due) = self.drill_due() else { return };
        let board = self.study.current();
        let known = self.book.moves(board).iter().any(|m| m.mv == mv);
        let (tried, answer) = (san(board, mv), san(board, due));
        let piece = board.piece_on(due.from).map_or("piece", piece_name);
        let other = self.other_line(mv);
        let Some(drill) = &mut self.openings.drill else { return };
        if mv == due {
            drill.tries = 0;
            drill.remark.clear();
            self.study.push(mv);
            self.drill_reply();
            if self.drill_due().is_none() {
                self.remember_line();
            }
            self.refresh();
            return;
        }
        if let Some(name) = other {
            // Right for the course, so it is not a slip.
            drill.remark = format!("{tried} belongs to \"{name}\". This time, play the other move you know.");
            return;
        }
        drill.tries += 1;
        let hint = if drill.tries == 1 {
            drill.slips += 1;
            format!("Look for a {piece} move.")
        } else {
            format!("The line goes {answer}.")
        };
        let what = if known { "is a book move too, but it leaves this line" } else { "is not the move here" };
        drill.remark = format!("{tried} {what}. {hint}");
    }

    /// Gives the move away.
    pub fn show_due(&mut self) {
        let Some(due) = self.drill_due() else { return };
        let answer = san(self.board(), due);
        if let Some(drill) = &mut self.openings.drill {
            drill.slips += u32::from(drill.tries == 0);
            drill.tries = 2;
            drill.remark = format!("The line goes {answer}. Play it on the board.");
        }
    }

    // Progress

    fn remember_line(&mut self) {
        let (Some(Topic::Line { course, line }), Some(drill)) = (self.openings.topic, &self.openings.drill) else {
            return;
        };
        let id = self.openings.courses[course].id(line);
        let old = self.settings.lines.get(&id).copied();
        self.settings.lines.insert(id, Memory::practised(old, drill.slips, self.today));
        self.orders.push(Order::Save);
    }

    pub fn state_of(&self, course: usize, line: usize) -> State {
        let id = self.openings.courses[course].id(line);
        Memory::state(self.settings.lines.get(&id).copied(), self.today)
    }

    /// Every line of every course, with how well it is known.
    fn states(&self) -> impl Iterator<Item = (usize, usize, State)> {
        let courses = self.openings.courses.iter().enumerate();
        courses.flat_map(move |(c, course)| (0..course.lines.len()).map(move |l| (c, l, self.state_of(c, l))))
    }

    /// Lines to practise again today.
    pub fn due_lines(&self) -> Vec<(usize, usize)> {
        self.states().filter(|s| s.2 == State::Due).map(|(c, l, _)| (c, l)).collect()
    }

    /// Lines played from memory without a slip the last time, and all lines.
    pub fn known_lines(&self) -> (usize, usize) {
        let clean = |id: &str| self.settings.lines.get(id).is_some_and(|m| m.streak > 0);
        let ids: HashSet<String> =
            self.openings.courses.iter().flat_map(|c| (0..c.lines.len()).map(|l| c.id(l))).collect();
        (ids.iter().filter(|id| clean(id)).count(), ids.len())
    }

    // Drawing

    /// The arrows for the board, with whether each stands for the student's side or the main road.
    pub fn study_arrows(&self) -> Vec<(Square, Square, bool)> {
        let board = self.board();
        let moves = |list: Vec<Move>| list.into_iter().map(|m| (m.from, landing(board, m)));
        match self.openings.page {
            Page::Practice => {
                let missed = self.openings.drill.as_ref().is_some_and(|d| d.tries >= 2);
                moves(self.drill_due().filter(|_| missed).into_iter().collect()).map(|(a, b)| (a, b, true)).collect()
            }
            Page::Map => {
                let roads = self.book.moves(board).iter().take(ROADS).map(|m| m.mv).collect();
                let drawn = moves(roads).enumerate().map(|(i, (a, b))| (a, b, i == 0));
                // The main road is drawn last, on top.
                drawn.rev().collect()
            }
            Page::Lesson => {
                let mine = self.openings.side().is_none_or(|side| board.side_to_move() != side);
                self.lesson_note().arrows.into_iter().map(|(a, b)| (a, b, mine)).collect()
            }
            Page::Library | Page::Course | Page::Branch => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{app::Tab, system::Settings};

    const ITALIAN: usize = 0;

    fn fresh() -> App {
        let mut app = App::new(Book::load(), Settings::default(), None, 7);
        app.today = 100;
        app.show_tab(Tab::Openings);
        app
    }

    fn play(app: &mut App, uci: &str) {
        app.click(uci[..2].parse().unwrap());
        app.click(uci[2..].parse().unwrap());
    }

    fn finish(app: &mut App) {
        while let Some(due) = app.drill_due() {
            app.make(due);
        }
    }

    #[test]
    fn a_lesson_walks_its_line_and_explains_every_move() {
        let mut app = fresh();
        app.open_course(ITALIAN);
        app.open_lesson(Topic::Line { course: ITALIAN, line: 0 });
        assert_eq!(app.study.at, 0);
        play(&mut app, "d2d4");
        assert!(app.study.at == 0 && app.openings.remark.contains("goes on with e4"));
        play(&mut app, "e2e4");
        assert!(app.openings.remark.is_empty() && app.lesson_note().text.contains("centre"));
        assert_eq!(app.study.plies.len(), app.openings.line().unwrap().notes.len());
        // A later line starts where it leaves the earlier ones.
        app.open_lesson(Topic::Line { course: ITALIAN, line: 1 });
        assert_eq!(app.study.plies[app.study.at].san, "d4");
    }

    #[test]
    fn a_line_played_without_a_slip_is_known_until_it_is_due() {
        let mut app = fresh();
        app.practise_line(ITALIAN, 0);
        assert_eq!(app.state_of(ITALIAN, 0), State::New);
        finish(&mut app);
        assert!(app.state_of(ITALIAN, 0) == State::Known && app.known_lines().0 == 1);
        assert!(app.orders.iter().any(|o| matches!(o, Order::Save)));
        app.today += 2;
        assert_eq!(app.due_lines(), [(ITALIAN, 0)]);
    }

    #[test]
    fn a_miss_gives_a_hint_then_the_move_and_counts_once() {
        let mut app = fresh();
        app.practise_line(ITALIAN, 0);
        play(&mut app, "a2a3");
        assert!(app.study.plies.is_empty() && app.study_arrows().is_empty());
        play(&mut app, "a2a3");
        assert_eq!(app.study_arrows(), [(Square::E2, Square::E4, true)]);
        finish(&mut app);
        assert_eq!(app.openings.drill.as_ref().unwrap().slips, 1);
        assert_eq!(app.state_of(ITALIAN, 0), State::Learning);
    }

    #[test]
    fn a_move_from_another_line_of_the_course_is_not_a_slip() {
        let mut app = fresh();
        app.practise_line(ITALIAN, 0);
        while app.study.at < 8 {
            app.make(app.drill_due().unwrap());
        }
        play(&mut app, "d2d4");
        let drill = app.openings.drill.as_ref().unwrap();
        assert!(drill.slips == 0 && drill.remark.contains("Open the centre"));
    }

    #[test]
    fn black_courses_turn_the_board_and_let_white_start() {
        let mut app = fresh();
        let caro = app.openings.courses.iter().position(|c| c.key == "caro-kann").unwrap();
        app.practise_line(caro, 0);
        assert!(app.flipped && app.study.at == 1);
        app.show_tab(Tab::Play);
        app.show_tab(Tab::Openings);
        assert!(app.flipped && app.openings.drill.is_some());
        app.open_library();
        assert!(!app.flipped && app.openings.drill.is_none());
    }

    #[test]
    fn mixed_practice_changes_the_line_each_time() {
        let mut app = fresh();
        app.practise_mixed(ITALIAN);
        for _ in 0..20 {
            let was = app.openings.topic;
            app.practise_mixed(ITALIAN);
            assert!(app.openings.topic != was && app.openings.drill.as_ref().unwrap().mixed);
        }
    }

    #[test]
    fn the_map_names_the_roads_and_a_click_takes_one() {
        let mut app = fresh();
        // A move in the library starts exploring.
        play(&mut app, "e2e4");
        assert!(app.openings.page == Page::Map && app.study.at == 1);
        let sicilian = app.book.moves(app.board()).iter().find(|m| m.san == "c5").unwrap().mv;
        assert_eq!(app.road_name(sicilian), "Sicilian Defense");
        app.click(Square::C5);
        assert_eq!(app.study.plies[1].san, "c5");
        assert_eq!(app.route().last().unwrap().1, "Sicilian Defense");
        assert!(app.courses_here().iter().any(|&c| app.openings.courses[c].key == "sicilian"));
        let arrows = app.study_arrows();
        assert!(arrows.len() == ROADS && arrows.last().unwrap().2);
    }

    #[test]
    fn the_map_leads_back_to_the_lesson() {
        let mut app = fresh();
        app.open_lesson(Topic::Line { course: ITALIAN, line: 1 });
        let at = app.study.at;
        app.open_map();
        play(&mut app, "b1c3");
        app.leave_map();
        assert!(app.openings.page == Page::Lesson && app.study.at == at);
        assert_eq!(app.study.plies[at].san, "d4");
    }

    #[test]
    fn any_named_opening_can_be_walked_and_practised_from_either_side() {
        let mut app = fresh();
        app.openings.search = "najdorf english".to_owned();
        app.search_changed();
        let topic = Topic::Named(app.openings.found[0]);
        app.open_lesson(topic);
        for at in 1..=app.study.plies.len() {
            app.go(at);
            let text = app.lesson_note().text;
            assert!(text.ends_with('.') && !text.contains("your"), "{text}");
        }
        app.practise(topic, Color::Black);
        assert!(app.flipped && app.study.at == 1);
        finish(&mut app);
        assert!(app.settings.lines.is_empty());
    }
}
