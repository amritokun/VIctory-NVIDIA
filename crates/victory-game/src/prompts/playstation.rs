//! PlayStation symbols in place of the letters of the title's Xbox button
//! pictures.
//!
//! Only the letters change: each icon keeps its back shape (the button's
//! frame), any shapes between, and the colour of the letters. A, B, X and Y
//! become cross, circle, square and triangle, drawn here from lines and
//! arcs as thin outlines, about half their disc across and centred in it.
//! LB, RB, LT and RT read L1, R1, L2 and R2 in the host's font, in the room of
//! the title's own lettering. View becomes the touchpad. Menu keeps its
//! picture (its three lines are those of Options), as do the sticks and the
//! direction pad.

use std::collections::HashMap;
use std::f64::consts::{FRAC_1_SQRT_2, TAU};

use victory_core::pad::PadControl;
use victory_formats::gfx::{self, Contour, Edge, Movie, Point, ShapeBody};

use super::{EmPoint, Glyph, Icons, Refusal, controls, read_icons};

/// A point in twips, y down, before it is rounded.
type Twips = [f64; 2];

/// The share of its disc a letter of the title's button pictures takes
/// (14 to 15 of 30 to 33 pixels at 1440p, Series 1.0.2.1). The symbols are
/// sized against the disc found from it.
const LETTER_IN_DISC: f64 = 0.46;
/// Each symbol's own bounds, as a share of the disc: thin outlines with
/// room inside, as a PlayStation pad's symbols are drawn. The circle's
/// diameter, the triangle's width, the square's side and the cross's.
const CIRCLE: f64 = 0.54;
const TRIANGLE: f64 = 0.56;
const SQUARE: f64 = 0.46;
const CROSS: f64 = 0.48;
/// Every symbol's stroke, and the cross's bars, as a share of the disc.
const STROKE: f64 = 0.07;
/// The triangle's height, as a share of its width.
const TRIANGLE_HEIGHT: f64 = 6.0 / 7.0;
/// How far the triangle's bounds are raised from the frame's middle, as a
/// share of its height, so that it looks centred (its centroid is low in
/// its bounds).
const TRIANGLE_RAISE: f64 = 1.0 / 12.0;
/// The touchpad: a wide, shallow rounded rectangle, its width and height
/// as shares of the disc and its corners' radius as a share of its height,
/// outlined with the symbols' stroke.
const TOUCHPAD_WIDTH: f64 = 0.60;
const TOUCHPAD_HEIGHT: f64 = 0.30;
const TOUCHPAD_CORNER: f64 = 0.25;

/// The face buttons' symbols.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Symbol {
    Cross,
    Circle,
    Square,
    Triangle,
}

/// What an icon becomes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Redraw {
    /// The front shape becomes the symbol.
    Face(Symbol),
    /// The front shape becomes the lettering, in its own room.
    Bumper(&'static str),
    /// The two front shapes, the title's two letters, become the two
    /// characters, in the room of both.
    Trigger(&'static str),
    /// The front shape becomes the touchpad.
    Touchpad,
}

fn redraw(controls: &[PadControl]) -> Option<Redraw> {
    use PadControl as C;
    Some(match controls {
        [C::A] => Redraw::Face(Symbol::Cross),
        [C::B] => Redraw::Face(Symbol::Circle),
        [C::X] => Redraw::Face(Symbol::Square),
        [C::Y] => Redraw::Face(Symbol::Triangle),
        [C::LeftShoulder] => Redraw::Bumper("L1"),
        [C::RightShoulder] => Redraw::Bumper("R1"),
        [C::LeftTrigger] => Redraw::Trigger("L2"),
        [C::RightTrigger] => Redraw::Trigger("R2"),
        [C::View] => Redraw::Touchpad,
        _ => return None,
    })
}

/// Twice the signed area of a polygon: above zero when it runs clockwise
/// on the screen (y down).
fn turning(points: &[Twips]) -> f64 {
    let next = points.iter().cycle().skip(1);
    points
        .iter()
        .zip(next)
        .map(|(a, b)| a[0] * b[1] - b[0] * a[1])
        .sum()
}

/// A closed polygon through `points`, turned clockwise for a filled outline
/// or the other way for a hole, as [`gfx::shape`] fills them.
fn polygon(points: &[Twips], filled: bool) -> Contour<Twips> {
    let mut points = points.to_vec();
    if (turning(&points) > 0.0) != filled {
        points.reverse();
    }
    let start = points[0];
    Contour {
        start,
        edges: points[1..]
            .iter()
            .chain([&start])
            .map(|&point| Edge::Line(point))
            .collect(),
    }
}

/// A circle of eight curves, clockwise when `filled`.
fn circle(middle: Twips, radius: f64, filled: bool) -> Contour<Twips> {
    const CURVES: u32 = 8;
    let step = TAU / f64::from(CURVES) * if filled { 1.0 } else { -1.0 };
    let reach = radius / (step / 2.0).cos();
    let at = |angle: f64, from: f64| {
        [
            middle[0] + from * angle.cos(),
            middle[1] + from * angle.sin(),
        ]
    };
    let start = at(0.0, radius);
    let edges = (1..=CURVES)
        .map(|index| Edge::Curve {
            control: at((f64::from(index) - 0.5) * step, reach),
            to: if index == CURVES {
                start
            } else {
                at(f64::from(index) * step, radius)
            },
        })
        .collect();
    Contour { start, edges }
}

/// The same outline run the other way, which turns a filled one into a
/// hole.
fn reversed(contour: &Contour<Twips>) -> Contour<Twips> {
    let ends: Vec<Twips> = std::iter::once(contour.start)
        .chain(contour.edges.iter().map(|edge| edge.points()[1]))
        .collect();
    let edges = contour
        .edges
        .iter()
        .zip(&ends)
        .rev()
        .map(|(edge, &from)| match *edge {
            Edge::Line(_) => Edge::Line(from),
            Edge::Curve { control, .. } => Edge::Curve { control, to: from },
        })
        .collect();
    Contour {
        start: ends[ends.len() - 1],
        edges,
    }
}

/// The triangle's three corners, apex first, `width` wide, its bounds
/// raised from `middle` so that it looks centred there.
fn triangle_corners(middle: Twips, width: f64) -> [Twips; 3] {
    let height = width * TRIANGLE_HEIGHT;
    let [x, y] = [middle[0], middle[1] - height * TRIANGLE_RAISE];
    [
        [x, y - height / 2.0],
        [x + width / 2.0, y + height / 2.0],
        [x - width / 2.0, y + height / 2.0],
    ]
}

/// `corners` drawn in by `by` on every side: scaled about their incentre.
fn inset(corners: [Twips; 3], by: f64) -> [Twips; 3] {
    let length = |a: Twips, b: Twips| (a[0] - b[0]).hypot(a[1] - b[1]);
    let [a, b, c] = corners;
    let sides = [length(b, c), length(c, a), length(a, b)];
    let perimeter: f64 = sides.iter().sum();
    let centre = [0, 1].map(|axis| {
        sides
            .iter()
            .zip(corners)
            .map(|(side, corner)| side * corner[axis])
            .sum::<f64>()
            / perimeter
    });
    let inradius = turning(&corners).abs() / perimeter;
    let scale = (inradius - by) / inradius;
    corners.map(|corner| [0, 1].map(|axis| centre[axis] + (corner[axis] - centre[axis]) * scale))
}

/// A face button's symbol around `middle`, in a disc `disc` across.
fn symbol(symbol: Symbol, middle: Twips, disc: f64) -> Vec<Contour<Twips>> {
    let stroke = disc * STROKE;
    let [x, y] = middle;
    match symbol {
        Symbol::Cross => {
            // A plus of arms `reach` long and `stroke` wide, with flat ends,
            // turned an eighth of a turn: its corners then reach half the
            // cross's side.
            let half = stroke / 2.0;
            let reach = disc * CROSS * FRAC_1_SQRT_2 - half;
            let plus = [
                [half, reach],
                [half, half],
                [reach, half],
                [reach, -half],
                [half, -half],
                [half, -reach],
                [-half, -reach],
                [-half, -half],
                [-reach, -half],
                [-reach, half],
                [-half, half],
                [-half, reach],
            ];
            let turned =
                plus.map(|[u, v]| [x + (u - v) * FRAC_1_SQRT_2, y + (u + v) * FRAC_1_SQRT_2]);
            vec![polygon(&turned, true)]
        }
        Symbol::Circle => {
            let radius = disc * CIRCLE / 2.0;
            vec![
                circle(middle, radius, true),
                circle(middle, radius - stroke, false),
            ]
        }
        Symbol::Square => {
            let half = disc * SQUARE / 2.0;
            vec![
                rectangle(middle, [half; 2], 0.0, true),
                rectangle(middle, [half - stroke; 2], 0.0, false),
            ]
        }
        Symbol::Triangle => {
            let corners = triangle_corners(middle, disc * TRIANGLE);
            vec![
                polygon(&corners, true),
                polygon(&inset(corners, stroke), false),
            ]
        }
    }
}

/// A rectangle around `middle`, `half` its width and height, with corners
/// rounded by `radius`; clockwise when `filled`, a hole otherwise.
fn rectangle(middle: Twips, half: [f64; 2], radius: f64, filled: bool) -> Contour<Twips> {
    let [x, y] = middle;
    let (left, right, top, bottom) = (x - half[0], x + half[0], y - half[1], y + half[1]);
    let corner = |control: Twips, to: Twips| {
        if radius > 0.0 {
            Edge::Curve { control, to }
        } else {
            Edge::Line(to)
        }
    };
    let start = [left + radius, top];
    let outline = Contour {
        start,
        edges: vec![
            Edge::Line([right - radius, top]),
            corner([right, top], [right, top + radius]),
            Edge::Line([right, bottom - radius]),
            corner([right, bottom], [right - radius, bottom]),
            Edge::Line([left + radius, bottom]),
            corner([left, bottom], [left, bottom - radius]),
            Edge::Line([left, top + radius]),
            corner([left, top], start),
        ],
    };
    if filled { outline } else { reversed(&outline) }
}

/// The touchpad around `middle`, in a disc `disc` across: a wide, shallow
/// rounded rectangle outlined with the symbols' stroke.
fn touchpad(middle: Twips, disc: f64) -> Vec<Contour<Twips>> {
    let stroke = disc * STROKE;
    let half = [disc * TOUCHPAD_WIDTH / 2.0, disc * TOUCHPAD_HEIGHT / 2.0];
    let radius = disc * TOUCHPAD_HEIGHT * TOUCHPAD_CORNER;
    // The hole's corners are rounded in the same proportion.
    let inner = half.map(|side| side - stroke);
    vec![
        rectangle(middle, half, radius, true),
        rectangle(middle, inner, radius * inner[1] / half[1], false),
    ]
}

/// The left, top, right and bottom edges of a shape or of contours.
type Room = [f64; 4];

fn middle([left, top, right, bottom]: Room) -> Twips {
    [(left + right) / 2.0, (top + bottom) / 2.0]
}

/// The characters of `text` set in one row from `glyphs`, each its own
/// contours, y down from the baseline; and the room they take.
fn set(text: &str, glyphs: &HashMap<char, Glyph>) -> Option<(Vec<Vec<Contour<EmPoint>>>, Room)> {
    let mut pen = 0.0;
    let mut characters = Vec::new();
    for character in text.chars() {
        let glyph = glyphs.get(&character)?;
        let place = |[x, y]: EmPoint| [x + pen, -y];
        characters.push(
            glyph
                .contours
                .iter()
                .map(|contour| contour.map(place))
                .collect::<Vec<_>>(),
        );
        pen += glyph.advance_ems;
    }
    let room = characters.iter().flatten().flat_map(Contour::points).fold(
        [f64::MAX, f64::MAX, f64::MIN, f64::MIN],
        |[l, t, r, b], [x, y]| [l.min(x), t.min(y), r.max(x), b.max(y)],
    );
    (room[2] > room[0] && room[3] > room[1]).then_some((characters, room))
}

/// `text` from `glyphs`, as large as fits in `room` and centred in it,
/// each character's contours apart.
fn lettering(
    text: &str,
    glyphs: &HashMap<char, Glyph>,
    room: Room,
) -> Option<Vec<Vec<Contour<Twips>>>> {
    let (characters, own) = set(text, glyphs)?;
    let scale =
        ((room[2] - room[0]) / (own[2] - own[0])).min((room[3] - room[1]) / (own[3] - own[1]));
    let (to, from) = (middle(room), middle(own));
    let place = |[x, y]: EmPoint| [to[0] + (x - from[0]) * scale, to[1] + (y - from[1]) * scale];
    Some(
        characters
            .iter()
            .map(|contours| contours.iter().map(|contour| contour.map(place)).collect())
            .collect(),
    )
}

// Every point lies near the title's own icons, so the conversion keeps it.
#[expect(clippy::cast_possible_truncation, reason = "a position near one icon")]
fn rounded(contours: &[Contour<Twips>]) -> Vec<Contour> {
    contours
        .iter()
        .map(|contour| {
            contour.map(|[x, y]| Point {
                x: x.round() as i32,
                y: y.round() as i32,
            })
        })
        .collect()
}

/// A shape's room and the colour of its fill, when that is one colour.
fn look(movie: &Movie, shape: u16) -> Option<(Room, [u8; 4])> {
    let look = movie.shape_look(shape)?;
    let room = [look.low.x, look.low.y, look.high.x, look.high.y].map(f64::from);
    (room[2] > room[0] && room[3] > room[1]).then_some((room, look.rgba?))
}

/// The new bodies of one icon's shapes, back to front; `None` when the icon
/// keeps its picture.
fn redrawn(
    movie: &Movie,
    redraw: Redraw,
    shapes: &[u16],
    glyphs: &HashMap<char, Glyph>,
) -> Option<Vec<ShapeBody>> {
    let [back, .., front] = *shapes else {
        return None;
    };
    let (frame, _) = look(movie, back)?;
    let (room, rgba) = look(movie, front)?;
    let drawn = |contours: &[Contour<Twips>]| gfx::shape(front, rgba, &rounded(contours));
    // The disc, from the letter's height; the View picture is about as tall
    // as a letter.
    let disc = (room[3] - room[1]) / LETTER_IN_DISC;
    Some(match redraw {
        Redraw::Face(face) => vec![drawn(&symbol(face, middle(frame), disc))?],
        Redraw::Touchpad => vec![drawn(&touchpad(middle(frame), disc))?],
        Redraw::Bumper(text) => vec![drawn(&lettering(text, glyphs, room)?.concat())?],
        Redraw::Trigger(text) => {
            // The two front shapes, left one first.
            let [.., _, next, _] = *shapes else {
                return None;
            };
            let (other, other_rgba) = look(movie, next)?;
            let mut pair = [(next, other, other_rgba), (front, room, rgba)];
            pair.sort_by(|a, b| middle(a.1)[0].total_cmp(&middle(b.1)[0]));
            let both = [
                other[0].min(room[0]),
                other[1].min(room[1]),
                other[2].max(room[2]),
                other[3].max(room[3]),
            ];
            let [first, second] = <[_; 2]>::try_from(lettering(text, glyphs, both)?).ok()?;
            let [(left, _, left_rgba), (right, _, right_rgba)] = pair;
            vec![
                gfx::shape(left, left_rgba, &rounded(&first))?,
                gfx::shape(right, right_rgba, &rounded(&second))?,
            ]
        }
    })
}

/// `movie` with PlayStation symbols in the known icons, the lettering of
/// L1, R1, L2 and R2 drawn with `glyph`'s outlines.
#[cfg_attr(
    not(any(windows, test)),
    expect(dead_code, reason = "only the Windows hook draws the symbols")
)]
pub(crate) fn playstation(
    movie: &[u8],
    glyph: &dyn Fn(char) -> Option<Glyph>,
) -> Result<Vec<u8>, Refusal> {
    let Icons { movie, icons } = read_icons(movie)?;
    let glyphs: HashMap<char, Glyph> = "LR12"
        .chars()
        .filter_map(|character| Some((character, glyph(character)?)))
        .collect();
    let bodies: Vec<ShapeBody> = icons
        .iter()
        .filter_map(|(number, shapes)| {
            let redraw = redraw(controls(*number)?)?;
            redrawn(&movie, redraw, shapes, &glyphs)
        })
        .flatten()
        .collect();
    if bodies.is_empty() {
        return Err(Refusal::NothingDrawn);
    }
    movie.replace_shapes(&bodies).ok_or(Refusal::Unreadable)
}

#[cfg(test)]
mod tests {
    use victory_core::pad::PadControl;
    use victory_formats::gfx::{self, Contour, Edge, Movie, Point, ShapeLook};

    use super::super::fixtures::{icon_movie, known_icons};
    use super::super::{Glyph, ICONS, Refusal, controls};
    use super::{
        Redraw, Symbol, Twips, inset, playstation, polygon, redraw, rounded, symbol, touchpad,
        triangle_corners, turning,
    };

    const WHITE: [u8; 4] = [0xFF; 4];
    const LETTERS: [u8; 4] = [10, 20, 30, 0xFF];

    /// A shape of one rectangle in one colour.
    fn solid(id: u16, rgba: [u8; 4], [left, top, right, bottom]: [i32; 4]) -> gfx::ShapeBody {
        let point = |x, y| Point { x, y };
        let rectangle = Contour {
            start: point(left, top),
            edges: [
                point(right, top),
                point(right, bottom),
                point(left, bottom),
                point(left, top),
            ]
            .map(Edge::Line)
            .to_vec(),
        };
        gfx::shape(id, rgba, &[rectangle]).unwrap()
    }

    /// The icon number that pictures `wanted` alone.
    fn number_of(wanted: PadControl) -> u16 {
        let (number, _) = known_icons()
            .into_iter()
            .find(|&(number, _)| controls(number) == Some(&[wanted][..]))
            .unwrap();
        u16::try_from(number).unwrap()
    }

    /// The front shape of the icon of `wanted`: the fixtures give icon n the
    /// shapes 100n, 100n + 1 and 100n + 2, back to front.
    fn front(wanted: PadControl) -> u16 {
        100 * number_of(wanted) + 2
    }

    fn is_trigger(number: u32) -> bool {
        matches!(
            controls(number),
            Some([PadControl::LeftTrigger | PadControl::RightTrigger])
        )
    }

    /// The fixture icons drawn like the title's: a frame filling the
    /// 1280-twip cell, a shape, then the letter. A trigger's last two shapes
    /// are its two letters, the left one first.
    fn title_like() -> Vec<u8> {
        let fixture = icon_movie(&known_icons());
        let movie = Movie::parse(&fixture).unwrap();
        let bodies: Vec<_> = known_icons()
            .into_iter()
            .flat_map(|(number, shapes)| {
                let (next, front) = if is_trigger(number) {
                    ([300, 320, 600, 960], [680, 320, 980, 960])
                } else {
                    ([200, 200, 1080, 1080], [440, 320, 840, 960])
                };
                [
                    solid(shapes[0], WHITE, [0, 0, 1280, 1280]),
                    solid(shapes[1], LETTERS, next),
                    solid(shapes[2], LETTERS, front),
                ]
            })
            .collect();
        movie.replace_shapes(&bodies).unwrap()
    }

    /// A square half an em wide on the baseline, clockwise with y up.
    fn square(_: char) -> Option<Glyph> {
        Some(Glyph {
            contours: vec![Contour {
                start: [0.0, 0.0],
                edges: [[0.0, 0.5], [0.5, 0.5], [0.5, 0.0], [0.0, 0.0]]
                    .map(Edge::Line)
                    .to_vec(),
            }],
            advance_ems: 0.6,
        })
    }

    /// Each shape's look in a movie, by id.
    fn looks(movie: &[u8]) -> Vec<(u16, Option<ShapeLook>)> {
        let parsed = Movie::parse(movie).unwrap();
        let mut ids: Vec<u16> = parsed.shape_counts().keys().copied().collect();
        ids.sort_unstable();
        ids.into_iter()
            .map(|id| (id, parsed.shape_look(id)))
            .collect()
    }

    fn look(movie: &[u8], id: u16) -> Option<ShapeLook> {
        Movie::parse(movie).unwrap().shape_look(id)
    }

    #[test]
    fn only_the_letters_of_the_face_shoulder_and_view_buttons_change() {
        use PadControl as C;
        let original = title_like();

        let redrawn = playstation(&original, &square).unwrap();

        let changed: Vec<u16> = looks(&original)
            .into_iter()
            .zip(looks(&redrawn))
            .filter(|(before, after)| before != after)
            .map(|((id, _), _)| id)
            .collect();
        let mut expected: Vec<u16> = [
            C::A,
            C::B,
            C::X,
            C::Y,
            C::LeftShoulder,
            C::RightShoulder,
            C::View,
        ]
        .into_iter()
        .map(front)
        .collect();
        for trigger in [C::LeftTrigger, C::RightTrigger] {
            expected.extend([front(trigger) - 1, front(trigger)]);
        }
        expected.sort_unstable();
        assert_eq!(changed, expected);
        // Every new shape keeps the letters' colour.
        for id in expected {
            assert_eq!(look(&redrawn, id).unwrap().rgba, Some(LETTERS), "{id}");
        }
    }

    #[test]
    fn a_face_symbol_is_sized_against_the_disc_and_centred_in_the_frame() {
        let redrawn = playstation(&title_like(), &square).unwrap();

        // The letter was 640 twips tall, 46% of a 1391-twip disc, around the
        // frame's middle at 640. The cross is 48% of the disc (668), the
        // square 46% (640); the triangle 56% wide (779), 6/7 as tall (668),
        // and raised a twelfth of its height (56).
        let point = |x, y| Point { x, y };
        for (button, bounds) in [
            (PadControl::A, (point(306, 306), point(974, 974))),
            (PadControl::X, (point(320, 320), point(960, 960))),
            (PadControl::Y, (point(250, 250), point(1030, 918))),
        ] {
            let drawn = look(&redrawn, front(button)).unwrap();
            assert_eq!((drawn.low, drawn.high), bounds, "{button:?}");
        }
    }

    /// The top and bottom of contours' points.
    fn extent(contours: &[Contour<Twips>]) -> (f64, f64) {
        contours
            .iter()
            .flat_map(Contour::points)
            .fold((f64::MAX, f64::MIN), |(low, high), [_, y]| {
                (low.min(y), high.max(y))
            })
    }

    #[test]
    fn the_strokes_are_thin_and_every_hole_is_wide_open() {
        let disc = 1280.0;
        let stroke = disc * super::STROKE;
        assert!((0.065..=0.075).contains(&(stroke / disc)), "{stroke}");
        // The square's hole is one stroke in from each side, and the
        // circle's ring one stroke wide, 54% of the disc across.
        let square = symbol(Symbol::Square, [640.0; 2], disc);
        let (top, _) = extent(&square[1..]);
        assert!((top - (640.0 - disc * 0.23 + stroke)).abs() < 1e-9);
        let circle = symbol(Symbol::Circle, [640.0; 2], disc);
        assert!((circle[0].start[0] - circle[1].start[0] - stroke).abs() < 1e-9);
        assert!((circle[0].start[0] - 640.0 - disc * 0.27).abs() < 1e-9);
        // Every hole is more than half as tall as its outline.
        let mut drawn: Vec<(String, Vec<Contour<Twips>>)> =
            [Symbol::Circle, Symbol::Square, Symbol::Triangle]
                .into_iter()
                .map(|face| (format!("{face:?}"), symbol(face, [640.0; 2], disc)))
                .collect();
        drawn.push(("touchpad".to_owned(), touchpad([640.0; 2], disc)));
        for (name, contours) in &drawn {
            let (outer, inner) = (extent(&contours[..1]), extent(&contours[1..]));
            assert!((inner.1 - inner.0) / (outer.1 - outer.0) > 0.5, "{name}");
        }
    }

    #[test]
    fn the_touchpad_is_a_wide_shallow_rounded_rectangle() {
        let disc = 1000.0;
        let outline = touchpad([500.0; 2], disc);

        let xs = || outline[0].points().map(|[x, _]| x);
        let width = xs().fold(f64::MIN, f64::max) - xs().fold(f64::MAX, f64::min);
        let (top, bottom) = extent(&outline[..1]);
        assert!((width - 600.0).abs() < 1e-9 && (bottom - top - 300.0).abs() < 1e-9);
        // Four rounded corners, each a quarter of its height across.
        let curves = |contour: &Contour<Twips>| {
            contour
                .edges
                .iter()
                .filter(|edge| matches!(edge, Edge::Curve { .. }))
                .count()
        };
        assert_eq!((curves(&outline[0]), curves(&outline[1])), (4, 4));
        assert_eq!(outline[0].start, [200.0 + 75.0, 350.0]);
    }

    #[test]
    fn a_trigger_puts_its_two_characters_in_its_two_letters_room() {
        let redrawn = playstation(&title_like(), &square).unwrap();
        let trigger = front(PadControl::LeftTrigger);

        let left = look(&redrawn, trigger - 1).unwrap();
        let right = look(&redrawn, trigger).unwrap();

        // Two half-em squares 0.1 em apart, 1.1 ems wide, fill the 680
        // twips both letters spanned, around their middle.
        assert_eq!((left.low.x, right.high.x), (300, 980));
        assert!(left.high.x < right.low.x);
        for drawn in [left, right] {
            assert!((drawn.low.y + drawn.high.y - 2 * 640).abs() <= 1);
        }
    }

    #[test]
    fn an_icon_whose_letter_is_not_one_colour_keeps_its_picture() {
        let mut gradient = title_like();
        let id = front(PadControl::A);
        // The letter's fill made a gradient (type 0x10). The shape's tag
        // is a long header, a length, then the id, the bounds, the count of
        // fills and the first one's type.
        let header = ((32u16 << 6) | 0x3F).to_le_bytes();
        let tag = gradient
            .windows(8)
            .position(|bytes| bytes[..2] == header && bytes[6..] == id.to_le_bytes())
            .unwrap();
        let bounds = tag + 8;
        let width = usize::from(gradient[bounds] >> 3);
        let fill = bounds + (5 + 4 * width).div_ceil(8) + 1;
        gradient[fill] = 0x10;
        assert_eq!(look(&gradient, id).unwrap().rgba, None);

        let redrawn = playstation(&gradient, &square).unwrap();

        assert_eq!(look(&redrawn, id), look(&gradient, id));
    }

    #[test]
    fn lettering_without_glyphs_leaves_the_shoulders_alone() {
        let original = title_like();

        let redrawn = playstation(&original, &|_| None).unwrap();

        let bumper = front(PadControl::LeftShoulder);
        let cross = front(PadControl::A);
        assert_eq!(look(&redrawn, bumper), look(&original, bumper));
        assert_ne!(look(&redrawn, cross), look(&original, cross));
    }

    #[test]
    fn a_movie_that_is_not_the_icon_movie_or_has_no_letters_is_refused() {
        assert_eq!(playstation(b"GFX", &square), Err(Refusal::NotIconMovie));
        // The fixtures' own shapes have no bounds to read.
        assert_eq!(
            playstation(&icon_movie(&known_icons()), &square),
            Err(Refusal::NothingDrawn)
        );
    }

    #[test]
    fn every_symbol_is_filled_outside_and_hollow_inside() {
        let corners = |contour: &Contour<Twips>| -> Vec<Twips> {
            std::iter::once(contour.start)
                .chain(contour.edges.iter().map(|edge| edge.points()[1]))
                .collect()
        };
        let mut drawn: Vec<(String, Vec<Contour<Twips>>)> = [
            Symbol::Cross,
            Symbol::Circle,
            Symbol::Square,
            Symbol::Triangle,
        ]
        .into_iter()
        .map(|face| (format!("{face:?}"), symbol(face, [640.0, 640.0], 640.0)))
        .collect();
        drawn.push(("touchpad".to_owned(), touchpad([640.0; 2], 1280.0)));
        for (name, contours) in &drawn {
            assert!(turning(&corners(&contours[0])) > 0.0, "{name}");
            for hole in &contours[1..] {
                assert!(turning(&corners(hole)) < 0.0, "{name}");
            }
            // Closed once rounded, as a shape needs.
            assert!(gfx::shape(1, WHITE, &rounded(contours)).is_some(), "{name}");
        }
        assert_eq!(symbol(Symbol::Cross, [0.0; 2], 6.0).len(), 1);
        assert_eq!(touchpad([0.0; 2], 1280.0).len(), 2);
    }

    #[test]
    fn every_icon_becomes_a_symbol_a_label_or_keeps_its_picture() {
        use PadControl as C;
        for &(number, controls) in ICONS {
            let expected = match controls {
                [C::A] => Some(Redraw::Face(Symbol::Cross)),
                [C::B] => Some(Redraw::Face(Symbol::Circle)),
                [C::X] => Some(Redraw::Face(Symbol::Square)),
                [C::Y] => Some(Redraw::Face(Symbol::Triangle)),
                [C::LeftShoulder] => Some(Redraw::Bumper("L1")),
                [C::RightShoulder] => Some(Redraw::Bumper("R1")),
                [C::LeftTrigger] => Some(Redraw::Trigger("L2")),
                [C::RightTrigger] => Some(Redraw::Trigger("R2")),
                [C::View] => Some(Redraw::Touchpad),
                // Menu's three lines are those of Options; the sticks and
                // the direction pad look alike on both pads.
                _ => None,
            };
            assert_eq!(redraw(controls), expected, "icon {number}");
        }
        let redrawn: Vec<u32> = ICONS
            .iter()
            .filter(|(_, controls)| redraw(controls).is_some())
            .map(|&(number, _)| number)
            .collect();
        assert_eq!(redrawn, [30, 31, 32, 33, 34, 35, 36, 37, 39]);
    }

    #[test]
    fn every_drawn_outline_is_closed_and_stays_in_the_cell() {
        let in_cell = |point: Twips| point.iter().all(|&at| (0.0..=1280.0).contains(&at));
        let mut outlines: Vec<Vec<Contour<Twips>>> = [
            Symbol::Cross,
            Symbol::Circle,
            Symbol::Square,
            Symbol::Triangle,
        ]
        .into_iter()
        .map(|face| symbol(face, [640.0, 640.0], 640.0))
        .collect();
        outlines.push(touchpad([640.0, 640.0], 1280.0));
        for contours in &outlines {
            assert!(contours.iter().flat_map(Contour::points).all(in_cell));
            for contour in rounded(contours) {
                assert_eq!(contour.edges.last().unwrap().points()[1], contour.start);
            }
        }
        // And every shape of a redrawn movie, curves' controls included.
        let original = title_like();
        let redrawn = playstation(&original, &square).unwrap();
        for ((_, before), (id, after)) in looks(&original).into_iter().zip(looks(&redrawn)) {
            let after = after.unwrap();
            if Some(after) != before {
                assert!(after.low.x >= 0 && after.low.y >= 0, "{id}");
                assert!(after.high.x <= 1280 && after.high.y <= 1280, "{id}");
            }
        }
    }

    #[test]
    fn a_movie_with_too_few_icons_is_left_as_it_is() {
        // 19 known icons, the face buttons among them: some other movie.
        let mut icons = known_icons();
        icons.retain(|&(number, _)| number >= 21);
        icons.truncate(19);

        assert_eq!(
            playstation(&icon_movie(&icons), &square),
            Err(Refusal::NotIconMovie)
        );
    }

    #[test]
    fn the_triangle_is_drawn_in_evenly() {
        let corners = triangle_corners([0.0, 0.0], 600.0);
        let inner = inset(corners, 100.0);

        // Each inner corner lies 100 twips inside the two sides it meets.
        let distance = |point: Twips, a: Twips, b: Twips| {
            ((b[0] - a[0]) * (a[1] - point[1]) - (a[0] - point[0]) * (b[1] - a[1])).abs()
                / (b[0] - a[0]).hypot(b[1] - a[1])
        };
        for index in 0..3 {
            let (a, b) = (corners[index], corners[(index + 1) % 3]);
            for corner in [inner[index], inner[(index + 1) % 3]] {
                assert!((distance(corner, a, b) - 100.0).abs() < 1e-6);
            }
        }
        let filled = polygon(&corners, true);
        assert_eq!(filled.edges.last().unwrap().points()[1], filled.start);
    }
}
