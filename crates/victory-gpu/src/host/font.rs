//! DirectWrite shapes the HUD's text with Windows' fallback fonts. Direct2D draws it
//! into a small reusable system-memory bitmap. Unchanged rows (including labels in
//! rapidly updated panels) reuse their measured glyphs and pixels.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use victory_i18n::Locale;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Gdi::*;
use windows::core::{PCWSTR, Result, w};

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
pub(super) struct Style {
    pixels: u32,
    width: u32,
    height: u32,
    wrap: bool,
}

impl Style {
    pub(super) fn new(pixels: u32, width: u32, height: u32, wrap: bool) -> Self {
        Self { pixels, width, height, wrap }
    }
}

pub(super) struct Bitmap {
    pub width: u32,
    pub height: u32,
    pub alpha: Vec<u8>,
}

struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    bits: *const u8,
    width: u32,
    height: u32,
}

impl Surface {
    fn new(width: u32, height: u32) -> Result<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                biHeight: -(height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        // SAFETY: the header describes a 32-bit top-down DIB and bits points to storage for its address.
        let bitmap = unsafe { CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)? };
        // SAFETY: passing no source DC makes a private compatible memory DC.
        let dc = unsafe { CreateCompatibleDC(None) };
        if dc.is_invalid() {
            // SAFETY: the DIB is ours and has never been selected.
            let _ = unsafe { DeleteObject(bitmap.into()) };
            return Err(windows::core::Error::from_thread());
        }
        // SAFETY: select our DIB into our memory DC; keep the old object for Drop.
        let previous = unsafe { SelectObject(dc, bitmap.into()) };
        if previous.is_invalid() {
            // SAFETY: no selection was made; both objects are ours.
            unsafe {
                let _ = DeleteDC(dc);
                let _ = DeleteObject(bitmap.into());
            }
            return Err(windows::core::Error::from_thread());
        }
        Ok(Self { dc, bitmap, previous, bits: bits.cast(), width, height })
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: restore the DC's original bitmap before deleting our DIB and DC.
        unsafe {
            SelectObject(self.dc, self.previous);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

struct Rasterizer {
    write: IDWriteFactory2,
    fallback: IDWriteFontFallback,
    typography: IDWriteTypography,
    target: ID2D1DCRenderTarget,
    ink: ID2D1SolidColorBrush,
    surface: Option<Surface>,
    formats: HashMap<(u32, bool), IDWriteTextFormat>,
    bitmaps: HashMap<Style, HashMap<String, Rc<Bitmap>>>,
    count: usize,
    locale: Locale,
}

const WHITE: D2D1_COLOR_F = D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
const BLACK: D2D1_COLOR_F = D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };

impl Rasterizer {
    fn new() -> Result<Self> {
        // SAFETY: the rasterizer and its single-threaded target stay on their creating thread.
        unsafe {
            let write: IDWriteFactory2 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let fallback = write.GetSystemFontFallback()?;
            let typography = write.CreateTypography()?;
            typography.AddFontFeature(DWRITE_FONT_FEATURE {
                nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
                parameter: 1,
            })?;
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let target = factory.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_IGNORE,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            })?;
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let ink = target.CreateSolidColorBrush(&WHITE, None)?;
            Ok(Self {
                write, fallback, typography, target, ink, surface: None,
                formats: HashMap::new(), bitmaps: HashMap::new(), count: 0,
                locale: victory_i18n::current(),
            })
        }
    }

    fn draw(&mut self, text: &str, style: Style) -> Result<Bitmap> {
        use windows::core::Interface;
        let Style { pixels, width, height, wrap } = style;
        let utf16: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: all DirectWrite and Direct2D objects were created on this thread;
        // strings, surface, and layout remain alive for the calls that read them.
        unsafe {
            let key = (pixels, wrap);
            if let std::collections::hash_map::Entry::Vacant(entry) = self.formats.entry(key) {
                let tag: Vec<u16> = self.locale.tag().encode_utf16().chain([0]).collect();
                let format = self.write.CreateTextFormat(
                    w!("Segoe UI"), None, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL, pixels as f32, PCWSTR(tag.as_ptr()),
                )?;
                if self.locale.rtl() {
                    format.SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT)?;
                }
                if !wrap {
                    format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                    let ellipsis = self.write.CreateEllipsisTrimmingSign(&format)?;
                    format.SetTrimming(&DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        ..Default::default()
                    }, &ellipsis)?;
                }
                entry.insert(format);
            }
            let layout = self.write.CreateTextLayout(&utf16, &self.formats[&key], width as f32, height as f32)?;
            layout.cast::<IDWriteTextLayout2>()?.SetFontFallback(&self.fallback)?;
            layout.SetTypography(&self.typography, DWRITE_TEXT_RANGE { startPosition: 0, length: utf16.len() as u32 })?;
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics)?;
            let line_height = height.min(metrics.height.ceil() as u32).max(1);

            if self.surface.as_ref().is_none_or(|s| width > s.width || line_height > s.height) {
                let (old_w, old_h) = self.surface.as_ref().map_or((0, 0), |s| (s.width, s.height));
                let surface = Surface::new(width.max(old_w), line_height.max(old_h))?;
                self.target.BindDC(surface.dc, &RECT {
                    left: 0, top: 0, right: surface.width as i32, bottom: surface.height as i32,
                })?;
                self.surface = Some(surface);
            }
            let Some(surface) = &self.surface else { return Err(windows::core::Error::empty()) };
            self.target.BeginDraw();
            self.target.Clear(Some(&BLACK));
            self.target.DrawTextLayout(Default::default(), &layout, &self.ink, D2D1_DRAW_TEXT_OPTIONS_CLIP);
            self.target.EndDraw(None, None)?;
            // GDI draws into the DIB through the bound DC. Flush before reading its bits.
            let _ = GdiFlush();
            let stride = surface.width as usize * 4;
            let pixels = std::slice::from_raw_parts(surface.bits, stride * line_height as usize);
            let alpha = pixels.chunks_exact(stride)
                .flat_map(|row| row[..width as usize * 4].chunks_exact(4).map(|p| p[0]))
                .collect();
            Ok(Bitmap { width, height: line_height, alpha })
        }
    }

    fn bitmap(&mut self, text: &str, style: Style) -> Result<Rc<Bitmap>> {
        let locale = victory_i18n::current();
        if locale != self.locale {
            self.locale = locale;
            self.formats.clear();
            self.bitmaps.clear();
            self.count = 0;
        }
        if let Some(bitmap) = self.bitmaps.get(&style).and_then(|group| group.get(text)) {
            return Ok(Rc::clone(bitmap));
        }
        let bitmap = Rc::new(self.draw(text, style)?);
        if self.count == 256 {
            self.bitmaps.clear();
            self.count = 0;
        }
        self.bitmaps.entry(style).or_default().insert(text.to_owned(), Rc::clone(&bitmap));
        self.count += 1;
        Ok(bitmap)
    }
}

thread_local! {
    static RASTERIZER: RefCell<Option<Rasterizer>> = const { RefCell::new(None) };
}

pub(super) fn bitmap(text: &str, style: Style) -> Option<Rc<Bitmap>> {
    if text.is_empty() || style.width == 0 || style.height == 0 {
        return None;
    }
    RASTERIZER.with_borrow_mut(|state| {
        let result = (|| {
            let rasterizer = match state {
                Some(rasterizer) => rasterizer,
                None => state.insert(Rasterizer::new()?),
            };
            rasterizer.bitmap(text, style)
        })();
        match result {
            Ok(bitmap) => Some(bitmap),
            Err(err) => {
                *state = None;
                static WARNED: std::sync::Once = std::sync::Once::new();
                WARNED.call_once(|| victory_i18n::log!(tracing::Level::WARN, "log-gpu-font-hud-text-renderer-failed", {}, %err,));
                None
            }
        }
    })
}

/// Opaque grayscale on the swap chain. The screen already contains the title,
/// and these pixels are copied over it with no blend stage.
pub(super) fn palette(format: DXGI_FORMAT) -> Option<(usize, [[u8; 8]; 256])> {
    let mut colors = [[0; 8]; 256];
    let bytes = match format {
        DXGI_FORMAT_R8G8B8A8_UNORM | DXGI_FORMAT_B8G8R8A8_UNORM => 4,
        DXGI_FORMAT_R10G10B10A2_UNORM => 4,
        DXGI_FORMAT_R16G16B16A16_FLOAT => 8,
        _ => return None,
    };
    for (i, result) in colors.iter_mut().enumerate() {
        match format {
            DXGI_FORMAT_R10G10B10A2_UNORM => {
                let v = (i as u32 * 1023 + 127) / 255;
                result[..4].copy_from_slice(&(0xC000_0000 | v | v << 10 | v << 20).to_le_bytes());
            }
            DXGI_FORMAT_R16G16B16A16_FLOAT => {
                // The nonzero intensities in [1/255, 1] are all normal binary16 values.
                let v = if i == 0 { 0 } else {
                    let v = (i as f32 / 255.0).to_bits();
                    ((v + (1 << 12) - (112 << 23)) >> 13) as u16
                };
                result[..2].copy_from_slice(&v.to_le_bytes());
                result.copy_within(..2, 2);
                result.copy_within(..2, 4);
                result[6..].copy_from_slice(&0x3C00u16.to_le_bytes());
            }
            _ => result[..4].copy_from_slice(&[i as u8, i as u8, i as u8, 0xFF]),
        }
    }
    Some((bytes, colors))
}
