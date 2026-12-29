//! The openings pages: the library, a course, a lesson, practice and the map.

use std::sync::Arc;

use cozy_chess::Square;
use eframe::egui::{
    self, Align, Align2, Color32, FontId, Frame, Rect, RichText, Role, ScrollArea, Sense, Stroke, StrokeKind,
    TextStyle, Ui, WidgetInfo, pos2, text::TextWrapping, vec2,
};

use super::{
    branch::{Choice, Filters},
    course::{Course, Shelf},
    memory::State,
    study::{Page, ROADS, Topic},
};
use crate::{
    app::App,
    board::{self, DANGER, GOOD},
    chess::landing,
    coach::review::{Grade, side_name},
    look::{
        ACCENT, BG, GLOW, IVORY, LINE, MUTED, PANEL, RAISED, TEXT, at_right, button, choice, field, grade_color, list,
        list_row, main_button, note, panel, quiet_button, strong, toggle,
    },
    view::{ending, engine_note, moves},
};

const SHELVES: [(Shelf, &str); 3] =
    [(Shelf::White, "Play White"), (Shelf::AgainstE4, "Black vs 1.e4"), (Shelf::AgainstD4, "Black vs 1.d4")];

pub fn show(ui: &mut Ui, app: &mut App) {
    match app.openings.page {
        Page::Library => library(ui, app),
        Page::Course => course(ui, app),
        Page::Lesson => lesson(ui, app),
        Page::Practice => practice(ui, app),
        Page::Map => map(ui, app),
        Page::Branch => branch(ui, app),
    }
}

fn state_look(state: State) -> (Color32, &'static str) {
    match state {
        State::New => (LINE, "New"),
        State::Learning => (GLOW, "Learning"),
        State::Known => (ACCENT, "Known"),
        State::Due => (grade_color(Grade::Mistake), "Practise again"),
    }
}

/// Paints text in at most `rows` rows of `width`.
fn text_at(ui: &Ui, at: egui::Pos2, width: f32, rows: usize, text: RichText, color: Color32) {
    let text = egui::WidgetText::from(text.color(color));
    let mut job = Arc::unwrap_or_clone(text.into_layout_job(ui.style(), TextStyle::Body.into(), Align::Min));
    job.wrap = TextWrapping { max_width: width, max_rows: rows, ..TextWrapping::default() };
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    ui.painter().galley(at, galley, color);
}

// The library

fn library(ui: &mut Ui, app: &mut App) {
    let hint = format!("Search {} openings by name or ECO code", app.book.openings.len());
    if field(ui, &hint, &mut app.openings.search).changed() {
        app.search_changed();
    }
    if !app.openings.search.trim().is_empty() {
        results(ui, app);
        return;
    }
    let due = app.due_lines();
    let (known, all) = app.known_lines();
    panel(12).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                ui.label(strong(format!("{known} of {all} lines known by heart"), 13.5));
                meter(ui, 180.0, known as f32 / all as f32);
            });
            at_right(ui, |ui| match due.first() {
                Some(&(course, line)) => {
                    if main_button(ui, &format!("Practise {} due", due.len())) {
                        app.practise_line(course, line);
                    }
                }
                None => {
                    if button(ui, "Explore the map") {
                        app.open_map();
                    }
                }
            });
        });
    });
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let width = (ui.available_width() - 8.0) / 3.0;
        for (shelf, name) in SHELVES {
            if choice(ui, name, app.openings.shelf == shelf, width) {
                app.openings.shelf = shelf;
            }
        }
    });
    let mut open = None;
    ScrollArea::vertical().id_salt("courses").auto_shrink(false).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        for (i, course) in app.openings.courses.iter().enumerate() {
            if course.shelf == app.openings.shelf && card(ui, app, i, course) {
                open = Some(i);
            }
        }
    });
    if let Some(i) = open {
        app.open_course(i);
    }
}

fn meter(ui: &mut Ui, width: f32, share: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 6.0), Sense::hover());
    ui.painter().rect_filled(rect, 3.0, LINE);
    let full = Rect::from_min_size(rect.min, vec2(width * share.clamp(0.0, 1.0), 6.0));
    ui.painter().rect_filled(full, 3.0, ACCENT);
}

fn card(ui: &mut Ui, app: &App, i: usize, course: &Course) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width() - 10.0, 112.0), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, course.name));
    if ui.is_rect_visible(rect) {
        let lit = response.hovered() || response.has_focus();
        ui.painter().rect_filled(rect, 9.0, if lit { RAISED } else { PANEL });
        let pic = Rect::from_min_size(rect.min + vec2(12.0, 12.0), vec2(88.0, 88.0));
        let position = course.lines[0].game.position_at(course.trunk());
        board::mini(ui, position, pic, course.side == cozy_chess::Color::Black);
        let left = pic.right() + 14.0;
        let width = rect.right() - left - 12.0;
        text_at(ui, pos2(left, rect.top() + 11.0), width, 1, strong(course.name, 15.0), TEXT);
        text_at(ui, pos2(left, rect.top() + 32.0), width, 1, RichText::new(course.level).size(12.5), GLOW);
        text_at(ui, pos2(left, rect.top() + 51.0), width, 2, RichText::new(course.about).size(12.5), MUTED);
        // One dash for each line.
        for line in 0..course.lines.len() {
            let dash = Rect::from_min_size(pos2(left + line as f32 * 26.0, rect.bottom() - 17.0), vec2(22.0, 5.0));
            ui.painter().rect_filled(dash, 2.5, state_look(app.state_of(i, line)).0);
        }
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

fn results(ui: &mut Ui, app: &mut App) {
    let mut open = None;
    let height = ui.available_height();
    list(ui, "found", height, |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        if app.openings.found.is_empty() {
            note(ui, "No opening matches that search.", MUTED);
        }
        for &id in &app.openings.found {
            let opening = &app.book.openings[id];
            if list_row(ui, &format!("{}  {}", opening.eco, opening.name), opening.pgn) {
                open = Some(id);
            }
        }
    });
    if let Some(id) = open {
        app.open_lesson(Topic::Named(id));
    }
}

// A course

fn course(ui: &mut Ui, app: &mut App) {
    let Some(Topic::Line { course: at, .. }) = app.openings.topic else { return };
    ui.horizontal(|ui| {
        if button(ui, "All openings") {
            app.open_library();
        }
        at_right(ui, |ui| {
            if quiet_button(ui, "Open map") {
                app.open_map();
            }
        });
    });
    if app.openings.page != Page::Course {
        return;
    }
    let mut lesson = None;
    let mut mixed = false;
    ScrollArea::vertical().id_salt("course").auto_shrink(false).show(ui, |ui| {
        ui.set_max_width(ui.available_width() - 10.0);
        ui.spacing_mut().item_spacing.y = 6.0;
        let course = &app.openings.courses[at];
        ui.label(strong(course.name, 20.0));
        note(ui, format!("You play {}. {}", side_name(course.side), course.about), TEXT);
        ui.add_space(6.0);
        ui.label(strong("Your plan", 14.0).color(GLOW));
        for (i, plan) in course.plans.iter().enumerate() {
            ui.horizontal_top(|ui| {
                ui.add_sized([14.0, 18.0], egui::Label::new(strong((i + 1).to_string(), 13.0).color(GLOW)));
                note(ui, *plan, TEXT);
            });
        }
        ui.add_space(2.0);
        ui.label(strong("Watch out", 14.0).color(grade_color(Grade::Mistake)));
        note(ui, course.watch, TEXT);
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(strong("Lines to learn", 14.0));
            at_right(ui, |ui| {
                mixed = quiet_button(ui, "Practise a mix");
            });
        });
        for (i, line) in course.lines.iter().enumerate() {
            if line_row(ui, line.name, line.about, app.state_of(at, i)) {
                lesson = Some(i);
            }
        }
    });
    if let Some(line) = lesson {
        app.open_lesson(Topic::Line { course: at, line });
    } else if mixed {
        app.practise_mixed(at);
    }
}

fn line_row(ui: &mut Ui, name: &str, about: &str, state: State) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 62.0), Sense::click());
    let (color, word) = state_look(state);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{name}, {word}")));
    if ui.is_rect_visible(rect) {
        let lit = response.hovered() || response.has_focus();
        ui.painter().rect_filled(rect, 8.0, if lit { RAISED } else { PANEL });
        let bar = Rect::from_min_size(rect.min + vec2(8.0, 10.0), vec2(4.0, rect.height() - 20.0));
        ui.painter().rect_filled(bar, 2.0, color);
        let quiet = if state == State::New { MUTED } else { color };
        let font = FontId::proportional(12.0);
        let tag = ui.painter().text(rect.right_top() + vec2(-12.0, 9.0), Align2::RIGHT_TOP, word, font, quiet);
        let left = rect.left() + 22.0;
        text_at(ui, pos2(left, rect.top() + 7.0), tag.left() - left - 8.0, 1, strong(name, 13.5), TEXT);
        let width = rect.right() - left - 12.0;
        text_at(ui, pos2(left, rect.top() + 26.0), width, 2, RichText::new(about).size(12.0), MUTED);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

// Lessons

/// The way out of a lesson or practice, and what it is about.
fn heading(ui: &mut Ui, app: &mut App) {
    let page = app.openings.page;
    let Some(topic) = app.openings.topic else { return };
    let hidden = app.openings.drill.as_ref().is_some_and(|d| d.mixed) && app.drill_due().is_some();
    let (back, title) = match topic {
        Topic::Line { course, line } => {
            let course = &app.openings.courses[course];
            (course.name, if hidden { "A line of my choosing" } else { course.lines[line].name })
        }
        Topic::Named(id) => ("All openings", app.book.openings[id].name),
    };
    ui.horizontal(|ui| {
        if button(ui, back) {
            match topic {
                Topic::Line { course, .. } => app.open_course(course),
                Topic::Named(_) => app.open_library(),
            }
        }
        at_right(ui, |ui| {
            if page == Page::Lesson && quiet_button(ui, "Open map") {
                app.open_map();
            } else if page == Page::Practice && !hidden && quiet_button(ui, "Show the lesson") {
                app.open_lesson(topic);
            }
        });
    });
    ui.label(strong(title, 16.0));
}

/// A move as a heading, and why it was played.
fn reason(ui: &mut Ui, app: &App, i: usize) {
    let mover = app.study.position_at(i).side_to_move();
    let mine = app.openings.side().is_none_or(|side| side == mover);
    let who = match app.openings.side() {
        Some(side) if side == mover => "You".to_owned(),
        _ => side_name(mover).to_owned(),
    };
    ui.horizontal(|ui| {
        ui.label(strong(app.study.move_name(i), 18.0).color(if mine { GLOW } else { IVORY }));
        ui.label(RichText::new(who).size(12.5).color(MUTED));
    });
    ui.add(egui::Label::new(RichText::new(app.note_on(i).text).size(14.5).color(TEXT)).wrap());
}

fn lesson(ui: &mut Ui, app: &mut App) {
    heading(ui, app);
    if app.openings.page != Page::Lesson {
        return;
    }
    let Some(topic) = app.openings.topic else { return };
    let (at, all) = (app.study.at, app.study.plies.len());
    panel(14).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 8.0;
        meter(ui, ui.available_width(), at as f32 / all.max(1) as f32);
        let line = app.openings.line().map(|l| (l.about, l.shared));
        if let Some((about, shared)) = line
            && at == shared
        {
            note(ui, about, TEXT);
            let start = if shared == 0 {
                "Press Next, or play the moves on the board."
            } else {
                "The moves so far come from an earlier line. Press Next to go on, or Start to see them again."
            };
            note(ui, start, MUTED);
        } else if at == 0 {
            note(ui, "Press Next to go through the line, with the idea behind each move.", TEXT);
        } else {
            reason(ui, app, at - 1);
        }
        if !app.openings.remark.is_empty() {
            note(ui, &app.openings.remark, grade_color(Grade::Mistake));
        }
        let mut go = None;
        let mut practise = None;
        ui.horizontal(|ui| {
            if at < all {
                if main_button(ui, "Next") {
                    go = Some(at + 1);
                }
            } else {
                match app.openings.side() {
                    Some(side) => {
                        if main_button(ui, "Now play it from memory") {
                            practise = Some(side);
                        }
                    }
                    None => practise = sides(ui),
                }
            }
            if at > 0 && button(ui, "Back") {
                go = Some(at - 1);
            }
            if at < all {
                at_right(ui, |ui| match app.openings.side() {
                    Some(side) => {
                        if quiet_button(ui, "Skip to practice") {
                            practise = Some(side);
                        }
                    }
                    None => {
                        if quiet_button(ui, "Skip to the end") {
                            go = Some(all);
                        }
                    }
                });
            }
        });
        if let Some(ply) = go {
            app.openings.remark.clear();
            app.go(ply);
        } else if let Some(side) = practise {
            app.practise(topic, side);
        }
        if app.openings.page == Page::Lesson {
            play_from_here(ui, app);
        }
    });
    if app.openings.page == Page::Lesson {
        moves(ui, app);
    }
}

fn sides(ui: &mut Ui) -> Option<cozy_chess::Color> {
    use cozy_chess::Color::{Black, White};
    let mut chosen = None;
    for (name, side) in [("Practise as White", White), ("Practise as Black", Black)] {
        if main_button(ui, name) {
            chosen = Some(side);
        }
    }
    chosen
}

// Practice

fn practice(ui: &mut Ui, app: &mut App) {
    heading(ui, app);
    let (Some(drill), Some(topic)) = (app.openings.drill.clone(), app.openings.topic) else { return };
    if app.openings.page != Page::Practice {
        return;
    }
    let due = app.drill_due().is_some();
    let (at, all) = (app.study.at, drill.line.plies.len());
    panel(14).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 8.0;
        meter(ui, ui.available_width(), at as f32 / all.max(1) as f32);
        if due {
            ui.label(strong(format!("Your move, {}", side_name(drill.side)), 18.0).color(GLOW));
            if !drill.remark.is_empty() {
                note(ui, &drill.remark, grade_color(Grade::Mistake));
            } else if at > 0 {
                // The other side's last move, which the student has to answer.
                note(ui, format!("{}: {}", app.study.move_name(at - 1), app.note_on(at - 1).text), TEXT);
            } else {
                note(ui, "Play the line from memory. You get a hint when a move is wrong.", TEXT);
            }
            if drill.tries < 2 && button(ui, "Show me the move") {
                app.show_due();
            }
        } else {
            finished(ui, app, topic, &drill);
            if app.drill_due().is_none() {
                play_from_here(ui, app);
            }
        }
    });
    if app.openings.page == Page::Practice {
        moves(ui, app);
    }
}

fn finished(ui: &mut Ui, app: &mut App, topic: Topic, drill: &super::study::Drill) {
    let (title, color) = match drill.slips {
        0 => ("Perfect. You know this line.".to_owned(), grade_color(Grade::Best)),
        1 => ("Done, with 1 slip.".to_owned(), GLOW),
        n => (format!("Done, with {n} slips."), GLOW),
    };
    ui.label(strong(title, 18.0).color(color));
    let Topic::Line { course, line } = topic else {
        if main_button(ui, "Practise again") {
            app.practise(topic, drill.side);
        }
        if button(ui, "Play the other side") {
            app.practise(topic, !drill.side);
        }
        return;
    };
    let id = app.openings.courses[course].id(line);
    let days = app.settings.lines.get(&id).map_or(0, |m| m.due.saturating_sub(app.today));
    let when = if days == 1 { "tomorrow".to_owned() } else { format!("in {days} days") };
    note(ui, format!("It will come up for practice again {when}."), TEXT);
    let next = (0..app.openings.courses[course].lines.len()).find(|&l| app.state_of(course, l) == State::New);
    let due = app.due_lines();
    ui.horizontal(|ui| {
        if drill.mixed {
            if main_button(ui, "Another one") {
                app.practise_mixed(course);
            }
        } else if let Some(&(c, l)) = due.first() {
            if main_button(ui, &format!("Next, {} due", due.len())) {
                app.practise_line(c, l);
            }
        } else if let Some(l) = next {
            if main_button(ui, "Learn the next line") {
                app.open_lesson(Topic::Line { course, line: l });
            }
        } else if main_button(ui, "Practise a mix") {
            app.practise_mixed(course);
        }
        if button(ui, "Again") {
            app.practise_line(course, line);
        }
    });
}

// The map

fn map(ui: &mut Ui, app: &mut App) {
    ui.horizontal(|ui| {
        let back = if app.openings.can_go_back() { "Back to the lesson" } else { "All openings" };
        if button(ui, back) {
            app.leave_map();
        }
        at_right(ui, |ui| {
            if app.openings.page == Page::Map && app.study.at > 0 && quiet_button(ui, "Restart") {
                app.go(0);
            }
        });
    });
    if app.openings.page == Page::Map {
        play_from_here(ui, app);
    }
    if app.openings.page != Page::Map {
        return;
    }
    let roads = app.book.moves(app.board()).to_vec();
    let at = app.study.at;
    let mut take = None;
    let mut lesson = None;
    let mut jump = None;
    ScrollArea::vertical().id_salt("map").auto_shrink(false).show(ui, |ui| {
        ui.set_max_width(ui.available_width() - 10.0);
        ui.spacing_mut().item_spacing.y = 8.0;
        let named = app.book.opening_of(&app.study);
        ui.label(strong(named.map_or("The starting position", |o| o.name), 20.0));
        if at > 0 {
            note(ui, app.study.text(0, at), MUTED);
        }
        let here = app.courses_here();
        if !here.is_empty() {
            ui.horizontal_wrapped(|ui| {
                for i in here {
                    if main_button(ui, &format!("Learn the {}", app.openings.courses[i].name)) {
                        lesson = Some(i);
                    }
                }
            });
        }
        match roads.first() {
            Some(main) => {
                let total: u32 = roads.iter().map(|m| m.weight).sum();
                Frame::new().fill(PANEL).corner_radius(9).inner_margin(12).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    let share = 100.0 * f64::from(main.weight) / f64::from(total);
                    ui.label(strong(format!("Most travelled: {}", main.san), 15.0).color(GLOW));
                    let text =
                        format!("{share:.0}% of the {total} named lines from here go this way. {}", app.why(main.mv));
                    note(ui, text, TEXT);
                });
                ui.label(strong("Where you can go", 14.0));
                ui.spacing_mut().item_spacing.y = 2.0;
                for m in &roads {
                    let name = app.road_name(m.mv);
                    if road(ui, m.san, name, m.weight, main.weight) {
                        take = Some(m.mv);
                    }
                }
            }
            None if app.book.name_of(app.board()).is_some() => {
                note(ui, "This is where the named line ends. From here on it is your own game.", TEXT);
            }
            None => note(ui, "No named opening goes this way. Take a step back to find one again.", TEXT),
        }
        let route = app.route();
        if !route.is_empty() {
            ui.add_space(8.0);
            ui.label(strong("How you got here", 14.0));
            for (n, name) in route {
                if stop(ui, &app.study.move_name(n - 1), name, n == at) {
                    jump = Some(n);
                }
            }
        }
    });
    if let Some(i) = lesson {
        app.open_course(i);
    } else if let Some(mv) = take {
        app.make(mv);
    } else if let Some(n) = jump {
        app.go(n);
    }
}

/// A row for a book move, with a bar for how many named lines take it.
fn road(ui: &mut Ui, san: &str, name: &str, weight: u32, most: u32) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{san} {name}")));
    if ui.is_rect_visible(rect) {
        if response.hovered() || response.has_focus() {
            ui.painter().rect_filled(rect, 6.0, RAISED);
        }
        let main = weight == most;
        text_at(ui, rect.min + vec2(8.0, 7.0), 52.0, 1, strong(san, 13.5), if main { GLOW } else { TEXT });
        let count = weight.to_string();
        let end = rect.right_top() + vec2(-8.0, 8.0);
        let tag = ui.painter().text(end, Align2::RIGHT_TOP, count, FontId::proportional(12.0), MUTED);
        let left = rect.left() + 64.0;
        text_at(ui, pos2(left, rect.top() + 7.0), tag.left() - left - 10.0, 1, RichText::new(name).size(13.0), TEXT);
        let track = Rect::from_min_size(pos2(left, rect.bottom() - 9.0), vec2(rect.right() - left - 8.0, 3.0));
        ui.painter().rect_filled(track, 1.5, LINE);
        let share = (weight as f32 / most as f32).max(0.02);
        let bar = Rect::from_min_size(track.min, vec2(track.width() * share, 3.0));
        ui.painter().rect_filled(bar, 1.5, if main { GLOW } else { MUTED });
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

fn stop(ui: &mut Ui, san: &str, name: &str, here: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, here, format!("{san} {name}")));
    if response.hovered() || response.has_focus() {
        ui.painter().rect_filled(rect, 6.0, RAISED);
    }
    let dot = rect.left_center() + vec2(12.0, 0.0);
    ui.painter().circle_filled(dot, 4.0, if here { GLOW } else { LINE });
    text_at(ui, rect.min + vec2(26.0, 5.0), 74.0, 1, RichText::new(san).size(12.5), MUTED);
    text_at(ui, rect.min + vec2(104.0, 5.0), rect.width() - 112.0, 1, RichText::new(name).size(13.0), TEXT);
    response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

// Playing on

fn play_from_here(ui: &mut Ui, app: &mut App) {
    if button(ui, "Start playing from here") {
        app.start_branch();
    }
}

fn branch(ui: &mut Ui, app: &mut App) {
    let Some(left) = app.openings.branch.as_ref().map(|b| b.left_page()) else { return };
    let back = match left {
        Page::Map => "Back to the map",
        Page::Practice => "Back to practice",
        _ => "Back to the lesson",
    };
    ui.horizontal(|ui| {
        if main_button(ui, back) {
            app.leave_branch();
        }
        at_right(ui, |ui| {
            if quiet_button(ui, "Start over") {
                app.restart_branch();
            }
        });
    });
    if app.openings.page != Page::Branch {
        return;
    }
    let see = app.settings.filters;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        // The first two have the longest names.
        let (long, short) = (102.0, (ui.available_width() - 16.0 - 204.0) / 3.0);
        let filters: [(&str, bool, fn(&mut Filters)); 5] = [
            ("Their moves", see.theirs, |f| f.theirs = !f.theirs),
            ("My moves", see.mine, |f| f.mine = !f.mine),
            ("Stockfish", see.engine, |f| f.engine = !f.engine),
            ("Book", see.book, |f| f.book = !f.book),
            ("Arrows", see.arrows, |f| f.arrows = !f.arrows),
        ];
        for (i, (name, on, flip)) in filters.into_iter().enumerate() {
            if choice(ui, name, on, if i < 2 { long } else { short }) {
                app.change_filters(flip);
            }
        }
    });
    if toggle(ui, "Stockfish answers by itself", see.auto) {
        app.change_filters(|f| f.auto = !f.auto);
    }
    engine_note(ui, app, "Connect Stockfish to see its lines and have it answer. The book's moves work without it.");
    if app.tab != crate::app::Tab::Openings {
        return;
    }
    if let Some((text, grade)) = app.branch_verdict() {
        note(ui, text, grade_color(grade));
    }
    let theirs = app.rival_to_move();
    if let Some(how) = ending(&app.study) {
        ui.label(strong(how, 15.0));
    } else {
        ui.horizontal(|ui| {
            ui.label(strong(if theirs { "What they may play" } else { "What you can play" }, 14.0));
            at_right(ui, |ui| {
                if app.thinking {
                    ui.label(RichText::new("Stockfish is thinking...").color(MUTED));
                } else if app.can_answer() && button(ui, "Let Stockfish answer") {
                    app.let_answer();
                }
            });
        });
        choices(ui, app, theirs);
    }
    moves(ui, app);
}

/// The moves that may come next, each a button that plays it.
fn choices(ui: &mut Ui, app: &mut App, theirs: bool) {
    let see = app.settings.filters;
    let found = app.choices();
    if found.is_empty() {
        let shown = if theirs { see.theirs } else { see.mine };
        let why = if !shown || !(see.engine || see.book) {
            "Hidden. Turn on the filters above to see them."
        } else if see.engine && app.engine_ready() && app.now().is_none() {
            "Looking at the position..."
        } else {
            "Nothing to show with these filters."
        };
        note(ui, why, MUTED);
        return;
    }
    let mut take = None;
    // Leaves room for the moves played.
    let height = (ui.available_height() - 130.0).max(90.0);
    ScrollArea::vertical().id_salt("choices").max_height(height).auto_shrink([false, true]).show(ui, |ui| {
        ui.set_max_width(ui.available_width() - 10.0);
        ui.spacing_mut().item_spacing.y = 2.0;
        for one in &found {
            if choice_row(ui, one, theirs) {
                take = Some(one.mv);
            }
        }
    });
    if let Some(mv) = take {
        app.make(mv);
    }
}

fn choice_row(ui: &mut Ui, one: &Choice, theirs: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{} {}", one.san, one.name)));
    if ui.is_rect_visible(rect) {
        let lit = response.hovered() || response.has_focus();
        ui.painter().rect_filled(rect, 6.0, if lit { RAISED } else { PANEL });
        let bar = Rect::from_min_size(rect.min + vec2(4.0, 8.0), vec2(3.0, rect.height() - 16.0));
        ui.painter().rect_filled(bar, 1.5, choice_color(one, theirs));
        text_at(ui, rect.min + vec2(14.0, 4.0), 58.0, 1, strong(&one.san, 13.5), TEXT);
        let tag = match (&one.score, one.book) {
            (Some(score), true) => format!("Book   {score}"),
            (Some(score), false) => score.clone(),
            (None, _) => "Book".to_owned(),
        };
        let font = FontId::proportional(12.5);
        let tag = ui.painter().text(rect.right_top() + vec2(-10.0, 5.0), Align2::RIGHT_TOP, tag, font, TEXT);
        let left = rect.left() + 74.0;
        text_at(ui, pos2(left, rect.top() + 5.0), tag.left() - left - 8.0, 1, RichText::new(one.name).size(12.5), GLOW);
        let below = rect.min + vec2(14.0, 22.0);
        text_at(ui, below, rect.width() - 24.0, 1, RichText::new(&one.line).size(12.5), MUTED);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Red for the other side's best moves, green for the student's, blue for those only the book has.
fn choice_color(one: &Choice, theirs: bool) -> Color32 {
    match (&one.score, theirs) {
        (None, _) => BOOK,
        (Some(_), true) => DANGER,
        (Some(_), false) => GOOD,
    }
}

// On the board

const BOOK: Color32 = Color32::from_rgb(0x5B, 0x7F, 0xB0);

pub fn arrows(app: &App) -> Vec<(Square, Square, Color32)> {
    if app.openings.page == Page::Branch {
        if !app.settings.filters.arrows {
            return Vec::new();
        }
        let (board, theirs) = (app.board(), app.rival_to_move());
        let drawn = |c: &Choice| (c.mv.from, landing(board, c.mv), choice_color(c, theirs));
        // The best move is drawn last, on top.
        return app.choices().iter().take(ROADS).rev().map(drawn).collect();
    }
    let paint = |main| match (app.openings.page, main) {
        (Page::Lesson, true) => GOOD,
        (Page::Lesson, false) => DANGER,
        (_, true) => GLOW,
        (_, false) => BOOK,
    };
    app.study_arrows().into_iter().map(|(from, to, main)| (from, to, paint(main))).collect()
}

/// Marks the squares a lesson talks about, and names the roads of the map where they end. `cell` gives
/// a square's place on the screen.
pub fn draw_on_board(ui: &Ui, app: &App, cell: impl Fn(Square) -> Rect) {
    if app.mode != crate::app::Mode::Study {
        return;
    }
    let painter = ui.painter();
    match app.openings.page {
        Page::Lesson => {
            for sq in app.lesson_note().marks {
                let rect = cell(sq);
                painter.rect_stroke(rect.shrink(2.0), 4.0, Stroke::new(rect.width() * 0.05, GOOD), StrokeKind::Inside);
            }
        }
        Page::Map => {
            let mut used = Vec::new();
            for (i, m) in app.book.moves(app.board()).iter().take(ROADS).enumerate() {
                let to = landing(app.board(), m.mv);
                if used.contains(&to) {
                    continue;
                }
                used.push(to);
                // Kept clear of the arrow's head.
                let above = cell(m.mv.from).center().y > cell(to).center().y;
                label(ui, cell(to), above, m.san, app.road_name(m.mv), i == 0);
            }
        }
        _ => {}
    }
}

/// A move and its opening's name along the top or bottom of a square.
fn label(ui: &Ui, cell: Rect, top: bool, san: &str, name: &str, main: bool) {
    // The kind of opening says little, and there is no room for it.
    let kinds = [" Opening", " Defense", " Game", " Variation", " Attack", " System"];
    let name = kinds.iter().find_map(|kind| name.strip_suffix(kind)).unwrap_or(name);
    let size = vec2(cell.width() - 4.0, if name.is_empty() { 17.0 } else { 30.0 });
    let y = if top { cell.top() + 2.0 } else { cell.bottom() - size.y - 2.0 };
    let rect = Rect::from_min_size(pos2(cell.left() + 2.0, y), size);
    ui.painter().rect_filled(rect, 4.0, if main { GLOW } else { IVORY });
    let width = rect.width() - 8.0;
    text_at(ui, rect.min + vec2(4.0, 0.0), width, 1, strong(san, 12.0), BG);
    text_at(ui, rect.min + vec2(4.0, 14.0), width, 1, RichText::new(name).size(10.5), BG);
}
