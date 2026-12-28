//! The courses in `data/courses`, whose README describes their format.

use std::collections::HashMap;

use cozy_chess::{Color, Square};

use crate::chess::{self, Game};

const FILES: [&str; 14] = [
    include_str!("../../../data/courses/italian.txt"),
    include_str!("../../../data/courses/london.txt"),
    include_str!("../../../data/courses/queens-gambit.txt"),
    include_str!("../../../data/courses/vienna.txt"),
    include_str!("../../../data/courses/scotch.txt"),
    include_str!("../../../data/courses/ruy-lopez.txt"),
    include_str!("../../../data/courses/caro-kann.txt"),
    include_str!("../../../data/courses/open-games.txt"),
    include_str!("../../../data/courses/scandinavian.txt"),
    include_str!("../../../data/courses/french.txt"),
    include_str!("../../../data/courses/sicilian.txt"),
    include_str!("../../../data/courses/qgd.txt"),
    include_str!("../../../data/courses/slav.txt"),
    include_str!("../../../data/courses/kings-indian.txt"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shelf {
    White,
    AgainstE4,
    AgainstD4,
}

/// Why a move is played, and what to draw on the board with it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Note {
    pub text: String,
    pub arrows: Vec<(Square, Square)>,
    pub marks: Vec<Square>,
}

pub struct Line {
    pub name: &'static str,
    pub about: &'static str,
    pub game: Game,
    /// One for each ply.
    pub notes: Vec<Note>,
    /// How many plies an earlier line has already explained.
    pub shared: usize,
}

pub struct Course {
    pub key: &'static str,
    pub name: &'static str,
    pub side: Color,
    pub shelf: Shelf,
    pub level: &'static str,
    pub about: &'static str,
    pub plans: Vec<&'static str>,
    pub watch: &'static str,
    pub lines: Vec<Line>,
}

pub fn load() -> Vec<Course> {
    // The files are part of the program, and a test reads them all.
    FILES.iter().map(|text| read(text).unwrap_or_else(|why| panic!("a course is damaged: {why}"))).collect()
}

fn read(text: &'static str) -> Result<Course, String> {
    let mut course = Course {
        key: "",
        name: "",
        side: Color::White,
        shelf: Shelf::White,
        level: "",
        about: "",
        plans: Vec::new(),
        watch: "",
        lines: Vec::new(),
    };
    let mut known: HashMap<u64, Note> = HashMap::new();
    for row in text.lines().filter(|r| !r.trim().is_empty()) {
        let (word, rest) = row.split_once(' ').ok_or(row)?;
        if word == "##" {
            let line = Line { name: rest, about: "", game: Game::default(), notes: Vec::new(), shared: 0 };
            course.lines.push(line);
            continue;
        }
        let Some(line) = course.lines.last_mut() else {
            match word {
                "#" => course.name = rest,
                "key" => course.key = rest,
                "side" => course.side = if rest == "black" { Color::Black } else { Color::White },
                "shelf" => {
                    course.shelf = match rest {
                        "white" => Shelf::White,
                        "e4" => Shelf::AgainstE4,
                        "d4" => Shelf::AgainstD4,
                        _ => return Err(row.to_owned()),
                    }
                }
                "level" => course.level = rest,
                "about" => course.about = rest,
                "plan" => course.plans.push(rest),
                "watch" => course.watch = rest,
                _ => return Err(row.to_owned()),
            }
            continue;
        };
        match word {
            "about" => line.about = rest,
            ">" => {
                for san in rest.split(' ') {
                    let key = play(&mut line.game, san)?;
                    line.notes.push(known.get(&key).cloned().ok_or(format!("{}: {san} is not explained", line.name))?);
                }
                line.shared = line.notes.len();
            }
            san => {
                let note = read_note(rest.strip_prefix("| ").ok_or(row)?)?;
                let key = play(&mut line.game, san)?;
                known.insert(key, note.clone());
                line.notes.push(note);
            }
        }
    }
    for line in &mut course.lines {
        line.game.at = 0;
    }
    Ok(course)
}

fn play(game: &mut Game, san: &str) -> Result<u64, String> {
    let mv =
        chess::from_san(game.current(), san).ok_or(format!("{san} is not legal after {}", game.text(0, game.at)))?;
    game.push(mv);
    Ok(chess::key(game.current()))
}

/// `The bishop aims at f7. {c4f7 d5}`
fn read_note(text: &str) -> Result<Note, String> {
    let (words, drawn) = text.split_once('{').unwrap_or((text, "}"));
    let mut note = Note { text: words.trim().to_owned(), ..Note::default() };
    for item in drawn.trim_end_matches('}').split_whitespace() {
        let square = |part: Option<&str>| part.and_then(|s| s.parse().ok()).ok_or(format!("{item} in {text}"));
        if item.len() == 2 {
            note.marks.push(square(Some(item))?);
        } else {
            note.arrows.push((square(item.get(..2))?, square(item.get(2..))?));
        }
    }
    Ok(note)
}

impl Course {
    /// The plies that every line begins with.
    pub fn trunk(&self) -> usize {
        self.lines.iter().skip(1).map(|l| l.shared).min().unwrap_or(6)
    }

    /// The name a line's progress is kept under.
    pub fn id(&self, line: usize) -> String {
        format!("{}/{}", self.key, self.lines[line].name)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn every_course_is_complete_and_ends_each_line_with_the_students_move() {
        let courses = load();
        let mut ids = HashSet::new();
        for course in &courses {
            assert!(!course.level.is_empty() && !course.about.is_empty() && !course.watch.is_empty(), "{}", course.key);
            assert!(course.plans.len() >= 2 && course.lines.len() >= 3, "{}", course.key);
            let shelf = course.shelf == Shelf::White;
            assert_eq!(shelf, course.side == Color::White, "{}", course.key);
            for (i, line) in course.lines.iter().enumerate() {
                assert!(ids.insert(course.id(i)));
                let count = line.game.plies.len();
                assert_eq!(line.notes.len(), count);
                assert!(line.shared < count && !line.about.is_empty());
                assert_eq!(line.game.position_at(count - 1).side_to_move(), course.side, "{}", line.name);
            }
        }
    }

    #[test]
    fn everything_drawn_belongs_to_the_position_it_is_drawn_on() {
        for line in load().iter().flat_map(|c| &c.lines) {
            for (i, note) in line.notes.iter().enumerate() {
                let board = line.game.position_at(i + 1);
                assert!(note.text.ends_with(['.', '!']) && !note.text.contains(['{', '}']), "{}", note.text);
                for &(from, _) in &note.arrows {
                    assert!(board.piece_on(from).is_some(), "{}: {}", line.name, line.game.move_name(i));
                }
            }
        }
    }

    #[test]
    fn a_line_with_a_mistake_in_it_is_refused() {
        assert!(read("# A\n## B\ne5 | No.").is_err());
        assert!(read("# A\n## B\n> e4").is_err_and(|why| why.contains("not explained")));
        assert!(read("# A\n## B\ne4 | Yes. {e4z9}").is_err());
        assert!(read("# A\n## B\ne4 | Yes. {e4d5 f5}").is_ok());
    }
}
