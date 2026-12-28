//! The UCI protocol: reading an engine's `info` lines, and picking a move at a playing strength.

use cozy_chess::Color;

/// A score from the point of view of the side to move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Score {
    Cp(i32),
    /// Moves to mate: positive when the side to move mates, zero or negative when it is mated.
    Mate(i32),
}

/// One line of play, best first, as UCI moves.
#[derive(Clone, Debug)]
pub struct Line {
    pub score: Score,
    pub moves: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Analysis {
    pub depth: u32,
    pub lines: Vec<Line>,
}

pub struct Info {
    pub depth: u32,
    pub rank: usize,
    pub line: Line,
}

impl Score {
    /// Centipawns, with mates beyond any material score.
    pub fn cp(self) -> i32 {
        match self {
            Self::Cp(n) => n,
            Self::Mate(n) if n > 0 => 100_000 - n,
            Self::Mate(n) => -100_000 - n,
        }
    }

    /// The score White's way round: `+0.35`, `-1.20`, `#4`, `#-2`.
    pub fn text(self, to_move: Color) -> String {
        let white = |n: i32| if to_move == Color::Black { -n } else { n };
        match self {
            Self::Mate(0) => "#".to_owned(),
            Self::Mate(n) => format!("#{}", white(n)),
            Self::Cp(n) => format!("{:+.2}", f64::from(white(n)) / 100.0),
        }
    }
}

/// Reads an `info` line that carries a whole line of play; bounds and progress lines give `None`.
pub fn read_info(text: &str) -> Option<Info> {
    let mut words = text.strip_prefix("info ")?.split_whitespace();
    let (mut depth, mut rank, mut score) = (0, 1, None);
    while let Some(word) = words.next() {
        match word {
            "depth" => depth = words.next()?.parse().ok()?,
            "multipv" => rank = words.next()?.parse().ok()?,
            "upperbound" | "lowerbound" | "string" => return None,
            "score" => {
                let kind = words.next()?;
                let n = words.next()?.parse().ok()?;
                score = Some(if kind == "mate" { Score::Mate(n) } else { Score::Cp(n) });
            }
            "pv" => {
                let line = Line { score: score?, moves: words.map(str::to_owned).collect() };
                return (!line.moves.is_empty()).then_some(Info { depth, rank, line });
            }
            _ => {}
        }
    }
    None
}

impl Analysis {
    pub fn add(&mut self, info: Info) {
        match info.rank.checked_sub(1) {
            Some(i) if i < self.lines.len() => self.lines[i] = info.line,
            Some(i) if i == self.lines.len() => self.lines.push(info.line),
            _ => return,
        }
        self.depth = info.depth;
    }

    /// The first move of the best line.
    pub fn best(&self) -> Option<&str> {
        self.lines.first()?.moves.first().map(String::as_str)
    }
}

pub struct Level {
    pub label: &'static str,
    pub depth: u32,
    pub lines: usize,
    /// In centipawns; a higher one makes a worse move likelier.
    heat: f64,
}

const fn strength(label: &'static str, depth: u32, lines: usize, heat: f64) -> Level {
    Level { label, depth, lines, heat }
}

const LADDER: [Level; 10] = [
    strength("New player", 6, 12, 260.0),
    strength("Beginner", 7, 10, 170.0),
    strength("Casual", 8, 8, 110.0),
    strength("Club novice", 9, 6, 70.0),
    strength("Improving", 10, 5, 45.0),
    strength("Club player", 11, 4, 28.0),
    strength("Strong club", 12, 3, 15.0),
    strength("Expert", 14, 2, 6.0),
    strength("Master", 16, 1, 0.0),
    strength("Full strength", 20, 1, 0.0),
];

pub const LEVELS: usize = LADDER.len();

/// Playing strengths 1 to 10.
pub fn level(n: usize) -> &'static Level {
    &LADDER[n.clamp(1, LEVELS) - 1]
}

/// The move a player of this strength makes. `roll` is uniform in 0..1.
pub fn pick<'a>(found: &'a Analysis, level: &Level, roll: f64) -> Option<&'a str> {
    let best = found.lines.first()?.score;
    let weight = |line: &Line| {
        // Even a beginner does not walk into mate in one when there is another move.
        let suicidal = line.score == Score::Mate(-1) && best != Score::Mate(-1);
        if level.heat <= 0.0 || suicidal {
            return 0.0;
        }
        let loss = (best.cp() - line.score.cp()).clamp(0, 2000);
        (-f64::from(loss) / level.heat).exp()
    };
    let mut at = roll * found.lines.iter().map(weight).sum::<f64>();
    for line in &found.lines {
        let w = weight(line);
        if at < w {
            return line.moves.first().map(String::as_str);
        }
        at -= w;
    }
    found.best()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn info_lines_give_depth_rank_score_and_moves() {
        let info = "info depth 12 seldepth 18 multipv 2 score cp -34 nodes 9 nps 9 time 1 pv e7e5 g1f3";
        let info = read_info(info).unwrap();
        assert_eq!((info.depth, info.rank, info.line.score), (12, 2, Score::Cp(-34)));
        assert_eq!(info.line.moves, ["e7e5", "g1f3"]);
        assert!(read_info("info depth 9 score cp 20 lowerbound nodes 5 pv e2e4").is_none());
        assert!(read_info("info depth 0 score mate 0").is_none());
        assert!(read_info("info string NNUE evaluation using nn.nnue").is_none());
    }

    #[test]
    fn scores_read_from_whites_side() {
        assert_eq!(Score::Cp(35).text(Color::White), "+0.35");
        assert_eq!(Score::Cp(120).text(Color::Black), "-1.20");
        assert_eq!(Score::Cp(0).text(Color::Black), "+0.00");
        assert_eq!(Score::Mate(3).text(Color::Black), "#-3");
        assert!(Score::Mate(0).cp() < Score::Mate(-1).cp());
        assert!(Score::Mate(1).cp() > Score::Mate(5).cp());
    }

    #[test]
    fn strength_decides_how_often_a_worse_move_is_played() {
        let line = |score, mv: &str| Line { score, moves: vec![mv.to_owned()] };
        let lines = vec![line(Score::Cp(50), "e2e4"), line(Score::Cp(-60), "a2a3"), line(Score::Mate(-1), "f2f3")];
        let found = Analysis { depth: 8, lines };
        assert_eq!(pick(&found, level(10), 0.99), Some("e2e4"));
        assert_eq!(pick(&found, level(1), 0.0), Some("e2e4"));
        assert_eq!(pick(&found, level(1), 0.999), Some("a2a3"));
        assert_eq!(pick(&Analysis::default(), level(1), 0.5), None);
    }
}
