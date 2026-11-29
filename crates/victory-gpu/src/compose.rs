//! Presented planes as one image: the console's display shows each plane's
//! source rectangle scaled into its place on the screen, and puts the
//! second (the interface) over the first (the scene). The game presents two
//! planes on Series S; a title with a dynamic resolution presents part of
//! its texture (`D3D12XBOX_PRESENT_PLANE_PARAMETERS::pSrcViewRects`).

use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::{PCSTR, s};

use crate::host::Host;

/// Display-space lift of dark scene pixels, before the interface is blended.
/// Zero preserves the title's output; the largest accepted lift is 0.3.
pub(crate) fn shadow_lift() -> f32 {
    std::env::var("VICTORY_SHADOW_LIFT")
        .ok()
        .and_then(|s| s.parse::<f32>().ok())
        .filter(|v| v.is_finite())
        .unwrap_or(0.0)
        .clamp(0.0, 0.3)
}

pub(crate) fn center_series_x_ui() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        crate::switch::on("VICTORY_NATIVE_1440P")
            && std::env::var_os("VICTORY_UI_LETTERBOX").is_none_or(|value| value != "0")
    })
}

/// Where a plane is shown: its source rectangle (pixels of its texture,
/// left, top, right, bottom; `None`: all of it) and its place on the screen
/// (fractions of it, the same order; `None`: all of it), as
/// `pSrcViewRects` and `pDestPlacementBase` give them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Placement {
    pub source: Option<[i32; 4]>,
    pub dest: Option<[f32; 4]>,
}

impl Placement {
    pub const WHOLE: Placement = Placement { source: None, dest: None };

    /// The texture shown whole over the whole screen.
    pub(crate) fn is_whole(&self, width: u64, height: u32) -> bool {
        self.uv(width, height) == [0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0, 1.0]
    }

    /// Keep the legacy interface canvas proportional when spanning a wider output.
    pub(crate) fn center_legacy_ui(self, canvas: (u64, u32), output: (u64, u32)) -> Self {
        let (width, height) = output;
        let (canvas_width, canvas_height) = canvas;
        if canvas_height == 0
            || canvas_width * 9 != u64::from(canvas_height) * 16
            || height == 0
            || width * 9 <= u64::from(height) * 16
            || !self.is_whole(canvas_width, canvas_height)
        {
            return self;
        }
        let band = (u64::from(height) * 16 + 4) / 9;
        let left = (width - band) / 2;
        let dest = [left as f32 / width as f32, 0.0, (left + band) as f32 / width as f32, 1.0];
        Self { dest: Some(dest), ..self }
    }

    /// The shader's constants: the source as texture coordinates, then the
    /// place on the screen.
    pub(crate) fn uv(&self, width: u64, height: u32) -> [f32; 8] {
        let [w, h] = [width as f32, height as f32];
        let source = self.source.map_or([0.0, 0.0, 1.0, 1.0], |[l, t, r, b]| {
            [l as f32 / w, t as f32 / h, r as f32 / w, b as f32 / h]
        });
        let dest = self.dest.unwrap_or([0.0, 0.0, 1.0, 1.0]);
        [source[0], source[1], source[2], source[3], dest[0], dest[1], dest[2], dest[3]]
    }
}

/// Root constants: scene and HUD placements, optional layer bits and shadow lift.
const CONSTANTS: u32 = 18;
const VIEWS: u32 = 5;
static PLAYING: std::sync::OnceLock<fn() -> bool> = std::sync::OnceLock::new();

pub fn set_gameplay_hud_probe(probe: fn() -> bool) {
    let _ = PLAYING.set(probe);
}

pub(crate) fn gameplay_hud_at_edges() -> bool {
    std::env::var_os("VICTORY_HUD_POSITION").is_some_and(|value| value == "edges")
        && PLAYING.get().is_some_and(|playing| playing())
}

const SOURCE: &str = r#"
#define RS "RootConstants(num32BitConstants=18, b0), DescriptorTable(SRV(t0, numDescriptors=4), UAV(u0)), StaticSampler(s0, filter=FILTER_MIN_MAG_MIP_LINEAR, addressU=TEXTURE_ADDRESS_CLAMP, addressV=TEXTURE_ADDRESS_CLAMP)"
Texture2D<float4> scene : register(t0);
Texture2D<float4> over : register(t1);
Texture2D<float4> markers : register(t2);
Buffer<uint> splits : register(t3);
RWBuffer<uint> found_splits : register(u0);
SamplerState smooth_ : register(s0);
cbuffer Planes : register(b0) {
    float4 scene_source; float4 scene_place;
    float4 over_source; float4 over_place;
    uint layers; float shadow_lift;
};
struct V { float4 at : SV_Position; float2 uv : TEXCOORD0; };
[RootSignature(RS)]
V vs(uint id : SV_VertexID) {
    V v;
    v.uv = float2((id << 1) & 2, id & 2);
    v.at = float4(v.uv * float2(2, -2) + float2(-1, 1), 0, 1);
    return v;
}
// A plane at screen position `uv`: its source rectangle stretched over its
// place, nothing (zero) outside that place.
float4 plane(Texture2D<float4> t, float4 source, float4 place, float2 uv) {
    float2 f = (uv - place.xy) / (place.zw - place.xy);
    if (any(f < 0) || any(f > 1)) return 0;
    return t.SampleLevel(smooth_, lerp(source.xy, source.zw, f), 0);
}
[RootSignature(RS)]
// Bit-level NaN/Inf-safe saturate (from aki-gta6/aki-runtime 33c21b9 via ProjectLeonida/mandy a8d2f48):
// plain saturate(NaN) evaluates to 0.0 (black specks / black sun).
float clean1(float x) {
#if CLEAN
    return (asuint(x) & 0x7FFFFFFFu) > 0x7F800000u ? 1.0 : saturate(x);
#else
    return saturate(x);
#endif
}
float3 clean(float3 x) {
    return float3(clean1(x.r), clean1(x.g), clean1(x.b));
}
groupshared uint covered[16];

uint seam(uint i, uint width) {
    const float candidates[8] = { 0.25, 0.28, 0.22, 0.31, 0.19, 0.35, 0.15, 0.10 };
    uint x = clamp((uint)round(candidates[i % 8] * width), 1u, width - 1);
    return i < 8 ? x : width - x;
}

// Two transparent columns protect the bilinear samples on each side of a cut.
[RootSignature(RS)]
[numthreads(16, 8, 1)]
void find_splits(uint3 id : SV_GroupThreadID, uint index : SV_GroupIndex) {
    uint width, height;
    over.GetDimensions(width, height);
    if (width < 4) {
        if (index == 0) { found_splits[0] = 0; found_splits[1] = width; }
        return;
    }
    uint x = seam(id.x, width);
    if (id.y == 0) covered[id.x] = 0;
    GroupMemoryBarrierWithGroupSync();
    for (uint y = id.y; y < height; y += 8) {
        if (over.Load(int3(x - 1, y, 0)).a != 0 || over.Load(int3(x, y, 0)).a != 0) {
            InterlockedOr(covered[id.x], 1);
            break;
        }
    }
    GroupMemoryBarrierWithGroupSync();
    if (index < 2) {
        uint cut = index == 0 ? 0 : width;
        for (uint i = index * 8; i < (index + 1) * 8; ++i) {
            if (covered[i] == 0) { cut = seam(i, width); break; }
        }
        found_splits[index] = cut;
    }
}

float4 edge_hud(float2 uv) {
    uint width, height;
    over.GetDimensions(width, height);
    float2 cut = float2(splits[0], splits[1]) / width;
    float span = over_place.z - over_place.x;
    float x = (uv.x - over_place.x) / span;
    if (uv.x < cut.x * span) {
        x = uv.x / span;
    } else if (uv.x > 1 - (1 - cut.y) * span) {
        x = 1 + (uv.x - 1) / span;
    } else if (x < cut.x || x > cut.y) {
        return 0;
    }
    return over.SampleLevel(smooth_, float2(x, uv.y), 0);
}

float4 ps(V v) : SV_Target {
    float4 s = plane(scene, scene_source, scene_place, v.uv);
    // Preserve bright and saturated highlights. The overlay is blended only
    // afterwards, so opaque phone/interface pixels retain their own colour.
    float dark = saturate(1.0 - 2.0 * max(s.r, max(s.g, s.b)));
    s.rgb += shadow_lift * dark * dark;
    if ((layers & 2) != 0) {
        float4 m = markers.SampleLevel(smooth_, v.uv, 0);
        s.rgb = m.rgb + s.rgb * (1 - clean1(m.a));
    }
    float4 o = 0;
    if ((layers & 4) != 0) o = edge_hud(v.uv);
    else if ((layers & 1) != 0) o = plane(over, over_source, over_place, v.uv);
    return float4(clean(o.rgb + s.rgb * (1 - clean1(o.a))), 1);
}
// One plane alone, unclamped: what a copy into a swap chain of its family
// would show (a float swap chain keeps values above one).
[RootSignature(RS)]
float4 ps_single(V v) : SV_Target {
    return float4(scene.SampleLevel(smooth_, v.uv, 0).rgb, 1);
}
"#;

/// Whether the composer's clamp keeps a NaN from coming out black
/// (`VICTORY_COMPOSE_NAN=0`: plain `saturate`, as before).
fn clean() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_COMPOSE_NAN").is_none_or(|v| v != "0"))
}

pub(crate) struct Composer {
    root: ID3D12RootSignature,
    pso: ID3D12PipelineState,
    views: Vec<Slot>,
    edges: std::sync::OnceLock<Option<ID3D12PipelineState>>,
    step: u32,
    format: DXGI_FORMAT,
}

struct Slot {
    views: ID3D12DescriptorHeap,
    splits: std::sync::OnceLock<Option<ID3D12Resource>>,
}

fn edge_pipeline(device: &ID3D12Device, root: &ID3D12RootSignature) -> windows::core::Result<ID3D12PipelineState> {
    let blob = compile(s!("find_splits"), s!("cs_5_1"))?;
    // SAFETY: the root and compiled shader are alive through pipeline creation.
    unsafe {
        device.CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
            pRootSignature: std::mem::transmute_copy(root),
            CS: D3D12_SHADER_BYTECODE { pShaderBytecode: blob.GetBufferPointer(), BytecodeLength: blob.GetBufferSize() },
            ..Default::default()
        })
    }
}

fn edge_buffer(device: &ID3D12Device) -> windows::core::Result<ID3D12Resource> {
    let mut buffer = None;
    // SAFETY: a default-heap buffer with two uints for the split coordinates.
    unsafe {
        device.CreateCommittedResource(
            &D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
            D3D12_HEAP_FLAG_NONE,
            &D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                Width: 8,
                Height: 1,
                DepthOrArraySize: 1,
                MipLevels: 1,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                ..Default::default()
            },
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            None,
            &mut buffer,
        )?;
    }
    buffer.ok_or_else(|| windows::core::Error::from_hresult(windows::Win32::Foundation::E_FAIL))
}

fn edge_views(
    device: &ID3D12Device,
    heap: &ID3D12DescriptorHeap,
    step: u32,
    splits: Option<&ID3D12Resource>,
) {
    // SAFETY: the caller owns the idle descriptor heap slot.
    unsafe {
        let cpu = heap.GetCPUDescriptorHandleForHeapStart();
        let at = |i| D3D12_CPU_DESCRIPTOR_HANDLE { ptr: cpu.ptr + i * step as usize };
        device.CreateShaderResourceView(splits, Some(&D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: DXGI_FORMAT_R32_UINT,
            ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                Buffer: D3D12_BUFFER_SRV { NumElements: 2, ..Default::default() },
            },
        }), at(3));
        device.CreateUnorderedAccessView(splits, None, Some(&D3D12_UNORDERED_ACCESS_VIEW_DESC {
            Format: DXGI_FORMAT_R32_UINT,
            ViewDimension: D3D12_UAV_DIMENSION_BUFFER,
            Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                Buffer: D3D12_BUFFER_UAV { NumElements: 2, ..Default::default() },
            },
        }), at(4));
    }
}
// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Composer {}
// SAFETY: as above.
unsafe impl Sync for Composer {}

fn compile(entry: PCSTR, target: PCSTR) -> windows::core::Result<ID3DBlob> {
    let source = format!("#define CLEAN {}\n{SOURCE}", u8::from(clean()));
    // The system's compiler, then DXC (`crate::hlsl::compile_for`).
    // SAFETY: both are NUL-terminated literals of our own.
    let (entry, target) = unsafe { (entry.to_string().unwrap_or_default(), target.to_string().unwrap_or_default()) };
    crate::hlsl::blob(&crate::hlsl::compile_for("compose", &source, &entry, &target)?)
}

impl Composer {
    pub(crate) fn new(host: &Host, format: DXGI_FORMAT) -> windows::core::Result<Self> {
        Self::for_device(&host.device, format)
    }

    /// Draws the first plane alone into a swap chain of `format`: for a
    /// plane no swap chain can be copied from (the packed float formats).
    /// [`Composer::record`] is given that plane twice; the second is unread.
    pub(crate) fn single(host: &Host, format: DXGI_FORMAT) -> windows::core::Result<Self> {
        Self::with_entry(&host.device, format, s!("ps_single"))
    }

    /// The back buffer format its pipeline draws into.
    pub(crate) fn format(&self) -> DXGI_FORMAT {
        self.format
    }

    fn for_device(
        device: &ID3D12Device,
        format: DXGI_FORMAT,
    ) -> windows::core::Result<Self> {
        Self::with_entry(device, format, s!("ps"))
    }

    fn with_entry(
        device: &ID3D12Device,
        format: DXGI_FORMAT,
        entry: PCSTR,
    ) -> windows::core::Result<Self> {
        let (vs, ps) = (
            compile(s!("vs"), s!("vs_5_1"))?,
            compile(entry, s!("ps_5_1"))?,
        );
        // SAFETY: the blobs' own bytes, alive through the calls.
        unsafe {
            let bytes = |b: &ID3DBlob| {
                std::slice::from_raw_parts(b.GetBufferPointer().cast::<u8>(), b.GetBufferSize())
            };
            crate::pipeline::samplers::know_own(device, bytes(&vs));
            let root: ID3D12RootSignature = device.CreateRootSignature(0, bytes(&vs))?;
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
            desc.BlendState.RenderTarget[0].RenderTargetWriteMask =
                D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8;
            let pso = device.CreateGraphicsPipelineState(&desc)?;
            Ok(Composer {
                root,
                pso,
                views: Vec::new(),
                edges: std::sync::OnceLock::new(),
                step: device
                    .GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV),
                format,
            })
        }
    }

    /// The completion fence protects each slot's descriptors from in-flight presents.
    pub(crate) fn record(
        &mut self,
        host: &Host,
        slot: usize,
        list: &ID3D12GraphicsCommandList,
        base: (&ID3D12Resource, DXGI_FORMAT, Placement),
        overlay: Option<(&ID3D12Resource, DXGI_FORMAT, Placement)>,
        markers: Option<&ID3D12Resource>,
        screen_edges: bool,
        back: &ID3D12Resource,
        (width, height): (u32, u32),
    ) -> windows::core::Result<()> {
        let mut constants = [0u32; CONSTANTS as usize];
        let planes = [Some(base), overlay, markers.map(|r| (r, DXGI_FORMAT_R8G8B8A8_UNORM, Placement::WHOLE))];
        for (i, plane) in planes[..2].iter().enumerate() {
            let Some((resource, _, placement)) = plane else { continue };
            // SAFETY: a live resource.
            let desc = unsafe { resource.GetDesc() };
            for (k, v) in placement.uv(desc.Width, desc.Height).into_iter().enumerate() {
                constants[i * 8 + k] = v.to_bits();
            }
        }
        constants[16] = u32::from(overlay.is_some()) | (u32::from(markers.is_some()) << 1);
        constants[17] = shadow_lift().to_bits();
        while self.views.len() <= slot {
            let heap = unsafe {
                host.device
                    .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                        Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                        NumDescriptors: VIEWS,
                        Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                        NodeMask: 0,
                    })?
            };
            edge_views(&host.device, &heap, self.step, None);
            self.views.push(Slot { views: heap, splits: std::sync::OnceLock::new() });
        }
        let slot = &self.views[slot];
        let views = &slot.views;
        let edges = if screen_edges && overlay.is_some() {
            let pipeline = self.edges.get_or_init(|| edge_pipeline(&host.device, &self.root)
                .inspect_err(|error| tracing::warn!(%error, "could not prepare screen-edge HUD placement")).ok());
            let splits = slot.splits.get_or_init(|| {
                let buffer = edge_buffer(&host.device)
                    .inspect_err(|error| tracing::warn!(%error, "could not allocate the HUD split buffer"))
                    .ok()?;
                edge_views(&host.device, views, self.step, Some(&buffer));
                Some(buffer)
            });
            pipeline.as_ref().zip(splits.as_ref())
        } else {
            None
        };
        // SAFETY: an open list; the views are made in slots no frame in flight
        // reads; live textures.
        unsafe {
            let (cpu, gpu) = (
                views.GetCPUDescriptorHandleForHeapStart(),
                views.GetGPUDescriptorHandleForHeapStart(),
            );
            for (i, plane) in planes.iter().enumerate() {
                let at = D3D12_CPU_DESCRIPTOR_HANDLE {
                    ptr: cpu.ptr + (i * self.step as usize),
                };
                // Inactive layers bind null so all slots in the table are valid.
                let (resource, format) = plane.map_or((None, DXGI_FORMAT_R8G8B8A8_UNORM), |(r, f, _)| (Some(r), f));
                let desc = D3D12_SHADER_RESOURCE_VIEW_DESC {
                    Format: format,
                    ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
                    Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                    Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                        Texture2D: D3D12_TEX2D_SRV {
                            MipLevels: 1,
                            ..Default::default()
                        },
                    },
                };
                crate::host::settle();
                host.device.CreateShaderResourceView(resource, Some(&desc), at);
            }
            let rtv = host.rtv(Some(back), None);
            list.SetDescriptorHeaps(&[Some(views.clone())]);
            if let Some((pipeline, splits)) = edges {
                list.SetComputeRootSignature(&self.root);
                list.SetComputeRootDescriptorTable(1, gpu);
                list.SetPipelineState(pipeline);
                list.Dispatch(1, 1, 1);
                crate::barstat::rb(list, &[crate::host::transition(
                    splits, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                )]);
                constants[16] |= 4;
            }
            list.OMSetRenderTargets(1, Some(&rtv), false, None);
            list.SetGraphicsRootSignature(&self.root);
            list.SetPipelineState(&self.pso);
            list.SetGraphicsRoot32BitConstants(0, CONSTANTS, constants.as_ptr().cast(), 0);
            list.SetGraphicsRootDescriptorTable(1, gpu);
            list.IASetPrimitiveTopology(
                windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
            );
            list.RSSetViewports(&[D3D12_VIEWPORT {
                Width: width as f32,
                Height: height as f32,
                MaxDepth: 1.0,
                ..Default::default()
            }]);
            list.RSSetScissorRects(&[windows::Win32::Foundation::RECT {
                left: 0,
                top: 0,
                right: width as i32,
                bottom: height as i32,
            }]);
            list.DrawInstanced(3, 1, 0, 0);
            if let Some((_, splits)) = edges {
                crate::barstat::rb(list, &[crate::host::transition(
                    splits, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                )]);
            }
        }
        Ok(())
    }
}

/// Select a legal float-sampled view of a display plane, preserving a typed
/// resource's format. Typeless resources use the corresponding display type.
/// sRGB planes are read as plain UNORM: the bytes go to the screen as they
/// are, as a one-plane present's copy does, not decoded to linear first.
pub(crate) fn view(d: &D3D12_RESOURCE_DESC) -> Option<DXGI_FORMAT> {
    if d.Dimension != D3D12_RESOURCE_DIMENSION_TEXTURE2D
        || d.DepthOrArraySize != 1
        || d.SampleDesc.Count != 1
        || d.Flags.contains(D3D12_RESOURCE_FLAG_DENY_SHADER_RESOURCE)
    {
        return None;
    }
    match d.Format.0 {
        9 => Some(DXGI_FORMAT_R16G16B16A16_FLOAT),
        23 => Some(DXGI_FORMAT_R10G10B10A2_UNORM),
        27 | 29 => Some(DXGI_FORMAT_R8G8B8A8_UNORM),
        90 | 91 => Some(DXGI_FORMAT_B8G8R8A8_UNORM),
        92 | 93 => Some(DXGI_FORMAT_B8G8R8X8_UNORM),
        10 | 11 | 13 | 24 | 26 | 28 | 31 | 67 | 87 | 88 => Some(d.Format),
        _ => None,
    }
}

#[cfg(all(test, feature = "diagnostics"))]
mod tests {
    use super::*;

    #[test]
    fn shadow_lift_preserves_highlights_and_opaque_ui_on_warp() {
        use crate::indirect::tests::WarpHarness;
        // Black, dark gray, a bright neutral, a saturated highlight, opaque
        // phone/UI, and a translucent overlay over black, respectively.
        let scenes = [
            [0.0; 4],
            [0.1, 0.1, 0.1, 1.0],
            [0.8, 0.8, 0.8, 1.0],
            [0.8, 0.0, 0.0, 1.0],
            [0.0; 4],
            [0.0; 4],
        ];
        let overlays = [
            [0.0; 4],
            [0.0; 4],
            [0.0; 4],
            [0.0; 4],
            [0.1, 0.2, 0.3, 1.0],
            [0.0, 0.25, 0.0, 0.5],
        ];
        for lift in [0.0f32, 0.03, 0.12, 0.3] {
            let mut gpu = WarpHarness::new().expect("a D3D12 WARP adapter");
            let format = DXGI_FORMAT_R8G8B8A8_UNORM;
            let composer = Composer::for_device(&gpu.device, format).unwrap();
            let (readback, mapped, _) = gpu.shared_buffer(256);
            // SAFETY: every resource and descriptor remains alive until the
            // harness fence completes; all transitions and view formats agree.
            unsafe {
                let texture = || {
                    let mut texture = None;
                    gpu.device
                        .CreateCommittedResource(
                            &D3D12_HEAP_PROPERTIES {
                                Type: D3D12_HEAP_TYPE_DEFAULT,
                                ..Default::default()
                            },
                            D3D12_HEAP_FLAG_NONE,
                            &D3D12_RESOURCE_DESC {
                                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                                Width: 6,
                                Height: 1,
                                DepthOrArraySize: 1,
                                MipLevels: 1,
                                Format: format,
                                SampleDesc: DXGI_SAMPLE_DESC {
                                    Count: 1,
                                    Quality: 0,
                                },
                                Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
                                ..Default::default()
                            },
                            D3D12_RESOURCE_STATE_RENDER_TARGET,
                            None,
                            &mut texture,
                        )
                        .unwrap();
                    texture.unwrap()
                };
                let base: ID3D12Resource = texture();
                let overlay = texture();
                let output = texture();
                let rtvs: ID3D12DescriptorHeap = gpu
                    .device
                    .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                        Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
                        NumDescriptors: 3,
                        ..Default::default()
                    })
                    .unwrap();
                let views: ID3D12DescriptorHeap = gpu
                    .device
                    .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                        Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                        NumDescriptors: VIEWS,
                        Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                        ..Default::default()
                    })
                    .unwrap();
                let rtv_step = gpu
                    .device
                    .GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_RTV)
                    as usize;
                let rtv = |i| D3D12_CPU_DESCRIPTOR_HANDLE {
                    ptr: rtvs.GetCPUDescriptorHandleForHeapStart().ptr + i * rtv_step,
                };
                let l = &gpu.list;
                for (i, resource) in [&base, &overlay, &output].iter().enumerate() {
                    gpu.device.CreateRenderTargetView(*resource, None, rtv(i));
                }
                for (i, colors) in [&scenes, &overlays].iter().enumerate() {
                    for (x, color) in colors.iter().enumerate() {
                        l.ClearRenderTargetView(
                            rtv(i),
                            color,
                            Some(&[windows::Win32::Foundation::RECT {
                                left: x as i32,
                                right: x as i32 + 1,
                                top: 0,
                                bottom: 1,
                            }]),
                        );
                    }
                }
                let srv_step = gpu
                    .device
                    .GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
                edge_views(&gpu.device, &views, srv_step, None);
                for (i, resource) in [&base, &overlay, &overlay].iter().enumerate() {
                    gpu.device.CreateShaderResourceView(
                        *resource,
                        None,
                        D3D12_CPU_DESCRIPTOR_HANDLE {
                            ptr: views.GetCPUDescriptorHandleForHeapStart().ptr + i * srv_step as usize,
                        },
                    );
                }
                crate::barstat::rb(&l, &[
                    crate::host::transition(
                        &base,
                        D3D12_RESOURCE_STATE_RENDER_TARGET,
                        D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                    ),
                    crate::host::transition(
                        &overlay,
                        D3D12_RESOURCE_STATE_RENDER_TARGET,
                        D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                    ),
                ]);
                l.OMSetRenderTargets(1, Some(&rtv(2)), false, None);
                l.SetDescriptorHeaps(&[Some(views.clone())]);
                l.SetGraphicsRootSignature(&composer.root);
                l.SetPipelineState(&composer.pso);
                // Both planes whole over the whole screen, then the lift.
                let mut constants = [0u32; CONSTANTS as usize];
                for (i, v) in Placement::WHOLE.uv(1, 1).into_iter().cycle().take(16).enumerate() {
                    constants[i] = v.to_bits();
                }
                constants[16] = 1;
                constants[17] = lift.to_bits();
                l.SetGraphicsRoot32BitConstants(0, CONSTANTS, constants.as_ptr().cast(), 0);
                l.SetGraphicsRootDescriptorTable(1, views.GetGPUDescriptorHandleForHeapStart());
                l.IASetPrimitiveTopology(
                    windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
                );
                l.RSSetViewports(&[D3D12_VIEWPORT {
                    Width: 6.0,
                    Height: 1.0,
                    MaxDepth: 1.0,
                    ..Default::default()
                }]);
                l.RSSetScissorRects(&[windows::Win32::Foundation::RECT {
                    left: 0,
                    right: 6,
                    top: 0,
                    bottom: 1,
                }]);
                l.DrawInstanced(3, 1, 0, 0);
                crate::barstat::rb(&l, &[crate::host::transition(
                    &output,
                    D3D12_RESOURCE_STATE_RENDER_TARGET,
                    D3D12_RESOURCE_STATE_COPY_SOURCE,
                )]);
                let destination = D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::transmute_copy(&readback),
                    Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                        PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                            Offset: 0,
                            Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                                Format: format,
                                Width: 6,
                                Height: 1,
                                Depth: 1,
                                RowPitch: 256,
                            },
                        },
                    },
                };
                let source = D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::transmute_copy(&output),
                    Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                        SubresourceIndex: 0,
                    },
                };
                l.CopyTextureRegion(&destination, 0, 0, 0, &source, None);
                gpu.submit_and_wait();
                let actual = std::slice::from_raw_parts(mapped, 24);
                // Render-target clears quantize the input before composition.
                let quantize = |v: f32| (v * 255.0).round() / 255.0;
                for x in 0..6 {
                    let s = scenes[x].map(quantize);
                    let o = overlays[x].map(quantize);
                    let dark = (1.0 - 2.0 * s[0].max(s[1]).max(s[2])).clamp(0.0, 1.0);
                    for channel in 0..4 {
                        let expected = if channel == 3 {
                            255
                        } else {
                            ((o[channel] + (s[channel] + lift * dark * dark) * (1.0 - o[3]))
                                .clamp(0.0, 1.0)
                                * 255.0)
                                .round() as u8
                        };
                        assert!(
                            actual[x * 4 + channel].abs_diff(expected) <= 1,
                            "lift={lift}, pixel={x}, channel={channel}: {actual:?}, expected {expected}"
                        );
                    }
                }
                eprintln!("shadow lift {lift}: WARP RGBA {actual:?}");
            }
        }
    }

    #[test]
    fn composes_scaled_premultiplied_plane_on_gpu() {
        check_composite(DXGI_FORMAT_R8G8B8A8_UNORM, Placement::WHOLE, false, FULL_WIDTH_COMPOSITE);
    }

    #[test]
    fn composes_bgrx_scene_with_rgba_overlay() {
        check_composite(DXGI_FORMAT_B8G8R8X8_UNORM, Placement::WHOLE, false, FULL_WIDTH_COMPOSITE);
    }

    #[test]
    fn centered_overlay_keeps_both_wings_clear_on_gpu() {
        let placement = Placement::WHOLE.center_legacy_ui((3840, 2160), (5120, 1440));
        check_composite(
            DXGI_FORMAT_R8G8B8A8_UNORM,
            placement,
            false,
            [128, 0, 0, 255, 64, 128, 0, 255, 128, 0, 0, 255],
        );
    }

    #[test]
    fn world_markers_keep_their_position_beyond_the_centered_hud() {
        let placement = Placement::WHOLE.center_legacy_ui((3840, 2160), (5120, 1440));
        check_composite(
            DXGI_FORMAT_R8G8B8A8_UNORM,
            placement,
            true,
            [128, 0, 0, 255, 0, 128, 128, 255, 0, 0, 255, 255],
        );
    }

    const FULL_WIDTH_COMPOSITE: [u8; 12] = [128, 0, 0, 255, 64, 128, 0, 255, 0, 0, 255, 255];
    const OVERLAY_PIXELS: [[f32; 4]; 3] = [
        [0.0; 4], [0.0, 0.5, 0.0, 0.5], [0.0, 0.0, 1.0, 1.0],
    ];

    #[test]
    fn screen_edges_move_whole_side_groups_and_keep_the_center() {
        let placement = Placement::WHOLE.center_legacy_ui((3840, 2160), (5120, 1440));
        let mut overlay = [[0.0; 4]; 8];
        overlay[0] = [0.0, 1.0, 0.0, 1.0];
        overlay[3] = [1.0; 4];
        overlay[7] = [0.0, 0.0, 1.0, 1.0];
        let mut expected = [[128, 0, 0, 255]; 16];
        expected[0] = [0, 255, 0, 255];
        expected[7] = [255; 4];
        expected[15] = [0, 0, 255, 255];
        check_planes(DXGI_FORMAT_R8G8B8A8_UNORM, placement, &overlay, false, true, expected.as_flattened());
    }

    #[test]
    fn screen_edges_leave_an_overlay_without_gaps_in_the_center() {
        let placement = Placement::WHOLE.center_legacy_ui((3840, 2160), (5120, 1440));
        let overlay = [[0.0, 1.0, 0.0, 1.0]; 8];
        let mut expected = [[128, 0, 0, 255]; 16];
        expected[4..12].fill([0, 255, 0, 255]);
        check_planes(DXGI_FORMAT_R8G8B8A8_UNORM, placement, &overlay, false, true, expected.as_flattened());
    }

    #[test]
    fn bgrx_plane_selects_a_typed_view() {
        for (storage, expected) in [
            (DXGI_FORMAT_B8G8R8X8_TYPELESS, DXGI_FORMAT_B8G8R8X8_UNORM),
            (DXGI_FORMAT_B8G8R8X8_UNORM, DXGI_FORMAT_B8G8R8X8_UNORM),
            (
                DXGI_FORMAT_B8G8R8X8_UNORM_SRGB,
                DXGI_FORMAT_B8G8R8X8_UNORM_SRGB,
            ),
        ] {
            let desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                DepthOrArraySize: 1,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Format: storage,
                ..Default::default()
            };
            assert_eq!(view(&desc), Some(expected));
        }
    }

    fn check_composite(base_format: DXGI_FORMAT, placement: Placement, with_markers: bool, expected: [u8; 12]) {
        check_planes(base_format, placement, &OVERLAY_PIXELS, with_markers, false, &expected);
    }

    fn check_planes(
        base_format: DXGI_FORMAT, placement: Placement, colors: &[[f32; 4]],
        with_markers: bool, screen_edges: bool, expected: &[u8],
    ) {
        let Some(host) = crate::host::host() else {
            eprintln!("skipping display-plane readback: no D3D12 device");
            return;
        };
        let format = DXGI_FORMAT_R8G8B8A8_UNORM;
        let mut compositor = Composer::new(host, format).unwrap();
        let list = host.new_list().unwrap();
        let texture = |width: u64, format: DXGI_FORMAT| -> ID3D12Resource {
            let mut resource = None;
            let desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: width,
                Height: 1,
                DepthOrArraySize: 1,
                MipLevels: 1,
                Format: format,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
                ..Default::default()
            };
            unsafe {
                host.device
                    .CreateCommittedResource(
                        &D3D12_HEAP_PROPERTIES {
                            Type: D3D12_HEAP_TYPE_DEFAULT,
                            ..Default::default()
                        },
                        D3D12_HEAP_FLAG_NONE,
                        &desc,
                        D3D12_RESOURCE_STATE_RENDER_TARGET,
                        None,
                        &mut resource,
                    )
                    .unwrap()
            };
            resource.unwrap()
        };
        // A half-red base at one resolution. The overlay at output resolution
        // contains transparent, half-opaque green and fully opaque blue pixels.
        let base = texture(1, base_format);
        let overlay = texture(colors.len() as u64, format);
        let markers = with_markers.then(|| texture(3, format));
        let width = (expected.len() / 4) as u32;
        let output = texture(u64::from(width), format);
        let target = D3D12_RESOURCE_STATE_RENDER_TARGET;
        let read = D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE;
        let cmds = &list.list;
        unsafe {
            cmds.ClearRenderTargetView(host.rtv(Some(&base), None), &[0.5, 0.0, 0.0, 1.0], None);
            let overlay_rtv = host.rtv(Some(&overlay), None);
            for (i, color) in colors.iter().enumerate() {
                let rect = windows::Win32::Foundation::RECT {
                    left: i as i32,
                    right: i as i32 + 1,
                    top: 0,
                    bottom: 1,
                };
                cmds.ClearRenderTargetView(overlay_rtv, color, Some(&[rect]));
            }
            crate::barstat::rb(&cmds, &[
                crate::host::transition(&base, target, read),
                crate::host::transition(&overlay, target, if screen_edges { read | D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE } else { read }),
            ]);
            if let Some(markers) = &markers {
                let marker_rtv = host.rtv(Some(markers), None);
                cmds.ClearRenderTargetView(marker_rtv, &[0.0; 4], None);
                cmds.ClearRenderTargetView(marker_rtv, &[0.0, 0.0, 1.0, 1.0], Some(&[
                    windows::Win32::Foundation::RECT { left: 1, top: 0, right: 3, bottom: 1 },
                ]));
                crate::barstat::rb(&cmds, &[crate::host::transition(markers, target, read)]);
            }
            compositor
                .record(
                    host,
                    0,
                    cmds,
                    (&base, view(&base.GetDesc()).expect("sampled display plane"), Placement::WHOLE),
                    Some((&overlay, format, placement)),
                    markers.as_ref(),
                    screen_edges,
                    &output,
                    (width, 1),
                )
                .unwrap();
            crate::barstat::rb(&cmds, &[crate::host::transition(
                &output,
                target,
                D3D12_RESOURCE_STATE_COPY_SOURCE,
            )]);
            let (buffer, footprint) =
                crate::capture::read_back(&host.device, cmds, &output).unwrap();
            list.close();
            host.execute(&[&list]);
            host.device.GetDeviceRemovedReason().unwrap();
            let mut mapped = std::ptr::null_mut();
            buffer.Map(0, None, Some(&mut mapped)).unwrap();
            let start = mapped.cast::<u8>().add(footprint.Offset as usize);
            let pixels = std::slice::from_raw_parts(start, expected.len()).to_vec();
            buffer.Unmap(0, None);
            for (actual, expected) in pixels
                .iter()
                .zip(expected)
            {
                assert!(
                    actual.abs_diff(*expected) <= 1,
                    "unexpected composite {pixels:?}"
                );
            }
            eprintln!("D3D12 display-plane readback RGBA: {pixels:?}");
        }
    }

    /// One plane, part of it shown (a dynamic resolution's source
    /// rectangle), then all of it in the right half of the screen.
    #[test]
    fn shows_a_planes_source_rectangle_in_its_place() {
        let Some(host) = crate::host::host() else {
            eprintln!("skipping display-plane readback: no D3D12 device");
            return;
        };
        let format = DXGI_FORMAT_R8G8B8A8_UNORM;
        let mut composer = Composer::new(host, format).unwrap();
        let texture = |width: u64| -> ID3D12Resource {
            let mut resource = None;
            let desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: width,
                Height: 1,
                DepthOrArraySize: 1,
                MipLevels: 1,
                Format: format,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
                ..Default::default()
            };
            // SAFETY: a description and an out pointer of ours.
            unsafe {
                host.device
                    .CreateCommittedResource(
                        &D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
                        D3D12_HEAP_FLAG_NONE,
                        &desc,
                        D3D12_RESOURCE_STATE_RENDER_TARGET,
                        None,
                        &mut resource,
                    )
                    .unwrap()
            };
            resource.unwrap()
        };
        let mut shown = |placement: Placement| -> [u8; 8] {
            let list = host.new_list().unwrap();
            // Red, green, blue, white.
            let base = texture(4);
            let output = texture(2);
            let (target, read) = (D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE);
            let cmds = &list.list;
            // SAFETY: an open list and live textures of ours.
            unsafe {
                let rtv = host.rtv(Some(&base), None);
                let colors = [[1.0, 0.0, 0.0, 1.0], [0.0, 1.0, 0.0, 1.0], [0.0, 0.0, 1.0, 1.0], [1.0; 4]];
                for (i, color) in colors.iter().enumerate() {
                    let rect = windows::Win32::Foundation::RECT { left: i as i32, right: i as i32 + 1, top: 0, bottom: 1 };
                    cmds.ClearRenderTargetView(rtv, color, Some(&[rect]));
                }
                cmds.ResourceBarrier(&[crate::host::transition(&base, target, read)]);
                composer.record(host, 0, cmds, (&base, format, placement), None, None, false, &output, (2, 1)).unwrap();
                cmds.ResourceBarrier(&[crate::host::transition(&output, target, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
                let (buffer, footprint) = crate::capture::read_back(&host.device, cmds, &output).unwrap();
                list.close();
                host.execute(&[&list]);
                host.device.GetDeviceRemovedReason().unwrap();
                let mut mapped = std::ptr::null_mut();
                buffer.Map(0, None, Some(&mut mapped)).unwrap();
                let start = mapped.cast::<u8>().add(footprint.Offset as usize);
                let pixels = std::slice::from_raw_parts(start, 8).try_into().unwrap();
                buffer.Unmap(0, None);
                pixels
            }
        };
        // Texels 1 and 2 (green, blue) over the two pixels of the screen.
        assert_eq!(
            shown(Placement { source: Some([1, 0, 3, 1]), dest: None }),
            [0, 255, 0, 255, 0, 0, 255, 255]
        );
        // The first texel alone, in the right half: black, then red.
        assert_eq!(
            shown(Placement { source: Some([0, 0, 1, 1]), dest: Some([0.5, 0.0, 1.0, 1.0]) }),
            [0, 0, 0, 255, 255, 0, 0, 255]
        );
    }
}

#[cfg(test)]
mod placement_tests {
    use super::Placement;

    #[test]
    fn placements_are_texture_coordinates_and_screen_fractions() {
        assert!(Placement::WHOLE.is_whole(1920, 1080));
        // A source rectangle that is the whole texture is whole too.
        let all = Placement { source: Some([0, 0, 1920, 1080]), dest: Some([0.0, 0.0, 1.0, 1.0]) };
        assert!(all.is_whole(1920, 1080));
        // A dynamic resolution's 1280x720 of a 1920x1080 texture.
        let part = Placement { source: Some([0, 0, 1280, 720]), dest: None };
        assert!(!part.is_whole(1920, 1080));
        let uv = part.uv(1920, 1080);
        assert!((uv[2] - 2.0 / 3.0).abs() < 1e-6 && (uv[3] - 2.0 / 3.0).abs() < 1e-6, "{uv:?}");
        assert_eq!(&uv[4..], &[0.0, 0.0, 1.0, 1.0]);
        let placed = Placement { source: None, dest: Some([0.25, 0.0, 0.75, 1.0]) };
        assert_eq!(placed.uv(8, 8), [0.0, 0.0, 1.0, 1.0, 0.25, 0.0, 0.75, 1.0]);
    }

    #[test]
    fn legacy_ui_preserves_its_aspect_on_wide_outputs() {
        let ui = Placement { source: Some([0, 0, 3840, 2160]), dest: Some([0.0, 0.0, 1.0, 1.0]) };
        let canvas = (3840, 2160);
        for (output, band) in [
            ((5120, 1440), [0.25, 0.0, 0.75, 1.0]),
            ((3840, 1080), [0.25, 0.0, 0.75, 1.0]),
            ((3440, 1440), [440.0 / 3440.0, 0.0, 3000.0 / 3440.0, 1.0]),
        ] {
            let placed = ui.center_legacy_ui(canvas, output);
            assert_eq!(placed.dest, Some(band));
            assert_eq!(placed.source, ui.source);
        }
        assert_eq!(ui.center_legacy_ui(canvas, (2560, 1440)), ui);
        assert_eq!(Placement::WHOLE.center_legacy_ui((5120, 1440), (5120, 1440)), Placement::WHOLE);
        let positioned = Placement { dest: Some([0.25, 0.0, 0.75, 1.0]), ..ui };
        assert_eq!(positioned.center_legacy_ui(canvas, (5120, 1440)), positioned);
    }
}
