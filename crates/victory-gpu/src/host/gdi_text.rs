//! The settings menu's letters, painted by a face of the host's own through GDI rather than by
//! the 16x16 dot table (`font.rs`): any Chinese, of any length, antialiased.
//!
//! The table stays as the fallback: `VICTORY_MENU_TEXT=0` asks for it, and a frame format this
//! module cannot mix falls back to it too (the frame-rate line in the corner always uses it).

use std::ptr;

use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R10G10B10A2_UNORM,
    DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_FORMAT_R8G8B8A8_UNORM,
};
use windows_sys::Win32::Graphics::Gdi::{
    ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection,
    CreateFontW, DEFAULT_CHARSET, DIB_RGB_COLORS, DeleteDC, DeleteObject, HBITMAP, HDC, HFONT,
    OUT_TT_PRECIS, SelectObject, SetBkMode, SetTextColor, TextOutW, TRANSPARENT,
};

/// The faces tried in turn, the first the one this menu is written in.
const FACES: [&str; 3] = ["Microsoft YaHei UI", "Microsoft YaHei", "SimHei"];
/// A pixel's bytes in a DIB section: blue, green, red, unused.
const DIB_BYTES: usize = 4;
/// What GDI writes as the coverage of a pixel: the red channel of white letters on black.
const DIB_RED: usize = 2;

/// The box painted with the host's font: `row` pixels per line, `left` before each line.
/// `None`: this module is off or the format is not one it mixes; the caller paints the table.
pub(super) fn paint(
    lines: &[String],
    format: DXGI_FORMAT,
    (width, height): (u32, u32),
    row: u32,
    left: u32,
    colours: [&'static [u8]; 2],
    pitch: usize,
) -> Option<Vec<u8>> {
    if std::env::var_os("VICTORY_MENU_TEXT").is_some_and(|v| v == "0") {
        return None;
    }
    let mix = mix_for(format)?;
    if lines.is_empty() || width == 0 || height == 0 || colours[0].len() != mix.bytes {
        return None;
    }
    // Letters no taller than the line they sit in, leaving a pixel above and below.
    let points = i32::try_from(row.saturating_sub(2).max(4)).ok()?;
    // SAFETY: plain GDI calls on a memory context and a DIB of our own; every handle is deleted
    // before returning, on the failure paths too.
    unsafe {
        let dc: HDC = CreateCompatibleDC(ptr::null_mut());
        if dc.is_null() {
            return None;
        }
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = u32::try_from(std::mem::size_of::<BITMAPINFOHEADER>()).ok()?;
        info.bmiHeader.biWidth = i32::try_from(width).ok()?;
        // A negative height: rows top down, the first line's at the top of the buffer.
        info.bmiHeader.biHeight = -i32::try_from(height).ok()?;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB;
        let mut bits: *mut std::ffi::c_void = ptr::null_mut();
        let bitmap: HBITMAP = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
        if bitmap.is_null() || bits.is_null() {
            DeleteDC(dc);
            return None;
        }
        let font: HFONT = face(3.max(points - 1));
        if font.is_null() {
            DeleteObject(bitmap);
            DeleteDC(dc);
            return None;
        }
        // A new DIB section's pixels are not zeroed: the box starts black, the letters white.
        ptr::write_bytes(bits, 0, width as usize * height as usize * DIB_BYTES);
        // Put back what the context had before, or the handles below are neither freed nor the DC's.
        let old_bitmap = SelectObject(dc, bitmap);
        let old_font = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT.cast_signed());
        SetTextColor(dc, 0x00FF_FFFF);
        for (i, line) in lines.iter().enumerate() {
            let top = u32::try_from(i).ok()?.saturating_mul(row);
            if top >= height {
                break;
            }
            let wide: Vec<u16> = line.encode_utf16().collect();
            if wide.is_empty() {
                continue;
            }
            let y = i32::try_from(top).ok()? + (i32::try_from(row).ok()? - points) / 2;
            let made = TextOutW(dc, i32::try_from(left).ok()?, y, wide.as_ptr(), i32::try_from(wide.len()).ok()?);
            if made == 0 {
                DeleteObject(font);
                DeleteObject(bitmap);
                DeleteDC(dc);
                return None;
            }
        }
        SelectObject(dc, old_font);
        SelectObject(dc, old_bitmap);
        let dib = std::slice::from_raw_parts(bits.cast::<u8>(), width as usize * height as usize * DIB_BYTES);
        // The DIB's pixels are the bitmap's: read them before the bitmap goes.
        let mut out = vec![0u8; pitch * height as usize];
        let filled = mix.fill(dib, width, height, pitch, colours, &mut out);
        DeleteObject(font);
        DeleteObject(bitmap);
        DeleteDC(dc);
        filled?;
        Some(out)
    }
}

/// The face the labels are drawn with, at `points` pixels tall.
fn face(points: i32) -> HFONT {
    let named = |name: &str| {
        let face: Vec<u16> = name.encode_utf16().chain([0]).collect();
        // SAFETY: the face name is NUL-terminated and outlives the call.
        unsafe {
            CreateFontW(
                -points,
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                u32::from(DEFAULT_CHARSET),
                u32::from(OUT_TT_PRECIS),
                0,
                u32::from(ANTIALIASED_QUALITY),
                0,
                face.as_ptr(),
            )
        }
    };
    for name in FACES {
        let font = named(name);
        if !font.is_null() {
            return font;
        }
    }
    ptr::null_mut()
}

/// How the coverage of a letter becomes a pixel of the frame's format.
struct Mix {
    /// The bytes of a pixel of that format.
    bytes: usize,
    format: DXGI_FORMAT,
}

impl Mix {
    /// Writes the covered pixels of the DIB into `out`, mixing the box's two colours.
    fn fill(&self, dib: &[u8], width: u32, height: u32, pitch: usize, colours: [&[u8]; 2], out: &mut [u8]) -> Option<()> {
        let [from, to] = colours;
        match self.format {
            DXGI_FORMAT_R8G8B8A8_UNORM | DXGI_FORMAT_B8G8R8A8_UNORM => {
                for y in 0..height as usize {
                    let line = y * pitch;
                    for x in 0..width as usize {
                        let coverage = dib[y * width as usize * DIB_BYTES + x * DIB_BYTES + DIB_RED];
                        for (k, (&a, &b)) in from.iter().zip(to).enumerate() {
                            out[line + x * 4 + k] = lerp(a, b, coverage);
                        }
                    }
                }
            }
            DXGI_FORMAT_R10G10B10A2_UNORM => {
                let (from, to) = (u32::from_le_bytes([from[0], from[1], from[2], from[3]]), u32::from_le_bytes([to[0], to[1], to[2], to[3]]));
                for y in 0..height as usize {
                    let line = y * pitch;
                    for x in 0..width as usize {
                        let coverage = dib[y * width as usize * DIB_BYTES + x * DIB_BYTES + DIB_RED];
                        // Ten bits a channel, two of alpha: each mixed on its own.
                        let mut value = from;
                        for shift in [0, 10, 20] {
                            let (a, b) = ((from >> shift) & 0x3FF, (to >> shift) & 0x3FF);
                            value = (value & !(0x3FF << shift)) | (u32::from(lerp_10(a, b, coverage)) << shift);
                        }
                        out[line + x * 4..line + x * 4 + 4].copy_from_slice(&value.to_le_bytes());
                    }
                }
            }
            DXGI_FORMAT_R16G16B16A16_FLOAT => {
                for y in 0..height as usize {
                    let line = y * pitch;
                    for x in 0..width as usize {
                        let coverage = dib[y * width as usize * DIB_BYTES + x * DIB_BYTES + DIB_RED];
                        for channel in 0..4 {
                            let index = channel * 2;
                            let [a0, a1] = [from[index], from[index + 1]];
                            let [b0, b1] = [to[index], to[index + 1]];
                            let (a, b) = (u16::from_le_bytes([a0, a1]), u16::from_le_bytes([b0, b1]));
                            let value = u16::try_from(u32::from(a) + (u32::from(b) - u32::from(a)) * u32::from(coverage) / 255).ok()?;
                            out[line + x * 8 + index..line + x * 8 + index + 2].copy_from_slice(&value.to_le_bytes());
                        }
                    }
                }
            }
            _ => return None,
        }
        Some(())
    }
}

/// The two colours' byte mixed by `coverage` (0: `from`, 255: `to`).
fn lerp(from: u8, to: u8, coverage: u8) -> u8 {
    let (a, b, c) = (i32::from(from), i32::from(to), i32::from(coverage));
    u8::try_from(a + (b - a) * c / 255).unwrap_or(from)
}

/// A ten-bit channel mixed likewise.
fn lerp_10(from: u32, to: u32, coverage: u8) -> u16 {
    let (a, b, c) = (i64::from(from), i64::from(to), i64::from(coverage));
    u16::try_from(a + (b - a) * c / 255).unwrap_or(from as u16)
}

fn mix_for(format: DXGI_FORMAT) -> Option<Mix> {
    let bytes = match format {
        DXGI_FORMAT_R8G8B8A8_UNORM | DXGI_FORMAT_B8G8R8A8_UNORM | DXGI_FORMAT_R10G10B10A2_UNORM => 4,
        DXGI_FORMAT_R16G16B16A16_FLOAT => 8,
        _ => return None,
    };
    Some(Mix { bytes, format })
}
