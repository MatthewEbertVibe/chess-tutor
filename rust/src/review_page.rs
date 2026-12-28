//! The Review tab: choosing a game, its summary, and going through it move by move.

use std::ops::RangeInclusive;

use cozy_chess::Color;
use eframe::egui::{
    self, Align, Align2, Color32, CursorIcon, FontId, Layout, Mesh, Pos2, Rect, Response, RichText, Role, ScrollArea,
    Sense, Shape, Stroke, StrokeKind, Ui, UiBuilder, WidgetInfo, pos2, vec2,
};

use crate::{
    app::{App, Page},
    badge,
    chesscom::{Entry, day, month_name},
    coach::{
        report::{self, phases},
        review::{Grade, side_name},
    },
    look::{
        ACCENT, BG, GLOW, IVORY, LINE, MUTED, PANEL, RAISED, TEXT, at_right, button, choice, field_row, grade_color,
        list, list_row, main_button, note, panel, quiet_button, strong,
    },
    view::{engine_note, lines, moves},
};

/// Black's colour in graphs, light enough to stand out from a panel.
const COAL: Color32 = Color32::from_rgb(0x6B, 0x73, 0x7E);
/// Ink on ivory.
const INK: Color32 = Color32::from_rgb(0x1A, 0x1C, 0x20);

fn label(ui: &Ui, at: Pos2, align: Align2, text: impl ToString, size: f32, color: Color32) {
    ui.painter().text(at, align, text, FontId::proportional(size), color);
}

// Choosing a game

pub fn games(ui: &mut Ui, app: &mut App) {
    if field_row(ui, "chess.com username", &mut app.user, "Get games", true) {
        app.fetch();
    }
    if field_row(ui, "Or paste any game's PGN here", &mut app.pgn, "Review it", false) {
        app.load_typed_pgn();
    }
    if !app.review_note.is_empty() {
        note(ui, &app.review_note, grade_color(Grade::Mistake));
    }
    if app.fetching {
        note(ui, "Asking chess.com...", MUTED);
    }
    let Some(month) = app.months.get(app.month) else { return };
    let title = format!("{} games in {}", app.entries.len(), month_name(month));
    ui.horizontal(|ui| {
        ui.label(strong(title, 13.5));
        at_right(ui, |ui| {
            if app.month + 1 < app.months.len() && button(ui, "Older") {
                app.load_month(app.month + 1);
            }
            if app.month > 0 && button(ui, "Newer") {
                app.load_month(app.month - 1);
            }
        });
    });
    let mut load = None;
    let height = ui.available_height();
    list(ui, "games", height, |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        for entry in &app.entries {
            if game_row(ui, entry, &app.settings.user) {
                load = Some(entry.pgn.clone());
            }
        }
    });
    if let Some(pgn) = load {
        app.load_pgn(&pgn);
    }
}

/// A game with a coloured strip that shows its result at a glance.
fn game_row(ui: &mut Ui, entry: &Entry, user: &str) -> bool {
    let (white, black) = (&entry.white, &entry.black);
    let title = format!("{} ({}) vs {} ({})", white.username, white.rating, black.username, black.rating);
    let outcome = entry.outcome_for(user);
    let detail = format!("{outcome}, {}, {}", entry.speed, day(entry.ended));
    let color = match outcome {
        "Won" => grade_color(Grade::Best),
        "Lost" => grade_color(Grade::Blunder),
        _ => MUTED,
    };
    let clicked = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let (strip, _) = ui.allocate_exact_size(vec2(4.0, 42.0), Sense::hover());
            ui.painter().rect_filled(strip.shrink2(vec2(0.0, 5.0)), 2.0, color);
            list_row(ui, &title, &detail)
        })
        .inner;
    clicked
}

// A reviewed game

pub fn report(ui: &mut Ui, app: &mut App) {
    ui.horizontal(|ui| {
        ui.set_min_height(38.0);
        if button(ui, "All games") {
            app.close_review();
        }
        panel(3).show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            ui.spacing_mut().interact_size.y = 26.0;
            for (page, name) in [(Page::Summary, "Summary"), (Page::Moves, "Moves")] {
                if choice(ui, name, app.page == page, 0.0) {
                    app.page = page;
                }
            }
        });
        at_right(ui, |ui| {
            if let Some(next) = app.next_error() {
                if app.page == Page::Moves && button(ui, "Next mistake") {
                    app.go(next);
                }
            } else if app.progress() >= 1.0 && app.engine_ready() {
                ui.label(RichText::new("No mistakes or blunders").color(MUTED));
            }
        });
    });
    engine_note(ui, app, "Connect Stockfish to grade this game.");
    if app.progress() < 1.0 && app.engine_ready() {
        ui.add(
            egui::ProgressBar::new(app.progress())
                .desired_height(18.0)
                .fill(ACCENT)
                .text(RichText::new(format!("Analysing {:.0}%", app.progress() * 100.0)).size(12.0)),
        );
    }
    match app.page {
        Page::Summary => {
            ScrollArea::vertical().id_salt("summary").auto_shrink(false).show(ui, |ui| summary(ui, app));
        }
        Page::Moves => {
            if app.retry.is_some() {
                retry(ui, app);
            } else {
                verdict(ui, app);
            }
            graph(ui, app, 64.0, false);
            // A short window keeps its room for the moves.
            if ui.available_height() > 240.0 {
                lines(ui, app);
            }
            moves(ui, app);
        }
    }
}

fn retry(ui: &mut Ui, app: &mut App) {
    let Some(retry) = app.retry.clone() else { return };
    panel(12).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        note(ui, retry.note, if retry.done { grade_color(Grade::Best) } else { TEXT });
        ui.horizontal(|ui| {
            if retry.done {
                if main_button(ui, "Next one") {
                    app.next_retry();
                }
            } else {
                if button(ui, "Show me") {
                    app.show_retry();
                }
                if button(ui, "Skip") {
                    app.next_retry();
                }
            }
            if quiet_button(ui, "Done") {
                app.stop_retry();
            }
        });
    });
}

/// What the coach makes of the move on the board.
fn verdict(ui: &mut Ui, app: &mut App) {
    let Some(i) = app.review.at.checked_sub(1) else {
        note(ui, "Press Next or the right arrow key to go through the game.", MUTED);
        return;
    };
    let grade = app.verdicts.get(i).copied().flatten().map(|v| v.grade);
    let mover = app.review.position_at(i).side_to_move();
    let mine = app.review_side().is_none_or(|s| s == mover);
    panel(12).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().interact_size.y = 28.0;
            if let Some(grade) = grade {
                let (tile, _) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::hover());
                badge::paint(ui.painter(), tile.center(), 14.0, grade);
            }
            let name = app.review.move_name(i);
            let title = grade.map_or_else(|| name.clone(), |g| format!("{name} {}", g.phrase()));
            ui.label(strong(title, 15.0).color(grade.map_or(TEXT, grade_color)));
            at_right(ui, |ui| {
                if let Some(score) = app.score_at(i + 1) {
                    score_chip(ui, &score);
                }
            });
        });
        match app.why_graded(i) {
            Some(why) if !why.is_empty() => note(ui, why, TEXT),
            Some(_) => {}
            None => note(ui, "Looking at this move...", MUTED),
        }
        if grade.is_some_and(Grade::is_serious) && mine && main_button(ui, "Find a better move") {
            app.retry_this();
        }
    });
}

/// A score on the colour of the side it favours.
fn score_chip(ui: &mut Ui, score: &str) {
    let black = score.starts_with('-') || score.starts_with("#-") || score == "0-1";
    let (fill, ink) = if black { (BG, TEXT) } else { (IVORY, INK) };
    let (rect, _) = ui.allocate_exact_size(vec2(56.0, 24.0), Sense::hover());
    ui.painter().rect(rect, 6.0, fill, Stroke::new(1.0, LINE), StrokeKind::Inside);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, score, strong_font(13.0), ink);
}

// The summary

fn summary(ui: &mut Ui, app: &mut App) {
    // Room for the scroll bar.
    ui.set_max_width(ui.available_width() - 10.0);
    ui.spacing_mut().item_spacing.y = 12.0;
    headline(ui, app);
    graph(ui, app, 100.0, true);
    ui.horizontal(|ui| {
        if main_button(ui, "Go through the moves") {
            app.page = Page::Moves;
            if app.review.at == 0 {
                app.go(1);
            }
        }
        if app.next_error().is_some() && button(ui, "Fix my mistakes") {
            app.start_retry();
        }
    });
    players(ui, app);
    breakdown(ui, app);
    turning_point(ui, app);
    phase_table(ui, app);
    time_graph(ui, app);
}

fn headline(ui: &mut Ui, app: &App) {
    let game = &app.review;
    let color = match (app.review_side(), report::winner(game)) {
        (Some(me), Some(won)) if me == won => grade_color(Grade::Best),
        (Some(_), Some(_)) => grade_color(Grade::Blunder),
        _ => TEXT,
    };
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 3.0;
        ui.add(egui::Label::new(strong(report::result(game), 18.0).color(color)).wrap());
        let mut whole = game.clone();
        whole.at = whole.plies.len();
        let opening = app.book.opening_of(&whole).map(|o| o.name.to_owned());
        let date = Some(game.tag("Date").replace('.', "-")).filter(|d| !d.is_empty() && !d.contains('?'));
        let facts: Vec<String> = [opening, report::pace(game), date].into_iter().flatten().collect();
        if !facts.is_empty() {
            note(ui, facts.join("  ·  "), MUTED);
        }
    });
}

/// Each player's name and accuracy, side by side.
fn players(ui: &mut Ui, app: &App) {
    let width = (ui.available_width() - 12.0) / 2.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        for side in [Color::White, Color::Black] {
            let (card, _) = ui.allocate_exact_size(vec2(width, 84.0), Sense::hover());
            ui.painter().rect_filled(card, 9.0, PANEL);
            let accuracy = app.accuracy(side, 0..app.verdicts.len());
            ring(ui, pos2(card.left() + 44.0, card.center().y), accuracy);
            let area = Rect::from_min_max(card.min + vec2(84.0, 14.0), card.max - vec2(8.0, 8.0));
            let ui = &mut ui.new_child(UiBuilder::new().max_rect(area).layout(Layout::top_down(Align::LEFT)));
            ui.spacing_mut().item_spacing.y = 2.0;
            let tag = app.review.tag(side_name(side));
            let name = if matches!(tag, "" | "?") { side_name(side) } else { tag };
            ui.add(egui::Label::new(strong(name, 14.0)).truncate());
            let rating = app.review.tag(&format!("{}Elo", side_name(side)));
            let detail =
                if rating.is_empty() { side_name(side).to_owned() } else { format!("{}, {rating}", side_name(side)) };
            ui.label(RichText::new(detail).size(12.0).color(MUTED));
            ui.label(RichText::new("Accuracy").size(12.0).color(MUTED));
        }
    });
}

/// The colour an accuracy is shown in.
fn accuracy_color(accuracy: f64) -> Color32 {
    grade_color(match accuracy {
        90.0.. => Grade::Brilliant,
        80.0.. => Grade::Best,
        70.0.. => Grade::Excellent,
        60.0.. => Grade::Inaccuracy,
        50.0.. => Grade::Mistake,
        _ => Grade::Blunder,
    })
}

/// A ring filled as far as the accuracy goes.
fn ring(ui: &Ui, center: Pos2, accuracy: Option<f64>) {
    let (radius, width) = (28.0, 6.0);
    ui.painter().circle_stroke(center, radius, Stroke::new(width, LINE));
    let Some(accuracy) = accuracy else {
        label(ui, center, Align2::CENTER_CENTER, "...", 15.0, MUTED);
        return;
    };
    let steps = (accuracy * 0.72).ceil().max(1.0) as usize;
    let turn = std::f32::consts::TAU * accuracy as f32 / 100.0;
    let arc = (0..=steps).map(|i| {
        let angle = turn * i as f32 / steps as f32 - std::f32::consts::FRAC_PI_2;
        center + radius * vec2(angle.cos(), angle.sin())
    });
    ui.painter().add(Shape::line(arc.collect(), Stroke::new(width, accuracy_color(accuracy))));
    label(ui, center, Align2::CENTER_CENTER, format!("{accuracy:.0}"), 18.0, TEXT);
}

/// One row of a table that compares the players: White's bar grows to the left, Black's to the right.
struct Versus<'a> {
    name: &'a str,
    /// Each side's value as text, its share of the longest bar, and the bar's colour.
    sides: [(String, f32, Color32); 2],
    badge: Option<Grade>,
}

impl Versus<'_> {
    fn show(&self, ui: &mut Ui) {
        let (row, response) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
        let [white, black] = &self.sides;
        response.widget_info(|| {
            WidgetInfo::labeled(Role::Label, true, format!("{}: White {}, Black {}", self.name, white.0, black.0))
        });
        let y = row.center().y;
        label(ui, pos2(row.left(), y), Align2::LEFT_CENTER, self.name, 13.0, TEXT);
        let (left, right) = (row.left() + 88.0, row.right());
        let middle = f32::midpoint(left, right);
        let gap = if self.badge.is_some() { 16.0 } else { 3.0 };
        if let Some(grade) = self.badge {
            badge::paint(ui.painter(), pos2(middle, y), 10.0, grade);
        }
        let room = middle - left - gap - 28.0;
        for (way, end, align, (text, share, color)) in
            [(-1.0, left, Align2::LEFT_CENTER, white), (1.0, right, Align2::RIGHT_CENTER, black)]
        {
            let empty = matches!(text.as_str(), "0" | "-");
            label(ui, pos2(end, y), align, text, 13.0, if empty { MUTED } else { TEXT });
            let near = middle + way * gap;
            let track = |length: f32| Rect::from_two_pos(pos2(near, y - 4.0), pos2(near + way * length, y + 4.0));
            ui.painter().rect_filled(track(room), 4.0, RAISED);
            if *share > 0.0 {
                ui.painter().rect_filled(track((room * share).max(6.0)), 4.0, *color);
            }
        }
    }
}

/// A titled panel, with the players named above their columns.
fn versus_table(ui: &mut Ui, title: &str, rows: impl IntoIterator<Item = Versus<'static>>) {
    panel(12).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
        ui.painter().text(row.left_center(), Align2::LEFT_CENTER, title, strong_font(13.5), TEXT);
        label(ui, pos2(row.left() + 88.0, row.center().y), Align2::LEFT_CENTER, "White", 12.0, MUTED);
        label(ui, row.right_center(), Align2::RIGHT_CENTER, "Black", 12.0, MUTED);
        for versus in rows {
            versus.show(ui);
        }
    });
}

/// How many moves of each grade the players made.
fn breakdown(ui: &mut Ui, app: &App) {
    let counts = Grade::ALL.map(|g| (g, [Color::White, Color::Black].map(|side| app.count(side, g))));
    let most = counts.iter().flat_map(|(_, n)| n).max().copied().unwrap_or(0).max(1);
    let rows = counts.map(|(grade, sides)| Versus {
        name: grade.name(),
        sides: sides.map(|n| (n.to_string(), n as f32 / most as f32, grade_color(grade))),
        badge: Some(grade),
    });
    versus_table(ui, "Moves", rows);
}

/// Accuracy in the opening, middlegame and endgame.
fn phase_table(ui: &mut Ui, app: &App) {
    let rows = phases(&app.review).into_iter().filter(|(_, plies)| !plies.is_empty()).map(|(name, plies)| Versus {
        name,
        sides: [Color::White, Color::Black].map(|side| match app.accuracy(side, plies.clone()) {
            Some(a) => (format!("{a:.0}"), a as f32 / 100.0, accuracy_color(a)),
            None => ("-".to_owned(), 0.0, LINE),
        }),
        badge: None,
    });
    versus_table(ui, "Accuracy", rows);
}

/// The move that changed the game most, which opens when clicked.
fn turning_point(ui: &mut Ui, app: &mut App) {
    if app.progress() < 1.0 {
        return;
    }
    let Some(i) = report::turning_point(&app.verdicts) else { return };
    let Some(verdict) = app.verdicts[i] else { return };
    let game = &app.review;
    let share = |n: usize| app.share_at(game.position_at(n)).map(|s| s * 100.0);
    let (Some(was), Some(is)) = (share(i), share(i + 1)) else { return };
    let (row, response) = ui.allocate_exact_size(vec2(ui.available_width(), 58.0), Sense::click());
    let title = format!("Turning point: {}", game.move_name(i));
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &title));
    let lit = response.hovered() || response.has_focus();
    ui.painter().rect_filled(row, 9.0, if lit { RAISED } else { PANEL });
    badge::paint(ui.painter(), row.left_center() + vec2(30.0, 0.0), 15.0, verdict.grade);
    let text = format!("White's winning chances went from {was:.0}% to {is:.0}%.");
    let at = |y: f32| row.min + vec2(58.0, y);
    ui.painter().text(at(11.0), Align2::LEFT_TOP, title, strong_font(14.0), TEXT);
    label(ui, at(32.0), Align2::LEFT_TOP, text, 12.5, MUTED);
    if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        app.page = Page::Moves;
        app.go(i + 1);
    }
}

fn strong_font(size: f32) -> FontId {
    FontId::new(size, egui::FontFamily::Name("strong".into()))
}

// Graphs

/// The ply a pointer over a graph means, out of `plies`.
fn pointed(at: Option<Pos2>, inner: Rect, plies: RangeInclusive<usize>) -> Option<usize> {
    let (first, last) = (*plies.start(), *plies.end());
    let share = ((at?.x - inner.left()) / inner.width()).clamp(0.0, 1.0);
    Some(first + (share * (last - first) as f32).round() as usize)
}

/// Says what a graph shows for a move, beside the pointer.
fn hint(response: &Response, app: &App, i: usize, detail: &str) {
    response.clone().on_hover_ui_at_pointer(|ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().interact_size.y = 18.0;
            if let Some(verdict) = app.verdicts.get(i).copied().flatten() {
                let (tile, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                badge::paint(ui.painter(), tile.center(), 9.0, verdict.grade);
            }
            ui.label(strong(app.review.move_name(i), 13.0));
            ui.label(RichText::new(detail).color(MUTED));
        });
    });
}

/// White's winning chances through the game, as a pale tide against Black's dark. Moves that mattered
/// are marked with their grade's colour.
fn graph(ui: &mut Ui, app: &mut App, height: f32, named: bool) {
    let game = &app.review;
    let count = game.plies.len();
    if count < 2 {
        return;
    }
    let names = if named { ui.allocate_space(vec2(ui.available_width(), 6.0)).1 } else { Rect::NOTHING };
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    let at = |x: usize, y: f32| rect.lerp_inside(vec2(x as f32 / count as f32, y));
    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect, 0.0, RAISED);
    let curve: Vec<Option<Pos2>> =
        (0..=count).map(|i| Some(at(i, 1.0 - app.share_at(game.position_at(i))?.clamp(0.02, 0.98)))).collect();
    let mut tide = Mesh::default();
    for pair in curve.windows(2) {
        if let [Some(a), Some(b)] = *pair {
            let base = tide.vertices.len() as u32;
            for p in [a, b, pos2(a.x, rect.bottom()), pos2(b.x, rect.bottom())] {
                tide.colored_vertex(p, IVORY);
            }
            tide.add_triangle(base, base + 1, base + 2);
            tide.add_triangle(base + 1, base + 2, base + 3);
        }
    }
    painter.add(Shape::mesh(tide));
    for part in curve.split(Option::is_none).filter(|p| p.len() > 1) {
        painter.add(Shape::line(part.iter().flatten().copied().collect(), Stroke::new(1.5, IVORY)));
    }
    painter.line_segment([at(0, 0.5), at(count, 0.5)], Stroke::new(1.0, COAL));
    if named {
        for (name, plies) in phases(game).into_iter().filter(|(_, r)| !r.is_empty()) {
            let start = at(plies.start, 0.0);
            if plies.start > 0 {
                painter.vline(start.x, rect.y_range(), Stroke::new(1.0, COAL));
            }
            // A short phase has no room for its name.
            if rect.width() * plies.len() as f32 / count as f32 > 74.0 {
                label(ui, pos2(start.x, names.top()), Align2::LEFT_CENTER, name, 11.5, MUTED);
            }
        }
    }
    let here = at(game.at, 0.0).x;
    painter.vline(here, rect.y_range(), Stroke::new(2.0, GLOW));
    let hovered = pointed(response.hover_pos(), rect, 0..=count);
    if let Some(n) = hovered {
        painter.vline(at(n, 0.0).x, rect.y_range(), Stroke::new(1.0, ACCENT));
    }
    for (i, verdict) in app.verdicts.iter().enumerate() {
        if let (Some(v), Some(p)) = (verdict, curve[i + 1])
            && (v.grade.is_serious() || matches!(v.grade, Grade::Brilliant | Grade::Great))
        {
            let p = rect.shrink(6.0).clamp(p);
            painter.circle(p, 4.5, grade_color(v.grade), Stroke::new(1.5, INK));
        }
    }
    if let Some(n) = hovered.filter(|&n| n > 0) {
        hint(&response, app, n - 1, &app.score_at(n).unwrap_or_default());
    }
    if response.on_hover_cursor(CursorIcon::PointingHand).clicked()
        && let Some(n) = hovered
    {
        app.page = Page::Moves;
        app.go(n);
    }
}

/// `4.5 s` or `1:20`.
fn clock_text(seconds: f32) -> String {
    if seconds < 60.0 {
        format!("{seconds:.1} s")
    } else {
        format!("{}:{:02}", seconds as u32 / 60, seconds as u32 % 60)
    }
}

/// How long each move took: White's bars go up and Black's down, with errors in their grade's colour.
fn time_graph(ui: &mut Ui, app: &mut App) {
    let game = &app.review;
    let Some(times) = report::times(game).filter(|t| t.len() > 1) else { return };
    let longest = times.iter().copied().fold(1.0, f32::max);
    let total = |side| -> f32 {
        let theirs = |&(i, _): &(usize, &f32)| game.position_at(i).side_to_move() == side;
        times.iter().enumerate().filter(theirs).map(|(_, t)| t).sum()
    };
    let used = format!(
        "White {}, Black {}, longest move {}",
        clock_text(total(Color::White)),
        clock_text(total(Color::Black)),
        clock_text(longest)
    );
    let mut go = None;
    panel(12).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.label(strong("Time on each move", 13.5));
        note(ui, used, MUTED);
        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 92.0), Sense::click());
        let count = times.len();
        let step = rect.width() / count as f32;
        let middle = rect.center().y;
        let painter = ui.painter();
        let centers = Rect::from_x_y_ranges(rect.left() + step / 2.0..=rect.right() - step / 2.0, rect.y_range());
        let hovered = pointed(response.hover_pos(), centers, 0..=count - 1);
        for (i, time) in times.iter().enumerate() {
            let x = rect.left() + step * i as f32;
            if hovered == Some(i) {
                let column = Rect::from_x_y_ranges(x..=x + step, rect.y_range());
                painter.rect_filled(column.expand2(vec2(1.0, 0.0)), 2.0, LINE);
            }
            let up = game.position_at(i).side_to_move() == Color::White;
            let long = (time / longest * (rect.height() / 2.0 - 2.0)).max(1.0);
            let grade = app.verdicts.get(i).copied().flatten().map(|v| v.grade).filter(|g| g.is_error());
            let color = grade.map_or(if up { IVORY } else { COAL }, grade_color);
            // Neighbours point opposite ways, so a bar may use most of two steps.
            let wide = (step * 1.6).clamp(1.5, 10.0);
            let near = if up { middle - 1.0 } else { middle + 1.0 };
            let far = if up { near - long } else { near + long };
            let bar = Rect::from_two_pos(pos2(x + (step - wide) / 2.0, near), pos2(x + (step + wide) / 2.0, far));
            painter.rect_filled(bar, (wide / 3.0).min(3.0), color);
        }
        painter.hline(rect.x_range(), middle, Stroke::new(1.0, LINE));
        if let Some(i) = hovered {
            hint(&response, app, i, &clock_text(times[i]));
        }
        if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            go = hovered;
        }
    });
    if let Some(i) = go {
        app.page = Page::Moves;
        app.go(i + 1);
    }
}
