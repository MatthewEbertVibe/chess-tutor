//! The app's state and every rule about how it changes. It touches nothing outside itself: work for
//! the engine, Claude, the network and the disk leaves as `Order`s that `main` carries out.

use std::{collections::HashMap, ops::Range};

use cozy_chess::{Board, Color, Move, Piece, Square};

use crate::{
    book::{Book, BookMove},
    chess::{self, Game, Outcome, landing, san},
    chesscom::Entry,
    coach::{
        advice::{self, cost, idea, piece_on},
        claude,
        prompt::Facts,
        report::{self, told_about},
        review::{self, Grade, Verdict, judge, piece_name, refine, side_name},
    },
    engine::{
        host::{Job, News, Search},
        uci::{self, Analysis, Score},
    },
    system::Settings,
};

/// The depth a position is followed to while it is on the board.
const LIVE_DEPTH: u32 = 18;
/// The depth every move of a game is graded at.
const GRADE_DEPTH: u32 = 14;
/// Early depths change their mind too often to be worth showing.
const TIP_DEPTH: u32 = 10;
/// The opponent plays from the opening book this many plies in.
const BOOK_PLIES: usize = 16;
const DRILL_PLIES: usize = 14;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Play,
    Study,
    Review,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Play,
    Openings,
    Review,
    Setup,
}

/// The two views of a reviewed game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Summary,
    Moves,
}

#[derive(Debug)]
pub enum Order {
    Engine(Job),
    Ask { seq: u64, prompt: String },
    Errand(Errand),
    Save,
}

/// Slow work done away from the window.
#[derive(Debug)]
pub enum Errand {
    FindEngine,
    InstallEngine,
    /// List a player's months and load the newest.
    Player(String),
    Month(String),
}

pub enum ErrandNews {
    Found(Option<String>),
    Installed(Result<String, String>),
    Months(Vec<String>),
    Games(Result<Vec<Entry>, String>),
}

#[derive(Debug, PartialEq)]
pub enum Engine {
    Missing,
    Starting,
    Ready(String),
    Failed(String),
}

/// Practising an opening line from memory.
#[derive(Clone)]
pub struct Drill {
    pub line: Game,
    pub side: Color,
    pub slips: u32,
    /// Wrong tries at the move now due.
    pub tries: u32,
    pub note: String,
}

/// What the coach says about the position on the board, and the arrows that go with it.
#[derive(Clone, Default)]
pub struct Tip {
    /// About the move just played.
    pub said: String,
    pub grade: Option<Grade>,
    /// What the other side threatens.
    pub warning: String,
    /// What to do now.
    pub plan: String,
    pub good: Vec<Move>,
    pub bad: Vec<Move>,
    /// The piece to look at.
    pub look: Option<Square>,
}

/// Finding a better move than one played in the game under review.
#[derive(Clone)]
pub struct Retry {
    /// The ply that was a mistake.
    pub ply: usize,
    /// The answer being checked.
    pub tried: Option<Move>,
    pub note: String,
    pub done: bool,
}

/// Claude's latest answer.
#[derive(Default)]
pub struct Said {
    pub title: String,
    /// `None` while Claude is thinking.
    pub answer: Option<Result<String, String>>,
}

pub struct App {
    pub book: Book,
    pub settings: Settings,
    pub orders: Vec<Order>,
    dice: u64,

    pub tab: Tab,
    pub mode: Mode,
    pub play: Game,
    pub study: Game,
    pub review: Game,
    pub flipped: bool,
    pub picked: Option<Square>,
    /// A pawn's move that waits for a choice of piece.
    pub promoting: Option<(Square, Square)>,

    pub student: Color,
    /// Show Stockfish's lines while playing.
    pub show_lines: bool,
    /// The opponent is choosing a move.
    pub thinking: bool,
    /// The student's move is being checked before the opponent answers.
    pub held: bool,
    /// The student's move was a mistake, and the coach is offering to take it back.
    pub paused: bool,
    pub tip: Tip,
    /// How much of a hint has been asked for: the idea, the piece, the move.
    pub hint: u32,
    pub retry: Option<Retry>,

    pub engine: Engine,
    pub engine_path: String,
    pub installing: bool,
    pub setup_note: String,
    /// Everything Stockfish has said, by position.
    seen: HashMap<String, Analysis>,
    /// Grades of the moves of the game on the board, where known.
    pub verdicts: Vec<Option<Verdict>>,
    live_seq: u64,
    live_fen: String,
    reply_seq: u64,
    grade_seq: u64,
    grading: Vec<String>,

    pub search: String,
    pub found: Vec<usize>,
    pub opening: Option<usize>,
    pub drill: Option<Drill>,

    pub user: String,
    pub months: Vec<String>,
    pub month: usize,
    pub entries: Vec<Entry>,
    pub fetching: bool,
    pub pgn: String,
    pub review_note: String,
    pub reviewing: bool,
    pub page: Page,

    /// How Claude is reached, if it can be.
    pub claude: Option<&'static str>,
    ask_seq: u64,
    pub said: Option<Said>,
    pub question: String,
    /// The mistake already explained, so that it is explained once.
    explained: String,
}

impl App {
    pub fn new(book: Book, mut settings: Settings, claude: Option<&'static str>, seed: u64) -> Self {
        settings.level = settings.level.clamp(1, uci::LEVELS);
        settings.help = settings.help.min(2);
        let mut app = Self {
            found: book.starters(),
            engine_path: settings.engine.clone(),
            user: settings.user.clone(),
            book,
            settings,
            orders: Vec::new(),
            dice: seed.max(1),
            tab: Tab::Play,
            mode: Mode::Play,
            play: Game::default(),
            study: Game::default(),
            review: Game::default(),
            flipped: false,
            picked: None,
            promoting: None,
            student: Color::White,
            show_lines: false,
            thinking: false,
            held: false,
            paused: false,
            tip: Tip::default(),
            hint: 0,
            retry: None,
            engine: Engine::Missing,
            installing: false,
            setup_note: String::new(),
            seen: HashMap::new(),
            verdicts: Vec::new(),
            live_seq: 0,
            live_fen: String::new(),
            reply_seq: 0,
            grade_seq: 0,
            grading: Vec::new(),
            search: String::new(),
            opening: None,
            drill: None,
            months: Vec::new(),
            month: 0,
            entries: Vec::new(),
            fetching: false,
            pgn: String::new(),
            review_note: String::new(),
            reviewing: false,
            page: Page::Summary,
            claude,
            ask_seq: 0,
            said: None,
            question: String::new(),
            explained: String::new(),
        };
        if app.settings.engine.is_empty() {
            app.orders.push(Order::Errand(Errand::FindEngine));
        } else {
            app.connect(app.settings.engine.clone());
        }
        app
    }

    /// The game on the board.
    pub fn game(&self) -> &Game {
        match self.mode {
            Mode::Play => &self.play,
            Mode::Study => &self.study,
            Mode::Review => &self.review,
        }
    }

    fn game_mut(&mut self) -> &mut Game {
        match self.mode {
            Mode::Play => &mut self.play,
            Mode::Study => &mut self.study,
            Mode::Review => &mut self.review,
        }
    }

    pub fn board(&self) -> &Board {
        self.game().current()
    }

    fn known(&self, board: &Board) -> Option<&Analysis> {
        self.seen.get(&board.to_string())
    }

    fn known_depth(&self, fen: &str) -> u32 {
        self.seen.get(fen).map_or(0, |s| s.depth)
    }

    /// What Stockfish knows about the position on the board.
    pub fn now(&self) -> Option<&Analysis> {
        self.known(self.board())
    }

    /// Stockfish's first choice in the position on the board.
    pub fn best_now(&self) -> Option<Move> {
        chess::from_uci(self.board(), self.now()?.best()?)
    }

    pub fn engine_ready(&self) -> bool {
        matches!(self.engine, Engine::Ready(_))
    }

    /// Whether the opponent, rather than the student, is to move in a live game.
    fn opponents_turn(&self) -> bool {
        self.mode == Mode::Play
            && self.engine_ready()
            && self.play.at_end()
            && self.board().side_to_move() != self.student
            && self.play.outcome() == Outcome::Playing
    }

    /// Whether the coach has something to say about the live game.
    pub fn coaching(&self) -> bool {
        self.settings.help > 0
            && self.mode == Mode::Play
            && self.engine_ready()
            && self.play.at_end()
            && self.play.outcome() == Outcome::Playing
    }

    /// A number from 0 to 1, by xorshift.
    fn roll(&mut self) -> f64 {
        self.dice ^= self.dice << 13;
        self.dice ^= self.dice >> 7;
        self.dice ^= self.dice << 17;
        (self.dice >> 12) as f64 / (1_u64 << 52) as f64
    }

    /// Brings the engine's work and the grades in line with the board.
    pub fn refresh(&mut self) {
        self.picked = None;
        self.promoting = None;
        self.hint = 0;
        self.follow();
        self.grade_rest();
        self.regrade();
    }

    /// Points Stockfish at the board's position, or the one after an answer being checked.
    fn follow(&mut self) {
        if !self.engine_ready() {
            return;
        }
        let tried = self.retry.as_ref().and_then(|r| r.tried);
        let board = tried.map_or_else(|| self.board().clone(), |mv| chess::after(self.board(), mv));
        let fen = board.to_string();
        // With the lines hidden, stopping sooner lets the student's last move be graded sooner.
        let depth = if self.mode == Mode::Play && !self.show_lines { GRADE_DEPTH } else { LIVE_DEPTH };
        let wanted = chess::outcome(&board) == Outcome::Playing && self.known_depth(&fen) < depth;
        if wanted && fen == self.live_fen {
            return;
        }
        self.live_seq += 1;
        self.live_fen = if wanted { fen } else { String::new() };
        let search = Search { seq: self.live_seq, fen: self.live_fen.clone(), depth, lines: 3 };
        self.orders.push(Order::Engine(Job::Live(search)));
    }

    /// Queues every position of the game that has not been looked at closely enough to grade.
    fn grade_rest(&mut self) {
        if !self.engine_ready() || self.mode == Mode::Study {
            return;
        }
        let game = self.game();
        let count = if game.plies.is_empty() { 0 } else { game.plies.len() + 1 };
        let playing = (0..count).map(|i| game.position_at(i)).filter(|b| chess::outcome(b) == Outcome::Playing);
        let want: Vec<String> = playing.map(Board::to_string).filter(|f| self.known_depth(f) < GRADE_DEPTH).collect();
        if want == self.grading {
            return;
        }
        self.grade_seq += 1;
        self.grading.clone_from(&want);
        self.orders.push(Order::Engine(Job::Review { seq: self.grade_seq, fens: want, depth: GRADE_DEPTH }));
    }

    /// Works out the grades that the analyses so far allow.
    fn regrade(&mut self) {
        let graded = |i| if self.mode == Mode::Study { None } else { self.verdict_of(self.game(), i) };
        self.verdicts = (0..self.game().plies.len()).map(graded).collect();
        self.advise();
    }

    fn verdict_of(&self, game: &Game, i: usize) -> Option<Verdict> {
        let deep = |board: &Board| self.known(board).filter(|a| a.depth >= GRADE_DEPTH);
        let (was, is) = (game.position_at(i), game.position_at(i + 1));
        let before = deep(was)?;
        let over = Analysis::default();
        let after = if chess::outcome(is) == Outcome::Playing { deep(is)? } else { &over };
        let mv = game.plies[i].mv;
        let plain = judge(was, mv, before, after, self.book.has_move(game, i));
        let last = i.checked_sub(1);
        let gift = last.and_then(|j| {
            let earlier = game.position_at(j);
            Some(judge(earlier, game.plies[j].mv, deep(earlier)?, before, false).loss)
        });
        let landed = last.map(|j| landing(game.position_at(j), game.plies[j].mv));
        Some(refine(plain, was, mv, before, gift.unwrap_or(0.0), landed))
    }

    /// How much of a review is done, from 0 to 1.
    pub fn progress(&self) -> f32 {
        let done = self.verdicts.iter().flatten().count();
        if self.verdicts.is_empty() { 1.0 } else { done as f32 / self.verdicts.len() as f32 }
    }

    // Moves on the board

    /// Where the picked piece can go.
    pub fn targets(&self) -> Vec<Square> {
        let board = self.board();
        let from = self.picked.map(|sq| chess::moves_from(board, sq)).unwrap_or_default();
        from.into_iter().map(|mv| landing(board, mv)).collect()
    }

    /// Whether the student may move the pieces now.
    pub fn may_move(&self) -> bool {
        let busy = self.retry.as_ref().is_some_and(|r| r.done || r.tried.is_some());
        !busy && !self.opponents_turn() && self.promoting.is_none()
    }

    fn owns(&self, sq: Square) -> bool {
        self.board().color_on(sq) == Some(self.board().side_to_move())
    }

    /// A click on a square picks a piece, puts it down again, or moves the picked one there.
    pub fn click(&mut self, sq: Square) {
        if !self.may_move() {
            return;
        }
        if self.owns(sq) {
            self.picked = if self.picked == Some(sq) { None } else { Some(sq) };
        } else if let Some(from) = self.picked.take() {
            self.try_move(from, sq);
        }
    }

    /// Takes hold of a piece, if it may be moved.
    pub fn lift(&mut self, sq: Square) -> bool {
        let can = self.may_move() && self.owns(sq);
        if can {
            self.picked = Some(sq);
        }
        can
    }

    pub fn drop_on(&mut self, from: Square, to: Option<Square>) {
        self.picked = None;
        if let Some(to) = to.filter(|_| self.may_move()) {
            self.try_move(from, to);
        }
    }

    /// The move from one square to another, asking for a promotion piece when it needs one.
    fn try_move(&mut self, from: Square, to: Square) {
        let board = self.board();
        let Some(mv) = chess::moves_from(board, from).into_iter().find(|&m| landing(board, m) == to) else { return };
        if mv.promotion.is_some() {
            self.promoting = Some((from, to));
        } else {
            self.make(mv);
        }
    }

    pub fn promote(&mut self, piece: Piece) {
        if let Some((from, to)) = self.promoting.take() {
            self.make(Move { from, to, promotion: Some(piece) });
        }
    }

    /// Plays the student's move.
    pub fn make(&mut self, mv: Move) {
        if self.drill.is_some() {
            self.drill_move(mv);
            return;
        }
        if self.retry.is_some() {
            self.try_again(mv);
            return;
        }
        self.stop_reply();
        let game = self.game_mut();
        // Stepping onto the move already played keeps the rest of the game.
        if game.plies.get(game.at).is_some_and(|p| p.mv == mv) {
            game.at += 1;
        } else {
            game.push(mv);
        }
        // The coach looks at the move before the opponent does.
        self.held = self.settings.help > 0 && self.opponents_turn();
        self.refresh();
        self.judge_held();
        self.ask_reply();
    }

    /// Lets the opponent answer once the student's move has been graded, unless it was a mistake.
    fn judge_held(&mut self) {
        if !self.held {
            return;
        }
        let Some(Some(verdict)) = self.verdicts.last() else { return };
        self.paused = verdict.grade.is_serious();
        self.held = false;
        self.advise();
        self.ask_reply();
    }

    /// Sets the opponent thinking when it is their turn.
    fn ask_reply(&mut self) {
        if self.held || self.paused || self.thinking || !self.opponents_turn() {
            return;
        }
        if self.play.at < BOOK_PLIES
            && let Some(mv) = self.pick_book()
        {
            self.play.push(mv);
            self.refresh();
            return;
        }
        let level = uci::level(self.settings.level);
        self.thinking = true;
        self.reply_seq += 1;
        let fen = self.play.current().to_string();
        let search = Search { seq: self.reply_seq, fen, depth: level.depth, lines: level.lines };
        self.orders.push(Order::Engine(Job::Reply(search)));
    }

    /// A book move, commoner ones more often; rare sidelines are left out.
    fn pick_book(&mut self) -> Option<Move> {
        let roll = self.roll();
        let moves = self.book.moves(self.play.current());
        let floor = moves.first()?.weight / 25;
        let main: Vec<&BookMove> = moves.iter().filter(|m| m.weight > floor).collect();
        let total: u32 = main.iter().map(|m| m.weight).sum();
        let mut at = roll * f64::from(total);
        for m in &main {
            at -= f64::from(m.weight);
            if at < 0.0 {
                return Some(m.mv);
            }
        }
        main.first().map(|m| m.mv)
    }

    fn stop_reply(&mut self) {
        self.held = false;
        self.paused = false;
        if self.thinking {
            self.thinking = false;
            self.reply_seq += 1;
            self.orders.push(Order::Engine(Job::Reply(Search::default())));
        }
    }

    // Coaching

    /// Works out what the coach says and draws for the position on the board.
    fn advise(&mut self) {
        self.tip = if self.coaching() { self.tip_now() } else { Tip::default() };
    }

    fn tip_now(&self) -> Tip {
        let mut tip = Tip::default();
        let game = &self.play;
        let board = game.current();
        let students_turn = board.side_to_move() == self.student;
        // The student's latest move.
        let mine = game.at.checked_sub(if students_turn { 2 } else { 1 });
        let judged = mine.and_then(|i| Some((i, (*self.verdicts.get(i)?)?)));
        if let Some((i, verdict)) = judged {
            tip.grade = Some(verdict.grade);
            tip.said = verdict_text(game, i, &verdict);
        }
        if !students_turn {
            if self.paused
                && let Some((i, verdict)) = judged
                && let Some(after) = self.known(board)
            {
                tip.plan = cost(game.position_at(i), game.plies[i].mv, &verdict, after);
                tip.bad.extend(self.best_now());
            }
            return tip;
        }
        tip.warning = advice::warning(board);
        tip.bad = advice::threats(board);
        tip.bad.truncate(2);
        let (Some(now), Some(best)) = (self.now().filter(|n| n.depth >= TIP_DEPTH), self.best_now()) else {
            return tip;
        };
        let last = game.at.checked_sub(1).map(|i| game.plies[i].mv);
        let first = &now.lines[0];
        let aim = idea(board, best, first.score, last);
        if self.settings.help == 2 || self.hint >= 2 {
            tip.plan = format!("Try {}: it {}.", san(board, best), aim.why);
            tip.good.push(best);
            // A second choice, when it is nearly as good.
            if let Some(second) = now.lines.get(1)
                && review::chances(first.score.cp()) - review::chances(second.score.cp()) < 4.0
                && let Some(other) = second.moves.first().and_then(|m| chess::from_uci(board, m))
            {
                let why = idea(board, other, second.score, last).why;
                let name = san(board, other);
                tip.plan += &if why == aim.why {
                    format!(" {name} does the same.")
                } else {
                    format!(" {name} is a good choice too: it {why}.")
                };
                tip.good.push(other);
            }
        } else {
            tip.plan = aim.nudge;
            if self.hint == 1 {
                tip.plan += &format!(" The piece to move is your {}.", piece_on(board, best.from));
                tip.look = Some(best.from);
            }
        }
        tip
    }

    pub fn set_help(&mut self, help: usize) {
        self.settings.help = help;
        self.orders.push(Order::Save);
        if help == 0 {
            self.held = false;
            self.paused = false;
        }
        self.advise();
        self.ask_reply();
    }

    /// Say more than the hint on show.
    pub fn more_hint(&mut self) {
        self.hint += 1;
        self.advise();
    }

    /// Keep a move the coach questioned.
    pub fn play_on(&mut self) {
        self.paused = false;
        self.advise();
        self.ask_reply();
    }

    // Trying a mistake again

    pub fn start_retry(&mut self) {
        self.retry_from(self.review.at);
    }

    /// Tries again the move that is on the board.
    pub fn retry_this(&mut self) {
        self.retry_from(self.review.at.saturating_sub(1));
    }

    pub fn next_retry(&mut self) {
        self.retry_from(self.retry.as_ref().map_or(self.review.at, |r| r.ply + 1));
    }

    pub fn stop_retry(&mut self) {
        self.retry = None;
        self.refresh();
    }

    /// Puts up the position before the next mistake at or after `from`, wrapping round.
    fn retry_from(&mut self, from: usize) {
        self.go(from);
        let Some(ply) = self.next_error().map(|n| n - 1) else { return };
        self.go(ply);
        self.page = Page::Moves;
        let note = format!("{} was played here. Find a better move.", self.review.move_name(ply));
        self.retry = Some(Retry { ply, tried: None, note, done: false });
    }

    fn try_again(&mut self, mv: Move) {
        let name = san(self.board(), mv);
        let Some(retry) = &mut self.retry else { return };
        if self.review.plies[retry.ply].mv == mv {
            retry.note = format!("{name} is the move that was played. Look for something better.");
            return;
        }
        retry.tried = Some(mv);
        retry.note = format!("Checking {name}...");
        self.follow();
        self.judge_retry();
    }

    /// Says whether the answer was good, once Stockfish has looked at it.
    fn judge_retry(&mut self) {
        let Some((ply, mv)) = self.retry.as_ref().and_then(|r| Some((r.ply, r.tried?))) else { return };
        let board = self.board();
        let next = chess::after(board, mv);
        let over = Analysis::default();
        let Some(before) = self.now().filter(|a| a.depth >= GRADE_DEPTH) else { return };
        let after = if chess::outcome(&next) == Outcome::Playing {
            let Some(after) = self.known(&next).filter(|a| a.depth >= GRADE_DEPTH) else { return };
            after
        } else {
            &over
        };
        let verdict = judge(board, mv, before, after, false);
        let name = san(board, mv);
        let note = match verdict.grade {
            Grade::Inaccuracy => {
                format!("{name} is not it. It is better, but there is something stronger still. Try again.")
            }
            Grade::Mistake | Grade::Miss | Grade::Blunder => {
                format!("{name} is not it. {} Try again.", cost(board, mv, &verdict, after))
            }
            _ => format!("Yes, {name}! It {}.", idea(board, mv, Score::Cp(0), None).why),
        };
        self.retry = Some(Retry { ply, tried: None, note, done: !verdict.grade.is_error() });
        self.follow();
    }

    /// Gives the answer away.
    pub fn show_retry(&mut self) {
        let Some(ply) = self.retry.as_ref().map(|r| r.ply) else { return };
        let (Some(best), Some(now)) = (self.best_now(), self.now()) else { return };
        let why = idea(self.board(), best, now.lines[0].score, None).why;
        let note = format!("The best move was {}: it {why}.", san(self.board(), best));
        self.retry = Some(Retry { ply, tried: None, note, done: true });
    }

    // Openings

    pub fn search_changed(&mut self) {
        self.found =
            if self.search.trim().is_empty() { self.book.starters() } else { self.book.search(&self.search, 60) };
    }

    pub fn open(&mut self, id: usize) {
        self.opening = Some(id);
        self.drill = None;
        self.study = self.book.line(id);
        self.refresh();
    }

    pub fn close_opening(&mut self) {
        self.opening = None;
        self.stop_drill();
    }

    pub fn start_drill(&mut self, side: Color) {
        let Some(id) = self.opening else { return };
        let line = self.book.study_line(id, DRILL_PLIES);
        self.drill = Some(Drill { line, side, slips: 0, tries: 0, note: String::new() });
        self.study = Game::default();
        self.flipped = side == Color::Black;
        self.drill_reply();
        self.refresh();
    }

    pub fn stop_drill(&mut self) {
        self.drill = None;
        self.refresh();
    }

    /// The move the line has next, or `None` at its end.
    pub fn drill_due(&self) -> Option<Move> {
        self.drill.as_ref()?.line.plies.get(self.study.at).map(|p| p.mv)
    }

    /// Plays the other side's move of the line, if it is their turn.
    fn drill_reply(&mut self) {
        if let (Some(drill), Some(due)) = (&self.drill, self.drill_due())
            && self.study.current().side_to_move() != drill.side
        {
            self.study.push(due);
        }
    }

    fn drill_move(&mut self, mv: Move) {
        let Some(due) = self.drill_due() else { return };
        let right = mv == due;
        let board = self.study.current();
        let known = self.book.moves(board).iter().any(|m| m.mv == mv);
        let (tried, answer) = (san(board, mv), san(board, due));
        let piece = board.piece_on(due.from).map_or("piece", piece_name);
        let Some(drill) = &mut self.drill else { return };
        if right {
            drill.tries = 0;
            drill.note.clear();
            self.study.push(mv);
            self.drill_reply();
            self.refresh();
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
        drill.note = format!("{tried} {what}. {hint}");
        self.picked = None;
    }

    /// The arrow that shows a move the student has missed twice.
    pub fn drill_hint(&self) -> Option<Move> {
        self.drill_due().filter(|_| self.drill.as_ref().is_some_and(|d| d.tries >= 2))
    }

    // Claude

    fn facts(&self) -> Facts<'_> {
        let game = self.game();
        let last = game.at.checked_sub(1);
        Facts {
            game,
            student: match self.mode {
                Mode::Play => Some(self.student),
                Mode::Study => self.drill.as_ref().map(|d| d.side),
                Mode::Review => self.review_side(),
            },
            opening: self.book.opening_of(game).map(|o| format!("{} {}", o.eco, o.name)).unwrap_or_default(),
            book_moves: self.book.moves(game.current()).iter().take(5).map(|m| m.san).collect(),
            now: self.now(),
            before: last.and_then(|i| self.known(game.position_at(i))),
            verdict: last.and_then(|i| *self.verdicts.get(i)?),
        }
    }

    fn ask(&mut self, title: String, ask: &str) {
        self.ask_seq += 1;
        self.said = Some(Said { title, answer: None });
        let prompt = self.facts().text(ask);
        self.orders.push(Order::Ask { seq: self.ask_seq, prompt });
    }

    pub fn send_question(&mut self) {
        let question = std::mem::take(&mut self.question).trim().to_owned();
        if !question.is_empty() {
            let ask = format!("The student asks: {question}");
            self.ask(question, &ask);
        }
    }

    /// `12. Nf3` for the last move on the board.
    pub fn last_move(&self) -> Option<String> {
        self.game().at.checked_sub(1).map(|i| self.game().move_name(i))
    }

    pub fn explain(&mut self) {
        if let Some(retry) = self.retry.as_ref().filter(|r| !r.done) {
            let played = &self.review.plies[retry.ply].san;
            let ask = format!(
                "The student is looking for a better move than {played} in this position. Give a hint about what to look for. Do not name the best move."
            );
            self.ask("A hint".to_owned(), &ask);
            return;
        }
        let Some(last) = self.last_move() else {
            let ask = "Explain what both sides are aiming for in this position.";
            self.ask("The starting position".to_owned(), ask);
            return;
        };
        let ask = match self.mode {
            Mode::Study => "Explain the idea behind the last move and what each side wants in this opening position.",
            Mode::Play if self.settings.help == 2 => {
                "Explain what matters in this position for the student. If it is the student's turn, explain why the engine's first choice is good, and what to watch out for."
            }
            Mode::Play => {
                "Explain what matters in this position for the student. If it is the student's turn, give a hint about what to look for without naming the best move."
            }
            Mode::Review => {
                "Explain the last move: what it did, whether it was good, and what would have been better if it was not."
            }
        };
        self.ask(last, ask);
    }

    /// Explains the student's newest mistake once its grade is known.
    fn explain_mistake(&mut self) {
        let asking = self.said.as_ref().is_some_and(|s| s.answer.is_none());
        let wanted = self.settings.explain_mistakes && self.claude.is_some() && !asking;
        if self.mode != Mode::Play || !wanted || !self.play.at_end() {
            return;
        }
        let mine = |&i: &usize| self.play.position_at(i).side_to_move() == self.student;
        let Some(i) = (0..self.play.plies.len()).rev().take(2).find(mine) else { return };
        let Some(Some(verdict)) = self.verdicts.get(i) else { return };
        let key = self.play.position_at(i + 1).to_string();
        if !verdict.grade.is_serious() || key == self.explained {
            return;
        }
        self.explained = key;
        let title = self.play.move_name(i);
        // The facts describe the position right after the mistake.
        let at = std::mem::replace(&mut self.play.at, i + 1);
        self.ask(
            title,
            "The student just made this mistake in a live game. Explain gently what it allows and what the better idea was.",
        );
        self.play.at = at;
    }

    // Games

    pub fn show_tab(&mut self, tab: Tab) {
        self.tab = tab;
        match tab {
            Tab::Play => self.show(Mode::Play),
            Tab::Openings => self.show(Mode::Study),
            Tab::Review => self.show(Mode::Review),
            Tab::Setup => {}
        }
    }

    fn show(&mut self, mode: Mode) {
        if mode != Mode::Play {
            // The game is picked up again when the student comes back to it.
            let paused = self.paused;
            self.stop_reply();
            self.paused = paused;
        }
        self.retry = None;
        self.mode = mode;
        let side = match mode {
            Mode::Play => Some(self.student),
            Mode::Study => self.drill.as_ref().map(|d| d.side),
            Mode::Review => self.review_side(),
        };
        self.flipped = side == Some(Color::Black);
        self.refresh();
        self.ask_reply();
    }

    pub fn new_game(&mut self, side: Color) {
        self.stop_reply();
        self.student = side;
        self.play = Game::default();
        self.show(Mode::Play);
    }

    pub fn take_back(&mut self) {
        self.stop_reply();
        let alone = !self.engine_ready();
        let game = &mut self.play;
        let mut at = game.plies.len().saturating_sub(1);
        // Back to the student's own turn.
        if !alone && at > 0 && game.position_at(at).side_to_move() != self.student {
            at -= 1;
        }
        game.at = at;
        game.plies.truncate(at);
        self.refresh();
        self.ask_reply();
    }

    pub fn set_level(&mut self, level: usize) {
        self.settings.level = level.clamp(1, uci::LEVELS);
        self.orders.push(Order::Save);
    }

    pub fn go(&mut self, ply: usize) {
        if self.drill.is_some() {
            return;
        }
        self.retry = None;
        let game = self.game_mut();
        game.at = ply.min(game.plies.len());
        self.refresh();
    }

    pub fn toggle_explain(&mut self) {
        self.settings.explain_mistakes = !self.settings.explain_mistakes;
        self.orders.push(Order::Save);
    }

    pub fn toggle_lines(&mut self) {
        self.show_lines = !self.show_lines;
        self.live_fen.clear();
        self.follow();
    }

    /// Whether engine lines are on show: always in a review, and in play only when asked for.
    pub fn shows_lines(&self) -> bool {
        // A mistake being tried again keeps its answer hidden until it is found.
        let hidden = self.retry.as_ref().is_some_and(|r| !r.done);
        !hidden && (self.mode == Mode::Review || (self.mode == Mode::Play && self.show_lines))
    }

    /// White's winning chances in a position, from 0 to 1, once it has been analysed.
    pub fn share_at(&self, board: &Board) -> Option<f32> {
        let mover = match chess::outcome(board) {
            Outcome::Checkmate => 0.0,
            Outcome::Playing => match review::worth(board, self.known(board)?) {
                90_000.. => 100.0,
                ..=-90_000 => 0.0,
                cp => review::chances(cp),
            },
            _ => 50.0,
        };
        let white = if board.side_to_move() == Color::Black { 100.0 - mover } else { mover };
        Some(white as f32 / 100.0)
    }

    // Reviewing

    /// Which side the chess.com user played in the game under review.
    pub fn review_side(&self) -> Option<Color> {
        let me = &self.settings.user;
        let played = |side| {
            let name = self.review.tag(side);
            // `You` is the student in a game played here.
            name == "You" || !me.is_empty() && name.eq_ignore_ascii_case(me)
        };
        if played("White") { Some(Color::White) } else { played("Black").then_some(Color::Black) }
    }

    fn load_review(&mut self, game: Game) {
        self.review = game;
        self.reviewing = true;
        self.page = Page::Summary;
        self.review_note.clear();
        self.show_tab(Tab::Review);
    }

    pub fn load_pgn(&mut self, pgn: &str) {
        match Game::from_pgn(pgn) {
            Ok(game) => self.load_review(game),
            Err(why) => {
                self.review_note = format!("That is not a game this app can read: {}.", why.trim_end_matches('.'));
            }
        }
    }

    pub fn load_typed_pgn(&mut self) {
        let pgn = std::mem::take(&mut self.pgn);
        if !pgn.trim().is_empty() {
            self.load_pgn(&pgn);
        }
    }

    pub fn review_play(&mut self) {
        let mut game = self.play.clone();
        game.at = 0;
        let (white, black) = if self.student == Color::White { ("You", "Stockfish") } else { ("Stockfish", "You") };
        game.tags = vec![("White".to_owned(), white.to_owned()), ("Black".to_owned(), black.to_owned())];
        self.load_review(game);
    }

    pub fn close_review(&mut self) {
        self.reviewing = false;
        self.retry = None;
        self.review = Game::default();
        self.refresh();
    }

    /// The ply count after the next serious error past the cursor, wrapping round.
    pub fn next_error(&self) -> Option<usize> {
        let side = self.review_side();
        let count = self.verdicts.len();
        let wrong = |&i: &usize| {
            let mine = side.is_none_or(|s| self.review.position_at(i).side_to_move() == s);
            mine && self.verdicts[i].is_some_and(|v| v.grade.is_serious())
        };
        (0..count).map(|k| (self.review.at + k) % count).find(wrong).map(|i| i + 1)
    }

    /// The verdicts on one side's moves among `plies`.
    fn verdicts_on(&self, side: Color, plies: Range<usize>) -> impl Iterator<Item = &Option<Verdict>> {
        let game = self.game();
        let theirs = move |i: &usize| game.position_at(*i).side_to_move() == side;
        plies.filter(theirs).filter_map(|i| self.verdicts.get(i))
    }

    /// Average accuracy of one side over `plies`, once all of them are graded.
    pub fn accuracy(&self, side: Color, plies: Range<usize>) -> Option<f64> {
        let marks: Option<Vec<f64>> =
            self.verdicts_on(side, plies).map(|v| Some(review::accuracy((*v)?.loss))).collect();
        let marks = marks.filter(|m| !m.is_empty())?;
        Some(marks.iter().sum::<f64>() / marks.len() as f64)
    }

    pub fn count(&self, side: Color, grade: Grade) -> usize {
        self.verdicts_on(side, 0..self.verdicts.len()).flatten().filter(|v| v.grade == grade).count()
    }

    /// The last move's grade and where it landed, for marking the board of a reviewed game.
    pub fn board_grade(&self) -> Option<(Square, Grade)> {
        let i = self.game().at.checked_sub(1).filter(|_| self.mode == Mode::Review)?;
        let grade = self.verdicts.get(i)?.as_ref()?.grade;
        Some((landing(self.review.position_at(i), self.review.plies[i].mv), grade))
    }

    /// Stockfish's score after `n` plies, from White's side.
    pub fn score_at(&self, n: usize) -> Option<String> {
        let board = self.game().position_at(n);
        match chess::outcome(board) {
            Outcome::Playing => Some(self.known(board)?.lines.first()?.score.text(board.side_to_move())),
            Outcome::Checkmate => Some(if board.side_to_move() == Color::Black { "1-0" } else { "0-1" }.to_owned()),
            _ => Some("0.00".to_owned()),
        }
    }

    /// Why a move of the reviewed game earned its grade.
    pub fn why_graded(&self, i: usize) -> Option<String> {
        let verdict = (*self.verdicts.get(i)?)?;
        let (board, mv) = (self.review.position_at(i), self.review.plies[i].mv);
        let last = i.checked_sub(1).map(|j| self.review.plies[j].mv);
        let first = self.known(board)?.lines.first()?.score;
        let text = match verdict.grade {
            Grade::Book => {
                self.book.name_of(&chess::after(board, mv)).map_or_else(String::new, |o| format!("{}.", o.name))
            }
            grade if grade.is_error() => {
                let after = self.known(self.review.position_at(i + 1)).cloned().unwrap_or_default();
                let better = verdict
                    .best
                    .map(|b| format!(" Better was {}: it {}.", san(board, b), idea(board, b, first, last).why));
                cost(board, mv, &verdict, &after) + &better.unwrap_or_default()
            }
            grade => {
                // A score belongs to the first choice alone.
                let score = if verdict.best == Some(mv) { first } else { Score::Cp(0) };
                let extra = match grade {
                    Grade::Brilliant => " It gives up material for something better.",
                    Grade::Great => " Every other move was clearly worse.",
                    _ => "",
                };
                format!("It {}.{extra}", idea(board, mv, score, last).why)
            }
        };
        let side = board.side_to_move();
        Some(told_about(&text, side, self.review_side() == Some(side)))
    }

    /// Whether a reviewed game's summary is on show.
    pub fn on_summary(&self) -> bool {
        self.mode == Mode::Review && self.reviewing && self.page == Page::Summary
    }

    /// Asks Claude for an account of the whole game.
    pub fn explain_game(&mut self) {
        let mut ask = format!("Result: {}.\n", report::result(&self.review));
        for side in [Color::White, Color::Black] {
            if let Some(accuracy) = self.accuracy(side, 0..self.verdicts.len()) {
                ask += &format!("{}'s accuracy: {accuracy:.0}%.\n", side_name(side));
            }
        }
        for (i, verdict) in self.verdicts.iter().enumerate() {
            if let Some(v) = verdict
                && (v.grade.is_serious() || matches!(v.grade, Grade::Brilliant | Grade::Great))
            {
                let why = self.why_graded(i).unwrap_or_default();
                ask += &format!("{} {}. {why}\n", self.review.move_name(i), v.grade.phrase());
            }
        }
        ask += "Those are the key moments of the whole game. Tell its story in four to six sentences: how the opening went, where it turned and why, and the one thing the student should work on.";
        self.ask("The whole game".to_owned(), &ask);
    }

    pub fn fetch(&mut self) {
        let name = self.user.trim().to_owned();
        if name.is_empty() || self.fetching {
            return;
        }
        self.fetching = true;
        self.review_note.clear();
        self.settings.user.clone_from(&name);
        self.orders.push(Order::Save);
        self.orders.push(Order::Errand(Errand::Player(name)));
    }

    pub fn load_month(&mut self, month: usize) {
        if let Some(url) = self.months.get(month).filter(|_| !self.fetching) {
            self.orders.push(Order::Errand(Errand::Month(url.clone())));
            self.month = month;
            self.fetching = true;
        }
    }

    // Stockfish

    fn connect(&mut self, path: String) {
        self.engine = Engine::Starting;
        self.setup_note.clear();
        self.settings.engine.clone_from(&path);
        self.engine_path.clone_from(&path);
        self.orders.push(Order::Engine(Job::Connect(path)));
        self.orders.push(Order::Save);
    }

    pub fn connect_typed(&mut self) {
        // Windows' "Copy as path" wraps the path in quotes.
        let path = self.engine_path.replace('"', "").trim().to_owned();
        if !path.is_empty() {
            self.connect(path);
        }
    }

    pub fn find_engine(&mut self) {
        self.setup_note.clear();
        self.orders.push(Order::Errand(Errand::FindEngine));
    }

    pub fn install_engine(&mut self) {
        if !self.installing {
            self.installing = true;
            self.setup_note.clear();
            self.orders.push(Order::Errand(Errand::InstallEngine));
        }
    }

    // News

    fn remember(&mut self, fen: String, found: Analysis) {
        if !found.lines.is_empty() && found.depth >= self.known_depth(&fen) {
            self.seen.insert(fen, found);
        }
    }

    pub fn on_engine(&mut self, news: News) {
        match news {
            News::Ready(name) => {
                self.engine = Engine::Ready(name);
                self.live_fen.clear();
                self.grading.clear();
                self.refresh();
                self.ask_reply();
            }
            News::Failed(why) => {
                self.engine = Engine::Failed(why);
                self.thinking = false;
                self.held = false;
                self.paused = false;
                if let Some(retry) = &mut self.retry
                    && retry.tried.take().is_some()
                {
                    retry.note = "Stockfish stopped before it could check that move.".to_owned();
                }
                self.advise();
            }
            News::Live { seq, found } if seq == self.live_seq => {
                let deep = found.depth >= GRADE_DEPTH;
                self.remember(self.live_fen.clone(), found);
                if deep {
                    self.graded();
                } else {
                    self.advise();
                }
            }
            News::Reviewed { seq, index, found } if seq == self.grade_seq => {
                if let Some(fen) = self.grading.get(index).cloned() {
                    self.remember(fen, found);
                    self.graded();
                }
            }
            News::Reply { seq, found } if seq == self.reply_seq && self.thinking => {
                self.thinking = false;
                // The student may be looking back at an earlier move.
                self.play.at = self.play.plies.len();
                let roll = self.roll();
                let choice = uci::pick(&found, uci::level(self.settings.level), roll);
                if let Some(mv) = choice.and_then(|m| chess::from_uci(self.play.current(), m)) {
                    self.play.push(mv);
                    self.refresh();
                }
            }
            _ => {}
        }
    }

    /// Follows up on an analysis deep enough to grade with.
    fn graded(&mut self) {
        self.regrade();
        self.judge_held();
        self.judge_retry();
        self.explain_mistake();
    }

    pub fn on_claude(&mut self, news: claude::News) {
        if news.seq == self.ask_seq
            && let Some(said) = &mut self.said
        {
            said.answer = Some(news.answer);
        }
    }

    pub fn on_errand(&mut self, news: ErrandNews) {
        match news {
            ErrandNews::Found(Some(path)) => self.connect(path),
            ErrandNews::Found(None) => {
                self.engine = Engine::Missing;
                self.setup_note = "Stockfish was not found on this computer.".to_owned();
            }
            ErrandNews::Installed(result) => {
                self.installing = false;
                match result {
                    Ok(path) => self.connect(path),
                    Err(why) => self.setup_note = why,
                }
            }
            ErrandNews::Months(months) => {
                self.months = months;
                self.month = 0;
            }
            ErrandNews::Games(result) => {
                self.fetching = false;
                match result {
                    Ok(games) => self.entries = games,
                    Err(why) => self.review_note = why,
                }
            }
        }
    }
}

/// What the coach says about a move that has been played.
fn verdict_text(game: &Game, i: usize, verdict: &Verdict) -> String {
    let name = &game.plies[i].san;
    let better = verdict.best.map(|b| san(game.position_at(i), b));
    match (verdict.grade, better) {
        (Grade::Book, _) => format!("{name} is a well-known opening move."),
        (Grade::Brilliant, _) => format!("{name} is brilliant: it gives up material for something better."),
        (Grade::Great, _) => format!("{name} is a great move: nothing else was nearly as good."),
        (Grade::Best, _) => format!("{name} was the best move here."),
        (Grade::Excellent, _) => format!("{name} is excellent, as good as the best move."),
        (Grade::Good, Some(better)) => format!("{name} is fine, though {better} was the first choice."),
        (Grade::Good, None) => format!("{name} is fine."),
        (Grade::Inaccuracy, Some(better)) => format!("{name} is playable, but {better} was stronger."),
        (Grade::Inaccuracy, None) => format!("{name} is playable, but there was better."),
        (Grade::Miss, Some(better)) => format!("{name} misses a chance: {better} was much stronger."),
        (Grade::Miss, None) => format!("{name} misses a chance."),
        (Grade::Mistake, _) => format!("{name} is a mistake."),
        (Grade::Blunder, _) => format!("{name} is a blunder."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::uci::Line;

    fn fresh() -> App {
        App::new(Book::load(), Settings::default(), None, 7)
    }

    /// An app whose engine has just answered, so that the opponent replies.
    fn connected() -> App {
        let mut app = fresh();
        app.on_engine(News::Ready("Stockfish".to_owned()));
        app
    }

    fn sq(name: &str) -> Square {
        name.parse().unwrap()
    }

    fn play(app: &mut App, from: &str, to: &str) {
        app.click(sq(from));
        app.click(sq(to));
    }

    fn one_line(cp: i32, mv: &str) -> Analysis {
        Analysis { depth: 18, lines: vec![Line { score: Score::Cp(cp), moves: vec![mv.to_owned()] }] }
    }

    fn learn(app: &mut App, board: &Board, cp: i32, mv: &str) {
        app.seen.insert(board.to_string(), one_line(cp, mv));
    }

    /// Stockfish finishes with the position it is following.
    fn live(app: &mut App, cp: i32, mv: &str) {
        app.on_engine(News::Live { seq: app.live_seq, found: one_line(cp, mv) });
    }

    /// A live game from a position that no opening reaches.
    fn endgame() -> App {
        let mut app = connected();
        app.set_help(0);
        app.play = Game::from_board(chess::parse_fen("4k3/8/8/8/8/8/4P3/4K3 w - - 0 1").unwrap());
        app
    }

    /// 1. e4 d6 with the student, White, to move, and both sides' analyses at hand.
    fn pirc() -> App {
        let mut app = connected();
        app.play = Game::from_pgn("1. e4 d6").unwrap();
        app.play.at = 2;
        let board = app.play.current().clone();
        learn(&mut app, &board, 40, "g1f3");
        app.refresh();
        app
    }

    fn retry_note(app: &App) -> (bool, &str) {
        let retry = app.retry.as_ref().unwrap();
        (retry.done, &retry.note)
    }

    #[test]
    fn clicks_and_drags_move_pieces_and_illegal_moves_are_ignored() {
        let mut app = fresh();
        play(&mut app, "e2", "e4");
        assert_eq!(app.last_move().unwrap(), "1. e4");
        play(&mut app, "e7", "e4");
        assert_eq!(app.play.plies.len(), 1);
        assert!(app.lift(sq("e7")) && !app.lift(sq("e4")));
        app.drop_on(sq("e7"), Some(sq("e5")));
        assert_eq!(app.last_move().unwrap(), "1... e5");
        app.drop_on(sq("g1"), None);
        app.take_back();
        assert_eq!(app.play.plies.len(), 1);
    }

    #[test]
    fn castling_is_played_by_moving_the_king_two_squares() {
        let mut app = fresh();
        app.play = Game::from_board(chess::parse_fen("4k3/8/8/8/8/8/8/4K2R w K - 0 1").unwrap());
        app.click(sq("e1"));
        assert!(app.targets().contains(&sq("g1")) && !app.targets().contains(&sq("h1")));
        app.click(sq("g1"));
        assert_eq!(app.last_move().unwrap(), "1. O-O");
    }

    #[test]
    fn a_pawn_reaching_the_last_rank_waits_for_a_choice_of_piece() {
        let mut app = fresh();
        app.load_pgn("[FEN \"7k/P7/8/8/8/8/8/K7 w - - 0 1\"]\n\n1. Kb1 Kg7 *");
        play(&mut app, "a7", "a8");
        assert!(app.promoting.is_some() && app.review.at == 0);
        app.promote(Piece::Knight);
        assert_eq!(app.last_move().unwrap(), "1. a8=N");
    }

    #[test]
    fn the_opponent_answers_from_the_book_first() {
        let mut app = connected();
        app.set_help(0);
        play(&mut app, "e2", "e4");
        assert_eq!(app.play.plies.len(), 2);
        app.new_game(Color::Black);
        assert!(app.play.plies.len() == 1 && app.flipped);
    }

    #[test]
    fn a_reply_lands_on_the_game_it_was_asked_for_and_only_once() {
        let mut app = endgame();
        play(&mut app, "e2", "e4");
        assert!(app.thinking);
        let seq = app.reply_seq;
        app.go(0);
        app.on_engine(News::Reply { seq, found: one_line(0, "e8e7") });
        assert_eq!(app.last_move().unwrap(), "1... Ke7");
        app.on_engine(News::Reply { seq, found: one_line(0, "e8e7") });
        assert_eq!(app.play.plies.len(), 2);
    }

    #[test]
    fn a_new_game_drops_the_reply_to_the_old_one() {
        let mut app = endgame();
        play(&mut app, "e2", "e4");
        let seq = app.reply_seq;
        app.new_game(Color::White);
        app.on_engine(News::Reply { seq, found: one_line(0, "e7e5") });
        assert!(app.play.plies.is_empty());
    }

    #[test]
    fn practice_accepts_the_line_and_points_out_other_moves() {
        let mut app = fresh();
        app.show_tab(Tab::Openings);
        app.open(app.book.search("Ruy Lopez", 5)[0]);
        app.start_drill(Color::White);
        play(&mut app, "a2", "a3");
        assert!(app.study.plies.is_empty() && app.drill_hint().is_none());
        play(&mut app, "a2", "a3");
        assert!(app.drill_hint().is_some());
        while let Some(due) = app.drill_due() {
            app.make(due);
        }
        assert_eq!(app.drill.unwrap().slips, 1);
        assert_eq!(app.study.plies.len(), DRILL_PLIES);
    }

    #[test]
    fn a_blunder_is_explained_once_with_its_position() {
        let mut app = connected();
        app.claude = Some("a test");
        learn(&mut app, &Board::default(), 30, "e2e4");
        app.orders.clear();
        play(&mut app, "g2", "g4");
        for _ in 0..2 {
            live(&mut app, 900, "d7d5");
            app.on_claude(claude::News { seq: app.ask_seq, answer: Ok("Because.".to_owned()) });
        }
        let asks: Vec<&String> = app
            .orders
            .iter()
            .filter_map(|o| if let Order::Ask { prompt, .. } = o { Some(prompt) } else { None })
            .collect();
        assert_eq!(asks.len(), 1);
        assert!(asks[0].contains("Last move: 1. g4 by White, graded Blunder"));
        let said = app.said.as_ref().unwrap();
        assert_eq!((said.title.as_str(), said.answer.as_ref()), ("1. g4", Some(&Ok("Because.".to_owned()))));
        assert!(app.play.at_end());
    }

    #[test]
    fn a_damaged_level_is_put_right() {
        let settings = Settings { level: 99, help: 9, ..Settings::default() };
        let app = App::new(Book::load(), settings, None, 0);
        assert_eq!((app.settings.level, app.settings.help), (uci::LEVELS, 2));
    }

    #[test]
    fn bad_games_and_failed_downloads_say_why() {
        let mut app = fresh();
        app.load_pgn("not a game at all");
        assert!(!app.review_note.is_empty() && app.mode == Mode::Play);
        app.user = "nobody".to_owned();
        app.fetch();
        assert!(app.fetching);
        app.on_errand(ErrandNews::Games(Err("No such player.".to_owned())));
        assert!(!app.fetching && app.review_note == "No such player.");
    }

    #[test]
    fn the_coach_suggests_a_move_and_says_what_it_is_for() {
        let app = pirc();
        assert_eq!(app.tip.good.iter().map(Move::to_string).collect::<Vec<_>>(), ["g1f3"]);
        assert_eq!(app.tip.plan, "Try Nf3: it brings your knight into the game.");
    }

    #[test]
    fn hints_give_away_a_little_at_a_time() {
        let mut app = pirc();
        app.set_help(1);
        assert!(app.tip.good.is_empty() && !app.tip.plan.contains("Nf3"));
        app.more_hint();
        assert!(app.tip.plan.contains("knight on g1") && app.tip.good.is_empty());
        app.more_hint();
        assert!(app.tip.plan.contains("Nf3") && app.tip.good.len() == 1);
    }

    fn blundered() -> App {
        let mut app = pirc();
        play(&mut app, "d1", "g4");
        assert!(app.held && app.play.plies.len() == 3);
        live(&mut app, 800, "c8g4");
        assert!(app.paused && !app.thinking && app.play.plies.len() == 3);
        app
    }

    #[test]
    fn the_opponent_waits_while_the_coach_questions_a_blunder() {
        let mut app = blundered();
        assert_eq!(app.tip.plan, "Black can play Bxg4 and win your queen on g4.");
        assert_eq!(app.tip.bad.len(), 1);
        // Looking elsewhere does not answer the question.
        app.show_tab(Tab::Openings);
        app.show_tab(Tab::Play);
        assert!(app.paused && app.play.plies.len() == 3);
        app.take_back();
        assert!(!app.paused && app.play.plies.len() == 2 && app.may_move());
    }

    #[test]
    fn a_questioned_move_can_be_kept() {
        let mut app = blundered();
        app.play_on();
        assert!(app.thinking || app.play.plies.len() == 4);
    }

    #[test]
    fn a_good_move_goes_straight_to_the_opponent() {
        let mut app = pirc();
        play(&mut app, "g1", "f3");
        live(&mut app, -40, "g8f6");
        assert!(!app.paused && !app.held);
        assert!(app.thinking || app.play.plies.len() == 4);
    }

    #[test]
    fn a_lost_engine_lets_go_of_a_move_being_checked() {
        let mut app = pirc();
        play(&mut app, "d1", "g4");
        app.on_engine(News::Failed("gone".to_owned()));
        assert!(!app.held && app.may_move());
    }

    #[test]
    fn a_review_says_why_and_offers_the_move_on_the_board_again() {
        let mut app = connected();
        app.settings.user = "ann".to_owned();
        app.load_pgn("[White \"bob\"]\n[Black \"ann\"]\n\n1. e4 d6 2. Qg4 a6 *");
        assert!(app.on_summary() && app.flipped);
        let game = app.review.clone();
        let lines = [(30, "e2e4"), (-30, "d7d6"), (40, "g1f3"), (800, "c8g4"), (40, "g4f3")];
        for (i, (cp, mv)) in lines.into_iter().enumerate() {
            learn(&mut app, game.position_at(i), cp, mv);
        }
        app.go(3);
        assert_eq!(app.board_grade(), Some((sq("g4"), Grade::Blunder)));
        let why = app.why_graded(2).unwrap();
        assert!(why.starts_with("Black can play Bxg4 and win White's queen on g4. Better was Nf3"), "{why}");
        app.go(4);
        // Black had a queen for the taking.
        assert_eq!(app.board_grade(), Some((sq("a6"), Grade::Miss)));
        app.retry_this();
        assert!(app.page == Page::Moves && app.review.at == 3);
        assert_eq!(app.retry.as_ref().unwrap().ply, 3);
    }

    #[test]
    fn a_mistake_in_a_reviewed_game_can_be_tried_again() {
        let mut app = connected();
        app.load_pgn("1. e4 d6 2. Qg4 Bxg4 *");
        let game = app.review.clone();
        let lines = [(30, "e2e4"), (-30, "d7d6"), (40, "g1f3"), (800, "c8g4"), (-800, "g1f3")];
        for (i, (cp, mv)) in lines.into_iter().enumerate() {
            learn(&mut app, game.position_at(i), cp, mv);
        }
        app.refresh();
        app.start_retry();
        assert!(app.review.at == 2 && !app.shows_lines());
        play(&mut app, "d1", "g4");
        assert!(!retry_note(&app).0 && retry_note(&app).1.contains("was played"));
        play(&mut app, "d1", "h5");
        live(&mut app, 150, "g8f6");
        assert!(!retry_note(&app).0 && retry_note(&app).1.starts_with("Qh5 is not it"));
        play(&mut app, "d2", "d4");
        live(&mut app, -38, "g8f6");
        assert!(retry_note(&app).0 && retry_note(&app).1.starts_with("Yes, d4!"));
        assert_eq!(app.review.plies.len(), 4);
    }
}
