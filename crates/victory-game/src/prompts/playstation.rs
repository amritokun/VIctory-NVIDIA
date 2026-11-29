//! PlayStation symbols in place of the letters of the title's Xbox button
//! pictures.
//!
//! Only the letters change: each icon keeps its back shape (the button's
//! frame), any shapes between, and the colour of the letters. A, B, X and Y
//! become cross, circle, square and triangle, drawn here from lines and
//! arcs, about as tall as the letter they replace and centred in the frame.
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

/// How much taller than the letter the circle and the triangle are drawn:
/// as tall as the letter they read smaller than the cross and the square.
/// (The letters are half their disc, 15 of 30 pixels at 1440p, Series
/// 1.0.2.1; a symbol much larger filled the small discs of inline prompts.)
const ROUND_HEIGHT: f64 = 1.07;
/// A symbol's stroke, as a share of the letter's height: the stems of the
/// title's letters, about 4 of 15 pixels.
const STROKE: f64 = 0.25;
/// The triangle's width, as a share of its height.
const TRIANGLE_WIDTH: f64 = 7.0 / 6.0;
/// How far the triangle's bounds are raised from the frame's middle, as a
/// share of its height, so that it looks centred (its centroid is low in
/// its bounds).
const TRIANGLE_RAISE: f64 = 1.0 / 12.0;
/// The most of the triangle's inradius its stroke takes, so that its hole
/// stays open in a small disc.
const TRIANGLE_STROKE: f64 = 0.5;
/// The touchpad's width, as a share of the View picture's larger side, its
/// height as a share of its width, and its bottom edge's width as a share
/// of its top edge's. Its outline takes the face symbols' stroke.
const TOUCHPAD_WIDTH: f64 = 1.35;
const TOUCHPAD_HEIGHT: f64 = 2.0 / 3.0;
const TOUCHPAD_BOTTOM: f64 = 0.8;
/// How far the touchpad's top edge bows up, as a share of its height.
const TOUCHPAD_BOW: f64 = 0.15;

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

/// The triangle's three corners, apex first, `height` tall, its bounds
/// raised from `middle` so that it looks centred there.
fn triangle_corners(middle: Twips, height: f64) -> [Twips; 3] {
    let [x, y] = [middle[0], middle[1] - height * TRIANGLE_RAISE];
    let half = height * TRIANGLE_WIDTH / 2.0;
    [
        [x, y - height / 2.0],
        [x + half, y + height / 2.0],
        [x - half, y + height / 2.0],
    ]
}

/// `corners` drawn in by `by` on every side, but by no more than
/// [`TRIANGLE_STROKE`] of their inradius: scaled about their incentre.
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
    let scale = (inradius - by.min(inradius * TRIANGLE_STROKE)) / inradius;
    corners.map(|corner| [0, 1].map(|axis| centre[axis] + (corner[axis] - centre[axis]) * scale))
}

/// A face button's symbol around `middle`, in place of a letter `letter`
/// tall.
fn symbol(symbol: Symbol, middle: Twips, letter: f64) -> Vec<Contour<Twips>> {
    let height = match symbol {
        Symbol::Circle | Symbol::Triangle => letter * ROUND_HEIGHT,
        Symbol::Cross | Symbol::Square => letter,
    };
    let stroke = letter * STROKE;
    let [x, y] = middle;
    match symbol {
        Symbol::Cross => {
            // A plus of arms `reach` long and `stroke` wide, turned an
            // eighth of a turn: its corners then reach half the height.
            let half = stroke / 2.0;
            let reach = height * FRAC_1_SQRT_2 - half;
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
        Symbol::Circle => vec![
            circle(middle, height / 2.0, true),
            circle(middle, height / 2.0 - stroke, false),
        ],
        Symbol::Square => {
            let square = |half: f64| {
                [
                    [x - half, y - half],
                    [x + half, y - half],
                    [x + half, y + half],
                    [x - half, y + half],
                ]
            };
            vec![
                polygon(&square(height / 2.0), true),
                polygon(&square(height / 2.0 - stroke), false),
            ]
        }
        Symbol::Triangle => {
            let corners = triangle_corners(middle, height);
            vec![
                polygon(&corners, true),
                polygon(&inset(corners, stroke), false),
            ]
        }
    }
}

/// The touchpad, `width` wide around `middle`, as an outline `stroke`
/// thick: wider at the top, whose edge bows up.
fn touchpad(middle: Twips, width: f64, stroke: f64) -> Vec<Contour<Twips>> {
    let height = width * TOUCHPAD_HEIGHT;
    let bow = height * TOUCHPAD_BOW;
    let [x, y] = middle;
    let (top, bottom) = (y - height / 2.0, y + height / 2.0);
    let (wide, narrow) = (width / 2.0, width * TOUCHPAD_BOTTOM / 2.0);
    // A side's distance from the middle at the height `at`, moved in by
    // `by` across the slanted side.
    let side = |at: f64, by: f64| {
        let slope = (wide - narrow) / height;
        wide - (at - top) * slope - by * slope.hypot(1.0)
    };
    // Corners from the top left, clockwise; the top edge's control point.
    let outline = |top: f64, bottom: f64, by: f64, filled: bool| {
        let (upper, lower) = (side(top, by), side(bottom, by));
        let control = [x, top - 2.0 * bow];
        let start = [x - upper, top];
        let edges = if filled {
            vec![
                Edge::Curve {
                    control,
                    to: [x + upper, top],
                },
                Edge::Line([x + lower, bottom]),
                Edge::Line([x - lower, bottom]),
                Edge::Line(start),
            ]
        } else {
            vec![
                Edge::Line([x - lower, bottom]),
                Edge::Line([x + lower, bottom]),
                Edge::Line([x + upper, top]),
                Edge::Curve { control, to: start },
            ]
        };
        Contour { start, edges }
    };
    vec![
        outline(top, bottom, 0.0, true),
        outline(top + stroke, bottom - stroke, stroke, false),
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
    // The View picture is about a letter's height, so the touchpad's
    // outline takes the face symbols' stroke.
    let letter = room[3] - room[1];
    Some(match redraw {
        Redraw::Face(face) => vec![drawn(&symbol(face, middle(frame), letter))?],
        Redraw::Touchpad => {
            let width = (room[2] - room[0]).max(letter) * TOUCHPAD_WIDTH;
            vec![drawn(&touchpad(middle(frame), width, letter * STROKE))?]
        }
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
    fn a_face_symbol_is_about_as_tall_as_the_letter_and_centred_in_the_frame() {
        let redrawn = playstation(&title_like(), &square).unwrap();

        // The letter was 640 twips tall, around the frame's middle at 640.
        // The triangle is 7% taller (685), 7/6 as wide as it is tall, and
        // raised a twelfth of its height (57).
        let point = |x, y| Point { x, y };
        for (button, bounds) in [
            (PadControl::A, (point(320, 320), point(960, 960))),
            (PadControl::X, (point(320, 320), point(960, 960))),
            (PadControl::Y, (point(241, 241), point(1039, 925))),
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
    fn a_stroke_is_a_letter_stem_and_the_triangle_keeps_its_hole() {
        // A 1280-twip disc, and a letter half of it as the title draws them.
        let letter = 640.0;
        let stroke = letter * super::STROKE;
        assert!((0.12..=0.14).contains(&(stroke / 1280.0)), "{stroke}");
        // The square's hole is one stroke in from each side.
        let square = symbol(Symbol::Square, [640.0; 2], letter);
        let (top, _) = extent(&square[1..]);
        assert!((top - (320.0 + stroke)).abs() < 1e-9);
        // The circle is 7% taller than the letter, 53.5% of the disc.
        let circle = symbol(Symbol::Circle, [640.0; 2], letter);
        let ring = circle[0].start[0] - circle[1].start[0];
        assert!((ring - stroke).abs() < 1e-9);
        assert!((circle[0].start[0] - 640.0 - letter * 1.07 / 2.0).abs() < 1e-9);
        // The triangle's stroke stops at half its inradius: its hole is half
        // as tall as it is, where a full stroke would leave a sliver.
        let triangle = symbol(Symbol::Triangle, [640.0; 2], letter);
        let (outer, inner) = (extent(&triangle[..1]), extent(&triangle[1..]));
        assert!(((inner.1 - inner.0) / (outer.1 - outer.0) - 0.5).abs() < 1e-9);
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
        drawn.push(("touchpad".to_owned(), touchpad([640.0; 2], 864.0, 120.0)));
        for (name, contours) in &drawn {
            assert!(turning(&corners(&contours[0])) > 0.0, "{name}");
            for hole in &contours[1..] {
                assert!(turning(&corners(hole)) < 0.0, "{name}");
            }
            // Closed once rounded, as a shape needs.
            assert!(gfx::shape(1, WHITE, &rounded(contours)).is_some(), "{name}");
        }
        assert_eq!(symbol(Symbol::Cross, [0.0; 2], 6.0).len(), 1);
        assert_eq!(touchpad([0.0; 2], 864.0, 120.0).len(), 2);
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
        outlines.push(touchpad([640.0, 640.0], 864.0, 120.0));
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
