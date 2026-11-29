//! The dot letters the stats panel (`panel.rs`, diagnostics builds) and the settings menu
//! (`menu.rs`, every build) are written with, and the pixels they are painted in.

use windows::Win32::Graphics::Dxgi::Common::*;

/// A character cell's dots and the space beside and below it.  Every painted
/// Unicode glyph is laid out on this same grid, so translated and English
/// lines can be mixed without changing panel geometry.
pub(super) const GLYPH: (u32, u32) = (5, 7);
pub(super) const CELL: (u32, u32) = (6, 9);

/// One character in a painted line: the narrow 5x7 source alphabet, a wide
/// 10x9 glyph from a Windows UI font split across two cells, or the filled
/// selection marker used only by the F1 menu.
#[derive(Clone, Copy)]
pub(super) enum Ink {
    Narrow([u8; 7]),
    UnicodeNarrow(char),
    UnicodeWide(char),
    Marker,
}

/// One display cell.  A wide character contributes two cells, `left` and
/// `right`; an ASCII character contributes one.  Zero-width combining
/// characters contribute none.
#[derive(Clone, Copy)]
pub(super) struct Cell {
    ink: Ink,
    half: u8,
}

impl Cell {
    #[cfg(test)]
    fn lit(self, x: u32, y: u32) -> bool {
        match self.ink {
            Ink::Narrow(rows) => {
                y < GLYPH.1 && x < GLYPH.0 && (rows[y as usize] >> (GLYPH.0 - 1 - x)) & 1 != 0
            }
            Ink::UnicodeNarrow(c) => {
                let glyph = scaled_unicode(c, false, 1);
                x < glyph.width && y < glyph.height && glyph.pixels[(y * glyph.width + x) as usize]
            }
            Ink::UnicodeWide(c) => {
                let glyph = scaled_unicode(c, true, 1);
                let column = x + u32::from(self.half) * GLYPH.0;
                column < glyph.width
                    && y < glyph.height
                    && glyph.pixels[(y * glyph.width + column) as usize]
            }
            Ink::Marker => {
                y < GLYPH.1
                    && x < GLYPH.0
                    && (SELECTION_MARKER[y as usize] >> (GLYPH.0 - 1 - x)) & 1 != 0
            }
        }
    }
}

const SELECTION_MARKER: [u8; 7] = [
    0b10000, 0b11000, 0b11110, 0b11111, 0b11110, 0b11000, 0b10000,
];

/// A block of text converted once into display cells.  The `columns` limit is
/// measured in cells, not UTF-8 bytes or Unicode scalar values.
pub(super) struct Text {
    lines: Vec<Vec<Cell>>,
}

impl Text {
    pub(super) fn new(lines: &[String], columns: u32, rows: u32, leading_marker: bool) -> Self {
        let mut out = Vec::with_capacity(rows as usize);
        for line in lines.iter().take(rows as usize) {
            let mut cells = Vec::with_capacity(columns as usize);
            for (index, c) in line.chars().enumerate() {
                if cells.len() >= columns as usize {
                    break;
                }
                let c = if c.is_ascii() {
                    c.to_ascii_uppercase()
                } else {
                    c
                };
                if c == '>' && leading_marker && index == 0 {
                    cells.push(Cell {
                        ink: Ink::Marker,
                        half: 0,
                    });
                    continue;
                }
                let width = victory_core::i18n::char_width(c);
                if width == 0 {
                    continue;
                }
                if c.is_ascii() {
                    cells.push(Cell {
                        ink: Ink::Narrow(glyph(c as u8)),
                        half: 0,
                    });
                } else if width == 1 {
                    cells.push(Cell {
                        ink: Ink::UnicodeNarrow(c),
                        half: 0,
                    });
                } else {
                    if cells.len() + 2 > columns as usize {
                        break;
                    }
                    cells.push(Cell {
                        ink: Ink::UnicodeWide(c),
                        half: 0,
                    });
                    if cells.len() < columns as usize {
                        cells.push(Cell {
                            ink: Ink::UnicodeWide(c),
                            half: 1,
                        });
                    }
                }
            }
            out.push(cells);
        }
        Self { lines: out }
    }

    #[cfg(test)]
    pub(super) fn lit(&self, x: u32, y: u32) -> bool {
        let Some(line) = self.lines.get((y / CELL.1) as usize) else {
            return false;
        };
        let column = x / CELL.0;
        let within = x % CELL.0;
        let within_y = y % CELL.1;
        line.get(column as usize)
            .is_some_and(|cell| cell.lit(within, within_y))
    }

    /// Paints this text at the final pixel scale over an already black box.
    /// ASCII keeps the compact dot alphabet; Unicode comes from a font drawn
    /// at the final size, so 1440p/4K glyphs retain their real strokes instead
    /// of being reduced to a 10-pixel master bitmap.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn paint(
        &self,
        out: &mut [u8],
        scale: u32,
        white: &[u8],
        pitch: usize,
        width: u32,
        height: u32,
        at: (u32, u32),
    ) {
        for (line_no, line) in self.lines.iter().enumerate() {
            let y = at.1 + line_no as u32 * CELL.1 * scale;
            for (column, cell) in line.iter().enumerate() {
                let x = at.0 + column as u32 * CELL.0 * scale;
                match cell.ink {
                    Ink::Narrow(rows) => dot_glyph(
                        out,
                        &rows,
                        GLYPH,
                        scale,
                        white,
                        pitch,
                        width,
                        height,
                        (x, y),
                    ),
                    Ink::Marker => dot_glyph(
                        out,
                        &SELECTION_MARKER,
                        GLYPH,
                        scale,
                        white,
                        pitch,
                        width,
                        height,
                        (x, y),
                    ),
                    Ink::UnicodeNarrow(c) => {
                        paint_unicode(out, c, false, scale, white, pitch, width, height, (x, y));
                    }
                    Ink::UnicodeWide(c) if cell.half == 0 => {
                        paint_unicode(out, c, true, scale, white, pitch, width, height, (x, y));
                    }
                    Ink::UnicodeWide(_) => {}
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn dot_glyph(
    out: &mut [u8],
    rows: &[u8],
    size: (u32, u32),
    scale: u32,
    white: &[u8],
    pitch: usize,
    width: u32,
    height: u32,
    (x, y): (u32, u32),
) {
    for row in 0..size.1 {
        for column in 0..size.0 {
            if (rows[row as usize] >> (size.0 - 1 - column)) & 1 == 0 {
                continue;
            }
            fill_pixel_block(
                out,
                white,
                pitch,
                width,
                height,
                (x + column * scale, y + row * scale),
                scale,
            );
        }
    }
}

fn fill_pixel_block(
    out: &mut [u8],
    colour: &[u8],
    pitch: usize,
    width: u32,
    height: u32,
    (x, y): (u32, u32),
    scale: u32,
) {
    for dy in 0..scale {
        let row = y + dy;
        if row >= height {
            break;
        }
        for dx in 0..scale {
            let column = x + dx;
            if column >= width {
                break;
            }
            let at = row as usize * pitch + column as usize * colour.len();
            if let Some(pixel) = out.get_mut(at..at + colour.len()) {
                pixel.copy_from_slice(colour);
            }
        }
    }
}

#[cfg(windows)]
fn unicode_face(c: char) -> &'static str {
    match u32::from(c) {
        0x1100..=0x11ff | 0x3130..=0x318f | 0xa960..=0xa97f | 0xac00..=0xd7ff => "Malgun Gothic",
        0x3040..=0x30ff | 0x31f0..=0x31ff | 0xff66..=0xff9d => "Yu Gothic UI",
        0x2e80..=0x9fff | 0xf900..=0xfaff | 0x20000..=0x2fa1f => han_face(),
        _ => "Segoe UI",
    }
}

#[cfg(windows)]
fn han_face() -> &'static str {
    match victory_core::i18n::language().as_str() {
        "ja-JP" => "Yu Gothic UI",
        "ko-KR" => "Malgun Gothic",
        _ => "SimSun",
    }
}

#[cfg(windows)]
struct ScaledGlyph {
    width: u32,
    height: u32,
    pixels: Vec<bool>,
}

#[cfg(windows)]
fn glyph_utf16(c: char) -> ([u16; 2], usize) {
    let code = u32::from(c);
    if code <= 0xffff {
        ([code as u16, 0], 1)
    } else {
        let value = code - 0x10000;
        (
            [
                0xd800 | ((value >> 10) as u16),
                0xdc00 | ((value & 0x3ff) as u16),
            ],
            2,
        )
    }
}

#[cfg(windows)]
#[allow(clippy::too_many_arguments)]
fn paint_unicode(
    out: &mut [u8],
    c: char,
    wide: bool,
    scale: u32,
    white: &[u8],
    pitch: usize,
    width: u32,
    height: u32,
    (x, y): (u32, u32),
) {
    let glyph = scaled_unicode(c, wide, scale);
    for gy in 0..glyph.height {
        for gx in 0..glyph.width {
            if glyph.pixels[(gy * glyph.width + gx) as usize] {
                fill_pixel_block(out, white, pitch, width, height, (x + gx, y + gy), 1);
            }
        }
    }
}

#[cfg(windows)]
fn scaled_unicode(c: char, wide: bool, scale: u32) -> ScaledGlyph {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    use windows_sys::Win32::Graphics::Gdi::*;

    struct Surface {
        dc: HDC,
        bitmap: HBITMAP,
        old_bitmap: HGDIOBJ,
        font: HFONT,
        old_font: HGDIOBJ,
        bits: *mut u32,
        width: i32,
        height: i32,
    }

    // SAFETY: every access is serialized by the enclosing mutex.
    unsafe impl Send for Surface {}

    impl Surface {
        fn new(wide: bool, face_name: &str, scale: u32) -> Option<Self> {
            // Render at twice the final cell resolution and reduce it below.
            // GDI's hinted 9-pixel CJK bitmap loses too many bottom strokes,
            // especially when the game window reports a one-dot UI scale.
            let render_scale = scale.saturating_mul(2);
            let width = if wide {
                12 * render_scale
            } else {
                6 * render_scale
            } as i32;
            let height = 9 * render_scale as i32;
            // SAFETY: all handles are checked before use, and the DIB stays
            // alive until this surface is dropped.
            unsafe {
                let dc = CreateCompatibleDC(std::ptr::null_mut());
                if dc.is_null() {
                    return None;
                }
                let mut info: BITMAPINFO = std::mem::zeroed();
                info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
                info.bmiHeader.biWidth = width;
                info.bmiHeader.biHeight = -height;
                info.bmiHeader.biPlanes = 1;
                info.bmiHeader.biBitCount = 32;
                info.bmiHeader.biCompression = BI_RGB;
                let mut bits = std::ptr::null_mut();
                let bitmap = CreateDIBSection(
                    dc,
                    &info,
                    DIB_RGB_COLORS,
                    &mut bits,
                    std::ptr::null_mut(),
                    0,
                );
                if bitmap.is_null() || bits.is_null() {
                    DeleteDC(dc);
                    return None;
                }
                let old_bitmap = SelectObject(dc, bitmap.cast());
                let face: Vec<u16> = face_name.encode_utf16().chain(Some(0)).collect();
                let font = CreateFontW(
                    -height,
                    0,
                    0,
                    0,
                    FW_NORMAL as i32,
                    0,
                    0,
                    0,
                    u32::from(DEFAULT_CHARSET),
                    u32::from(OUT_DEFAULT_PRECIS),
                    u32::from(CLIP_DEFAULT_PRECIS),
                    u32::from(ANTIALIASED_QUALITY),
                    u32::from(DEFAULT_PITCH),
                    face.as_ptr(),
                );
                if font.is_null() {
                    SelectObject(dc, old_bitmap);
                    DeleteObject(bitmap.cast());
                    DeleteDC(dc);
                    return None;
                }
                let old_font = SelectObject(dc, font.cast());
                SetBkMode(dc, TRANSPARENT as i32);
                SetTextColor(dc, 0x00FF_FFFF);
                SetTextAlign(dc, TA_LEFT | TA_TOP);
                Some(Self {
                    dc,
                    bitmap,
                    old_bitmap,
                    font,
                    old_font,
                    bits: bits.cast(),
                    width,
                    height,
                })
            }
        }

        fn draw(&self, c: char) -> ScaledGlyph {
            // SAFETY: the DIB is top-down, 32 bits a pixel, and the string and
            // surface remain alive for the call.
            unsafe {
                std::ptr::write_bytes(self.bits, 0, (self.width * self.height) as usize);
                let (text, length) = glyph_utf16(c);
                TextOutW(self.dc, 0, 0, text.as_ptr(), length as i32);
                GdiFlush();
                let mut pixels = Vec::with_capacity((self.width * self.height) as usize);
                for y in 0..self.height as usize {
                    for x in 0..self.width as usize {
                        let pixel = *self.bits.add(y * self.width as usize + x);
                        pixels.push(pixel > 0x0060_6060);
                    }
                }
                let width = self.width as u32 / 2;
                let height = self.height as u32 / 2;
                let mut reduced = vec![false; (width * height) as usize];
                for y in 0..height {
                    for x in 0..width {
                        reduced[(y * width + x) as usize] = pixels
                            [(y * 2 * self.width as u32 + x * 2) as usize]
                            || pixels[(y * 2 * self.width as u32 + x * 2 + 1) as usize]
                            || pixels[((y * 2 + 1) * self.width as u32 + x * 2) as usize]
                            || pixels[((y * 2 + 1) * self.width as u32 + x * 2 + 1) as usize];
                    }
                }
                ScaledGlyph {
                    width,
                    height,
                    pixels: reduced,
                }
            }
        }
    }

    impl Drop for Surface {
        fn drop(&mut self) {
            // SAFETY: objects selected in `new` and not shared with another DC.
            unsafe {
                SelectObject(self.dc, self.old_font);
                SelectObject(self.dc, self.old_bitmap);
                DeleteObject(self.font.cast());
                DeleteObject(self.bitmap.cast());
                DeleteDC(self.dc);
            }
        }
    }

    struct Raster {
        surfaces: HashMap<(String, bool, u32), Surface>,
        glyphs: HashMap<(String, char, bool, u32), ScaledGlyph>,
    }

    static RASTER: OnceLock<Mutex<Raster>> = OnceLock::new();
    let mut raster = RASTER
        .get_or_init(|| {
            Mutex::new(Raster {
                surfaces: HashMap::new(),
                glyphs: HashMap::new(),
            })
        })
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let face = unicode_face(c);
    if let Some(glyph) = raster.glyphs.get(&(face.to_owned(), c, wide, scale)) {
        return ScaledGlyph {
            width: glyph.width,
            height: glyph.height,
            pixels: glyph.pixels.clone(),
        };
    }
    let key = (face.to_owned(), wide, scale);
    if !raster.surfaces.contains_key(&key)
        && let Some(surface) = Surface::new(wide, face, scale)
    {
        raster.surfaces.insert(key.clone(), surface);
    }
    let glyph = if let Some(surface) = raster.surfaces.get(&key) {
        surface.draw(c)
    } else {
        ScaledGlyph::fallback(c, wide, scale)
    };
    raster.glyphs.insert(
        (face.to_owned(), c, wide, scale),
        ScaledGlyph {
            width: glyph.width,
            height: glyph.height,
            pixels: glyph.pixels.clone(),
        },
    );
    glyph
}

#[cfg(windows)]
impl ScaledGlyph {
    fn fallback(_c: char, wide: bool, scale: u32) -> Self {
        let width = if wide { 12 * scale } else { 6 * scale };
        let height = 9 * scale;
        let mut pixels = vec![false; (width * height) as usize];
        let rows = glyph(b'?');
        for y in 0..7 * scale {
            for x in 0..5 * scale {
                let dot_x = x / scale;
                let dot_y = y / scale;
                if (rows[dot_y as usize] >> (4 - dot_x)) & 1 != 0 {
                    pixels[(y * width + x) as usize] = true;
                }
            }
        }
        Self {
            width,
            height,
            pixels,
        }
    }
}

#[cfg(not(windows))]
#[allow(clippy::too_many_arguments)]
fn paint_unicode(
    out: &mut [u8],
    _c: char,
    _wide: bool,
    scale: u32,
    white: &[u8],
    pitch: usize,
    width: u32,
    height: u32,
    (x, y): (u32, u32),
) {
    let rows = glyph(b'?');
    for row in 0..7 {
        for column in 0..5 {
            if (rows[row] >> (4 - column)) & 1 != 0 {
                fill_pixel_block(
                    out,
                    white,
                    pitch,
                    width,
                    height,
                    (x + column * scale, y + row * scale),
                    scale,
                );
            }
        }
    }
}

/// Seven rows of five dots, the leftmost the highest bit.
#[rustfmt::skip]
pub(super) const fn glyph(c: u8) -> [u8; 7] {
    match c {
        b'0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        b'1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        b'2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        b'3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        b'4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        b'5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        b'6' => [0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
        b'7' => [0b11111, 0b00001, 0b00010, 0b00010, 0b00100, 0b00100, 0b00100],
        b'8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        b'9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100],
        b'A' => [0b00100, 0b01010, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001],
        b'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        b'C' => [0b01111, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b01111],
        b'D' => [0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110],
        b'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        b'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        b'G' => [0b01111, 0b10000, 0b10000, 0b10011, 0b10001, 0b10001, 0b01111],
        b'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        b'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        b'J' => [0b00111, 0b00010, 0b00010, 0b00010, 0b00010, 0b10010, 0b01100],
        b'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        b'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        b'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        b'N' => [0b10001, 0b11001, 0b11001, 0b10101, 0b10011, 0b10011, 0b10001],
        b'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        b'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        b'Q' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
        b'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        b'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        b'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        b'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        b'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        b'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
        b'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        b'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        b'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
        b'.' => [0, 0, 0, 0, 0, 0b01100, 0b01100],
        b'/' => [0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000],
        b'%' => [0b11000, 0b11001, 0b00010, 0b00100, 0b01000, 0b10011, 0b00011],
        b'-' => [0, 0, 0, 0b11111, 0, 0, 0],
        // For the settings menu (menu.rs).
        b'>' => [0b01000, 0b00100, 0b00010, 0b00001, 0b00010, 0b00100, 0b01000],
        b'<' => [0b00010, 0b00100, 0b01000, 0b10000, 0b01000, 0b00100, 0b00010],
        b'*' => [0, 0b00100, 0b10101, 0b01110, 0b10101, 0b00100, 0],
        b':' => [0, 0b01100, 0b01100, 0, 0b01100, 0b01100, 0],
        b'_' => [0, 0, 0, 0, 0, 0, 0b11111],
        b'=' => [0, 0, 0b11111, 0, 0b11111, 0, 0],
        b'(' => [0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010],
        b')' => [0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000],
        b'+' => [0, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0],
        b',' => [0, 0, 0, 0, 0b01100, 0b00100, 0b01000],
        b'!' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0, 0b00100],
        b'?' => [0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0, 0b00100],
        b'\'' => [0b00100, 0b00100, 0b01000, 0, 0, 0, 0],
        b' ' => [0; 7],
        _ => [0b11111, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11111],
    }
}

/// The bytes of a black and a white pixel of a swap chain's format.
pub(super) fn colours(format: DXGI_FORMAT) -> Option<[&'static [u8]; 2]> {
    Some(match format {
        DXGI_FORMAT_R8G8B8A8_UNORM | DXGI_FORMAT_B8G8R8A8_UNORM => [&[0, 0, 0, 0xFF], &[0xFF; 4]],
        DXGI_FORMAT_R10G10B10A2_UNORM => [&[0, 0, 0, 0xC0], &[0xFF; 4]],
        // Halves of 0 and 1.
        DXGI_FORMAT_R16G16B16A16_FLOAT => [
            &[0, 0, 0, 0, 0, 0, 0, 0x3C],
            &[0, 0x3C, 0, 0x3C, 0, 0x3C, 0, 0x3C],
        ],
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_layout_is_still_one_cell_a_character() {
        let text = Text::new(&["AB".to_owned()], 2, 1, false);
        assert!(text.lit(2, 0), "A's first dot is still at the same place");
        assert!(!text.lit(1, 0));
        assert_eq!(victory_core::i18n::display_width("AB"), 2);
    }

    #[cfg(windows)]
    #[test]
    fn scripts_choose_their_windows_font() {
        assert_eq!(unicode_face('\u{ff76}'), "Yu Gothic UI");
        assert_eq!(unicode_face('\u{d7b0}'), "Malgun Gothic");
        assert_eq!(unicode_face('\u{20000}'), han_face());
        assert_eq!(unicode_face('\u{0416}'), "Segoe UI");
        assert_eq!(glyph_utf16('\u{56fd}'), ([0x56fd, 0], 1));
        assert_eq!(glyph_utf16('\u{20000}'), ([0xd840, 0xdc00], 2));
        assert!(
            scaled_unicode('\u{00e9}', false, 1)
                .pixels
                .iter()
                .any(|pixel| *pixel)
        );
        assert!(
            scaled_unicode('\u{0416}', false, 1)
                .pixels
                .iter()
                .any(|pixel| *pixel)
        );
    }

    #[cfg(windows)]
    #[test]
    fn chinese_glyphs_have_ink_and_two_cells() {
        let glyph = scaled_unicode('设', true, 1);
        assert!(
            glyph.pixels.iter().any(|pixel| *pixel),
            "SimSun produced no '设' pixels"
        );
        let text = Text::new(&["设置".to_owned()], 4, 1, false);
        assert!((0..CELL.0 * 2).any(|x| (0..CELL.1).any(|y| text.lit(x, y))));
        assert!((CELL.0 * 2..CELL.0 * 4).any(|x| (0..CELL.1).any(|y| text.lit(x, y))));
        assert_eq!(victory_core::i18n::display_width("设置"), 4);

        let scale = 3;
        let width = 4 * CELL.0 * scale;
        let height = CELL.1 * scale;
        let mut pixels = vec![0u8; (width * height) as usize];
        text.paint(
            &mut pixels,
            scale,
            &[255],
            width as usize,
            width,
            height,
            (0, 0),
        );
        assert!(
            pixels
                .chunks_exact(width as usize)
                .any(|row| row.iter().any(|pixel| *pixel != 0))
        );

        for scale in [1, 2, 4] {
            let glyph = scaled_unicode('国', true, scale);
            assert!(glyph.height >= 9 * scale);
            let inked_rows: Vec<u32> = (0..glyph.height)
                .filter(|y| {
                    glyph.pixels[(*y * glyph.width) as usize..((*y + 1) * glyph.width) as usize]
                        .iter()
                        .any(|p| *p)
                })
                .collect();
            let span =
                inked_rows.last().copied().unwrap_or(0) - inked_rows.first().copied().unwrap_or(0);
            assert!(
                span >= glyph.height - 6,
                "glyph span {span} of {} at scale {scale}",
                glyph.height
            );
            assert!(
                inked_rows
                    .last()
                    .is_some_and(|row| *row >= glyph.height * 85 / 100),
                "bottom clipped at scale {scale}"
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn painted_chinese_keeps_lower_strokes_at_ui_scales() {
        let text = Text::new(&["国".to_owned()], 2, 1, false);
        for scale in [1, 2, 4] {
            let width = 2 * CELL.0 * scale;
            let height = CELL.1 * scale;
            let mut pixels = vec![0u8; (width * height) as usize];
            text.paint(
                &mut pixels,
                scale,
                &[255],
                width as usize,
                width,
                height,
                (0, 0),
            );
            let last = pixels
                .chunks_exact(width as usize)
                .rposition(|row| row.iter().any(|pixel| *pixel != 0))
                .expect("painted Chinese produced no pixels");
            assert!(
                last >= (height * 3 / 4) as usize,
                "lower strokes clipped at UI scale {scale}: last painted row {last} of {height}"
            );
        }
    }
}
