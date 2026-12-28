//! The window: the board on the left; tabs, the coach and everything else on the right.

use cozy_chess::{Color, Piece};
use eframe::egui::{self, Align, Color32, Key, Layout, Rect, RichText, ScrollArea, Sense, Ui, UiBuilder, pos2, vec2};

use crate::{
    app::{App, Drill, Engine, Mode, Tab},
    badge, board,
    chess::{self, Game, Outcome},
    coach::review::{Grade, line_text, side_name},
    engine::uci,
    look::{
        ACCENT, BG, GLOW, LINE, MUTED, TEXT, at_right, button, choice, field, field_row, grade_color, list, list_row,
        main_button, note, panel, quiet_button, strong, toggle,
    },
    review_page,
};

/// The least width of the right-hand column.
const SIDE_W: f32 = 430.0;
const GAP: f32 = 18.0;

pub fn show(ui: &mut Ui, app: &mut App) {
    keys(ui, app);
    ui.painter().rect_filled(ui.max_rect(), 0.0, BG);
    let area = ui.max_rect().shrink(GAP);
    let room = (area.width() - SIDE_W - GAP - 24.0).min(area.height() - 104.0);
    let size = (room.max(320.0) / 8.0).floor() * 8.0;
    let split = area.left() + size + 24.0;
    let left = Rect::from_min_max(area.min, pos2(split, area.bottom()));
    let right = Rect::from_min_max(pos2(split + GAP, area.top()), area.max);
    ui.scope_builder(UiBuilder::new().max_rect(left), |ui| {
        ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
        let far = if app.flipped { Color::White } else { Color::Black };
        player(ui, app, far);
        ui.horizontal(|ui| {
            board::eval_bar(ui, app, size);
            board::show(ui, app, size);
        });
        player(ui, app, !far);
        steps(ui, app);
    });
    ui.scope_builder(UiBuilder::new().max_rect(right), |ui| {
        ui.spacing_mut().item_spacing.y = 12.0;
        tabs(ui, app);
        if app.tab != Tab::Setup {
            egui::Panel::bottom("coach").frame(panel(12)).show_separator_line(false).resizable(false).show(ui, |ui| {
                coach(ui, app);
            });
        }
        let mut page = ui.available_rect_before_wrap();
        if app.tab != Tab::Setup {
            // Room above the coach.
            page.max.y -= 12.0;
        }
        ui.scope_builder(UiBuilder::new().max_rect(page), |ui| {
            ui.set_clip_rect(page.intersect(ui.clip_rect()));
            match app.tab {
                Tab::Play => play(ui, app),
                Tab::Openings => study(ui, app),
                Tab::Review if app.reviewing => review_page::report(ui, app),
                Tab::Review => review_page::games(ui, app),
                Tab::Setup => setup(ui, app),
            }
        });
    });
}

fn keys(ui: &Ui, app: &mut App) {
    // The arrows belong to a field while someone types in it.
    if ui.ctx().egui_wants_keyboard_input() {
        return;
    }
    let pressed = |key| ui.input(|i| i.key_pressed(key));
    if pressed(Key::ArrowLeft) {
        app.go(app.game().at.saturating_sub(1));
    } else if pressed(Key::ArrowRight) {
        app.go(app.game().at + 1);
    } else if pressed(Key::Home) {
        app.go(0);
    } else if pressed(Key::End) {
        app.go(usize::MAX);
    } else if pressed(Key::Escape) {
        app.promoting = None;
    }
}

fn player(ui: &mut Ui, app: &App, side: Color) {
    let game = app.game();
    let name = match app.mode {
        Mode::Play if side == app.student => "You".to_owned(),
        Mode::Play if app.engine_ready() => format!("Stockfish, level {}", app.settings.level),
        Mode::Play | Mode::Study => side_name(side).to_owned(),
        Mode::Review => match (game.tag(side_name(side)), game.tag(&format!("{}Elo", side_name(side)))) {
            ("" | "?", _) => side_name(side).to_owned(),
            (who, "") => who.to_owned(),
            (who, elo) => format!("{who} ({elo})"),
        },
    };
    // The clock this side was left with after its latest move.
    let latest = (0..game.at).rev().find(|&i| game.position_at(i).side_to_move() == side);
    let clock = latest.map_or("", |i| &game.plies[i].clock);
    let turn = game.current().side_to_move() == side && game.outcome() == Outcome::Playing;
    ui.allocate_ui(vec2(ui.available_width(), 20.0), |ui| {
        ui.spacing_mut().interact_size.y = 20.0;
        ui.horizontal_centered(|ui| {
            ui.add_space(24.0);
            let (dot, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
            ui.painter().circle_filled(dot.center(), 4.0, if turn { ACCENT } else { LINE });
            ui.label(strong(name, 13.5).color(if turn { TEXT } else { MUTED }));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(RichText::new(clock).color(MUTED)));
        });
    });
}

fn steps(ui: &mut Ui, app: &mut App) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.add_space(18.0);
        if app.promoting.is_some() {
            ui.label(strong("Promote to", 13.5));
            for (piece, name) in
                [(Piece::Queen, "Queen"), (Piece::Rook, "Rook"), (Piece::Bishop, "Bishop"), (Piece::Knight, "Knight")]
            {
                if button(ui, name) {
                    app.promote(piece);
                }
            }
            return;
        }
        if app.drill.is_none() {
            let at = app.game().at;
            for (name, to) in [("Start", 0), ("Back", at.saturating_sub(1)), ("Next", at + 1), ("End", usize::MAX)] {
                if ui.add(egui::Button::new(name).min_size(vec2(58.0, 32.0))).clicked() {
                    app.go(to);
                }
            }
        }
        at_right(ui, |ui| {
            if quiet_button(ui, "Flip board") {
                app.flipped = !app.flipped;
            }
        });
    });
}

fn tabs(ui: &mut Ui, app: &mut App) {
    panel(4).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let width = (ui.available_width() - 12.0) / 4.0;
            for (tab, name) in
                [(Tab::Play, "Play"), (Tab::Openings, "Openings"), (Tab::Review, "Review"), (Tab::Setup, "Setup")]
            {
                if choice(ui, name, app.tab == tab, width) {
                    app.show_tab(tab);
                }
            }
        });
    });
}

/// What to say when a feature needs Stockfish and it is not there.
pub fn engine_note(ui: &mut Ui, app: &mut App, need: &str) {
    match app.engine {
        Engine::Ready(_) => {}
        Engine::Starting => note(ui, "Starting Stockfish...", MUTED),
        Engine::Missing | Engine::Failed(_) => {
            note(ui, need, MUTED);
            if main_button(ui, "Connect Stockfish") {
                app.show_tab(Tab::Setup);
            }
        }
    }
}

fn ending(game: &Game) -> Option<String> {
    Some(match game.outcome() {
        Outcome::Playing => return None,
        Outcome::Checkmate => format!("Checkmate. {} wins.", side_name(!game.current().side_to_move())),
        Outcome::Stalemate => "Draw by stalemate.".to_owned(),
        Outcome::Material => "Draw: neither side has enough pieces to mate.".to_owned(),
        Outcome::FiftyMoves => "Draw by the fifty-move rule.".to_owned(),
        Outcome::Repetition => "Draw by repetition.".to_owned(),
    })
}

// Play

fn play(ui: &mut Ui, app: &mut App) {
    ui.horizontal(|ui| {
        for (name, side) in [("New game as White", Color::White), ("New game as Black", Color::Black)] {
            if button(ui, name) {
                app.new_game(side);
            }
        }
    });
    ui.horizontal(|ui| {
        let level = app.settings.level;
        if button(ui, "-") {
            app.set_level(level - 1);
        }
        if button(ui, "+") {
            app.set_level(level + 1);
        }
        ui.label(strong(format!("Level {level}: {}", uci::level(level).label), 13.5));
        at_right(ui, |ui| {
            if quiet_button(ui, "Take back") {
                app.take_back();
            }
        });
    });
    ui.horizontal(|ui| {
        ui.set_min_height(38.0);
        ui.label(strong("Coach", 13.5));
        panel(3).show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            for (help, name) in ["Off", "Hints", "Show moves"].into_iter().enumerate() {
                if choice(ui, name, app.settings.help == help, 0.0) {
                    app.set_help(help);
                }
            }
        });
    });
    engine_note(
        ui,
        app,
        "Connect Stockfish to play against it and have your moves graded. Until then you can move both sides.",
    );
    if let Some(how) = ending(&app.play) {
        ui.horizontal(|ui| {
            ui.label(strong(how, 15.0));
            at_right(ui, |ui| {
                if main_button(ui, "Review game") {
                    app.review_play();
                }
            });
        });
    }
    lines(ui, app);
    moves(ui, app);
}

/// What the coach has to say about the position, with what the student can do about it.
fn tip(ui: &mut Ui, app: &mut App) {
    if app.held {
        note(ui, "Looking at your move...", MUTED);
        return;
    }
    if !app.tip.said.is_empty() {
        note(ui, &app.tip.said, app.tip.grade.map_or(TEXT, grade_color));
    }
    if !app.tip.warning.is_empty() {
        note(ui, &app.tip.warning, grade_color(Grade::Blunder));
    }
    if !app.tip.plan.is_empty() {
        note(ui, &app.tip.plan, TEXT);
    }
    if app.paused {
        ui.horizontal(|ui| {
            if main_button(ui, "Take it back") {
                app.take_back();
            }
            if button(ui, "Keep it") {
                app.play_on();
            }
        });
    } else if app.tip.plan.is_empty() {
        note(ui, if app.thinking { "Your opponent is thinking..." } else { "Looking at the position..." }, MUTED);
    } else if app.settings.help == 1
        && app.hint < 2
        && button(ui, if app.hint == 0 { "Which piece?" } else { "Show me the move" })
    {
        app.more_hint();
    }
}

/// The engine's best lines for the position on the board.
pub fn lines(ui: &mut Ui, app: &App) {
    let Some(now) = app.now().filter(|_| app.shows_lines()) else { return };
    let board = app.board();
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        for (i, line) in now.lines.iter().take(3).enumerate() {
            let color = if i == 0 { TEXT } else { MUTED };
            ui.horizontal(|ui| {
                ui.set_height(19.0);
                ui.spacing_mut().interact_size.y = 19.0;
                let score = strong(line.score.text(board.side_to_move()), 13.0).color(color);
                ui.add_sized([48.0, 18.0], egui::Label::new(score).halign(egui::Align::LEFT));
                let text = RichText::new(line_text(board, &line.moves, 7)).size(13.0).color(color);
                ui.add(egui::Label::new(text).truncate());
            });
        }
    });
}

/// The moves of the game on the board, with their grades.
pub fn moves(ui: &mut Ui, app: &mut App) {
    if let Some(opening) = app.book.opening_of(app.game()) {
        note(ui, opening.name, MUTED);
    }
    let mut go = None;
    let height = ui.available_height();
    list(ui, "moves", height, |ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 1.0);
        let game = app.game();
        if game.plies.is_empty() {
            note(ui, "Moves appear here. Click a piece, then a square, or drag it.", MUTED);
        }
        let offset = usize::from(game.start.side_to_move() == Color::Black);
        let first = usize::from(game.start.fullmove_number());
        for row in 0..(game.plies.len() + offset).div_ceil(2) {
            ui.horizontal(|ui| {
                ui.spacing_mut().interact_size.y = 26.0;
                let number = RichText::new(format!("{}.", first + row)).size(12.5).color(MUTED);
                ui.add_sized([34.0, 26.0], egui::Label::new(number).halign(egui::Align::LEFT));
                for half in [row * 2, row * 2 + 1] {
                    match half.checked_sub(offset).filter(|&i| i < game.plies.len()) {
                        Some(i) => {
                            if move_button(ui, app, i) {
                                go = Some(i + 1);
                            }
                        }
                        None => ui.add_space(164.0),
                    }
                }
            });
        }
    });
    if let Some(ply) = go {
        app.go(ply);
    }
}

fn move_button(ui: &mut Ui, app: &App, i: usize) -> bool {
    let game = app.game();
    let grade = app.verdicts.get(i).copied().flatten().map(|v| v.grade);
    let color = grade.filter(|g| !g.mark().is_empty()).map_or(TEXT, grade_color);
    let here = game.at == i + 1;
    let (rect, response) = ui.allocate_exact_size(vec2(160.0, 26.0), Sense::click());
    let label = format!("{}{}", game.plies[i].san, grade.map_or("", Grade::mark));
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, here, &label));
    if here || response.hovered() || response.has_focus() {
        ui.painter().rect_filled(rect, 5.0, if here { LINE } else { crate::look::RAISED });
    }
    let font = egui::FontId::proportional(13.5);
    ui.painter().text(rect.left_center() + vec2(30.0, 0.0), egui::Align2::LEFT_CENTER, label, font, color);
    if let Some(grade) = grade {
        badge::paint(ui.painter(), rect.left_center() + vec2(15.0, 0.0), 8.5, grade);
    }
    // Following a game keeps its latest move in view.
    let was = ui.data_mut(|d| std::mem::replace(d.get_temp_mut_or_default::<bool>(response.id), here));
    if here && !was {
        response.scroll_to_me(Some(Align::Center));
    }
    response.clicked()
}

// Openings

fn study(ui: &mut Ui, app: &mut App) {
    let Some(id) = app.opening else {
        let hint = format!("Search {} openings by name or ECO code", app.book.openings.len());
        if field(ui, &hint, &mut app.search).changed() {
            app.search_changed();
        }
        let mut open = None;
        let height = ui.available_height();
        list(ui, "openings", height, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            if app.found.is_empty() {
                note(ui, "No opening matches that search.", MUTED);
            }
            for &id in &app.found {
                let opening = &app.book.openings[id];
                if list_row(ui, &format!("{}  {}", opening.eco, opening.name), opening.pgn) {
                    open = Some(id);
                }
            }
        });
        if let Some(id) = open {
            app.open(id);
        }
        return;
    };
    ui.horizontal(|ui| {
        if button(ui, "All openings") {
            app.close_opening();
        }
        if app.drill.is_some() {
            at_right(ui, |ui| {
                if quiet_button(ui, "Stop practising") {
                    app.stop_drill();
                }
            });
        }
    });
    let opening = &app.book.openings[id];
    ui.label(strong(format!("{}  {}", opening.eco, opening.name), 16.0));
    if let Some(drill) = app.drill.clone() {
        practice(ui, app, &drill);
        moves(ui, app);
        return;
    }
    ui.horizontal(|ui| {
        for (name, side) in [("Practise as White", Color::White), ("Practise as Black", Color::Black)] {
            if main_button(ui, name) {
                app.start_drill(side);
            }
        }
    });
    let mut follow = None;
    let next = app.book.moves(app.board());
    if !next.is_empty() {
        note(ui, "Book moves from here", MUTED);
        list(ui, "next", next.len().min(4) as f32 * 44.0 + 14.0, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for m in next {
                let lines = format!("{} {}", m.weight, if m.weight == 1 { "line" } else { "lines" });
                let named = app.book.name_of(&chess::after(app.board(), m.mv));
                let detail = named.map_or_else(|| lines.clone(), |o| format!("{}, {lines}", o.name));
                if list_row(ui, m.san, &detail) {
                    follow = Some(m.mv);
                }
            }
        });
    }
    if let Some(mv) = follow {
        app.make(mv);
    }
    moves(ui, app);
}

fn practice(ui: &mut Ui, app: &mut App, drill: &Drill) {
    if app.drill_due().is_some() {
        let (at, all) = (app.study.at / 2 + 1, drill.line.plies.len().div_ceil(2));
        let side = side_name(drill.side);
        note(ui, format!("Play {side}'s next move from memory. Move {at} of {all}."), TEXT);
        if !drill.note.is_empty() {
            note(ui, &drill.note, grade_color(Grade::Mistake));
        }
        return;
    }
    let done = match drill.slips {
        0 => "Line complete with no slips.".to_owned(),
        1 => "Line complete with 1 slip.".to_owned(),
        n => format!("Line complete with {n} slips."),
    };
    note(ui, done, TEXT);
    ui.horizontal(|ui| {
        if main_button(ui, "Practise again") {
            app.start_drill(drill.side);
        }
        if button(ui, "Play the other side") {
            app.start_drill(!drill.side);
        }
    });
}

// Setup

fn setup(ui: &mut Ui, app: &mut App) {
    ui.label(strong("Stockfish", 16.0));
    let (state, color): (String, Color32) = match &app.engine {
        Engine::Ready(name) => (format!("Connected: {name}"), grade_color(Grade::Best)),
        Engine::Starting => ("Starting...".to_owned(), MUTED),
        Engine::Missing => ("Not connected.".to_owned(), MUTED),
        Engine::Failed(why) => (why.clone(), grade_color(Grade::Blunder)),
    };
    note(ui, state, color);
    if !app.setup_note.is_empty() {
        note(ui, &app.setup_note, grade_color(Grade::Mistake));
    }
    if field_row(ui, "Path to the Stockfish program", &mut app.engine_path, "Connect", true) {
        app.connect_typed();
    }
    ui.horizontal(|ui| {
        if button(ui, "Find it for me") {
            app.find_engine();
        }
        let label = if app.installing { "Downloading..." } else { "Download Stockfish 19 (78 MB)" };
        if cfg!(windows) && button(ui, label) {
            app.install_engine();
        }
    });
    ui.add_space(10.0);
    ui.label(strong("While you play", 16.0));
    if toggle(ui, "Show Stockfish's lines", app.show_lines) {
        app.toggle_lines();
    }
    if toggle(ui, "Claude explains my mistakes", app.settings.explain_mistakes) {
        app.toggle_explain();
    }
    ui.add_space(10.0);
    ui.label(strong("Claude", 16.0));
    let how = match app.claude {
        None => "Not connected. Install Claude Code from claude.com/claude-code and sign in, or set ANTHROPIC_API_KEY, then restart this app.".to_owned(),
        Some(route) => format!("Connected through {route}. Your question, the position and Stockfish's lines are sent to Claude when you ask for an explanation."),
    };
    note(ui, how, MUTED);
}

// The coach

fn coach(ui: &mut Ui, app: &mut App) {
    ui.spacing_mut().item_spacing.y = 10.0;
    if app.coaching() {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            tip(ui, app);
        });
    }
    ui.horizontal(|ui| {
        ui.label(strong("Ask Claude", 14.0));
        at_right(ui, |ui| {
            let hidden = app.retry.as_ref().is_some_and(|r| !r.done);
            let summary = app.on_summary();
            let label = match app.mode {
                Mode::Play if app.settings.help == 2 => "Explain more",
                Mode::Play => "Give me a hint",
                _ if hidden => "Give me a hint",
                Mode::Review if summary => "Sum up this game",
                _ if app.retry.is_some() || app.game().at == 0 => "Explain this position",
                _ => "Explain this move",
            };
            if main_button(ui, label) {
                if summary {
                    app.explain_game();
                } else {
                    app.explain();
                }
            }
        });
    });
    if let Some(said) = &app.said {
        let height = if app.mode == Mode::Play { 104.0 } else { 150.0 };
        ScrollArea::vertical().id_salt("said").max_height(height).auto_shrink([false, true]).show(ui, |ui| {
            ui.label(strong(&said.title, 13.0).color(GLOW));
            match &said.answer {
                None => note(ui, "Thinking...", MUTED),
                Some(Ok(text)) => note(ui, text, TEXT),
                Some(Err(why)) => note(ui, why, grade_color(Grade::Mistake)),
            }
        });
    }
    if field_row(ui, "Ask about this position", &mut app.question, "Ask", false) {
        app.send_question();
    }
}
