//! The launcher's icons, drawn with lines: no emoji or symbol characters, which Windows draws
//! in colour from its emoji font and which do not match the rest of the window.

use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    Home,
    Settings,
    Download,
    Help,
    Play,
    Version,
    Pulse,
    Bolt,
    Check,
    Back,
    Folder,
    Copy,
    Chip,
    Refresh,
}

/// Draws `icon` in `rect` (square, any size), with lines `color`.
pub fn paint(p: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let s = rect.width().min(rect.height());
    let c = rect.center();
    // Points on a 24-unit grid centred in the rect, like the design's SVG icons.
    let at = |x: f32, y: f32| -> Pos2 { c + vec2((x - 12.0) * s / 24.0, (y - 12.0) * s / 24.0) };
    let w = (s / 12.0).max(1.4);
    let line = |pts: &[(f32, f32)]| {
        Shape::line(
            pts.iter().map(|&(x, y)| at(x, y)).collect(),
            Stroke::new(w, color),
        )
    };
    let closed = |pts: &[(f32, f32)]| {
        Shape::closed_line(
            pts.iter().map(|&(x, y)| at(x, y)).collect(),
            Stroke::new(w, color),
        )
    };
    let r = |u: f32| u * s / 24.0;
    match icon {
        Icon::Home => {
            p.add(closed(&[
                (3.5, 11.0),
                (12.0, 4.0),
                (20.5, 11.0),
                (20.5, 20.0),
                (14.5, 20.0),
                (14.5, 14.5),
                (9.5, 14.5),
                (9.5, 20.0),
                (3.5, 20.0),
            ]));
        }
        Icon::Settings => {
            p.circle_stroke(at(12.0, 12.0), r(3.2), Stroke::new(w, color));
            p.circle_stroke(at(12.0, 12.0), r(7.0), Stroke::new(w, color));
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                let (sin, cos) = a.sin_cos();
                p.line_segment(
                    [
                        at(12.0 + cos * 7.0, 12.0 + sin * 7.0),
                        at(12.0 + cos * 9.6, 12.0 + sin * 9.6),
                    ],
                    Stroke::new(w * 1.4, color),
                );
            }
        }
        Icon::Download => {
            p.add(line(&[(12.0, 3.5), (12.0, 15.0)]));
            p.add(line(&[(7.0, 10.5), (12.0, 15.5), (17.0, 10.5)]));
            p.add(line(&[
                (4.0, 16.5),
                (4.0, 20.0),
                (20.0, 20.0),
                (20.0, 16.5),
            ]));
        }
        Icon::Help => {
            p.circle_stroke(at(12.0, 12.0), r(9.0), Stroke::new(w, color));
            p.add(line(&[
                (9.4, 9.4),
                (10.0, 8.0),
                (12.0, 7.2),
                (14.0, 8.0),
                (14.6, 9.6),
                (13.8, 11.2),
                (12.0, 12.4),
                (12.0, 14.0),
            ]));
            p.circle_filled(at(12.0, 17.0), w * 0.8, color);
        }
        Icon::Play => {
            p.add(Shape::convex_polygon(
                vec![at(8.0, 5.0), at(19.0, 12.0), at(8.0, 19.0)],
                color,
                Stroke::NONE,
            ));
        }
        Icon::Version => {
            p.add(closed(&[
                (12.0, 3.0),
                (20.0, 7.0),
                (20.0, 17.0),
                (12.0, 21.0),
                (4.0, 17.0),
                (4.0, 7.0),
            ]));
            p.add(line(&[(4.0, 7.0), (12.0, 11.0), (20.0, 7.0)]));
            p.add(line(&[(12.0, 11.0), (12.0, 21.0)]));
        }
        Icon::Pulse => {
            p.add(line(&[
                (3.0, 12.0),
                (7.0, 12.0),
                (10.0, 5.0),
                (14.0, 19.0),
                (17.0, 12.0),
                (21.0, 12.0),
            ]));
        }
        Icon::Bolt => {
            p.add(closed(&[
                (13.0, 2.5),
                (5.0, 13.5),
                (11.5, 13.5),
                (10.5, 21.5),
                (19.0, 10.5),
                (12.5, 10.5),
            ]));
        }
        Icon::Check => {
            p.add(line(&[(5.0, 12.5), (10.0, 17.5), (19.5, 7.0)]));
        }
        Icon::Back => {
            p.add(line(&[(9.0, 5.0), (4.5, 9.5), (9.0, 14.0)]));
            p.add(line(&[
                (4.5, 9.5),
                (14.0, 9.5),
                (17.0, 10.5),
                (19.0, 13.0),
                (19.0, 15.5),
                (17.0, 18.5),
                (14.0, 19.5),
                (9.0, 19.5),
            ]));
        }
        Icon::Folder => {
            p.add(closed(&[
                (3.0, 6.0),
                (9.5, 6.0),
                (11.5, 8.5),
                (21.0, 8.5),
                (21.0, 19.0),
                (3.0, 19.0),
            ]));
        }
        Icon::Copy => {
            p.rect_stroke(
                Rect::from_min_max(at(9.0, 9.0), at(20.0, 20.0)),
                r(2.0),
                Stroke::new(w, color),
                eframe::egui::StrokeKind::Middle,
            );
            p.add(line(&[
                (15.0, 5.5),
                (15.0, 4.0),
                (4.0, 4.0),
                (4.0, 15.0),
                (5.5, 15.0),
            ]));
        }
        Icon::Chip => {
            p.rect_stroke(
                Rect::from_min_max(at(6.0, 6.0), at(18.0, 18.0)),
                r(2.0),
                Stroke::new(w, color),
                eframe::egui::StrokeKind::Middle,
            );
            p.rect_filled(
                Rect::from_min_max(at(9.5, 9.5), at(14.5, 14.5)),
                r(1.0),
                color,
            );
            for k in [9.0, 12.0, 15.0] {
                p.add(line(&[(k, 3.0), (k, 6.0)]));
                p.add(line(&[(k, 18.0), (k, 21.0)]));
                p.add(line(&[(3.0, k), (6.0, k)]));
                p.add(line(&[(18.0, k), (21.0, k)]));
            }
        }
        Icon::Refresh => {
            let pts: Vec<Pos2> = (0..=20)
                .map(|i| {
                    let a = (-60.0 + i as f32 * 14.5_f32).to_radians();
                    at(12.0 + 8.0 * a.cos(), 12.0 + 8.0 * a.sin())
                })
                .collect();
            let end = *pts.last().unwrap();
            p.add(Shape::line(pts, Stroke::new(w, color)));
            p.add(Shape::line(
                vec![
                    end + vec2(-r(4.5), -r(0.5)),
                    end,
                    end + vec2(r(0.5), -r(4.5)),
                ],
                Stroke::new(w, color),
            ));
        }
    }
    let _ = pos2;
}
