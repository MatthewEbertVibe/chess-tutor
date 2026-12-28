//! The board: squares, pieces, highlights, arrows, and moving pieces by click or by drag.

use cozy_chess::{Board, Color, File, Move, Piece, Rank, Square};
use eframe::egui::{
    Align2, Color32, FontId, Image, ImageSource, Painter, Pos2, Rect, Sense, Shape, Stroke, Ui, include_image, pos2,
    vec2,
};

use crate::{
    app::{App, Mode},
    badge,
    chess::landing,
    look::{ACCENT, DARK, GLOW, IVORY, LIGHT, grade_color},
    openings,
};

pub const GOOD: Color32 = Color32::from_rgb(0x2F, 0x8F, 0x63);
const ALSO_GOOD: Color32 = Color32::from_rgb(0x7F, 0xB5, 0x9A);
pub const DANGER: Color32 = Color32::from_rgb(0xD9, 0x48, 0x3B);

/// The cburnett pieces (BSD 3-clause, see `ui/pieces/LICENSE`).
fn drawing(piece: Piece, side: Color) -> ImageSource<'static> {
    use Color::{Black, White};
    match (side, piece) {
        (White, Piece::Pawn) => include_image!("../../ui/pieces/wP.svg"),
        (White, Piece::Knight) => include_image!("../../ui/pieces/wN.svg"),
        (White, Piece::Bishop) => include_image!("../../ui/pieces/wB.svg"),
        (White, Piece::Rook) => include_image!("../../ui/pieces/wR.svg"),
        (White, Piece::Queen) => include_image!("../../ui/pieces/wQ.svg"),
        (White, Piece::King) => include_image!("../../ui/pieces/wK.svg"),
        (Black, Piece::Pawn) => include_image!("../../ui/pieces/bP.svg"),
        (Black, Piece::Knight) => include_image!("../../ui/pieces/bN.svg"),
        (Black, Piece::Bishop) => include_image!("../../ui/pieces/bB.svg"),
        (Black, Piece::Rook) => include_image!("../../ui/pieces/bR.svg"),
        (Black, Piece::Queen) => include_image!("../../ui/pieces/bQ.svg"),
        (Black, Piece::King) => include_image!("../../ui/pieces/bK.svg"),
    }
}

fn paint_piece(ui: &Ui, board: &Board, sq: Square, rect: Rect) {
    if let (Some(piece), Some(side)) = (board.piece_on(sq), board.color_on(sq)) {
        Image::new(drawing(piece, side)).paint_at(ui, rect);
    }
}

/// A small board to recognise a position by.
pub fn mini(ui: &Ui, board: &Board, rect: Rect, flipped: bool) {
    let grid = Grid { rect, flipped };
    ui.painter().rect_filled(rect, 0.0, LIGHT);
    for i in 0..64 {
        let (col, row) = (i % 8, i / 8);
        let sq = grid.square(col, row);
        if (col + row) % 2 == 1 {
            ui.painter().rect_filled(grid.cell(sq), 0.0, DARK);
        }
        paint_piece(ui, board, sq, grid.cell(sq));
    }
}

/// Where the squares are on the screen.
#[derive(Clone, Copy)]
struct Grid {
    rect: Rect,
    flipped: bool,
}

impl Grid {
    fn side(self) -> f32 {
        self.rect.width() / 8.0
    }

    /// The square in a column and row counted from the top left.
    fn square(self, col: usize, row: usize) -> Square {
        let sq = Square::new(File::index(col), Rank::index(7 - row));
        if self.flipped { sq.flip_file().flip_rank() } else { sq }
    }

    fn cell(self, sq: Square) -> Rect {
        let sq = if self.flipped { sq.flip_file().flip_rank() } else { sq };
        let at = vec2(sq.file() as usize as f32, 7.0 - sq.rank() as usize as f32);
        Rect::from_min_size(self.rect.min + at * self.side(), vec2(self.side(), self.side()))
    }

    fn under(self, at: Pos2) -> Option<Square> {
        let cell = (at - self.rect.min) / self.side();
        let on = |v: f32| (0.0..8.0).contains(&v).then_some(v as usize);
        Some(self.square(on(cell.x)?, on(cell.y)?))
    }
}

pub fn show(ui: &mut Ui, app: &mut App, size: f32) {
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::click_and_drag());
    let grid = Grid { rect, flipped: app.flipped };
    let held = ui.make_persistent_id("held");
    let square_at = |at: Option<Pos2>| at.and_then(|p| grid.under(p));
    if response.drag_started()
        && let Some(from) = square_at(ui.input(|i| i.pointer.press_origin()))
        && app.lift(from)
    {
        ui.data_mut(|d| d.insert_temp(held, from));
    }
    if response.clicked()
        && let Some(sq) = square_at(response.interact_pointer_pos())
    {
        app.click(sq);
    }
    let mut lifted: Option<Square> = ui.data(|d| d.get_temp(held));
    if response.drag_stopped()
        && let Some(from) = lifted.take()
    {
        app.drop_on(from, square_at(response.interact_pointer_pos()));
    }
    if !response.dragged() {
        lifted = None;
        ui.data_mut(|d| d.remove::<Square>(held));
    }

    draw_squares(ui, app, grid, lifted);
    for (from, to, color) in arrows(app) {
        draw_arrow(ui.painter(), grid.cell(from).center(), grid.cell(to).center(), grid.side(), color);
    }
    openings::page::draw_on_board(ui, app, |sq| grid.cell(sq));
    if let Some((sq, grade)) = app.board_grade() {
        // On the corner of the square, and inside the board.
        let radius = grid.side() * 0.2;
        let corner = grid.cell(sq).right_top() + vec2(-radius * 0.4, radius * 0.4);
        badge::paint(ui.painter(), rect.shrink(radius).clamp(corner), radius, grade);
    }
    if let (Some(from), Some(at)) = (lifted, response.interact_pointer_pos()) {
        let side = grid.side();
        let inside = rect.shrink(side / 2.0).clamp(at);
        paint_piece(ui, app.board(), from, Rect::from_center_size(inside, vec2(side, side)));
    }
}

/// The colour over each square, and how strongly: a check, the piece in hand, the latest move.
pub fn wash(app: &App) -> impl Fn(Square) -> Option<(Color32, f32)> + use<> {
    let game = app.game();
    let board = game.current();
    let last = game.at.checked_sub(1).map(|i| (game.plies[i].mv.from, landing(game.position_at(i), game.plies[i].mv)));
    let checked = (!board.checkers().is_empty()).then(|| board.king(board.side_to_move()));
    let (picked, look) = (app.picked, app.tip.look);
    let glow = app.board_grade().map_or(GLOW, |(_, grade)| grade_color(grade));
    move |sq| {
        if checked == Some(sq) {
            Some((DANGER, 0.65))
        } else if picked == Some(sq) || look == Some(sq) {
            Some((ACCENT, 0.6))
        } else if last.is_some_and(|(from, to)| from == sq || to == sq) {
            Some((glow, 0.5))
        } else {
            None
        }
    }
}

fn draw_squares(ui: &Ui, app: &App, grid: Grid, lifted: Option<Square>) {
    let board = app.board();
    let painter = ui.painter();
    let side = grid.side();
    let washed = wash(app);
    let targets = app.targets();
    for i in 0..64 {
        let (col, row) = (i % 8, i / 8);
        let sq = grid.square(col, row);
        let cell = grid.cell(sq);
        let (base, ink) = if (col + row) % 2 == 0 { (LIGHT, DARK) } else { (DARK, LIGHT) };
        let fill = washed(sq).map_or(base, |(color, share)| base.lerp_to_gamma(color, share));
        painter.rect_filled(cell, 0.0, fill);
        let mark = |at: Pos2, align, text: String| painter.text(at, align, text, FontId::proportional(10.5), ink);
        if col == 0 {
            mark(cell.min + vec2(3.0, 1.0), Align2::LEFT_TOP, sq.rank().to_string());
        }
        if row == 7 {
            mark(cell.max - vec2(4.0, 1.0), Align2::RIGHT_BOTTOM, sq.file().to_string());
        }
        if lifted != Some(sq) {
            paint_piece(ui, board, sq, cell);
        }
        if targets.contains(&sq) {
            let green = Color32::from_rgb(0x2F, 0x6B, 0x4F).gamma_multiply(0.75);
            if board.piece_on(sq).is_some() {
                painter.circle_stroke(cell.center(), side * 0.43, Stroke::new(side * 0.07, green));
            } else {
                painter.circle_filled(cell.center(), side * 0.14, green);
            }
        }
    }
}

fn draw_arrow(painter: &Painter, from: Pos2, to: Pos2, side: f32, color: Color32) {
    let color = color.gamma_multiply(0.82);
    let along = (to - from).normalized();
    let across = along.rot90();
    let neck = to - along * side * 0.34;
    let tail = from + along * side * 0.18;
    // One outline, so that nothing overlaps and the colour stays even.
    let shaft = across * side * 0.07;
    let wing = across * side * 0.22;
    painter.add(Shape::convex_polygon(
        vec![tail + shaft, neck + shaft, neck - shaft, tail - shaft],
        color,
        Stroke::NONE,
    ));
    painter.add(Shape::convex_polygon(vec![neck + wing, to, neck - wing], color, Stroke::NONE));
}

/// The arrows the student may see: the coach's, the engine's best move, or those of the openings page.
pub fn arrows(app: &App) -> Vec<(Square, Square, Color32)> {
    let coached = app.mode == Mode::Play && app.settings.help > 0;
    if app.mode == Mode::Study {
        return openings::page::arrows(app);
    }
    let moves: Vec<(Move, Color32)> = if coached {
        let good = app.tip.good.iter().copied().zip([GOOD, ALSO_GOOD]);
        app.tip.bad.iter().map(|&m| (m, DANGER)).chain(good).collect()
    } else if app.shows_lines() {
        app.best_now().map(|m| (m, GOOD)).into_iter().collect()
    } else {
        Vec::new()
    };
    let board = app.board();
    moves.into_iter().map(|(m, color)| (m.from, landing(board, m), color)).collect()
}

/// White's and Black's shares of the winning chances.
pub fn eval_bar(ui: &mut Ui, app: &App, height: f32) {
    let (rect, response) = ui.allocate_exact_size(vec2(14.0, height), Sense::hover());
    let share = app.share_at(app.board()).unwrap_or(0.5);
    let share = ui.ctx().animate_value_with_time(response.id, share, 0.25);
    let black = Color32::from_rgb(0x3B, 0x3F, 0x45);
    let (top, bottom, split) = if app.flipped { (IVORY, black, share) } else { (black, IVORY, 1.0 - share) };
    let split = rect.top() + split * height;
    let painter = ui.painter();
    painter.rect_filled(rect, 4.0, bottom);
    let cap = Rect::from_min_max(rect.min, pos2(rect.right(), split));
    painter.with_clip_rect(cap).rect_filled(rect, 4.0, top);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn squares_are_found_from_either_side() {
        let rect = Rect::from_min_size(pos2(10.0, 20.0), vec2(80.0, 80.0));
        let white = Grid { rect, flipped: false };
        let black = Grid { rect, flipped: true };
        assert_eq!(white.under(pos2(11.0, 99.0)), Some(Square::A1));
        assert_eq!(black.under(pos2(11.0, 99.0)), Some(Square::H8));
        assert_eq!(white.under(pos2(9.0, 50.0)), None);
        for sq in cozy_chess::BitBoard::FULL {
            assert_eq!(white.under(white.cell(sq).center()), Some(sq));
            assert_eq!(black.under(black.cell(sq).center()), Some(sq));
        }
    }
}
