//! Paints whole Unicode lines through Uniscribe, including OpenType shaping and fallback fonts.

use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Globalization::{
    SSA_FALLBACK, SSA_GLYPHS, SSA_LINK, ScriptString_pSize, ScriptStringAnalyse, ScriptStringFree,
    ScriptStringOut,
};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLACKNESS, CLIP_DEFAULT_PRECIS, CreateCompatibleDC,
    CreateDIBSection, CreateFontW, DEFAULT_CHARSET, DIB_RGB_COLORS, DeleteDC, DeleteObject,
    ETO_CLIPPED, FW_NORMAL, GdiFlush, HBITMAP, HDC, HFONT, NONANTIALIASED_QUALITY,
    OUT_DEFAULT_PRECIS, PatBlt, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};

use super::language::Language;

pub(super) const WIDTH: u32 = 608;
pub(super) const ROW_HEIGHT: u32 = 16;
const FONT_HEIGHT: u32 = 12;

struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    font: HFONT,
    pixels: *mut u8,
}

impl Surface {
    fn new(language: Language, width: u32, height: u32, scale: u32) -> Option<Self> {
        // SAFETY: all GDI handles are owned by this render and are closed in Drop.
        unsafe {
            let mut surface = Self {
                dc: CreateCompatibleDC(null_mut()),
                bitmap: null_mut(),
                font: null_mut(),
                pixels: null_mut(),
            };
            if surface.dc.is_null() {
                return None;
            }
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width as i32,
                    biHeight: -(height as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut pixels = null_mut();
            surface.bitmap = CreateDIBSection(
                surface.dc,
                &info,
                DIB_RGB_COLORS,
                &mut pixels,
                null_mut(),
                0,
            );
            surface.pixels = pixels.cast();
            surface.font = CreateFontW(
                -((FONT_HEIGHT * scale) as i32),
                0,
                0,
                0,
                FW_NORMAL as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET.into(),
                OUT_DEFAULT_PRECIS.into(),
                CLIP_DEFAULT_PRECIS.into(),
                NONANTIALIASED_QUALITY.into(),
                0,
                language.font(),
            );
            if surface.bitmap.is_null() || pixels.is_null() || surface.font.is_null() {
                return None;
            }
            let bitmap = SelectObject(surface.dc, surface.bitmap);
            let font = SelectObject(surface.dc, surface.font);
            if bitmap.is_null()
                || bitmap as isize == -1
                || font.is_null()
                || font as isize == -1
                || PatBlt(surface.dc, 0, 0, width as i32, height as i32, BLACKNESS) == 0
            {
                return None;
            }
            SetTextColor(surface.dc, 0xffffff);
            SetBkMode(surface.dc, TRANSPARENT as i32);
            Some(surface)
        }
    }

    fn line(&self, text: &str, rect: RECT) -> bool {
        if text.is_empty() {
            return true;
        }
        let utf16: Vec<u16> = text.encode_utf16().collect();
        let length = utf16.len() as i32;
        let mut analysis = null_mut();
        // SAFETY: the DC, text and analysis stay live through the shaping and drawing calls.
        unsafe {
            if ScriptStringAnalyse(
                self.dc,
                utf16.as_ptr().cast(),
                length,
                length + length / 2 + 16,
                -1,
                SSA_GLYPHS | SSA_FALLBACK | SSA_LINK,
                0,
                null(),
                null(),
                null(),
                null(),
                null(),
                &mut analysis,
            ) != 0
            {
                return false;
            }
            let height = ScriptString_pSize(analysis)
                .as_ref()
                .map_or(0, |size| size.cy);
            let y = rect.top + (rect.bottom - rect.top - height).max(0) / 2;
            let result = ScriptStringOut(analysis, rect.left, y, ETO_CLIPPED, &rect, 0, 0, 0);
            ScriptStringFree(&mut analysis);
            result == 0
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: deleting our DC first deselects its font and bitmap.
        unsafe {
            DeleteDC(self.dc);
            if !self.bitmap.is_null() {
                DeleteObject(self.bitmap);
            }
            if !self.font.is_null() {
                DeleteObject(self.font);
            }
        }
    }
}

pub(super) fn paint(
    language: Language,
    lines: &[String],
    scale: u32,
    [width, height]: [u32; 2],
    rim: u32,
    colours: [&[u8]; 2],
    pitch: usize,
) -> Option<Vec<u8>> {
    let surface = Surface::new(language, width, height, scale)?;
    let rim = (rim * scale) as i32;
    let row = (ROW_HEIGHT * scale) as i32;
    for (y, line) in lines.iter().enumerate() {
        let top = rim + y as i32 * row;
        let area = RECT {
            left: rim,
            top,
            right: width as i32 - rim,
            bottom: top + row,
        };
        let drawn = if let Some((label, value)) = line.split_once('\t') {
            let split = width as i32 / 2;
            surface.line(
                label,
                RECT {
                    right: split - rim,
                    ..area
                },
            ) && surface.line(
                value,
                RECT {
                    left: split,
                    ..area
                },
            )
        } else {
            surface.line(line, area)
        };
        if !drawn {
            return None;
        }
    }
    // SAFETY: the DIB is top-down BGRA, has no row padding and remains live until after the copy.
    let bitmap = unsafe {
        if GdiFlush() == 0 {
            return None;
        }
        std::slice::from_raw_parts(surface.pixels, width as usize * height as usize * 4)
    };
    let mut pixels = vec![0; pitch * height as usize];
    let stride = width as usize * 4;
    let bytes = colours[0].len();
    for (from, to) in bitmap
        .chunks_exact(stride)
        .zip(pixels.chunks_exact_mut(pitch))
    {
        for (pixel, out) in from.chunks_exact(4).zip(to.chunks_exact_mut(bytes)) {
            out.copy_from_slice(colours[usize::from(pixel[0] >= 128)]);
        }
    }
    Some(pixels)
}
