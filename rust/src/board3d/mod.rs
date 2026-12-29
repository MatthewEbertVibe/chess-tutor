//! The 3D board: the same moves, highlights and arrows as `board.rs`, on a board that can be turned.

mod camera;
mod mesh;
mod render;

use std::f32::consts::{FRAC_PI_2, PI};

use cozy_chess::{Board, Color, Piece, Square};
use eframe::{
    CreationContext,
    egui::{self, Align2, Color32, FontId, PointerButton, Pos2, Rect, Sense, Ui, pos2, vec2 as egui_vec2},
    egui_wgpu,
};
use glam::{
    Mat4, Vec2, Vec3, Vec4,
    camera::rh::{proj::directx, view::look_at_mat4},
    vec2, vec3, vec4,
};

use crate::{
    app::App,
    badge,
    board::{arrows, wash},
    look::{DARK, LIGHT, MUTED, quiet_button},
    openings,
};
use camera::{Camera, middle};
use render::{Globals, Instance, KIND_ARROW, KIND_PIECE, Scene, Target};

const IVORY_WOOD: Color32 = Color32::from_rgb(0xEC, 0xD2, 0xA2);
const EBONY: Color32 = Color32::from_rgb(0x46, 0x33, 0x2B);
const FRAME_WOOD: Color32 = Color32::from_rgb(0x5C, 0x39, 0x24);
const TABLE_WOOD: Color32 = Color32::from_rgb(0x3A, 0x2C, 0x24);

/// How high the player looks from at first, and the range they can turn through.
const PITCH: f32 = 0.92;
const PITCHES: std::ops::RangeInclusive<f32> = 0.38..=1.5;
const ZOOMS: std::ops::RangeInclusive<f32> = 1.0..=2.4;
/// Seconds a piece takes to move.
const SLIDE: f64 = 0.28;
/// How high a held piece floats.
const LIFT: f32 = 0.30;

/// Tells the renderer what it will draw on.
pub fn install(cc: &CreationContext<'_>) {
    if let Some(state) = &cc.wgpu_render_state {
        state.renderer.write().callback_resources.insert(Target(state.target_format));
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Man {
    sq: Square,
    piece: Piece,
    side: Color,
}

fn men(board: &Board) -> Vec<Man> {
    let man = |sq| Some(Man { sq, piece: board.piece_on(sq)?, side: board.color_on(sq)? });
    board.occupied().into_iter().filter_map(man).collect()
}

/// What the player has done to the view, and the move being shown.
#[derive(Clone)]
struct View {
    yaw: f32,
    pitch: f32,
    zoom: f32,
    /// The view has been turned before, so there is no need to say that it can be.
    turned: bool,
    /// The piece in hand and where it is.
    held: Option<(Square, Vec3)>,
    /// Where the pointer was when it last turned the board.
    turning: Option<Pos2>,
    men: Vec<Man>,
    /// Pieces on their way: the square each goes to and where it set off from.
    moving: Vec<(Square, Vec3)>,
    since: f64,
}

impl Default for View {
    fn default() -> Self {
        Self {
            yaw: 0.0,
            pitch: PITCH,
            zoom: 1.0,
            turned: false,
            held: None,
            turning: None,
            men: Vec::new(),
            moving: Vec::new(),
            since: 0.0,
        }
    }
}

impl View {
    /// Sets pieces moving when the position has changed. `dropped` was let go of there by hand.
    fn follow(&mut self, board: &Board, now: f64, dropped: Option<(Square, Vec3)>) {
        let new = men(board);
        if new == self.men {
            return;
        }
        let mut left: Vec<Man> = self.men.iter().filter(|m| !new.contains(m)).copied().collect();
        self.moving.clear();
        if !self.men.is_empty() {
            for man in new.iter().filter(|m| !self.men.contains(m)) {
                let far = |m: &Man| middle(m.sq).distance(middle(man.sq));
                let of = |piece| {
                    let same = left.iter().enumerate().filter(move |(_, m)| m.side == man.side && m.piece == piece);
                    same.min_by(|a, b| far(a.1).total_cmp(&far(b.1))).map(|(i, _)| i)
                };
                // A promoted piece comes from its pawn.
                if let Some(i) = of(man.piece).or_else(|| of(Piece::Pawn)) {
                    let from = left.swap_remove(i).sq;
                    let at = dropped.filter(|d| d.0 == from).map_or(middle(from), |d| d.1);
                    self.moving.push((man.sq, at));
                }
            }
        }
        self.men = new;
        self.since = now;
    }

    /// Where a piece is while the latest move is shown.
    fn place(&self, man: Man, now: f64) -> Vec3 {
        let to = middle(man.sq);
        let Some(&(_, from)) = self.moving.iter().find(|(sq, _)| *sq == man.sq) else { return to };
        let t = ((now - self.since) / SLIDE) as f32;
        if t >= 1.0 {
            return to;
        }
        let t = t * t * (3.0 - 2.0 * t);
        // Knights jump; the rest barely leave the board. One that was in hand is already up.
        let hop = if from.y > 0.0 {
            0.0
        } else if man.piece == Piece::Knight {
            1.1
        } else {
            0.10
        };
        from.lerp(to, t) + Vec3::Y * hop * (PI * t).sin()
    }
}

fn linear(color: Color32) -> Vec3 {
    let rgba = egui::Rgba::from(color);
    vec3(rgba.r(), rgba.g(), rgba.b())
}

/// What is drawn besides the pieces.
struct Marks {
    wash: Vec<(Square, Color32, f32)>,
    targets: Vec<Square>,
    hover: Option<Square>,
    arrows: Vec<(Square, Square, Color32)>,
}

/// The picture of some pieces in their places, seen through a camera that is `yaw` round the board.
fn compose(camera: &Camera, yaw: f32, size: [u32; 2], placed: &[(Man, Vec3)], marks: &Marks) -> Scene {
    // The lamp stays on the player's left, as if it were the board that turned.
    let lamp = Mat4::from_rotation_y(yaw).transform_vector3(vec3(-0.62, 1.15, 0.30)).normalize();
    let light = directx::orthographic(-6.4, 6.4, -6.4, 6.4, 1.0, 22.0) * look_at_mat4(lamp * 11.0, Vec3::ZERO, Vec3::Y);
    let mut globals = Globals {
        view_proj: camera.view_proj,
        light_proj: light,
        eye: camera.eye.extend(size[0] as f32),
        lamp: lamp.extend(placed.len().min(64) as f32),
        light_square: linear(LIGHT).extend(1.0),
        dark_square: linear(DARK).extend(1.0),
        wash: [Vec4::ZERO; 64],
        marks: [Vec4::ZERO; 64],
        feet: [Vec4::ZERO; 64],
    };
    for &(sq, color, share) in &marks.wash {
        globals.wash[sq as usize] = linear(color).extend(share);
    }
    for &sq in &marks.targets {
        let taken = placed.iter().any(|(m, _)| m.sq == sq);
        globals.marks[sq as usize] = if taken { vec4(0.0, 1.0, 0.0, 0.0) } else { vec4(1.0, 0.0, 0.0, 0.0) };
    }
    if let Some(sq) = marks.hover {
        globals.marks[sq as usize].z = 1.0;
    }
    let mut pieces = Vec::new();
    for (i, &(man, at)) in placed.iter().take(64).enumerate() {
        let touch = (1.0 - at.y / 0.5).clamp(0.0, 1.0);
        globals.feet[i] = vec4(at.x, at.z, mesh::foot(man.piece), touch);
        let (wood, facing) = match man.side {
            Color::White => (IVORY_WOOD, 0.0),
            Color::Black => (EBONY, PI),
        };
        // Knights look across the board, so that their heads show from either side.
        let facing = if man.piece == Piece::Knight { facing + FRAC_PI_2 + 1.2 } else { facing };
        let seed = man.sq as usize as f32 * 0.37;
        let look = Instance {
            place: at.extend(facing),
            color: linear(wood).extend(1.0),
            look: vec4(KIND_PIECE, seed, 1.0, 0.0),
        };
        pieces.push((man.piece, look));
    }
    let top = |sq: Square, bare: f32| {
        let man = placed.iter().find(|(m, _)| m.sq == sq);
        middle(sq) + Vec3::Y * man.map_or(bare, |(m, _)| mesh::height(m.piece) + 0.04)
    };
    let arrow = |&(from, to, color): &(Square, Square, Color32)| {
        let mesh = mesh::arrow(top(from, 0.1), top(to, 0.03));
        let corners = mesh.indices.iter().map(|&i| mesh.vertices[i as usize]).collect();
        let look =
            Instance { place: Vec4::ZERO, color: linear(color).extend(1.0), look: vec4(KIND_ARROW, 0.0, 1.0, 0.0) };
        (corners, look)
    };
    Scene {
        size,
        globals: Box::new(globals),
        pieces,
        arrows: marks.arrows.iter().map(arrow).collect(),
        frame: linear(FRAME_WOOD).extend(1.0),
        table: linear(TABLE_WOOD).extend(1.0),
    }
}

pub fn show(ui: &mut Ui, app: &mut App, size: f32) {
    let (rect, response) = ui.allocate_exact_size(egui_vec2(size, size), Sense::click_and_drag());
    let id = egui::Id::unique("board3d");
    let mut view: View = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    let now = ui.input(|i| i.time);

    if response.hovered() {
        let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
        let zoom = view.zoom * (scroll * 0.0025).exp() * pinch;
        view.zoom = zoom.clamp(*ZOOMS.start(), *ZOOMS.end());
    }
    let side = ui.ctx().animate_value_with_time(id.with("side"), if app.flipped { PI } else { 0.0 }, 0.5);
    let mut camera = Camera::new(view.yaw + side, view.pitch, view.zoom);
    let within = |at: Pos2| {
        let at = (at - rect.min) / size;
        vec2(at.x, at.y)
    };
    let seen = |camera: &Camera, app: &App, at: Option<Pos2>| at.and_then(|p| camera.pick(app.board(), within(p)));

    // Dragging a piece moves it. Dragging anything else turns the board.
    if response.drag_started() {
        let origin = ui.input(|i| i.pointer.press_origin());
        let from = seen(&camera, app, origin).filter(|_| response.drag_started_by(PointerButton::Primary));
        match from {
            Some(from) if app.lift(from) => view.held = Some((from, middle(from))),
            _ => view.turning = origin,
        }
    }
    // Measured from where the pointer last was, so that no part of a quick drag is lost.
    if let (Some(was), Some(is)) = (view.turning, response.interact_pointer_pos()) {
        let by = (is - was) / size;
        view.yaw -= by.x * 3.4;
        view.pitch = (view.pitch + by.y * 2.6).clamp(*PITCHES.start(), *PITCHES.end());
        view.turning = Some(is);
        view.turned = true;
        camera = Camera::new(view.yaw + side, view.pitch, view.zoom);
    }
    let yaw = view.yaw + side;
    let pointer = response.interact_pointer_pos().map(within);
    if let (Some((_, at)), Some(p)) = (&mut view.held, pointer)
        && let Some(ground) = camera.ground(p)
    {
        *at = ground.clamp(vec3(-4.4, 0.0, -4.4), vec3(4.4, 0.0, 4.4)) + Vec3::Y * LIFT;
    }
    if response.clicked()
        && let Some(sq) = seen(&camera, app, response.interact_pointer_pos())
    {
        app.click(sq);
    }
    let mut dropped = None;
    if response.drag_stopped() {
        view.turning = None;
        dropped = view.held.take();
        if let Some((from, _)) = dropped {
            app.drop_on(from, pointer.and_then(|p| camera.square(p)));
        }
    } else if !response.dragged() {
        view.held = None;
        view.turning = None;
    }

    view.follow(app.board(), now, dropped);
    if now - view.since < SLIDE {
        ui.ctx().request_repaint();
    }
    let placed: Vec<(Man, Vec3)> = view
        .men
        .iter()
        .map(|&man| match view.held {
            Some((from, at)) if from == man.sq => (man, at),
            _ => (man, view.place(man, now)),
        })
        .collect();
    let washed = wash(app);
    let marks = Marks {
        wash: cozy_chess::BitBoard::FULL.into_iter().filter_map(|sq| washed(sq).map(|(c, a)| (sq, c, a))).collect(),
        targets: app.targets(),
        hover: view.held.and(pointer).and_then(|p| camera.square(p)),
        arrows: arrows(app),
    };
    let pixels = (size * ui.ctx().pixels_per_point()).round().max(1.0) as u32;
    let scene = compose(&camera, yaw, [pixels, pixels], &placed, &marks);
    ui.painter().add(egui_wgpu::Callback::new_paint_callback(rect, scene));

    label(ui, rect, &camera, yaw);
    if let Some((sq, grade)) = app.board_grade() {
        // Beside the piece's head.
        let tall = app.board().piece_on(sq).map_or(0.0, mesh::height);
        let right = vec3(yaw.cos(), 0.0, -yaw.sin()) * 0.3;
        let at = camera.project(middle(sq) + right + Vec3::Y * tall);
        let radius = size / 45.0;
        let inside = rect.shrink(radius).clamp(rect.min + egui_vec2(at.x, at.y) * size);
        badge::paint(ui.painter(), inside, radius, grade);
    }
    // The openings page writes on squares; it gets each one's place in the picture.
    openings::page::draw_on_board(ui, app, |sq| {
        let corner = |x: f32, z: f32| {
            let at = camera.project(middle(sq) + vec3(x, 0.0, z));
            rect.min + egui_vec2(at.x, at.y) * size
        };
        Rect::from_points(&[corner(-0.5, -0.5), corner(-0.5, 0.5), corner(0.5, -0.5), corner(0.5, 0.5)])
    });
    let holding = view.held.is_some() || view.turning.is_some();
    if holding {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    }
    if !view.turned {
        let hint = "Drag the board to turn it. Scroll to zoom.";
        ui.painter().text(rect.center_bottom(), Align2::CENTER_BOTTOM, hint, FontId::proportional(12.0), MUTED);
    }
    if view.yaw != 0.0 || view.pitch != PITCH || view.zoom != 1.0 {
        let corner = Rect::from_min_size(rect.right_top() - egui_vec2(104.0, 0.0), egui_vec2(104.0, 32.0));
        let back = ui.scope_builder(egui::UiBuilder::new().max_rect(corner), |ui| quiet_button(ui, "Reset view"));
        if back.inner {
            view = View { yaw: 0.0, pitch: PITCH, zoom: 1.0, ..view };
        }
    }
    ui.data_mut(|d| d.insert_temp(id, view));
}

/// Writes the files and ranks on the two sides of the frame nearest the player.
fn label(ui: &Ui, rect: Rect, camera: &Camera, yaw: f32) {
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let near = if yaw.cos() >= 0.0 { 4.24 } else { -4.24 };
    let write = |at: Vec3, text: String| {
        let at: Vec2 = camera.project(at);
        let at = pos2(rect.left() + at.x * rect.width(), rect.top() + at.y * rect.height());
        painter.text(at, Align2::CENTER_CENTER, text, FontId::proportional(11.0), LIGHT.gamma_multiply(0.85));
    };
    for i in 0..8 {
        let along = i as f32 - 3.5;
        write(vec3(along, 0.0, near), cozy_chess::File::index(i).to_string());
        write(vec3(-near, 0.0, -along), cozy_chess::Rank::index(i).to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use render::Darkroom;

    fn placed(board: &Board) -> Vec<(Man, Vec3)> {
        men(board).into_iter().map(|m| (m, middle(m.sq))).collect()
    }

    fn after(board: &Board, moves: &str) -> Board {
        moves.split(' ').fold(board.clone(), |b, m| crate::chess::after(&b, crate::chess::from_san(&b, m).unwrap()))
    }

    /// Set `BOARD_SHOTS` to a folder to look at the pictures.
    fn keep(name: &str, pixels: &[u8], size: [u32; 2]) {
        if let Some(dir) = std::env::var_os("BOARD_SHOTS") {
            // Over the app's background, as in the window.
            let over =
                |p: &[u8]| [0, 1, 2].map(|i| p[i] + (crate::look::BG[i] as u32 * (255 - p[3] as u32) / 255) as u8);
            let solid: Vec<u8> = pixels.chunks(4).flat_map(over).collect();
            let path = std::path::Path::new(&dir).join(format!("{name}.png"));
            image::save_buffer(path, &solid, size[0], size[1], image::ColorType::Rgb8).unwrap();
        }
    }

    /// The whole app at a desk without a screen, used with a mouse.
    struct Desk {
        ctx: egui::Context,
        app: App,
        now: f64,
        textures: egui::TexturesDelta,
        shapes: Vec<egui::epaint::ClippedShape>,
    }

    const DESK: egui::Vec2 = egui_vec2(1220.0, 800.0);

    /// Textures are kept for `keep`, and egui's debug builds panic if any are dropped unused.
    impl Drop for Desk {
        fn drop(&mut self) {
            self.textures.clear();
        }
    }

    impl Desk {
        fn new() -> Self {
            let ctx = egui::Context::default();
            egui_extras::install_image_loaders(&ctx);
            crate::look::install(&ctx);
            let settings = crate::system::Settings { help: 0, board_3d: true, ..Default::default() };
            let app = App::new(crate::book::Book::load(), settings, None, 7);
            let mut desk = Self { ctx, app, now: 0.0, textures: Default::default(), shapes: Vec::new() };
            desk.wait();
            desk
        }

        fn frame(&mut self, events: Vec<egui::Event>) {
            self.now += 0.03;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, DESK)),
                time: Some(self.now),
                events,
                ..Default::default()
            };
            let app = &mut self.app;
            let out = self.ctx.run_ui(input, |ui| crate::view::show(ui, app));
            self.textures.append(out.textures_delta);
            self.shapes = out.shapes;
        }

        fn wait(&mut self) {
            for _ in 0..30 {
                self.frame(Vec::new());
            }
        }

        fn button(&mut self, at: Pos2, button: PointerButton, pressed: bool) {
            let modifiers = Default::default();
            self.frame(vec![egui::Event::PointerButton { pos: at, button, pressed, modifiers }]);
        }

        fn click(&mut self, at: Pos2) {
            self.frame(vec![egui::Event::PointerMoved(at)]);
            self.button(at, PointerButton::Primary, true);
            self.button(at, PointerButton::Primary, false);
            self.wait();
        }

        /// Presses and moves, without letting go.
        fn pull(&mut self, from: Pos2, to: Pos2, button: PointerButton) {
            self.frame(vec![egui::Event::PointerMoved(from)]);
            self.button(from, button, true);
            for i in 1..=10 {
                self.frame(vec![egui::Event::PointerMoved(from.lerp(to, i as f32 / 10.0))]);
            }
        }

        fn view(&self) -> View {
            self.ctx.data(|d| d.get_temp(egui::Id::unique("board3d"))).unwrap()
        }

        /// Where a point of the board is in the window.
        fn at(&self, point: Vec3) -> Pos2 {
            let view = self.view();
            let yaw = view.yaw + if self.app.flipped { PI } else { 0.0 };
            let at = Camera::new(yaw, view.pitch, view.zoom).project(point) * 656.0;
            pos2(42.0 + at.x, 48.0 + at.y)
        }

        fn sq(&self, sq: Square) -> Pos2 {
            self.at(middle(sq))
        }

        fn keep(&self, name: &str) {
            if std::env::var_os("BOARD_SHOTS").is_some()
                && let Some(room) = Darkroom::open()
            {
                let size = [DESK.x as u32, DESK.y as u32];
                keep(name, &room.window(&self.ctx, &self.textures, self.shapes.clone(), size, 1.0), size);
            }
        }
    }

    #[test]
    fn the_board_is_played_and_turned_with_the_mouse() {
        let mut desk = Desk::new();
        let sans = |desk: &Desk| desk.app.play.plies.iter().map(|p| p.san.clone()).collect::<Vec<_>>().join(" ");
        desk.keep("app-start");
        // A click on a pawn's head, then on a square.
        desk.click(desk.at(middle(Square::E2) + Vec3::Y * 0.6));
        assert_eq!(desk.app.picked, Some(Square::E2));
        desk.keep("app-picked");
        desk.click(desk.sq(Square::E4));
        assert_eq!(sans(&desk), "e4");
        // A piece dragged to a square.
        let (from, to) = (desk.at(middle(Square::B8) + Vec3::Y * 0.4), desk.sq(Square::C6));
        desk.pull(from, to, PointerButton::Primary);
        assert!(desk.view().held.is_some_and(|(sq, _)| sq == Square::B8));
        desk.keep("app-held");
        desk.button(to, PointerButton::Primary, false);
        desk.wait();
        assert_eq!(sans(&desk), "e4 Nc6");
        assert!(desk.view().held.is_none());
        // An empty square dragged turns the board, and moves nothing.
        let from = desk.sq(Square::D5);
        desk.pull(from, from + egui_vec2(140.0, -40.0), PointerButton::Primary);
        desk.button(from + egui_vec2(140.0, -40.0), PointerButton::Primary, false);
        assert!(desk.view().yaw < -0.3 && desk.view().pitch < PITCH);
        // The right button turns it from anywhere, a piece included.
        let (yaw, from) = (desk.view().yaw, desk.sq(Square::G2));
        desk.pull(from, from + egui_vec2(60.0, 0.0), PointerButton::Secondary);
        desk.button(from + egui_vec2(60.0, 0.0), PointerButton::Secondary, false);
        assert!(desk.view().yaw < yaw);
        assert_eq!(sans(&desk), "e4 Nc6");
        // Moves still land where they are aimed at from there, and zoomed in.
        desk.frame(vec![egui::Event::PointerMoved(desk.sq(Square::E4)), egui::Event::Zoom(1.3)]);
        desk.wait();
        assert!((desk.view().zoom - 1.3).abs() < 0.01);
        desk.click(desk.at(middle(Square::D2) + Vec3::Y * 0.6));
        desk.click(desk.sq(Square::D4));
        assert_eq!(sans(&desk), "e4 Nc6 d4");
        desk.keep("app-turned");
        // A slow computer sees a whole drag in three frames, and turns the board as far.
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let (yaw, from) = (desk.view().yaw, desk.sq(Square::D5));
        let to = from + egui_vec2(100.0, 0.0);
        desk.frame(vec![egui::Event::PointerMoved(from), button(from, true)]);
        desk.frame(vec![egui::Event::PointerMoved(from + egui_vec2(50.0, 0.0))]);
        desk.frame(vec![egui::Event::PointerMoved(to), button(to, false)]);
        desk.wait();
        let turned = yaw - desk.view().yaw;
        assert!((turned - 100.0 / 656.0 * 3.4).abs() < 0.01, "turned {turned}");
        // The button puts the view back, and the other side sees it from theirs.
        desk.click(pos2(646.0, 64.0));
        assert!(desk.view().yaw == 0.0 && desk.view().zoom == 1.0);
        desk.app.flipped = true;
        desk.wait();
        desk.click(desk.at(middle(Square::D7) + Vec3::Y * 0.6));
        desk.click(desk.sq(Square::D5));
        assert_eq!(sans(&desk), "e4 Nc6 d4 d5");
        desk.keep("app-flipped");
        // The choice of board is remembered.
        desk.click(pos2(570.0, 760.0));
        assert!(!desk.app.settings.board_3d);
        assert!(desk.app.orders.iter().any(|o| matches!(o, crate::app::Order::Save)));
    }

    #[test]
    fn the_board_is_drawn_with_pieces_marks_and_arrows() {
        let Some(room) = Darkroom::open() else {
            eprintln!("no graphics adapter, so nothing was drawn");
            return;
        };
        let board = after(&Board::default(), "e4 e5 Nf3 Nc6 Bb5 a6");
        let good = Color32::from_rgb(0x2F, 0x8F, 0x63);
        let marks = Marks {
            wash: vec![(Square::A7, crate::look::GLOW, 0.45), (Square::A6, crate::look::GLOW, 0.45)],
            targets: vec![Square::A4, Square::A6, Square::C4, Square::C6],
            hover: None,
            arrows: vec![(Square::B5, Square::C6, good), (Square::E1, Square::G1, crate::look::GLOW)],
        };
        let none = || Marks { wash: Vec::new(), targets: Vec::new(), hover: None, arrows: Vec::new() };
        let shot = |name: &str, yaw: f32, pitch: f32, zoom: f32, marks: &Marks| {
            let camera = Camera::new(yaw, pitch, zoom);
            let pixels = room.scene(&compose(&camera, yaw, [900, 900], &placed(&board), marks));
            keep(name, &pixels, [900, 900]);
            pixels
        };
        let marked = shot("white", 0.0, PITCH, 1.0, &marks);
        let plain = shot("plain", 0.0, PITCH, 1.0, &none());
        assert_ne!(marked, plain);
        // White's near corner of the picture is table fading out; the middle is board.
        assert_eq!(plain[3], 0);
        assert_eq!(plain[(450 * 900 + 450) * 4 + 3], 255);
        // The light square h1 is brighter than the dark a1, and both are neither black nor burnt out.
        let camera = Camera::new(0.0, PITCH, 1.0);
        let bright = |sq| {
            let at = camera.project(middle(sq) + vec3(0.42, 0.0, 0.42)) * 900.0;
            plain[(at.y as usize * 900 + at.x as usize) * 4] as i32
        };
        let (light, dark) = (bright(Square::E4), bright(Square::D4));
        assert!(light > dark + 20 && dark > 40 && light < 255, "light {light}, dark {dark}");
        if std::env::var_os("BOARD_SHOTS").is_some() {
            shot("black", PI, PITCH, 1.0, &none());
            shot("low", 0.6, 0.45, 1.0, &none());
            shot("close", 0.5, 0.5, 2.4, &none());
            shot("side", -0.6, 0.6, 2.0, &none());
        }
    }

    #[test]
    fn openings_and_grades_are_written_on_the_board() {
        let words = |desk: &Desk| {
            let mut found = String::new();
            for clipped in &desk.shapes {
                if let egui::Shape::Text(text) = &clipped.shape
                    && text.pos.x < 698.0
                {
                    found += text.galley.text();
                    found.push('\n');
                }
            }
            found
        };
        let mut desk = Desk::new();
        desk.click(pos2(898.0, 38.0));
        desk.app.open_map();
        desk.wait();
        desk.keep("app-map");
        assert!(words(&desk).contains("King's Pawn"), "{}", words(&desk));
        desk.click(pos2(1019.0, 38.0));
        desk.app.load_pgn("1. e4 e5 2. Qh5 Nf6 3. Qxe5+ Be7");
        desk.app.go(4);
        let verdict = |grade| Some(crate::coach::review::Verdict { grade, loss: 0.0, best: None });
        desk.app.verdicts = vec![verdict(crate::coach::review::Grade::Blunder); 6];
        desk.wait();
        assert!(desk.app.board_grade().is_some());
        desk.keep("app-review");
    }

    #[test]
    fn a_moved_piece_sets_off_from_where_it_was() {
        let start = Board::default();
        let mut view = View::default();
        view.follow(&start, 0.0, None);
        assert!(view.moving.is_empty(), "nothing moves when the board first appears");
        view.follow(&after(&start, "Nf3"), 1.0, None);
        assert_eq!(view.moving, [(Square::F3, middle(Square::G1))]);
        let knight = Man { sq: Square::F3, piece: Piece::Knight, side: Color::White };
        assert_eq!(view.place(knight, 1.0), middle(Square::G1));
        assert!(view.place(knight, 1.0 + SLIDE / 2.0).y > 1.0);
        assert_eq!(view.place(knight, 9.0), middle(Square::F3));
        // Castling moves two pieces, and a promotion comes from the pawn.
        let castle: Board = "4k3/8/8/8/8/8/8/4K2R w K - 0 1".parse().unwrap();
        view.follow(&castle, 2.0, None);
        view.follow(&after(&castle, "O-O"), 3.0, None);
        assert_eq!(view.moving.len(), 2);
        let pawn: Board = "4k3/P7/8/8/8/8/8/4K3 w - - 0 1".parse().unwrap();
        view.follow(&pawn, 4.0, None);
        view.follow(&after(&pawn, "a8=Q"), 5.0, None);
        assert_eq!(view.moving, [(Square::A8, middle(Square::A7))]);
    }
}
