//! The badges that stand for how good a move was. Each is drawn here from lines and circles.

use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, vec2};

use crate::{coach::review::Grade, look::grade_color};

const PALE: Color32 = Color32::WHITE;
const INK: Color32 = Color32::from_rgb(0x1A, 0x1C, 0x20);

/// Draws symbols in units of the badge's radius, from its centre.
struct Pen<'a> {
    painter: &'a Painter,
    center: Pos2,
    radius: f32,
    color: Color32,
}

impl Pen<'_> {
    fn at(&self, x: f32, y: f32) -> Pos2 {
        self.center + vec2(x, y) * self.radius
    }

    fn dot(&self, x: f32, y: f32, r: f32) {
        self.painter.circle_filled(self.at(x, y), r * self.radius, self.color);
    }

    /// A line with round ends.
    fn line(&self, points: &[(f32, f32)], width: f32) {
        let path = points.iter().map(|&(x, y)| self.at(x, y)).collect();
        self.painter.add(Shape::line(path, Stroke::new(width * self.radius, self.color)));
        for &(x, y) in [points.first(), points.last()].into_iter().flatten() {
            self.dot(x, y, width / 2.0);
        }
    }

    fn shape(&self, points: &[(f32, f32)]) {
        let path = points.iter().map(|&(x, y)| self.at(x, y)).collect();
        self.painter.add(Shape::convex_polygon(path, self.color, Stroke::NONE));
    }

    fn exclamation(&self, x: f32) {
        self.line(&[(x, -0.48), (x, 0.08)], 0.25);
        self.dot(x, 0.48, 0.15);
    }

    fn question(&self, x: f32) {
        let bend = (0..=10).map(|i| {
            let turn = (190.0 + 24.0 * i as f32).to_radians();
            (x + 0.25 * turn.cos(), -0.28 + 0.25 * turn.sin())
        });
        self.line(&bend.chain([(x, 0.13)]).collect::<Vec<_>>(), 0.2);
        self.dot(x, 0.48, 0.14);
    }

    fn star(&self) {
        let point = |i: usize, r: f32| {
            let turn = (36.0 * i as f32 - 90.0).to_radians();
            (r * turn.cos(), r * turn.sin() + 0.04)
        };
        self.shape(&[1, 3, 5, 7, 9].map(|i| point(i, 0.34)));
        for tip in [0, 2, 4, 6, 8] {
            // The base reaches inwards, so that no seam shows.
            self.shape(&[point(tip + 9, 0.32), point(tip, 0.72), point(tip + 1, 0.32), (0.0, 0.04)]);
        }
    }
}

pub fn paint(painter: &Painter, center: Pos2, radius: f32, grade: Grade) {
    let fill = grade_color(grade);
    let tile = Rect::from_center_size(center, Vec2::splat(radius * 2.0));
    let round = radius * 0.62;
    painter.rect_filled(tile, round, fill);
    painter.rect_stroke(tile, round, Stroke::new(radius * 0.09, fill.lerp_to_gamma(INK, 0.35)), StrokeKind::Inside);
    let bright = 0.3 * f32::from(fill.r()) + 0.59 * f32::from(fill.g()) + 0.11 * f32::from(fill.b());
    let pen = Pen { painter, center, radius, color: if bright > 150.0 { INK } else { PALE } };
    match grade {
        Grade::Brilliant => {
            pen.exclamation(-0.26);
            pen.exclamation(0.26);
        }
        Grade::Great => pen.exclamation(0.0),
        Grade::Best => pen.star(),
        Grade::Excellent => {
            pen.line(&[(-0.4, 0.0), (0.0, -0.4), (0.4, 0.0)], 0.22);
            pen.line(&[(-0.4, 0.44), (0.0, 0.04), (0.4, 0.44)], 0.22);
        }
        Grade::Good => pen.line(&[(-0.42, 0.05), (-0.1, 0.36), (0.44, -0.32)], 0.24),
        Grade::Book => {
            pen.shape(&[(-0.6, -0.42), (-0.07, -0.26), (-0.07, 0.48), (-0.6, 0.32)]);
            pen.shape(&[(0.07, -0.26), (0.6, -0.42), (0.6, 0.32), (0.07, 0.48)]);
        }
        Grade::Inaccuracy => {
            pen.question(-0.28);
            pen.exclamation(0.36);
        }
        Grade::Mistake => pen.question(0.0),
        Grade::Miss => {
            pen.line(&[(-0.34, -0.34), (0.34, 0.34)], 0.25);
            pen.line(&[(0.34, -0.34), (-0.34, 0.34)], 0.25);
        }
        Grade::Blunder => {
            pen.question(-0.33);
            pen.question(0.33);
        }
    }
}
