//! The shapes on the 3D board, made here from outlines and formulas. A square is 1 wide.

use std::f32::consts::{PI, TAU};

use bytemuck::{Pod, Zeroable};
use cozy_chess::Piece;
use glam::{Vec2, Vec3, vec2, vec3};

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Vertex {
    pub pos: Vec3,
    pub normal: Vec3,
}

#[derive(Default)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

/// How far the frame reaches from the middle of the board.
pub const FRAME: f32 = 4.45;
/// How thick the board is.
pub const THICK: f32 = 0.35;
/// Sides of a turned shape.
const TURNS: usize = 56;

/// A smooth stretch of an outline: radius and height. Stretches meet at a crease.
type Curve = Vec<(f32, f32)>;

pub fn height(piece: Piece) -> f32 {
    match piece {
        Piece::Pawn => 0.80,
        Piece::Rook => 0.88,
        Piece::Knight => 1.05,
        Piece::Bishop => 1.17,
        Piece::Queen => 1.36,
        Piece::King => 1.56,
    }
}

pub fn foot(piece: Piece) -> f32 {
    match piece {
        Piece::Pawn => 0.265,
        Piece::Bishop => 0.30,
        Piece::Rook | Piece::Knight => 0.315,
        Piece::Queen => 0.335,
        Piece::King => 0.35,
    }
}

/// How wide a piece is at a height, for finding the one under the pointer.
pub fn width_at(piece: Piece, y: f32) -> f32 {
    let (foot, share) = (foot(piece), y / height(piece));
    match piece {
        _ if !(0.0..=1.0).contains(&share) => 0.0,
        _ if y < 0.17 => foot,
        Piece::Knight => 0.26,
        Piece::Rook => 0.25,
        // A waist, then the head.
        _ if share < 0.55 => foot * 0.62,
        Piece::Pawn => 0.17,
        _ if share > 0.93 => 0.08,
        _ => 0.2,
    }
}

pub fn piece(piece: Piece) -> Mesh {
    let mut mesh = Mesh::default();
    match piece {
        Piece::Pawn => {
            let mut outline = base(piece, 0.105, 0.46);
            outline.extend(collar(0.175, 0.46));
            outline.push(ball(0.645, 0.155, -1.15));
            mesh.turn(&outline);
        }
        Piece::Rook => {
            let mut outline = base(piece, 0.18, 0.56);
            outline.push(vec![(0.18, 0.56), (0.20, 0.60), (0.245, 0.635)]);
            outline.push(vec![(0.245, 0.635), (0.25, 0.70)]);
            mesh.turn(&outline);
            mesh.carve(rook_top, vec3(-0.27, 0.66, -0.27), vec3(0.27, 0.90, 0.27), 0.011);
        }
        Piece::Bishop => {
            let mut outline = base(piece, 0.105, 0.60);
            outline.extend(collar(0.19, 0.60));
            outline.extend(collar(0.145, 0.65));
            outline.push(ball(1.13, 0.042, -1.2));
            mesh.turn(&outline);
            mesh.carve(bishop_head, vec3(-0.19, 0.68, -0.19), vec3(0.19, 1.12, 0.19), 0.010);
        }
        Piece::Knight => {
            let foot = foot(piece);
            let mut outline = stand(foot);
            outline.push(vec![(foot * 0.86, 0.17), (foot * 0.84, 0.205), (foot * 0.74, 0.235), (0.0, 0.25)]);
            mesh.turn(&outline);
            let horse = Horse::new();
            mesh.carve(|p| horse.at(p), vec3(-0.30, 0.19, -0.24), vec3(0.40, 1.08, 0.24), 0.0115);
        }
        Piece::Queen => {
            let mut outline = base(piece, 0.112, 0.80);
            outline.extend(collar(0.205, 0.80));
            outline.extend(collar(0.155, 0.85));
            outline.push(vec![(0.115, 0.89), (0.12, 0.98), (0.155, 1.10), (0.215, 1.20)]);
            outline.push(vec![(0.215, 1.20), (0.215, 1.215)]);
            outline.push(vec![(0.19, 1.215), (0.15, 1.225), (0.11, 1.26), (0.05, 1.29), (0.0, 1.295)]);
            outline.push(ball(1.315, 0.045, -1.4));
            mesh.turn(&outline);
            for i in 0..9 {
                let (z, x) = (i as f32 / 9.0 * TAU).sin_cos();
                mesh.bead(vec3(x * 0.193, 1.222, z * 0.193), 0.036);
            }
        }
        Piece::King => {
            let mut outline = base(piece, 0.12, 0.88);
            outline.extend(collar(0.215, 0.88));
            outline.extend(collar(0.165, 0.93));
            outline.push(vec![(0.125, 0.97), (0.135, 1.06), (0.165, 1.16), (0.205, 1.25)]);
            outline.push(vec![(0.205, 1.25), (0.205, 1.27)]);
            outline.push(vec![(0.19, 1.27), (0.14, 1.315), (0.07, 1.34), (0.0, 1.345)]);
            outline.push(vec![(0.05, 1.33), (0.05, 1.355), (0.03, 1.375)]);
            mesh.turn(&outline);
            mesh.carve(cross, vec3(-0.13, 1.33, -0.06), vec3(0.13, 1.58, 0.06), 0.008);
        }
    }
    mesh
}

/// The foot that every piece stands on.
fn stand(foot: f32) -> Vec<Curve> {
    vec![
        vec![(foot * 0.96, 0.0), (foot, 0.02), (foot, 0.06)],
        vec![(foot, 0.06), (foot * 0.985, 0.095), (foot * 0.90, 0.12)],
        vec![(foot * 0.90, 0.12), (foot * 0.86, 0.13)],
        vec![(foot * 0.86, 0.13), (foot * 0.88, 0.15), (foot * 0.86, 0.17)],
    ]
}

/// The foot and a stem that narrows to `neck` at height `top`.
fn base(piece: Piece, neck: f32, top: f32) -> Vec<Curve> {
    let foot = foot(piece);
    let mut outline = stand(foot);
    let at = |share: f32, y: f32| (neck + (foot * 0.86 - neck) * share, 0.17 + (top - 0.17) * y);
    outline.push(vec![at(1.0, 0.0), at(0.72, 0.10), at(0.36, 0.28), at(0.14, 0.52), at(0.03, 0.78), at(0.0, 1.0)]);
    outline
}

fn collar(radius: f32, y: f32) -> Vec<Curve> {
    vec![
        vec![(radius * 0.6, y - 0.012), (radius * 0.92, y)],
        vec![(radius * 0.92, y), (radius, y + 0.014), (radius * 0.92, y + 0.03)],
        vec![(radius * 0.92, y + 0.03), (radius * 0.55, y + 0.055)],
    ]
}

/// A ball from an angle below its middle to its top.
fn ball(y: f32, radius: f32, from: f32) -> Curve {
    (0..=10)
        .map(|i| {
            let (up, out) = (from + (PI / 2.0 - from) * i as f32 / 10.0).sin_cos();
            (out.max(0.0) * radius, y + up * radius)
        })
        .collect()
}

/// A point on the smooth curve through `points`, `t` of the way from point `i` to the next.
fn between(points: &[Vec2], i: usize, t: f32, closed: bool) -> Vec2 {
    let n = points.len() as isize;
    let get = |j: isize| {
        let j = i as isize + j;
        points[if closed { j.rem_euclid(n) } else { j.clamp(0, n - 1) } as usize]
    };
    let (a, b, c, d) = (get(-1), get(0), get(1), get(2));
    0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t + (3.0 * b - a - 3.0 * c + d) * t * t * t)
}

// Carved shapes: negative inside, positive outside, and near enough a distance close to the surface.

fn rook_top(p: Vec3) -> f32 {
    let r = p.x.hypot(p.z);
    let wall = (r - 0.25).max(0.165 - r);
    let slot = (0..3)
        .map(|i| {
            let (s, c) = (i as f32 * PI / 3.0).sin_cos();
            (p.x * s - p.z * c).abs() - 0.038
        })
        .fold(f32::MAX, f32::min);
    let battlements = wall.max((0.765 - p.y).max(-slot).min(0.78 - p.y).max(-slot).max(p.y - 0.88));
    let floor = (r - 0.25).max(p.y - 0.765);
    floor.min(battlements).max(0.68 - p.y)
}

fn bishop_head(p: Vec3) -> f32 {
    let t = ((p.y - 0.69) / 0.42).clamp(0.0, 1.0);
    // An egg, widest a third of the way up.
    let egg = 0.158 * (PI * t.powf(0.62)).sin().max(0.0).powf(0.62);
    let head = (p.x.hypot(p.z) - egg).max(p.y - 1.11).max(0.69 - p.y) * 0.75;
    let slope = vec3(-0.62, 0.785, 0.0);
    let cut = ((p - vec3(0.06, 0.95, 0.0)).dot(slope).abs() - 0.017).max(0.012 - p.x);
    head.max(-cut)
}

fn cross(p: Vec3) -> f32 {
    let (x, y) = (p.x.abs(), p.y - 1.465);
    let upright = (x - (0.022 + 0.24 * y.abs())).max(y.abs() - 0.095);
    let arms = (y.abs() - (0.020 + 0.24 * x)).max(x - 0.088);
    upright.min(arms).max(p.z.abs() - 0.03)
}

/// The knight's head: an outline seen from the side, swelling towards the middle.
struct Horse {
    outline: Vec<Vec2>,
}

impl Horse {
    fn new() -> Self {
        // From the chest up the throat, round the muzzle, over the ears and down the mane.
        let points = [
            (0.205, 0.18),
            (0.225, 0.29),
            (0.205, 0.39),
            (0.150, 0.48),
            (0.105, 0.555),
            (0.125, 0.600),
            (0.190, 0.590),
            (0.255, 0.555),
            (0.310, 0.545),
            (0.345, 0.580),
            (0.360, 0.635),
            (0.335, 0.695),
            (0.265, 0.765),
            (0.205, 0.845),
            (0.165, 0.905),
            (0.150, 0.965),
            (0.125, 1.045),
            (0.070, 0.985),
            (0.000, 0.980),
            (-0.090, 0.945),
            (-0.170, 0.865),
            (-0.225, 0.750),
            (-0.250, 0.610),
            (-0.248, 0.460),
            (-0.235, 0.320),
            (-0.225, 0.18),
        ]
        .map(|(x, y)| vec2(x, y));
        let outline = (0..points.len())
            .flat_map(|i| (0..4).map(move |k| (i, k as f32 / 4.0)))
            .map(|(i, t)| between(&points, i, t, true))
            .collect();
        Self { outline }
    }

    /// How deep inside the outline a point is; negative outside.
    fn depth(&self, p: Vec2) -> f32 {
        let (mut near, mut inside) = (f32::MAX, false);
        let mut a = self.outline[self.outline.len() - 1];
        for &b in &self.outline {
            let (ab, ap) = (b - a, p - a);
            near = near.min((ap - ab * (ap.dot(ab) / ab.length_squared()).clamp(0.0, 1.0)).length_squared());
            if (a.y > p.y) != (b.y > p.y) && p.x < a.x + ab.x * (p.y - a.y) / ab.y {
                inside = !inside;
            }
            a = b;
        }
        if inside { near.sqrt() } else { -near.sqrt() }
    }

    fn at(&self, p: Vec3) -> f32 {
        let flat = p.truncate();
        let depth = self.depth(flat);
        if depth <= 0.0 {
            return (-depth).max(p.z.abs() - 0.2) + 0.001;
        }
        let bump = |x: f32, y: f32, r: f32| (-(flat - vec2(x, y)).length_squared() / (r * r)).exp();
        // Broad at the chest, narrow at the muzzle.
        let neck = 0.115 + 0.085 * (1.0 - ((p.y - 0.18) / 0.36).clamp(0.0, 1.0));
        let muzzle = ((p.x - 0.12) / 0.22).clamp(0.0, 1.0) * ((p.y - 0.5) / 0.05).clamp(0.0, 1.0);
        let most = neck - 0.045 * muzzle;
        let round = (depth / 0.11).min(1.0);
        let mut wide = most * (1.0 - (1.0 - round) * (1.0 - round)).sqrt();
        // The cheek, the eye under its brow, the nostril and the mouth.
        wide += 0.026 * bump(0.115, 0.690, 0.075);
        wide += 0.016 * bump(0.190, 0.790, 0.020) - 0.014 * bump(0.215, 0.765, 0.022);
        wide -= 0.024 * bump(0.322, 0.640, 0.018);
        let mouth = (flat.y - (0.592 + (0.345 - flat.x) * 0.22)).abs();
        if flat.x > 0.24 {
            wide -= 0.020 * (1.0 - mouth / 0.012).max(0.0);
        }
        // Locks of the mane, combed back and down.
        let back = ((0.0 - p.x) / 0.08).clamp(0.0, 1.0) * ((p.y - 0.36) / 0.10).clamp(0.0, 1.0);
        let crest = back * (1.0 - ((depth - 0.075) / 0.03).clamp(0.0, 1.0)) * (depth / 0.03).min(1.0);
        wide += crest * (0.009 + 0.009 * ((p.y + p.x * 0.75) * 48.0).sin());
        let mut body = (p.z.abs() - wide) * 0.7;
        // Two ears.
        if p.y > 0.93 {
            body = body.max((0.022 + (p.y - 0.955).max(0.0) * 0.1 - p.z.abs()).min(p.y - 0.955));
        }
        body.max(-depth)
    }
}

impl Mesh {
    /// Turns an outline about the upright axis.
    fn turn(&mut self, outline: &[Curve]) {
        for curve in outline {
            let points: Vec<Vec2> = curve.iter().map(|&(r, y)| vec2(r, y)).collect();
            let steps = if points.len() == 2 { 1 } else { 5 };
            let mut fine: Vec<Vec2> = (0..points.len() - 1)
                .flat_map(|i| (0..steps).map(move |k| (i, k as f32 / steps as f32)))
                .map(|(i, t)| between(&points, i, t, false))
                .collect();
            fine.extend(points.last());
            let first = self.vertices.len() as u32;
            for (i, at) in fine.iter().enumerate() {
                let along = fine[(i + 1).min(fine.len() - 1)] - fine[i.saturating_sub(1)];
                let out = vec2(along.y, -along.x).normalize_or(Vec2::Y);
                for k in 0..=TURNS {
                    let (s, c) = (k as f32 / TURNS as f32 * TAU).sin_cos();
                    let r = at.x.max(0.0);
                    self.vertices
                        .push(Vertex { pos: vec3(r * c, at.y, r * s), normal: vec3(out.x * c, out.y, out.x * s) });
                }
            }
            let row = TURNS as u32 + 1;
            for i in 0..fine.len() as u32 - 1 {
                for k in 0..TURNS as u32 {
                    let a = first + i * row + k;
                    self.indices.extend([a, a + row, a + 1, a + 1, a + row, a + row + 1]);
                }
            }
        }
    }

    fn bead(&mut self, at: Vec3, radius: f32) {
        const N: u32 = 12;
        let first = self.vertices.len() as u32;
        for i in 0..=N {
            let (ring, y) = (i as f32 / N as f32 * PI).sin_cos();
            for k in 0..=N {
                let (s, c) = (k as f32 / N as f32 * TAU).sin_cos();
                let normal = vec3(ring * c, y, ring * s);
                self.vertices.push(Vertex { pos: at + normal * radius, normal });
            }
        }
        for i in 0..N {
            for k in 0..N {
                let a = first + i * (N + 1) + k;
                self.indices.extend([a, a + 1, a + N + 1, a + 1, a + N + 2, a + N + 1]);
            }
        }
    }

    /// Wraps a surface around everything where `shape` is negative, on a grid of `step` (surface nets).
    fn carve(&mut self, shape: impl Fn(Vec3) -> f32, min: Vec3, max: Vec3, step: f32) {
        let n = ((max - min) / step).ceil().as_uvec3() + 1;
        let corner = |x: u32, y: u32, z: u32| min + vec3(x as f32, y as f32, z as f32) * step;
        let index = |x: u32, y: u32, z: u32| ((z * n.y + y) * n.x + x) as usize;
        let mut values = Vec::with_capacity((n.x * n.y * n.z) as usize);
        for z in 0..n.z {
            for y in 0..n.y {
                for x in 0..n.x {
                    values.push(shape(corner(x, y, z)));
                }
            }
        }
        // One vertex in every cell that the surface passes through, amid its crossings of the edges.
        let mut cells = vec![u32::MAX; values.len()];
        let corners: [(u32, u32, u32); 8] = std::array::from_fn(|i| (i as u32 & 1, i as u32 >> 1 & 1, i as u32 >> 2));
        for z in 0..n.z - 1 {
            for y in 0..n.y - 1 {
                for x in 0..n.x - 1 {
                    let v = corners.map(|(i, j, k)| values[index(x + i, y + j, z + k)]);
                    let (mut sum, mut count) = (Vec3::ZERO, 0.0);
                    for a in 0..8 {
                        for bit in [1, 2, 4] {
                            let b = a | bit;
                            if a != b && (v[a] < 0.0) != (v[b] < 0.0) {
                                let place = |c: (u32, u32, u32)| vec3(c.0 as f32, c.1 as f32, c.2 as f32);
                                sum += place(corners[a]).lerp(place(corners[b]), v[a] / (v[a] - v[b]));
                                count += 1.0;
                            }
                        }
                    }
                    if count > 0.0 {
                        let pos = corner(x, y, z) + sum / count * step;
                        let e = step * 0.8;
                        let slope = |d: Vec3| shape(pos + d) - shape(pos - d);
                        let normal = vec3(slope(Vec3::X * e), slope(Vec3::Y * e), slope(Vec3::Z * e));
                        cells[index(x, y, z)] = self.vertices.len() as u32;
                        self.vertices.push(Vertex { pos, normal: normal.normalize_or(Vec3::Y) });
                    }
                }
            }
        }
        // A quad across every edge of the grid that the surface crosses.
        for z in 1..n.z - 1 {
            for y in 1..n.y - 1 {
                for x in 1..n.x - 1 {
                    let here = values[index(x, y, z)] < 0.0;
                    let mut quad = |other: usize, around: [usize; 4]| {
                        if here != (values[other] < 0.0) {
                            let [a, b, c, d] = around.map(|i| cells[i]);
                            self.indices.extend([a, b, c, a, c, d]);
                        }
                    };
                    let at = index(x, y, z);
                    let (dx, dy, dz) = (1, n.x as usize, (n.x * n.y) as usize);
                    quad(at + dx, [at, at - dy, at - dy - dz, at - dz]);
                    quad(at + dy, [at, at - dx, at - dx - dz, at - dz]);
                    quad(at + dz, [at, at - dx, at - dx - dy, at - dy]);
                }
            }
        }
    }

    fn quad(&mut self, corners: [Vec3; 4]) {
        let [a, b, c, _] = corners;
        let normal = (b - a).cross(c - a).normalize();
        let first = self.vertices.len() as u32;
        self.vertices.extend(corners.map(|pos| Vertex { pos, normal }));
        self.indices.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
    }
}

/// The board with a bevelled frame. Its top is at 0.
pub fn board() -> Mesh {
    let mut mesh = Mesh::default();
    let ring = |r: f32, y: f32| [vec3(-r, y, r), vec3(r, y, r), vec3(r, y, -r), vec3(-r, y, -r)];
    let rings = [ring(FRAME - 0.05, 0.0), ring(FRAME, -0.05), ring(FRAME, -THICK)];
    mesh.quad(rings[0]);
    for pair in rings.windows(2) {
        for i in 0..4 {
            let j = (i + 1) % 4;
            mesh.quad([pair[1][i], pair[1][j], pair[0][j], pair[0][i]]);
        }
    }
    mesh
}

pub fn table() -> Mesh {
    let mut mesh = Mesh::default();
    let r = 9.0;
    mesh.quad([vec3(-r, -THICK, r), vec3(r, -THICK, r), vec3(r, -THICK, -r), vec3(-r, -THICK, -r)]);
    mesh
}

/// An arrow that arches over the pieces.
pub fn arrow(from: Vec3, to: Vec3) -> Mesh {
    const STEPS: usize = 28;
    const SIDES: usize = 12;
    let mut mesh = Mesh::default();
    let flat = vec3(to.x - from.x, 0.0, to.z - from.z);
    let rise = 0.30 + 0.13 * flat.length();
    let top = (from + to) / 2.0 + Vec3::Y * ((from.y - to.y).abs() / 2.0 + rise * 2.0);
    let on = |t: f32| from * (1.0 - t) * (1.0 - t) + top * 2.0 * t * (1.0 - t) + to * t * t;
    let across = flat.cross(Vec3::Y).normalize_or(Vec3::X);
    // The head takes the last stretch, whatever the arrow's length.
    let length: f32 = (0..STEPS).map(|i| on(i as f32 / 28.0).distance(on((i + 1) as f32 / 28.0))).sum();
    let neck = 1.0 - (0.34 / length).min(0.5);
    let mut rows: Vec<(Vec3, f32)> = (0..=STEPS)
        .map(|i| {
            let t = i as f32 / STEPS as f32;
            (on(t * neck), 0.028 + 0.026 * t)
        })
        .collect();
    let end = on(neck);
    rows.extend([(end, 0.135), (to, 0.0)]);
    let head = (to - end).normalize_or(Vec3::NEG_Y);
    for (i, pair) in rows.windows(2).enumerate() {
        let along = if i > STEPS { head } else { (rows[i + 1].0 - rows[i].0).normalize_or(head) };
        let along = if along.length_squared() > 0.0 { along } else { head };
        let up = across.cross(along).normalize_or(Vec3::Y);
        let first = mesh.vertices.len() as u32;
        // The back of the head faces backwards; the head's sides lean forwards.
        let lean = if i == STEPS { -head * 9.0 } else { along * ((pair[0].1 - pair[1].1) / 0.34) };
        for &(at, radius) in pair {
            for k in 0..=SIDES {
                let (s, c) = (k as f32 / SIDES as f32 * TAU).sin_cos();
                let out = across * c + up * s;
                mesh.vertices.push(Vertex { pos: at + out * radius, normal: (out + lean).normalize() });
            }
        }
        let row = SIDES as u32 + 1;
        for k in 0..SIDES as u32 {
            let a = first + k;
            mesh.indices.extend([a, a + row, a + 1, a + 1, a + row, a + row + 1]);
        }
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_piece_is_whole_and_fits_its_square() {
        for kind in Piece::ALL {
            let mesh = piece(kind);
            assert!(mesh.indices.len() > 3000);
            assert!(mesh.indices.iter().all(|&i| (i as usize) < mesh.vertices.len()), "{kind:?} has a hole");
            let top = mesh.vertices.iter().map(|v| v.pos.y).fold(0.0, f32::max);
            assert!((top - height(kind)).abs() < 0.03, "{kind:?} is {top} tall");
            for v in &mesh.vertices {
                assert!(v.pos.x.hypot(v.pos.z) < 0.45 && v.pos.y >= -0.001, "{kind:?} sticks out at {}", v.pos);
                assert!((v.normal.length() - 1.0).abs() < 0.01, "{kind:?} has a bad normal");
            }
        }
    }
}
