//! The HUD surfaces share text layout and their opaque overlay upload. CPU text
//! and graphs are only repainted when a surface changes; present copies the last
//! uploaded picture from the card.

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use super::font::{self, Style};
use super::{Host, HostList, transition};

const UPLOADS: usize = 4;

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) struct Geometry {
    pub width: u32,
    pub height: u32,
    pub rim: u32,
    pub pixels: u32,
    pub row: u32,
}

impl Geometry {
    pub(super) fn new(
        (width, height): (u32, u32), rows: u32, columns: u32, font_divisor: u32, below: u32,
    ) -> Self {
        let pixels = (height / font_divisor).clamp(8, 48);
        let row = (pixels * 3).div_ceil(2);
        let rim = (pixels / 3).max(2);
        Self {
            width: width.min(pixels * columns + 2 * rim).max(1),
            height: height.min(row * rows + 2 * rim + below).max(1),
            rim, pixels, row,
        }
    }

    pub(super) fn inner_width(self) -> u32 {
        self.width.saturating_sub(2 * self.rim)
    }
}

pub(super) struct Canvas<'a> {
    pixels: &'a mut [u8],
    palette: &'a [[u8; 8]; 256],
    bytes: usize,
    pitch: usize,
    size: (u32, u32),
}

impl Canvas<'_> {
    pub(super) fn dot(&mut self, x: u32, y: u32, alpha: u8) {
        if x >= self.size.0 || y >= self.size.1 {
            return;
        }
        let at = y as usize * self.pitch + x as usize * self.bytes;
        self.pixels[at..at + self.bytes].copy_from_slice(&self.palette[alpha as usize][..self.bytes]);
    }

    fn text(&mut self, geometry: Geometry, lines: &[String], wrap: bool) -> (u32, u32) {
        let width = geometry.inner_width();
        let mut y = geometry.rim;
        let mut widest = 0;
        for line in lines {
            let remaining = geometry.height.saturating_sub(geometry.rim + y);
            if remaining == 0 {
                break;
            }
            let limit = if wrap { remaining } else { geometry.row.min(remaining) };
            let style = Style::new(geometry.pixels, width, limit, wrap);
            let mut row = geometry.row;
            if let Some(bitmap) = font::bitmap(line, style) {
                for (dy, pixels) in bitmap.alpha.chunks_exact(bitmap.width as usize).enumerate() {
                    for (dx, &alpha) in pixels.iter().enumerate().filter(|&(_, &a)| a != 0) {
                        self.dot(geometry.rim + dx as u32, y + dy as u32, alpha);
                        widest = widest.max(dx as u32 + 1);
                    }
                }
                row = row.max(bitmap.height);
            }
            y += row;
        }
        ((widest + 2 * geometry.rim).min(geometry.width), (y + geometry.rim).min(geometry.height))
    }
}

pub(super) struct Buffers {
    geometry: Geometry,
    format: DXGI_FORMAT,
    pitch: u32,
    bytes: usize,
    palette: [[u8; 8]; 256],
    picture: Vec<u8>,
    uploads: Vec<(ID3D12Resource, *mut u8)>,
    card: ID3D12Resource,
    turn: usize,
    fresh: bool,
    used: bool,
}

// SAFETY: free-threaded resources, and memory only written under the presenter's lock.
unsafe impl Send for Buffers {}

impl Buffers {
    pub(super) fn new(host: &Host, geometry: Geometry, format: DXGI_FORMAT) -> Option<Self> {
        let (bytes, palette) = font::palette(format)?;
        let pitch = (geometry.width * bytes as u32).next_multiple_of(256);
        let length = u64::from(pitch) * u64::from(geometry.height);
        let uploads = (0..UPLOADS).map(|_| host.upload_buffer(length)).collect::<Option<Vec<_>>>()?;
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: length,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            ..Default::default()
        };
        let mut card: Option<ID3D12Resource> = None;
        // SAFETY: plain creation of a buffer.
        unsafe {
            host.device
                .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COMMON, None, &mut card)
                .ok()?;
        }
        Some(Self {
            geometry, format, bytes, palette, pitch, picture: vec![0; length as usize],
            uploads, card: card?, turn: 0, fresh: false, used: false,
        })
    }

    pub(super) fn matches(&self, geometry: Geometry, format: DXGI_FORMAT) -> bool {
        (self.geometry, self.format) == (geometry, format)
    }

    pub(super) fn write(&mut self, lines: &[String], wrap: bool, extra: impl FnOnce(&mut Canvas<'_>)) -> (u32, u32) {
        let geometry = self.geometry;
        let row_bytes = geometry.width as usize * self.bytes;
        let black = &self.palette[0][..self.bytes];
        for row in self.picture.chunks_exact_mut(self.pitch as usize) {
            for pixel in row[..row_bytes].chunks_exact_mut(self.bytes) {
                pixel.copy_from_slice(black);
            }
        }
        let mut canvas = Canvas {
            pixels: &mut self.picture, pitch: self.pitch as usize, bytes: self.bytes,
            palette: &self.palette, size: (geometry.width, geometry.height),
        };
        let text = canvas.text(geometry, lines, wrap);
        extra(&mut canvas);
        self.turn = (self.turn + 1) % UPLOADS;
        // SAFETY: a mapped upload buffer of the picture's size, which the card read frames ago.
        unsafe { std::ptr::copy_nonoverlapping(self.picture.as_ptr(), self.uploads[self.turn].1, self.picture.len()) };
        self.fresh = true;
        text
    }

    pub(super) fn copy(
        &mut self, list: &HostList, back: &ID3D12Resource,
        (x, y): (u32, u32), (width, height): (u32, u32),
    ) {
        let w = self.geometry.width.min(width);
        let h = self.geometry.height.min(height);
        if w == 0 || h == 0 || (!self.fresh && !self.used) {
            return;
        }
        list.keep(&self.card);
        if self.fresh {
            list.keep(&self.uploads[self.turn].0);
        }
        let list = &list.list;
        // SAFETY: this list now owns the GPU resources until its submission finishes.
        unsafe {
            if std::mem::take(&mut self.fresh) {
                // Buffers decay to COMMON at the end of the previous submission.
                self.used = true;
                list.CopyResource(&self.card, &self.uploads[self.turn].0);
                crate::barstat::rb(list, &[transition(&self.card, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
            }
            let from = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&self.card),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                        Offset: 0,
                        Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                            Format: self.format,
                            Width: self.geometry.width,
                            Height: self.geometry.height,
                            Depth: 1,
                            RowPitch: self.pitch,
                        },
                    },
                },
            };
            let to = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(back),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
            };
            let part = D3D12_BOX { left: 0, top: 0, front: 0, right: w, bottom: h, back: 1 };
            list.CopyTextureRegion(&to, x, y, 0, &from, Some(&part));
        }
    }
}
