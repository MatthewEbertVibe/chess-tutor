//! Where the 3D board is seen from, and what is under the pointer.

use cozy_chess::{Board, File, Rank, Square};
use glam::{
    Mat4, Vec2, Vec3,
    camera::rh::{proj::directx, view::look_at_mat4},
    vec2, vec3,
};

use super::mesh::{self, FRAME, THICK};

/// The board fills this much of the picture.
const FILL: f32 = 0.985;
const FIELD: f32 = 0.42;

/// The middle of a square, on the board's surface. White is nearest at `z` 4.
pub fn middle(sq: Square) -> Vec3 {
    vec3(sq.file() as usize as f32 - 3.5, 0.0, 3.5 - sq.rank() as usize as f32)
}

fn square_at(at: Vec3) -> Option<Square> {
    let on = |v: f32| (0.0..8.0).contains(&v).then_some(v as usize);
    Some(Square::new(File::index(on(at.x + 4.0)?), Rank::index(on(4.0 - at.z)?)))
}

pub struct Camera {
    pub eye: Vec3,
    pub view_proj: Mat4,
    back: Mat4,
}

impl Camera {
    /// Looks at the board from `yaw` round it (0 is White's side) and `pitch` above it, as close as
    /// keeps all of it in a square picture, then `zoom` times closer.
    pub fn new(yaw: f32, pitch: f32, zoom: f32) -> Self {
        let out = vec3(yaw.sin() * pitch.cos(), pitch.sin(), yaw.cos() * pitch.cos());
        let look = |far: f32| {
            let lens = directx::perspective(FIELD, 1.0, (far - 12.0).max(0.5), far + 14.0);
            lens * look_at_mat4(out * far, Vec3::ZERO, Vec3::Y)
        };
        let bounds = |m: Mat4| {
            let (mut min, mut max) = (Vec2::MAX, Vec2::MIN);
            for (r, y) in [(FRAME, -THICK), (FRAME, 0.0), (3.85, 1.4)] {
                for (x, z) in [(-r, -r), (-r, r), (r, -r), (r, r)] {
                    let p = m.project_point3(vec3(x, y, z)).truncate();
                    (min, max) = (min.min(p), max.max(p));
                }
            }
            (min, max)
        };
        let (mut near, mut far) = (13.0, 60.0);
        for _ in 0..18 {
            let mid = (near + far) / 2.0;
            let (min, max) = bounds(look(mid));
            let fits = min.x >= -FILL && max.x <= FILL && max.y - min.y <= 2.0 * FILL;
            if fits { far = mid } else { near = mid }
        }
        let far = far / zoom;
        let straight = look(far);
        let (min, max) = bounds(straight);
        // Slides the picture so that the board is in its middle, without tilting the view.
        let view_proj = Mat4::from_translation(vec3(0.0, -(min.y + max.y) / 2.0, 0.0)) * straight;
        Self { eye: out * far, view_proj, back: view_proj.inverse() }
    }

    /// Where a point is in the picture, from 0 to 1 across and down.
    pub fn project(&self, at: Vec3) -> Vec2 {
        let p = self.view_proj.project_point3(at);
        vec2(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5)
    }

    fn ray(&self, at: Vec2) -> (Vec3, Vec3) {
        let ndc = vec2(at.x * 2.0 - 1.0, 1.0 - at.y * 2.0);
        let through = self.back.project_point3(ndc.extend(0.5));
        (self.eye, (through - self.eye).normalize())
    }

    /// The point of the board's plane that is seen at a place in the picture.
    pub fn ground(&self, at: Vec2) -> Option<Vec3> {
        let (eye, way) = self.ray(at);
        (way.y < -0.01).then(|| eye - way * (eye.y / way.y))
    }

    /// The square seen at a place in the picture, looking past the pieces.
    pub fn square(&self, at: Vec2) -> Option<Square> {
        square_at(self.ground(at)?)
    }

    /// What is seen at a place in the picture: the square of the piece there, or the bare square.
    pub fn pick(&self, board: &Board, at: Vec2) -> Option<Square> {
        let (_, way) = self.ray(at);
        let ground = self.ground(at)?;
        let tallest = 1.6;
        let start = ground - way * (tallest / -way.y);
        for i in 0..=80 {
            let p = start.lerp(ground, i as f32 / 80.0);
            // A piece may lean over a neighbouring square on the screen, but never stands on it.
            if let Some(sq) = square_at(p)
                && let Some(piece) = board.piece_on(sq)
                && (p - middle(sq)).with_y(0.0).length() < mesh::width_at(piece, p.y)
            {
                return Some(sq);
            }
        }
        square_at(ground)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_seen_is_what_is_picked() {
        let start = Board::default();
        let empty: Board = "4k3/8/8/8/8/8/8/4K3 w - - 0 1".parse().unwrap();
        for (yaw, pitch) in [(0.0, 0.9), (std::f32::consts::PI, 0.9), (0.7, 0.6), (-2.0, 1.4)] {
            let camera = Camera::new(yaw, pitch, 1.0);
            for sq in cozy_chess::BitBoard::FULL {
                let at = camera.project(middle(sq));
                assert!((0.0..1.0).contains(&at.x) && (0.0..1.0).contains(&at.y));
                assert_eq!(camera.square(at), Some(sq));
                if sq.rank() != Rank::First && sq.rank() != Rank::Eighth {
                    let clear = ![Square::E2, Square::D2, Square::F2, Square::E7, Square::D7, Square::F7].contains(&sq);
                    assert!(!clear || camera.pick(&empty, at) == Some(sq), "{sq} from {yaw} {pitch}");
                }
            }
            // The head of a piece picks it, though the board behind it is another square.
            let head = camera.project(middle(Square::E1) + Vec3::Y * 1.25);
            assert_eq!(camera.pick(&empty, head), Some(Square::E1));
        }
        let camera = Camera::new(0.0, 0.9, 1.0);
        let head = camera.project(middle(Square::E2) + Vec3::Y * 0.65);
        assert_eq!(camera.pick(&start, head), Some(Square::E2));
        assert_eq!(camera.pick(&start, vec2(0.01, 0.01)), None);
    }

    #[test]
    fn the_whole_board_is_in_view_from_every_side() {
        for i in 0..24 {
            for pitch in [0.4, 0.9, 1.5] {
                let camera = Camera::new(i as f32 / 24.0 * std::f32::consts::TAU, pitch, 1.0);
                for (x, z) in [(-FRAME, -FRAME), (-FRAME, FRAME), (FRAME, -FRAME), (FRAME, FRAME)] {
                    let at = camera.project(vec3(x, 0.0, z));
                    assert!(at.min_element() >= 0.0 && at.max_element() <= 1.0, "{at} at {i} {pitch}");
                }
            }
        }
    }
}
