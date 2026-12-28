//! Runs one UCI engine on a thread of its own. A newer or more urgent job stops the search in hand,
//! and a game review picks up again afterwards.

use std::{
    io::{BufRead, BufReader, Write},
    process::{Child, ChildStdin, Stdio},
    sync::mpsc::{Receiver, Sender, channel},
    thread,
    time::{Duration, Instant},
};

use super::uci::{Analysis, read_info};
use crate::system;

/// One search. An empty `fen` cancels the one before it.
#[derive(Clone, Debug, Default)]
pub struct Search {
    pub seq: u64,
    pub fen: String,
    pub depth: u32,
    pub lines: usize,
}

#[derive(Debug)]
pub enum Job {
    /// Start this program, replacing any engine already running.
    Connect(String),
    /// Follow one position, reporting each depth.
    Live(Search),
    /// Choose a move for a playing strength.
    Reply(Search),
    /// Analyse every position of a game. An empty list stops the review.
    Review { seq: u64, fens: Vec<String>, depth: u32 },
}

pub enum News {
    Ready(String),
    Failed(String),
    Live { seq: u64, found: Analysis },
    Reply { seq: u64, found: Analysis },
    Reviewed { seq: u64, index: usize, found: Analysis },
}

/// What wakes the engine's thread. Output is numbered by the engine it came from, so that what a
/// replaced one still says is ignored.
enum Event {
    Job(Job),
    Line(u64, String),
    Closed(u64),
}

#[derive(Clone)]
pub struct Engine(Sender<Event>);

impl Engine {
    pub fn start(tell: impl Fn(News) + Send + 'static) -> Self {
        let (events, inbox) = channel();
        let desk = Desk { events: events.clone(), tell, engine: None, born: 0, queue: Queue::default() };
        thread::spawn(move || desk.serve(&inbox));
        Self(events)
    }

    pub fn send(&self, job: Job) {
        // The thread lives as long as the app.
        let _ = self.0.send(Event::Job(job));
    }
}

/// Searches waiting to be run.
#[derive(Default)]
struct Queue {
    live: Option<Search>,
    reply: Option<Search>,
    review: Vec<String>,
    review_seq: u64,
    review_at: usize,
    review_depth: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Urgency {
    Review,
    Live,
    Reply,
}

impl Queue {
    fn urgency(&self) -> Option<Urgency> {
        if self.reply.is_some() {
            Some(Urgency::Reply)
        } else if self.live.is_some() {
            Some(Urgency::Live)
        } else {
            (self.review_at < self.review.len()).then_some(Urgency::Review)
        }
    }

    fn next(&mut self) -> Option<(Urgency, Search)> {
        let urgency = self.urgency()?;
        let search = match urgency {
            Urgency::Reply => self.reply.take()?,
            Urgency::Live => self.live.take()?,
            Urgency::Review => {
                let fen = self.review[self.review_at].clone();
                Search { seq: self.review_seq, fen, depth: self.review_depth, lines: 1 }
            }
        };
        Some((urgency, search))
    }
}

/// The search in hand.
struct Current {
    urgency: Urgency,
    search: Search,
    found: Analysis,
    /// It was told to stop, so its result is not wanted.
    dropped: bool,
}

struct Running {
    id: u64,
    child: Child,
    stdin: ChildStdin,
    name: String,
    path: String,
    ready: bool,
    multipv: usize,
    current: Option<Current>,
}

impl Running {
    /// A failed write needs no handling: the engine is gone, and `Closed` follows.
    fn say(&mut self, line: &str) {
        let _ = writeln!(self.stdin, "{line}");
    }

    fn stop(&mut self) {
        if let Some(current) = &mut self.current
            && !current.dropped
        {
            current.dropped = true;
            self.say("stop");
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct Desk<T> {
    events: Sender<Event>,
    tell: T,
    engine: Option<Running>,
    born: u64,
    queue: Queue,
}

const HANDSHAKE: Duration = Duration::from_secs(10);

impl<T: Fn(News)> Desk<T> {
    fn serve(mut self, inbox: &Receiver<Event>) {
        let mut deadline: Option<Instant> = None;
        loop {
            let event = match deadline {
                None => inbox.recv().ok(),
                Some(at) => inbox.recv_timeout(at.saturating_duration_since(Instant::now())).ok(),
            };
            match event {
                Some(Event::Job(Job::Connect(path))) => deadline = self.open(path).then(|| Instant::now() + HANDSHAKE),
                Some(Event::Job(job)) => self.take(job),
                Some(Event::Line(id, line)) if self.is_current(id) => self.hear(&line),
                Some(Event::Closed(id)) if self.is_current(id) => {
                    self.engine = None;
                    (self.tell)(News::Failed("The engine stopped.".to_owned()));
                }
                Some(_) => {}
                None if deadline.is_none() => return,
                None => {}
            }
            if self.engine.as_ref().is_none_or(|e| e.ready) {
                deadline = None;
            } else if deadline.is_some_and(|at| Instant::now() >= at) {
                deadline = None;
                if let Some(mute) = self.engine.take() {
                    (self.tell)(News::Failed(format!("{} did not answer as a UCI chess engine.", mute.path)));
                }
            }
            self.advance();
        }
    }

    fn is_current(&self, id: u64) -> bool {
        self.engine.as_ref().is_some_and(|e| e.id == id)
    }

    /// Starts an engine and reads its output on another thread.
    fn open(&mut self, path: String) -> bool {
        self.engine = None;
        self.born += 1;
        let id = self.born;
        let spawned = system::command(&path).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
        let mut child = match spawned {
            Ok(child) => child,
            Err(e) => {
                (self.tell)(News::Failed(format!("Could not start {path} ({e}).")));
                return false;
            }
        };
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else { return false };
        let events = self.events.clone();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let _ = events.send(Event::Line(id, line));
            }
            let _ = events.send(Event::Closed(id));
        });
        let name = "UCI engine".to_owned();
        let mut engine = Running { id, child, stdin, name, path, ready: false, multipv: 0, current: None };
        engine.say("uci");
        self.engine = Some(engine);
        true
    }

    fn take(&mut self, job: Job) {
        let some = |s: Search| (!s.fen.is_empty()).then_some(s);
        let replaced = match job {
            Job::Connect(_) => return,
            Job::Live(search) => {
                self.queue.live = some(search);
                Urgency::Live
            }
            Job::Reply(search) => {
                self.queue.reply = some(search);
                Urgency::Reply
            }
            Job::Review { seq, fens, depth } => {
                self.queue.review = fens;
                self.queue.review_seq = seq;
                self.queue.review_at = 0;
                self.queue.review_depth = depth;
                Urgency::Review
            }
        };
        if let Some(engine) = &mut self.engine
            && engine.current.as_ref().is_some_and(|c| c.urgency == replaced)
        {
            engine.stop();
        }
    }

    fn hear(&mut self, line: &str) {
        let Some(engine) = &mut self.engine else { return };
        if !engine.ready {
            if let Some(name) = line.strip_prefix("id name ") {
                engine.name = name.trim().to_owned();
            } else if line.trim() == "uciok" {
                engine.ready = true;
                let threads = thread::available_parallelism().map_or(1, |n| n.get().clamp(2, 5) - 1);
                engine.say(&format!("setoption name Threads value {threads}"));
                engine.say("setoption name Hash value 64");
                engine.say("ucinewgame");
                (self.tell)(News::Ready(engine.name.clone()));
            }
            return;
        }
        if line.starts_with("bestmove") {
            let Some(done) = engine.current.take().filter(|c| !c.dropped) else { return };
            let (seq, found) = (done.search.seq, done.found);
            (self.tell)(match done.urgency {
                Urgency::Reply => News::Reply { seq, found },
                Urgency::Live => News::Live { seq, found },
                Urgency::Review => {
                    self.queue.review_at += 1;
                    News::Reviewed { seq, index: self.queue.review_at - 1, found }
                }
            });
        } else if let Some(current) = &mut engine.current
            && let Some(info) = read_info(line)
        {
            let whole = info.rank == current.search.lines;
            current.found.add(info);
            if whole && current.urgency == Urgency::Live && !current.dropped && current.found.depth >= 6 {
                (self.tell)(News::Live { seq: current.search.seq, found: current.found.clone() });
            }
        }
    }

    /// Stops a search that something more urgent is waiting behind, or starts the next one.
    fn advance(&mut self) {
        let Some(engine) = self.engine.as_mut().filter(|e| e.ready) else { return };
        if let Some(current) = &engine.current {
            if self.queue.urgency() > Some(current.urgency) {
                engine.stop();
            }
            return;
        }
        let Some((urgency, search)) = self.queue.next() else { return };
        if engine.multipv != search.lines {
            engine.multipv = search.lines;
            engine.say(&format!("setoption name MultiPV value {}", search.lines));
        }
        engine.say(&format!("position fen {}", search.fen));
        engine.say(&format!("go depth {}", search.depth));
        engine.current = Some(Current { urgency, search, found: Analysis::default(), dropped: false });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::install;

    #[test]
    fn stockfish_analyses_replies_and_reviews_in_order_of_urgency() {
        let Some(path) = install::find(std::path::Path::new(".")) else {
            eprintln!("skipped: Stockfish is not installed");
            return;
        };
        let (tx, news) = channel();
        let engine = Engine::start(move |n| drop(tx.send(n)));
        let next = || news.recv_timeout(Duration::from_secs(20)).expect("the engine went quiet");
        engine.send(Job::Connect("/no/such/engine".to_owned()));
        assert!(matches!(next(), News::Failed(_)));

        let start = cozy_chess::Board::default().to_string();
        let mated = "rnb1kbnr/pppp1ppp/8/4p3/6Pq/5P2/PPPPP2P/RNBQKBNR w KQkq - 1 3".to_owned();
        engine.send(Job::Connect(path));
        engine.send(Job::Review { seq: 7, fens: vec![start.clone(), start.clone(), mated], depth: 12 });
        engine.send(Job::Reply(Search { seq: 3, fen: start, depth: 8, lines: 4 }));
        assert!(matches!(next(), News::Ready(name) if name.starts_with("Stockfish")));
        let mut reviewed = 0;
        let mut replied = false;
        while reviewed < 3 {
            match next() {
                News::Reply { seq, found } => {
                    assert_eq!((seq, found.lines.len(), reviewed), (3, 4, 0));
                    replied = true;
                }
                News::Reviewed { seq, index, found } => {
                    assert_eq!((seq, index), (7, reviewed));
                    assert_eq!(found.lines.is_empty(), index == 2);
                    reviewed += 1;
                }
                _ => panic!("unexpected news"),
            }
        }
        assert!(replied);
    }
}
