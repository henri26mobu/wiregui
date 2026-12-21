// Line icons drawn with the painter, in place of the emoji font glyphs.
// Each icon fits in a 16 x 16 box centred on `c`, 1.5 px strokes in the text colour.
use eframe::egui::{self, Color32, Pos2, Rect, Shape, Stroke, vec2};
use std::f32::consts::PI;

#[derive(Clone, Copy)]
pub enum Icon {
    Plus,
    Trash,
    Eye,
    EyeOff,
    Download,
    Qr,
    Sun,
    Moon,
    Layers,
}

// points of an arc from angle a0 to a1 (radians, y axis pointing down)
fn arc(c: Pos2, r: f32, a0: f32, a1: f32, n: usize) -> Vec<Pos2> {
    (0..=n)
        .map(|i| {
            let a = a0 + (a1 - a0) * i as f32 / n as f32;
            c + vec2(a.cos(), a.sin()) * r
        })
        .collect()
}

pub fn paint(p: &egui::Painter, c: Pos2, icon: Icon, color: Color32) {
    let s = Stroke::new(1.5, color);
    let at = |x: f32, y: f32| c + vec2(x, y);
    let line = |pts: Vec<Pos2>| {
        p.add(Shape::line(pts, s));
    };
    let closed = |pts: Vec<Pos2>| {
        p.add(Shape::closed_line(pts, s));
    };
    match icon {
        Icon::Plus => {
            line(vec![at(-5.5, 0.0), at(5.5, 0.0)]);
            line(vec![at(0.0, -5.5), at(0.0, 5.5)]);
        }
        Icon::Trash => {
            line(vec![at(-6.0, -4.5), at(6.0, -4.5)]);
            line(vec![
                at(-2.5, -4.5),
                at(-2.0, -6.5),
                at(2.0, -6.5),
                at(2.5, -4.5),
            ]);
            line(vec![
                at(-4.8, -4.5),
                at(-4.0, 6.5),
                at(4.0, 6.5),
                at(4.8, -4.5),
            ]);
            line(vec![at(-1.5, -2.0), at(-1.3, 4.0)]);
            line(vec![at(1.5, -2.0), at(1.3, 4.0)]);
        }
        Icon::Eye | Icon::EyeOff => {
            // almond: two parabolas meeting at the corners
            let n = 16;
            let mut pts: Vec<Pos2> = (0..=n)
                .map(|i| {
                    let x = -7.0 + 14.0 * i as f32 / n as f32;
                    at(x, -4.5 * (1.0 - (x / 7.0).powi(2)))
                })
                .collect();
            pts.extend((1..n).rev().map(|i| {
                let x = -7.0 + 14.0 * i as f32 / n as f32;
                at(x, 4.5 * (1.0 - (x / 7.0).powi(2)))
            }));
            closed(pts);
            p.circle_stroke(c, 2.0, s);
            if matches!(icon, Icon::EyeOff) {
                line(vec![at(-6.0, 6.0), at(6.0, -6.0)]);
            }
        }
        Icon::Download => {
            line(vec![at(0.0, -6.5), at(0.0, 2.5)]);
            line(vec![at(-3.5, -1.0), at(0.0, 2.5), at(3.5, -1.0)]);
            line(vec![
                at(-6.0, 3.5),
                at(-6.0, 6.5),
                at(6.0, 6.5),
                at(6.0, 3.5),
            ]);
        }
        Icon::Qr => {
            // three finder squares and a few modules
            for (x, y) in [(-6.0, -6.0), (1.5, -6.0), (-6.0, 1.5)] {
                closed(vec![
                    at(x, y),
                    at(x + 4.5, y),
                    at(x + 4.5, y + 4.5),
                    at(x, y + 4.5),
                ]);
                p.rect_filled(
                    Rect::from_center_size(at(x + 2.25, y + 2.25), vec2(1.6, 1.6)),
                    0.0,
                    color,
                );
            }
            for (x, y) in [(2.5, 2.5), (5.2, 2.5), (5.2, 5.2), (2.5, 5.2)] {
                if (x, y) != (5.2, 2.5) {
                    p.rect_filled(Rect::from_center_size(at(x, y), vec2(1.8, 1.8)), 0.0, color);
                }
            }
        }
        Icon::Sun => {
            p.circle_stroke(c, 3.0, s);
            for k in 0..8 {
                let d = vec2((k as f32 * PI / 4.0).cos(), (k as f32 * PI / 4.0).sin());
                line(vec![c + d * 5.0, c + d * 7.0]);
            }
        }
        Icon::Moon => {
            // crescent: outer circle minus the same circle shifted up-right
            let (r, v) = (6.0f32, vec2(3.5, -3.5));
            let d = v.length();
            let toward = (-v).angle();
            let outer = (-d / (2.0 * r)).acos();
            let inner = (d / (2.0 * r)).acos();
            let mut pts = arc(c, r, toward - outer, toward + outer, 24);
            pts.extend(
                arc(c + v, r, toward + inner, toward - inner, 12)
                    .into_iter()
                    .skip(1),
            );
            pts.pop();
            closed(pts);
        }
        Icon::Layers => {
            closed(vec![
                at(0.0, -6.0),
                at(7.0, -2.5),
                at(0.0, 1.0),
                at(-7.0, -2.5),
            ]);
            line(vec![at(-7.0, 1.5), at(0.0, 5.0), at(7.0, 1.5)]);
        }
    }
}
