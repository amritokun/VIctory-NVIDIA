//! Our F3 panel as the user drew it: two translucent bars over the picture, Windows'
//! own font (Segoe UI, smoothed), drawn into a premultiplied RGBA picture on the processor and
//! blended over the swap chain's buffer by a small pixel program (the panel of `hud.rs` used to
//! be copied over the picture, which cannot be translucent).

use std::cell::RefCell;

use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::{PCSTR, s};

use super::{Host, transition};

/// A premultiplied RGBA picture (bytes R, G, B, A).
pub(super) struct Canvas {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
}

/// Horizontal placement of a text.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Align {
    Left,
    Right,
    Center,
}

impl Canvas {
    pub fn new(w: u32, h: u32) -> Canvas {
        Canvas {
            w,
            h,
            px: vec![0; (w * h * 4) as usize],
        }
    }

    /// `color` at `alpha` over what is there, at one pixel.
    fn put(&mut self, x: i32, y: i32, [r, g, b]: [u8; 3], alpha: f32) {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 || alpha <= 0.0 {
            return;
        }
        let a = alpha.min(1.0);
        let i = ((y as u32 * self.w + x as u32) * 4) as usize;
        let keep = 1.0 - a;
        let p = &mut self.px[i..i + 4];
        p[0] = (f32::from(r) * a + f32::from(p[0]) * keep).round() as u8;
        p[1] = (f32::from(g) * a + f32::from(p[1]) * keep).round() as u8;
        p[2] = (f32::from(b) * a + f32::from(p[2]) * keep).round() as u8;
        p[3] = (255.0 * a + f32::from(p[3]) * keep).round() as u8;
    }

    /// A rectangle of `color` at `alpha` (floating coordinates, rounded).
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: [u8; 3], alpha: f32) {
        let (x0, y0) = (x.round() as i32, y.round() as i32);
        let (x1, y1) = (
            (x + w).round().max(x0 as f32 + 1.0) as i32,
            (y + h).round().max(y0 as f32 + 1.0) as i32,
        );
        for yy in y0..y1 {
            for xx in x0..x1 {
                self.put(xx, yy, color, alpha);
            }
        }
    }

    /// A dashed horizontal line.
    #[allow(clippy::too_many_arguments)]
    pub fn dashed(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        thick: f32,
        dash: f32,
        color: [u8; 3],
        alpha: f32,
    ) {
        let mut at = x;
        while at < x + w {
            self.rect(at, y, dash.min(x + w - at), thick, color, alpha);
            at += dash * 2.0;
        }
    }

    /// `text` in Segoe UI of `size` pixels and `weight` (400 normal, 600 semibold, 700 bold),
    /// its cell's top at `y`; returns its width.
    #[allow(clippy::too_many_arguments)]
    pub fn text(
        &mut self,
        x: f32,
        y: f32,
        size: f32,
        weight: i32,
        color: [u8; 3],
        alpha: f32,
        align: Align,
        text: &str,
    ) -> f32 {
        let Some(found) = GDI.with(|g| {
            g.borrow_mut()
                .get_or_insert_with(Gdi::new)
                .cached(size, weight, text)
        }) else {
            return 0.0;
        };
        let (w, h, mask) = (found.0, found.1, &found.2);
        let x0 = match align {
            Align::Left => x,
            Align::Right => x - w as f32,
            Align::Center => x - w as f32 / 2.0,
        }
        .round() as i32;
        let y0 = y.round() as i32;
        // A thin shadow first, so that small text reads over a bright picture (no backdrop).
        let off = (size / 14.0).round().max(1.0) as i32;
        for (dx, dy, c, a) in [(off, off, [0u8, 0, 0], 0.55 * alpha), (0, 0, color, alpha)] {
            for yy in 0..h {
                for xx in 0..w {
                    let m = mask[(yy * w + xx) as usize];
                    if m > 0 {
                        self.put(
                            x0 + xx as i32 + dx,
                            y0 + yy as i32 + dy,
                            c,
                            a * f32::from(m) / 255.0,
                        );
                    }
                }
            }
        }
        w as f32
    }

    /// The width `text` would take.
    pub fn measure(&self, size: f32, weight: i32, text: &str) -> f32 {
        GDI.with(|g| {
            g.borrow_mut()
                .get_or_insert_with(Gdi::new)
                .measure(size, weight, text)
        }) as f32
    }
}

thread_local! {
    static GDI: RefCell<Option<Gdi>> = const { RefCell::new(None) };
}

/// A memory device context with a 32-bit picture to draw text into, and the fonts made so far.
struct Gdi {
    dc: windows_sys::Win32::Graphics::Gdi::HDC,
    bits: *mut u8,
    bw: u32,
    bh: u32,
    fonts: Vec<((u32, i32), windows_sys::Win32::Graphics::Gdi::HFONT)>,
    /// Texts drawn before (labels repeat every picture; numbers often do).
    cache: std::collections::HashMap<(u32, i32, String), std::rc::Rc<(u32, u32, Vec<u8>)>>,
}

impl Gdi {
    fn new() -> Gdi {
        use windows_sys::Win32::Graphics::Gdi::*;
        let (bw, bh) = (2400u32, 220u32);
        // SAFETY: a memory DC and a DIB section of our own, selected into it for the run.
        unsafe {
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            let mut bi: BITMAPINFO = std::mem::zeroed();
            bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            bi.bmiHeader.biWidth = bw as i32;
            bi.bmiHeader.biHeight = -(bh as i32);
            bi.bmiHeader.biPlanes = 1;
            bi.bmiHeader.biBitCount = 32;
            bi.bmiHeader.biCompression = BI_RGB;
            let mut bits = std::ptr::null_mut();
            let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
            SelectObject(dc, bmp);
            SetBkMode(dc, TRANSPARENT as i32);
            SetTextColor(dc, 0x00FF_FFFF);
            Gdi {
                dc,
                bits: bits.cast(),
                bw,
                bh,
                fonts: Vec::new(),
                cache: std::collections::HashMap::new(),
            }
        }
    }

    fn font(&mut self, size: f32, weight: i32) {
        use windows_sys::Win32::Graphics::Gdi::*;
        let key = (size.round() as u32, weight);
        let font = match self.fonts.iter().find(|f| f.0 == key) {
            Some(f) => f.1,
            None => {
                let face: Vec<u16> = "Segoe UI".encode_utf16().chain([0]).collect();
                // SAFETY: a plain font creation; kept for the run.
                let f = unsafe {
                    CreateFontW(
                        -(key.0 as i32),
                        0,
                        0,
                        0,
                        weight,
                        0,
                        0,
                        0,
                        u32::from(DEFAULT_CHARSET),
                        u32::from(OUT_TT_PRECIS),
                        u32::from(CLIP_DEFAULT_PRECIS),
                        u32::from(ANTIALIASED_QUALITY),
                        u32::from(VARIABLE_PITCH | FF_SWISS),
                        face.as_ptr(),
                    )
                };
                self.fonts.push((key, f));
                f
            }
        };
        // SAFETY: our DC and a font of ours.
        unsafe { SelectObject(self.dc, font) };
    }

    fn measure(&mut self, size: f32, weight: i32, text: &str) -> u32 {
        use windows_sys::Win32::Graphics::Gdi::GetTextExtentPoint32W;
        self.font(size, weight);
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut sz = windows_sys::Win32::Foundation::SIZE::default();
        // SAFETY: our DC; the string and its length.
        unsafe { GetTextExtentPoint32W(self.dc, wide.as_ptr(), wide.len() as i32, &mut sz) };
        sz.cx.max(0) as u32
    }

    /// [`Gdi::draw`], kept: a text drawn before is not drawn again.
    fn cached(
        &mut self,
        size: f32,
        weight: i32,
        text: &str,
    ) -> Option<std::rc::Rc<(u32, u32, Vec<u8>)>> {
        let key = ((size * 4.0).round() as u32, weight, text.to_owned());
        if let Some(found) = self.cache.get(&key) {
            return Some(found.clone());
        }
        if self.cache.len() > 2000 {
            self.cache.clear();
        }
        let made = std::rc::Rc::new(self.draw(size, weight, text)?);
        self.cache.insert(key, made.clone());
        Some(made)
    }

    /// The text's coverage, one byte a pixel: (width, height, mask).
    fn draw(&mut self, size: f32, weight: i32, text: &str) -> Option<(u32, u32, Vec<u8>)> {
        use windows_sys::Win32::Graphics::Gdi::*;
        if self.dc.is_null() || self.bits.is_null() || text.is_empty() {
            return None;
        }
        self.font(size, weight);
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut sz = windows_sys::Win32::Foundation::SIZE::default();
        // SAFETY: our DC, its DIB's memory (bw x bh x 4 bytes), the string and its length.
        unsafe {
            GetTextExtentPoint32W(self.dc, wide.as_ptr(), wide.len() as i32, &mut sz);
            let (w, h) = (
                (sz.cx.max(1) as u32 + 4).min(self.bw),
                (sz.cy.max(1) as u32 + 2).min(self.bh),
            );
            for row in 0..h {
                std::ptr::write_bytes(
                    self.bits.add((row * self.bw * 4) as usize),
                    0,
                    (w * 4) as usize,
                );
            }
            TextOutW(self.dc, 0, 0, wide.as_ptr(), wide.len() as i32);
            GdiFlush();
            let mut mask = vec![0u8; (w * h) as usize];
            for row in 0..h {
                for col in 0..w {
                    let p = self.bits.add(((row * self.bw + col) * 4) as usize);
                    mask[(row * w + col) as usize] = (*p).max(*p.add(1)).max(*p.add(2));
                }
            }
            Some((w, h, mask))
        }
    }
}

const SOURCE: &str = r#"
#define RS "DescriptorTable(SRV(t0), visibility=SHADER_VISIBILITY_PIXEL), RootConstants(num32BitConstants=7, b0, visibility=SHADER_VISIBILITY_PIXEL), UAV(u0, visibility=SHADER_VISIBILITY_PIXEL), StaticSampler(s0, filter=FILTER_MIN_MAG_MIP_POINT, addressU=TEXTURE_ADDRESS_CLAMP, addressV=TEXTURE_ADDRESS_CLAMP)"
#define CRS "DescriptorTable(SRV(t1)), UAV(u0), RootConstants(num32BitConstants=5, b0)"
Texture2D<float4> panel : register(t0);
SamplerState point_ : register(s0);
cbuffer Part : register(b0) { float4 part; float linear_out; float band; float shade_on; };
// The brightness of the picture behind each bar (0 top, 1 bottom), smoothed over time.
RWStructuredBuffer<float> light : register(u0);
struct V { float4 at : SV_Position; float2 uv : TEXCOORD0; };
[RootSignature(RS)]
V vs(uint id : SV_VertexID) {
    V v;
    v.uv = float2((id << 1) & 2, id & 2);
    v.at = float4(v.uv * float2(2, -2) + float2(-1, 1), 0, 1);
    return v;
}
[RootSignature(RS)]
float4 ps(V v) : SV_Target {
    float4 c = panel.SampleLevel(point_, part.xy + v.uv * part.zw, 0);
    if (linear_out > 0.5 && c.a > 0) {
        float3 straight = c.rgb / c.a;
        c.rgb = straight * straight * c.a;
    }
    if (shade_on > 0.5) {
        // A black shade under the panel, darkest at the bar's outer edge, as strong as
        // the picture behind is bright: none over a dark scene.
        uint b = band > 0.5 ? 1 : 0;
        float strength = 0.62 * smoothstep(0.10, 0.55, light[b]);
        float edge = b == 1 ? v.uv.y : 1.0 - v.uv.y;
        float s = strength * smoothstep(0.0, 0.4, edge);
        c.a = c.a + s * (1.0 - c.a);
    }
    return c;
}

// The brightness of the two bars' rows of the picture, copied into `scene`: 2048 points
// of each, averaged by one group, eased into `light`.
Texture2D<float4> scene : register(t1);
cbuffer Measure : register(b0) { uint scene_w; uint top_h; uint bottom_h; float ease; uint linear_in; };
groupshared float sums[256];
[RootSignature(CRS)]
[numthreads(256, 1, 1)]
void measure(uint t : SV_GroupIndex) {
    uint b = t / 128;
    uint local = t % 128;
    uint y0 = b == 0 ? 0 : top_h;
    uint h = b == 0 ? top_h : bottom_h;
    float sum = 0;
    [loop] for (uint j = 0; j < 16; j++) {
        uint i = local * 16 + j;
        uint x = (uint)(((i % 64) + 0.5) * scene_w / 64.0);
        uint y = y0 + (uint)(((i / 64) + 0.5) * h / 32.0);
        float3 rgb = saturate(scene.Load(int3(x, y, 0)).rgb);
        float l = dot(rgb, float3(0.2126, 0.7152, 0.0722));
        sum += linear_in != 0 ? sqrt(l) : l;
    }
    sums[t] = sum;
    GroupMemoryBarrierWithGroupSync();
    [loop] for (uint step = 64; step > 0; step >>= 1) {
        if (local < step) sums[t] += sums[t + step];
        GroupMemoryBarrierWithGroupSync();
    }
    if (local == 0) light[b] = lerp(light[b], sums[t] / 2048.0, ease);
}
"#;

fn compile(entry: PCSTR, target: PCSTR) -> windows::core::Result<ID3DBlob> {
    // SAFETY: NUL-terminated literals of our own.
    let (entry, target) = unsafe {
        (
            entry.to_string().unwrap_or_default(),
            target.to_string().unwrap_or_default(),
        )
    };
    crate::hlsl::blob(&crate::hlsl::compile_for(
        "panel overlay",
        SOURCE,
        &entry,
        &target,
    )?)
}

/// The shade's measuring program, compiled once on a thread of its own (the system's
/// compiler takes seconds over it, which the frames must not wait for): `None` until ready.
fn shade_code() -> Option<&'static Option<Vec<u8>>> {
    static CODE: std::sync::OnceLock<Option<Vec<u8>>> = std::sync::OnceLock::new();
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        let _ = std::thread::Builder::new()
            .name("victory-panel-shade".into())
            .spawn(|| {
                let _ = CODE.set(
                    crate::hlsl::compile_for("panel overlay", SOURCE, "measure", "cs_5_1").ok(),
                );
            });
    });
    CODE.get()
}

fn shade_wanted() -> bool {
    std::env::var("VICTORY_PANEL_SHADE").map_or(true, |v| v != "0")
}

/// A pointer the painting thread may write through (the slot is not read by the card meanwhile).
pub(super) struct SendPtr(pub *mut u8);
// SAFETY: one thread writes a slot at a time, and the card reads it only after `commit`.
unsafe impl Send for SendPtr {}

/// An upload buffer to write the next picture into: its index, memory, row pitch and size, and
/// whether the picture must go whole (a new layer).
pub(super) struct Slot {
    pub idx: usize,
    pub ptr: SendPtr,
    pub pitch: u32,
    pub w: u32,
    pub h: u32,
    pub full: bool,
}

impl Slot {
    /// Writes `c`'s rows that differ from `last` (all if `full` or the size changed) and keeps it
    /// as the new `last`: the rows written, or `None` if nothing changed.
    pub fn fill(&self, c: Canvas, last: &mut Vec<u8>) -> Option<(u32, u32)> {
        let rows = c.h.min(self.h);
        let stride = (c.w * 4) as usize;
        let row = |_px: &[u8], r: u32| -> std::ops::Range<usize> {
            r as usize * stride..(r as usize + 1) * stride
        };
        let (first, end) = if !self.full && last.len() == c.px.len() {
            let changed: Vec<u32> = (0..rows)
                .filter(|&r| c.px[row(&c.px, r)] != last[row(last, r)])
                .collect();
            (*changed.first()?, changed.last()? + 1)
        } else {
            (0, rows)
        };
        for r in first..end {
            let from = &c.px[row(&c.px, r)];
            // SAFETY: a mapped upload buffer of `pitch` x `h` bytes, written by this thread only.
            unsafe {
                std::ptr::copy_nonoverlapping(
                    from.as_ptr(),
                    self.ptr.0.add((r * self.pitch) as usize),
                    from.len().min((self.w * 4) as usize),
                )
            };
        }
        *last = c.px;
        Some((first, end))
    }
}

/// The card's side: the picture's uploads, its texture, and the program that blends it.
pub(super) struct Layer {
    format: DXGI_FORMAT,
    w: u32,
    h: u32,
    pitch: u32,
    uploads: Vec<(ID3D12Resource, *mut u8)>,
    turn: usize,
    fresh: bool,
    texture: ID3D12Resource,
    copied: bool,
    /// The rows of the newest picture to bring over, and whether the next one must be whole.
    dirty: (u32, u32),
    needs_full: bool,
    heap: ID3D12DescriptorHeap,
    root: ID3D12RootSignature,
    pso: ID3D12PipelineState,
    /// The shade: the bars' rows of the picture and the program that measures their
    /// brightness (none if either could not be made, or `VICTORY_PANEL_SHADE=0`), and the
    /// brightness the card keeps.
    shade: Option<Shade>,
    light: ID3D12Resource,
    /// Whether the shade was made (or given up on), when the brightness was last
    /// measured (every 400 ms, eased by the time between), and the descriptor size.
    shade_tried: bool,
    measured_at: Option<std::time::Instant>,
    inc: u64,
}

struct Shade {
    scene: ID3D12Resource,
    root: ID3D12RootSignature,
    pso: ID3D12PipelineState,
}

// SAFETY: free-threaded resources, written only under the presenter's lock.
unsafe impl Send for Layer {}

impl Layer {
    /// For a picture of `w` x `h` blended over buffers of `format`.
    pub fn new(host: &Host, format: DXGI_FORMAT, w: u32, h: u32) -> Option<Layer> {
        let pitch = (w * 4).next_multiple_of(256);
        let bytes = u64::from(pitch) * u64::from(h);
        let uploads = (0..4)
            .map(|_| host.upload_buffer(bytes))
            .collect::<Option<Vec<_>>>()?;
        let (vs, ps) = (
            compile(s!("vs"), s!("vs_5_1")).ok()?,
            compile(s!("ps"), s!("ps_5_1")).ok()?,
        );
        if shade_wanted() {
            let _ = shade_code();
        }
        // SAFETY: plain creations; the blobs' bytes alive through the calls.
        unsafe {
            let bytes_of = |b: &ID3DBlob| {
                std::slice::from_raw_parts(b.GetBufferPointer().cast::<u8>(), b.GetBufferSize())
            };
            let root: ID3D12RootSignature =
                host.device.CreateRootSignature(0, bytes_of(&vs)).ok()?;
            let code = |b: &ID3DBlob| D3D12_SHADER_BYTECODE {
                pShaderBytecode: b.GetBufferPointer(),
                BytecodeLength: b.GetBufferSize(),
            };
            let mut desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&root),
                VS: code(&vs),
                PS: code(&ps),
                SampleMask: u32::MAX,
                RasterizerState: D3D12_RASTERIZER_DESC {
                    FillMode: D3D12_FILL_MODE_SOLID,
                    CullMode: D3D12_CULL_MODE_NONE,
                    ..Default::default()
                },
                PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
                NumRenderTargets: 1,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                ..Default::default()
            };
            desc.RTVFormats[0] = format;
            let rt = &mut desc.BlendState.RenderTarget[0];
            rt.BlendEnable = true.into();
            rt.SrcBlend = D3D12_BLEND_ONE;
            rt.DestBlend = D3D12_BLEND_INV_SRC_ALPHA;
            rt.BlendOp = D3D12_BLEND_OP_ADD;
            rt.SrcBlendAlpha = D3D12_BLEND_ZERO;
            rt.DestBlendAlpha = D3D12_BLEND_ONE;
            rt.BlendOpAlpha = D3D12_BLEND_OP_ADD;
            rt.RenderTargetWriteMask = D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8;
            let pso: ID3D12PipelineState = host.device.CreateGraphicsPipelineState(&desc).ok()?;
            let heap_props = D3D12_HEAP_PROPERTIES {
                Type: D3D12_HEAP_TYPE_DEFAULT,
                ..Default::default()
            };
            let tdesc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: u64::from(w),
                Height: h,
                DepthOrArraySize: 1,
                MipLevels: 1,
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
                ..Default::default()
            };
            let mut texture: Option<ID3D12Resource> = None;
            host.device
                .CreateCommittedResource(
                    &heap_props,
                    D3D12_HEAP_FLAG_NONE,
                    &tdesc,
                    D3D12_RESOURCE_STATE_COPY_DEST,
                    None,
                    &mut texture,
                )
                .ok()?;
            let texture = texture?;
            let heap: ID3D12DescriptorHeap = host
                .device
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                    NumDescriptors: 2,
                    Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                    NodeMask: 0,
                })
                .ok()?;
            let srv = D3D12_SHADER_RESOURCE_VIEW_DESC {
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
                Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                    Texture2D: D3D12_TEX2D_SRV {
                        MipLevels: 1,
                        ..Default::default()
                    },
                },
            };
            host.device.CreateShaderResourceView(
                Some(&texture),
                Some(&srv),
                heap.GetCPUDescriptorHandleForHeapStart(),
            );
            // Floats the card keeps: the brightness behind each bar.
            let bdesc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                Width: 256,
                Height: 1,
                DepthOrArraySize: 1,
                MipLevels: 1,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                ..Default::default()
            };
            let mut light: Option<ID3D12Resource> = None;
            host.device
                .CreateCommittedResource(
                    &heap_props,
                    D3D12_HEAP_FLAG_NONE,
                    &bdesc,
                    D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                    None,
                    &mut light,
                )
                .ok()?;
            let light = light?;
            Some(Layer {
                format,
                w,
                h,
                pitch,
                uploads,
                turn: 0,
                fresh: false,
                texture,
                copied: false,
                dirty: (0, h),
                needs_full: true,
                heap,
                root,
                pso,
                shade: None,
                light,
                shade_tried: !shade_wanted(),
                measured_at: None,
                inc: u64::from(
                    host.device
                        .GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV),
                ),
            })
        }
    }

    /// The shade's parts, once its program is compiled: the bars' rows of the picture
    /// (in the buffer's format) and the measuring pipeline. Quick: no compiling here.
    fn make_shade(&self, host: &Host, cs: &[u8]) -> Option<Shade> {
        // SAFETY: plain creations; `cs` alive through them.
        unsafe {
            let croot: ID3D12RootSignature = host.device.CreateRootSignature(0, cs).ok()?;
            let cdesc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&croot),
                CS: D3D12_SHADER_BYTECODE {
                    pShaderBytecode: cs.as_ptr().cast(),
                    BytecodeLength: cs.len(),
                },
                ..Default::default()
            };
            let cpso: ID3D12PipelineState = host.device.CreateComputePipelineState(&cdesc).ok()?;
            let heap_props = D3D12_HEAP_PROPERTIES {
                Type: D3D12_HEAP_TYPE_DEFAULT,
                ..Default::default()
            };
            let sdesc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: u64::from(self.w),
                Height: self.h,
                DepthOrArraySize: 1,
                MipLevels: 1,
                Format: self.format,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
                ..Default::default()
            };
            let mut scene: Option<ID3D12Resource> = None;
            host.device
                .CreateCommittedResource(
                    &heap_props,
                    D3D12_HEAP_FLAG_NONE,
                    &sdesc,
                    D3D12_RESOURCE_STATE_COPY_DEST,
                    None,
                    &mut scene,
                )
                .ok()?;
            let scene = scene?;
            let ssrv = D3D12_SHADER_RESOURCE_VIEW_DESC {
                Format: self.format,
                ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
                Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                    Texture2D: D3D12_TEX2D_SRV {
                        MipLevels: 1,
                        ..Default::default()
                    },
                },
            };
            let mut at = self.heap.GetCPUDescriptorHandleForHeapStart();
            at.ptr += host
                .device
                .GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV)
                as usize;
            host.device
                .CreateShaderResourceView(Some(&scene), Some(&ssrv), at);
            Some(Shade {
                scene,
                root: croot,
                pso: cpso,
            })
        }
    }

    pub fn fits(&self, format: DXGI_FORMAT, w: u32, h: u32) -> bool {
        (self.format, self.w, self.h) == (format, w, h)
    }

    /// Where the next picture may be written (by the painting thread, not the frame's): an upload
    /// buffer the card read long ago (there are four, a picture twice a second).
    pub fn next_slot(&self) -> Slot {
        let idx = (self.turn + 1) % self.uploads.len();
        Slot {
            idx,
            ptr: SendPtr(self.uploads[idx].1),
            pitch: self.pitch,
            w: self.w,
            h: self.h,
            full: self.needs_full,
        }
    }

    /// The painting thread wrote rows `first..last` of a picture into slot `idx`.
    pub fn commit(&mut self, idx: usize, first: u32, last: u32) {
        self.turn = idx;
        self.dirty = (first, last.min(self.h));
        self.needs_full = false;
        self.fresh = true;
    }

    /// The next picture, put in an upload buffer the card read long ago (on the calling thread).
    #[allow(dead_code)]
    pub fn write(&mut self, c: &Canvas) {
        let rows = c.h.min(self.h);
        let stride = (c.w * 4) as usize;
        fn row_of(px: &[u8], r: u32, stride: usize) -> &[u8] {
            &px[r as usize * stride..(r as usize + 1) * stride]
        }
        let _ = (row_of, stride);
        let (first, last) = (0, rows);
        self.dirty = (first, last);
        self.turn = (self.turn + 1) % self.uploads.len();
        let dst = self.uploads[self.turn].1;
        for row in first..last {
            let from = &c.px[(row * c.w * 4) as usize..((row + 1) * c.w * 4) as usize];
            // SAFETY: a mapped upload buffer of `pitch` x `h` bytes.
            unsafe {
                std::ptr::copy_nonoverlapping(
                    from.as_ptr(),
                    dst.add((row * self.pitch) as usize),
                    from.len().min((self.w * 4) as usize),
                )
            };
        }
        self.fresh = true;
    }

    /// Records the blend of the picture's parts over `back` (in the state to be copied into, as
    /// it is left): each part `(src_y, height, dst_y)` in the picture's and the buffer's rows.
    pub fn draw(
        &mut self,
        host: &Host,
        list: &ID3D12GraphicsCommandList,
        back: &ID3D12Resource,
        (width, height): (u32, u32),
        parts: &[(u32, u32, u32)],
    ) {
        if !self.shade_tried
            && let Some(code) = shade_code()
        {
            self.shade_tried = true;
            self.shade = code.as_deref().and_then(|cs| self.make_shade(host, cs));
            if self.shade.is_none() {
                tracing::warn!(
                    "panel F3: the shade under the panel could not be made; it is drawn without it"
                );
            }
        }
        let now = std::time::Instant::now();
        let since = self.measured_at.map_or(1.0, |t| (now - t).as_secs_f32());
        let measure = self.shade.is_some() && since >= 0.4;
        let ease = if measure {
            self.measured_at = Some(now);
            1.0 - (-since.min(1.0) / 0.8).exp()
        } else {
            0.0
        };
        // SAFETY: an open list; live resources; the barriers bring each to the state it is used in.
        unsafe {
            if std::mem::take(&mut self.fresh) {
                if self.copied {
                    list.ResourceBarrier(&[transition(
                        &self.texture,
                        D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                        D3D12_RESOURCE_STATE_COPY_DEST,
                    )]);
                }
                let from = D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::transmute_copy(&self.uploads[self.turn].0),
                    Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                        PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                            Offset: 0,
                            Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                                Width: self.w,
                                Height: self.h,
                                Depth: 1,
                                RowPitch: self.pitch,
                            },
                        },
                    },
                };
                let to = D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::transmute_copy(&self.texture),
                    Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                        SubresourceIndex: 0,
                    },
                };
                let (y0, y1) = self.dirty;
                let rows = D3D12_BOX {
                    left: 0,
                    top: y0,
                    front: 0,
                    right: self.w,
                    bottom: y1,
                    back: 1,
                };
                list.CopyTextureRegion(&to, 0, y0, 0, &from, Some(&rows));
                list.ResourceBarrier(&[transition(
                    &self.texture,
                    D3D12_RESOURCE_STATE_COPY_DEST,
                    D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                )]);
                self.copied = true;
            }
            if !self.copied {
                return;
            }
            let linear = if self.format == DXGI_FORMAT_R16G16B16A16_FLOAT {
                1.0f32
            } else {
                0.0
            };
            let inc = self.inc;
            let w = self.w.min(width);
            if let Some(shade) = self.shade.as_ref().filter(|_| measure) {
                // The bars' rows of the picture into `scene` (where the panel's own rows
                // are), then their brightness, measured and eased on the card.
                list.ResourceBarrier(&[transition(
                    back,
                    D3D12_RESOURCE_STATE_COPY_DEST,
                    D3D12_RESOURCE_STATE_COPY_SOURCE,
                )]);
                let to = D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::transmute_copy(&shade.scene),
                    Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                        SubresourceIndex: 0,
                    },
                };
                let from = D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::transmute_copy(back),
                    Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                        SubresourceIndex: 0,
                    },
                };
                let mut rows_of = [0u32; 2];
                for (n, &(src_y, part_h, dst_y)) in parts.iter().enumerate().take(2) {
                    let part_h = part_h.min(height.saturating_sub(dst_y));
                    if part_h == 0 || w == 0 {
                        continue;
                    }
                    rows_of[n] = part_h;
                    let rows = D3D12_BOX {
                        left: 0,
                        top: dst_y,
                        front: 0,
                        right: w,
                        bottom: dst_y + part_h,
                        back: 1,
                    };
                    list.CopyTextureRegion(&to, 0, src_y, 0, &from, Some(&rows));
                }
                list.ResourceBarrier(&[
                    transition(
                        back,
                        D3D12_RESOURCE_STATE_COPY_SOURCE,
                        D3D12_RESOURCE_STATE_RENDER_TARGET,
                    ),
                    transition(
                        &shade.scene,
                        D3D12_RESOURCE_STATE_COPY_DEST,
                        D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                    ),
                ]);
                list.SetDescriptorHeaps(&[Some(self.heap.clone())]);
                list.SetComputeRootSignature(&shade.root);
                list.SetPipelineState(&shade.pso);
                let mut table = self.heap.GetGPUDescriptorHandleForHeapStart();
                table.ptr += inc;
                list.SetComputeRootDescriptorTable(0, table);
                list.SetComputeRootUnorderedAccessView(1, self.light.GetGPUVirtualAddress());
                let second_at = parts.get(1).map_or(rows_of[0], |p| p.0);
                for (i, v) in [
                    w.max(1),
                    second_at,
                    rows_of[1],
                    ease.to_bits(),
                    u32::from(linear > 0.5),
                ]
                .into_iter()
                .enumerate()
                {
                    list.SetComputeRoot32BitConstant(2, v, i as u32);
                }
                list.Dispatch(1, 1, 1);
                list.ResourceBarrier(&[
                    D3D12_RESOURCE_BARRIER {
                        Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
                        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
                        Anonymous: D3D12_RESOURCE_BARRIER_0 {
                            UAV: std::mem::ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER {
                                pResource: std::mem::transmute_copy(&self.light),
                            }),
                        },
                    },
                    transition(
                        &shade.scene,
                        D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                        D3D12_RESOURCE_STATE_COPY_DEST,
                    ),
                ]);
            } else {
                list.ResourceBarrier(&[transition(
                    back,
                    D3D12_RESOURCE_STATE_COPY_DEST,
                    D3D12_RESOURCE_STATE_RENDER_TARGET,
                )]);
            }
            let shade_on = if self.shade.is_some() { 1.0f32 } else { 0.0 };
            let rtv = host.rtv(Some(back), None);
            list.OMSetRenderTargets(1, Some(&rtv), false, None);
            list.SetDescriptorHeaps(&[Some(self.heap.clone())]);
            list.SetGraphicsRootSignature(&self.root);
            list.SetPipelineState(&self.pso);
            list.SetGraphicsRootDescriptorTable(0, self.heap.GetGPUDescriptorHandleForHeapStart());
            list.SetGraphicsRootUnorderedAccessView(2, self.light.GetGPUVirtualAddress());
            list.IASetPrimitiveTopology(
                windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
            );
            for (n, &(src_y, part_h, dst_y)) in parts.iter().enumerate() {
                let part_h = part_h.min(height.saturating_sub(dst_y));
                if part_h == 0 || w == 0 {
                    continue;
                }
                let k = [
                    0.0f32,
                    src_y as f32 / self.h as f32,
                    w as f32 / self.w as f32,
                    part_h as f32 / self.h as f32,
                    linear,
                    if n == 0 { 0.0 } else { 1.0 },
                    shade_on,
                ];
                for (i, v) in k.iter().enumerate() {
                    list.SetGraphicsRoot32BitConstant(1, v.to_bits(), i as u32);
                }
                list.RSSetViewports(&[D3D12_VIEWPORT {
                    TopLeftX: 0.0,
                    TopLeftY: dst_y as f32,
                    Width: w as f32,
                    Height: part_h as f32,
                    MinDepth: 0.0,
                    MaxDepth: 1.0,
                }]);
                list.RSSetScissorRects(&[windows::Win32::Foundation::RECT {
                    left: 0,
                    top: dst_y as i32,
                    right: w as i32,
                    bottom: (dst_y + part_h) as i32,
                }]);
                list.DrawInstanced(3, 1, 0, 0);
            }
            list.ResourceBarrier(&[transition(
                back,
                D3D12_RESOURCE_STATE_RENDER_TARGET,
                D3D12_RESOURCE_STATE_COPY_DEST,
            )]);
        }
    }
}
