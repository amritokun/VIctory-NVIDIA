//! The guides Ray Reconstruction reads, made from a G-buffer that keeps them otherwise: a
//! compute pass of ours, recorded into the title's list just before the upscaling, reads the
//! G-buffer's targets and writes three textures of ours at the render size, which are tagged in
//! their place (`super::gather`):
//!
//! - diffuse albedo, RGBA16F: the albedo slot read through the view the title rendered it with.
//!   GTA VI writes it through an sRGB view of a typeless texture; Streamline makes its views in a
//!   resource's own format and NVIDIA takes linear albedo only, so the texture cannot be tagged
//!   as it is. Read through the sRGB view, the hardware makes it linear.
//! - normals with linear roughness in alpha, RGBA16F (`DLSSDNormalRoughnessMode::ePacked`): the
//!   normal decoded as the map says (`oct24`: two 12-bit octahedral components in green, blue and
//!   alpha, as the title's own lighting reads them), normalized; roughness from its channel, one
//!   minus it for gloss. NVIDIA takes world or view space (guide 4.1.3); the space is kept.
//! - specular albedo, RGBA16F: NVIDIA's `EnvBRDFApprox2` (guide 4.2.1) of F0 (`f0sq`: decoded
//!   `x²(2 - x²)` first), `alpha = roughness²` and `N·V`, or the slot as it is when it holds
//!   specular albedo already.
//!
//! A texel no G-buffer shader wrote keeps the zero its targets were cleared to: the sky. In the
//! target pictures of 2026-11-29 (frame 9446, every other texel of 1706x960) that was 78% of the
//! frame, zero in the albedo, the normal and the F0 slot alike, and no texel was zero in the
//! normal slot without being zero in the other two. Decoded like the rest it is black albedo and
//! roughness one (gloss zero) with whatever normal zero decodes to; NVIDIA asks for other values
//! there (the Ray Reconstruction integration guide, 3.4.1 to 3.4.4: albedo 0.5, since "a common
//! integration error is to leave sky pixels un-cleared", specular albedo 0, normal 0, roughness
//! 0). The pass writes those ([`UNWRITTEN`]) where the colours of all three slots are zero.
//!
//! shortcut: `N·V` is [`NOV`] for every pixel. The view direction needs the camera's rotation,
//! and the title's normals are in world space while what the upscaler is told of the camera
//! (`plan::Camera`) has its projection only; the title's view matrix is in its constant buffers,
//! not found yet. 0.5 is the cosine of 60 degrees, where the split-sum terms of a dielectric are
//! near their average; at grazing angles the specular albedo comes out too small, which Ray
//! Reconstruction's demodulation sees as brighter reflections there.
//!
//! The textures are ours for the run (made again when the render size changes) and rest in
//! shader-resource state ([`STATE`], the state Streamline is told); the pass moves them to
//! unordered access and back. Each list that records the pass keeps them, and the descriptor
//! heap made for it, until it is reset (`HostList::keep`): a size change while an older list is
//! in flight frees nothing it uses. The pass sets its own root signature, pipeline and
//! descriptor heap; the caller has the title's state set again after the upscaling
//! (`Guides::recorded_work`).
//!
//! shortcut: lists that record upscalings on two threads write the same three textures; they
//! run in submission order on the one queue, so each pass and its upscaling finish before the
//! next pass starts, as long as upscalings are never submitted to two queues.

use std::sync::{Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use super::{Map, Normals, Roughness, Specular};

/// The state the textures rest in and Streamline is told: shader resource for every stage.
pub(super) const STATE: u32 = 0xc0;

/// What `N·V` is taken as ([shortcut](self)).
pub(super) const NOV: f32 = 0.5;

/// The diffuse albedo a texel no G-buffer shader wrote gets (the sky), as NVIDIA's guide asks
/// for it there; its specular albedo, normal and roughness are zero. The shader takes the number
/// from here ([`Kinds::defines`]).
pub(super) const UNWRITTEN: f32 = 0.5;

/// The format of the three textures.
const FORMAT: DXGI_FORMAT = DXGI_FORMAT_R16G16B16A16_FLOAT;

/// Threads a group takes on each side.
const GROUP: u32 = 8;

/// How the inputs are read: the shader is compiled for one map ([`Kinds::defines`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Kinds {
    pub oct24: bool,
    /// The channel roughness is in (0 red, 3 alpha).
    pub rough_channel: u32,
    pub gloss: bool,
    /// 0: specular albedo as it is; 1: linear F0; 2: F0 as `x²(2 - x²)`.
    pub specular: u32,
}

impl Kinds {
    pub(super) fn of(map: &Map) -> Kinds {
        Kinds {
            oct24: map.normals_kind == Normals::Oct24,
            rough_channel: if map.roughness == Roughness::Packed { 3 } else { 0 },
            gloss: matches!(map.roughness, Roughness::Gloss(_)),
            specular: match map.specular_kind {
                Specular::Albedo => 0,
                Specular::F0 => 1,
                Specular::F0Squared => 2,
            },
        }
    }

    fn defines(&self) -> String {
        format!(
            "#define OCT24 {}\n#define ROUGH_CHANNEL {}\n#define GLOSS {}\n#define SPECULAR {}\n#define UNWRITTEN {UNWRITTEN:?}\n",
            u32::from(self.oct24),
            self.rough_channel,
            u32::from(self.gloss),
            self.specular
        )
    }
}

/// The pass; the `#define`s of [`Kinds`] go in front. `EnvBRDFApprox2` is NVIDIA's (guide 4.2.1,
/// after Ray Tracing Gems, chapter 32), unchanged.
///
/// The constants are not named `Pass`: to the system's compiler that is a word of its own in
/// any case of letters (the effect files' `pass`), "error X3000: syntax error: unexpected token
/// 'Pass'", and the pass was made only where DXC was found to compile it instead
/// (`crate::hlsl`: where `VICTORY_DXC` says, or beside the Windows SDK's `dxil.dll`), so not on
/// a PC without that SDK: Ray Reconstruction then never had its guides.
const SOURCE: &str = r#"
#define RS "RootConstants(num32BitConstants=4, b0), DescriptorTable(SRV(t0, numDescriptors=4), UAV(u0, numDescriptors=3))"
cbuffer Constants : register(b0) {
    uint width;
    uint height;
    float nov;
    uint unused;
};
Texture2D<float4> albedo_in : register(t0);
Texture2D<float4> normals_in : register(t1);
Texture2D<float4> rough_in : register(t2);
Texture2D<float4> specular_in : register(t3);
RWTexture2D<float4> albedo_out : register(u0);
RWTexture2D<float4> specular_out : register(u1);
RWTexture2D<float4> normals_out : register(u2);

// GTA VI's G-buffer normal: x in the upper and y in the lower 12 bits of g | b << 8 | a << 16,
// each q / 2047.5 - 1, folded as an octahedron (its lighting reads it so).
float3 oct24(float3 gba) {
    uint3 b = (uint3)round(saturate(gba) * 255.0);
    uint p = b.x | (b.y << 8) | (b.z << 16);
    float2 e = float2((float)((p >> 12) & 0xfff), (float)(p & 0xfff)) / 2047.5 - 1.0;
    float3 n = float3(e, 1.0 - abs(e.x) - abs(e.y));
    float t = saturate(-n.z);
    n.x -= n.x >= 0.0 ? t : -t;
    n.y -= n.y >= 0.0 ? t : -t;
    return n;
}

float3 EnvBRDFApprox2(float3 SpecularColor, float alpha, float NoV) {
    NoV = abs(NoV);
    float4 X;
    X.x = 1.f;
    X.y = NoV;
    X.z = NoV * NoV;
    X.w = NoV * X.z;
    float4 Y;
    Y.x = 1.f;
    Y.y = alpha;
    Y.z = alpha * alpha;
    Y.w = alpha * Y.z;
    float2x2 M1 = float2x2(0.99044f, -1.28514f, 1.29678f, -0.755907f);
    float3x3 M2 = float3x3(1.f, 2.92338f, 59.4188f, 20.3225f, -27.0302f, 222.592f, 121.563f, 626.13f, 316.627f);
    float2x2 M3 = float2x2(0.0365463f, 3.32707f, 9.0632f, -9.04756f);
    float3x3 M4 = float3x3(1.f, 3.59685f, -1.36772f, 9.04401f, -16.3174f, 9.22949f, 5.56589f, 19.7886f, -20.2123f);
    float bias = dot(mul(M1, X.xy), Y.xy) * rcp(dot(mul(M2, X.xyw), Y.xyw));
    float scale = dot(mul(M3, X.xy), Y.xy) * rcp(dot(mul(M4, X.xzw), Y.xyw));
    bias *= saturate(SpecularColor.g * 50);
    return mad(SpecularColor, max(0, scale), max(0, bias));
}

[RootSignature(RS)]
[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    if (id.x >= width || id.y >= height) {
        return;
    }
    float4 normal_texel = normals_in[id.xy];
    float3 albedo = albedo_in[id.xy].rgb;
    float3 specular = specular_in[id.xy].rgb;
    // A texel no G-buffer shader wrote (the sky; the targets are cleared to zero): the values
    // NVIDIA asks for there, not what zero decodes to.
    if (!any(normal_texel.rgb) && !any(albedo) && !any(specular)) {
        albedo_out[id.xy] = float4(UNWRITTEN, UNWRITTEN, UNWRITTEN, 1.0);
        specular_out[id.xy] = float4(0.0, 0.0, 0.0, 1.0);
        normals_out[id.xy] = float4(0.0, 0.0, 0.0, 0.0);
        return;
    }
#if OCT24
    float3 n = oct24(normal_texel.gba);
#else
    float3 n = normal_texel.rgb;
#endif
    float length_squared = dot(n, n);
    n = length_squared > 1e-12 ? n * rsqrt(length_squared) : float3(0.0, 0.0, 1.0);
    float roughness = saturate(rough_in[id.xy][ROUGH_CHANNEL]);
#if GLOSS
    roughness = 1.0 - roughness;
#endif
#if SPECULAR == 2
    float3 x2 = specular * specular;
    specular = x2 * (2.0 - x2);
#endif
#if SPECULAR != 0
    specular = EnvBRDFApprox2(specular, roughness * roughness, nov);
#endif
    albedo_out[id.xy] = float4(albedo, 1.0);
    specular_out[id.xy] = float4(specular, 1.0);
    normals_out[id.xy] = float4(n, roughness);
}
"#;

/// The pass's root signature and pipeline for one [`Kinds`].
struct Made {
    root: ID3D12RootSignature,
    pso: ID3D12PipelineState,
}

// SAFETY: made once, then only handed by reference to `SetComputeRootSignature` and
// `SetPipelineState` while recording; both objects are immutable once made.
unsafe impl Send for Made {}
// SAFETY: as above.
unsafe impl Sync for Made {}

impl Made {
    fn new(device: &ID3D12Device, kinds: Kinds) -> windows::core::Result<Made> {
        let source = format!("{}{SOURCE}", kinds.defines());
        let code = crate::hlsl::compile_for("Ray Reconstruction guides", &source, "main", "cs_5_1")?;
        let bytes = code.as_slice();
        // SAFETY: the blob's own bytes; its root signature is inside it.
        unsafe {
            let root: ID3D12RootSignature = device.CreateRootSignature(0, bytes)?;
            let pso: ID3D12PipelineState = device.CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&root),
                CS: D3D12_SHADER_BYTECODE { pShaderBytecode: bytes.as_ptr().cast(), BytecodeLength: bytes.len() },
                ..Default::default()
            })?;
            Ok(Made { root, pso })
        }
    }
}

/// The pass for the run's map (one map a run: `super::map` is read once).
fn made(device: &ID3D12Device, kinds: Kinds) -> Result<&'static Made, String> {
    static MADE: OnceLock<Result<(Kinds, Made), String>> = OnceLock::new();
    let made = MADE.get_or_init(|| {
        let made = Made::new(device, kinds).map(|m| (kinds, m)).map_err(|e| format!("not compiled or not made: {e}"));
        match &made {
            Ok(_) => tracing::info!(?kinds, "Ray Reconstruction: the pass that makes its guides of the G-buffer is ready"),
            Err(why) => tracing::warn!("Ray Reconstruction: the pass that makes its guides: {why}"),
        }
        made
    });
    match made {
        Ok((k, m)) if *k == kinds => Ok(m),
        Ok((k, _)) => Err(format!("made for {k:?}, asked for {kinds:?}")),
        Err(why) => Err(why.clone()),
    }
}

/// One of the title's textures the pass reads, and the format it was rendered with.
pub(super) struct Input {
    pub texture: ID3D12Resource,
    pub view_format: u32,
}

/// The format a shader view of `input` takes: the one it was rendered with when the texture is
/// typeless (an sRGB view of a typeless texture reads linear), else the texture's own.
pub(super) fn view_format(input: &Input) -> DXGI_FORMAT {
    // SAFETY: a live texture.
    let own = unsafe { input.texture.GetDesc() }.Format;
    if super::typeless(own.0 as u32) { DXGI_FORMAT(input.view_format as i32) } else { own }
}

/// Our three textures (albedo, specular albedo, normals with roughness) at one render size.
struct Targets {
    size: [u32; 2],
    textures: [ID3D12Resource; 3],
}

// SAFETY: the textures are only cloned (a reference count) under the mutex and recorded into
// lists; nothing changes them on the CPU.
unsafe impl Send for Targets {}

static TARGETS: Mutex<Option<Targets>> = Mutex::new(None);

fn texture(device: &ID3D12Device, size: [u32; 2]) -> windows::core::Result<ID3D12Resource> {
    let mut texture: Option<ID3D12Resource> = None;
    // SAFETY: plain creation of a texture of ours.
    unsafe {
        device.CreateCommittedResource(
            &D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
            D3D12_HEAP_FLAG_NONE,
            &D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: u64::from(size[0]),
                Height: size[1],
                DepthOrArraySize: 1,
                MipLevels: 1,
                Format: FORMAT,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                ..Default::default()
            },
            D3D12_RESOURCE_STATES(STATE as i32),
            None,
            &mut texture,
        )?;
    }
    texture.ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))
}

/// Our textures for `size`, made when there are none of it.
fn targets(device: &ID3D12Device, size: [u32; 2]) -> Result<[ID3D12Resource; 3], String> {
    let mut targets = TARGETS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(t) = targets.as_ref()
        && t.size == size
    {
        return Ok(t.textures.clone());
    }
    let made = (|| Ok::<_, windows::core::Error>([texture(device, size)?, texture(device, size)?, texture(device, size)?]))()
        .map_err(|e| format!("its {}x{} textures were not made: {e}", size[0], size[1]))?;
    tracing::info!(?size, "Ray Reconstruction: textures for its guides made (3 x RGBA16F)");
    *targets = Some(Targets { size, textures: made.clone() });
    Ok(made)
}

/// A shader-visible heap with the four inputs' views (t0..t3) and the three outputs' (u0..u2).
fn views(device: &ID3D12Device, inputs: &[Input; 4], outputs: &[ID3D12Resource; 3]) -> windows::core::Result<ID3D12DescriptorHeap> {
    // SAFETY: a heap of ours, written before it is used; live textures; formats a view of
    // them may take (a typeless texture's own family, as the title rendered it).
    unsafe {
        let heap: ID3D12DescriptorHeap = device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
            Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
            NumDescriptors: 7,
            Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
            ..Default::default()
        })?;
        let step = device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) as usize;
        let start = heap.GetCPUDescriptorHandleForHeapStart();
        let at = |i: usize| D3D12_CPU_DESCRIPTOR_HANDLE { ptr: start.ptr + i * step };
        for (i, input) in inputs.iter().enumerate() {
            let desc = D3D12_SHADER_RESOURCE_VIEW_DESC {
                Format: view_format(input),
                ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
                Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_SRV { MipLevels: 1, ..Default::default() } },
            };
            device.CreateShaderResourceView(&input.texture, Some(&desc), at(i));
        }
        for (i, output) in outputs.iter().enumerate() {
            let desc = D3D12_UNORDERED_ACCESS_VIEW_DESC {
                Format: FORMAT,
                ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D,
                Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_UAV::default() },
            };
            device.CreateUnorderedAccessView(output, None, Some(&desc), at(4 + i));
        }
        Ok(heap)
    }
}

/// Records the pass into `list`: our textures to unordered access, the dispatch over `size`,
/// and back to [`STATE`].
///
/// # Safety
/// `list` is open; `heap` holds the views of [`views`] for `outputs`, all alive until the list
/// has run; the inputs are in a state a compute shader reads.
unsafe fn encode(list: &ID3D12GraphicsCommandList, made: &Made, heap: &ID3D12DescriptorHeap, outputs: &[ID3D12Resource; 3], size: [u32; 2]) {
    let rest = D3D12_RESOURCE_STATES(STATE as i32);
    let to = |from, to| outputs.iter().map(|t| crate::host::transition(t, from, to)).collect::<Vec<_>>();
    // SAFETY: as the caller promises.
    unsafe {
        crate::barstat::rb(list, &to(rest, D3D12_RESOURCE_STATE_UNORDERED_ACCESS));
        list.SetDescriptorHeaps(&[Some(heap.clone())]);
        list.SetComputeRootSignature(&made.root);
        list.SetPipelineState(&made.pso);
        let constants = [size[0], size[1], NOV.to_bits(), 0];
        list.SetComputeRoot32BitConstants(0, 4, constants.as_ptr().cast(), 0);
        list.SetComputeRootDescriptorTable(1, heap.GetGPUDescriptorHandleForHeapStart());
        list.Dispatch(size[0].div_ceil(GROUP), size[1].div_ceil(GROUP), 1);
        crate::barstat::rb(list, &to(D3D12_RESOURCE_STATE_UNORDERED_ACCESS, rest));
    }
}

/// The pass recorded into `host` for a `render`-sized upscaling: albedo, specular albedo and
/// normals with roughness, in [`STATE`]. `Err`: why not (nothing recorded).
pub(super) fn record(host: &crate::host::HostList, render: [u32; 2], kinds: Kinds, inputs: &[Input; 4]) -> Result<[ID3D12Resource; 3], String> {
    let device = &crate::host::host().ok_or("no host device")?.device;
    let made = made(device, kinds)?;
    let outputs = targets(device, render)?;
    crate::host::settle();
    let heap = views(device, inputs, &outputs).map_err(|e| format!("its views were not made: {e}"))?;
    // SAFETY: the list is open (the upscaling records into it); the heap and textures are kept
    // with it below; `super::gather` moved the inputs to shader-resource state in this list.
    unsafe { encode(&host.list, made, &heap, &outputs, render) };
    host.keep(&heap);
    for texture in &outputs {
        host.keep(texture);
    }
    Ok(outputs)
}

/// Whether the pass takes a texel as one no G-buffer shader wrote: the colours of its albedo,
/// normal and specular slots are all zero (the CPU's reading of the shader, for the tests).
#[cfg(test)]
pub(super) fn unwritten(albedo_texel: [u8; 4], normal_texel: [u8; 4], specular_texel: [u8; 4]) -> bool {
    [albedo_texel, normal_texel, specular_texel].iter().all(|t| t[..3] == [0, 0, 0])
}

/// What the pass makes of one texel that is not [`unwritten`]: the CPU's reading of the
/// shader, for the tests.
#[cfg(test)]
pub(super) fn reference(kinds: Kinds, normal_texel: [u8; 4], rough_texel: [u8; 4], specular_texel: [u8; 4]) -> ([f32; 3], f32, [f32; 3]) {
    let f = |b: u8| f32::from(b) / 255.0;
    let n = if kinds.oct24 {
        let p = u32::from(normal_texel[1]) | u32::from(normal_texel[2]) << 8 | u32::from(normal_texel[3]) << 16;
        let mut n = [((p >> 12) & 0xfff) as f32 / 2047.5 - 1.0, (p & 0xfff) as f32 / 2047.5 - 1.0, 0.0];
        n[2] = 1.0 - n[0].abs() - n[1].abs();
        let t = (-n[2]).clamp(0.0, 1.0);
        for c in &mut n[..2] {
            *c -= if *c >= 0.0 { t } else { -t };
        }
        n
    } else {
        [f(normal_texel[0]), f(normal_texel[1]), f(normal_texel[2])]
    };
    let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    let n = if length > 1e-6 { n.map(|c| c / length) } else { [0.0, 0.0, 1.0] };
    let mut roughness = f(rough_texel[kinds.rough_channel as usize]);
    if kinds.gloss {
        roughness = 1.0 - roughness;
    }
    let mut specular = [0, 1, 2].map(|i| f(specular_texel[i]));
    if kinds.specular == 2 {
        specular = specular.map(|x| x * x * (2.0 - x * x));
    }
    if kinds.specular != 0 {
        specular = env_brdf_approx2(specular, roughness * roughness, NOV);
    }
    (n, roughness, specular)
}

/// NVIDIA's `EnvBRDFApprox2` on the CPU (the matrices as HLSL's `float2x2(a, b, c, d)`, rows
/// `(a, b)` and `(c, d)`; `mul(M, v)` is `M v`).
#[cfg(test)]
fn env_brdf_approx2(specular: [f32; 3], alpha: f32, nov: f32) -> [f32; 3] {
    let nov = nov.abs();
    let x = [1.0, nov, nov * nov, nov * nov * nov];
    let y = [1.0, alpha, alpha * alpha, alpha * alpha * alpha];
    let m1 = [[0.99044, -1.28514], [1.29678, -0.755907]];
    let m2 = [[1.0, 2.92338, 59.4188], [20.3225, -27.0302, 222.592], [121.563, 626.13, 316.627]];
    let m3 = [[0.0365463, 3.32707], [9.0632, -9.04756]];
    let m4 = [[1.0, 3.59685, -1.36772], [9.04401, -16.3174, 9.22949], [5.56589, 19.7886, -20.2123]];
    let mul2 = |m: [[f32; 2]; 2], v: [f32; 2]| [m[0][0] * v[0] + m[0][1] * v[1], m[1][0] * v[0] + m[1][1] * v[1]];
    let mul3 = |m: [[f32; 3]; 3], v: [f32; 3]| [0, 1, 2].map(|r| m[r][0] * v[0] + m[r][1] * v[1] + m[r][2] * v[2]);
    let dot2 = |a: [f32; 2], b: [f32; 2]| a[0] * b[0] + a[1] * b[1];
    let dot3 = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let mut bias = dot2(mul2(m1, [x[0], x[1]]), [y[0], y[1]]) / dot3(mul3(m2, [x[0], x[1], x[3]]), [y[0], y[1], y[3]]);
    let scale = dot2(mul2(m3, [x[0], x[1]]), [y[0], y[1]]) / dot3(mul3(m4, [x[0], x[2], x[3]]), [y[0], y[1], y[3]]);
    bias *= (specular[1] * 50.0).clamp(0.0, 1.0);
    specular.map(|s| s * scale.max(0.0) + bias.max(0.0))
}

/// GTA VI's G-buffer export of a normal, as its pixel shaders do it (`PS_Cable_Deferred`): the
/// octahedral encoding of `n` packed as `x << 12 | y` in 24 bits, `q = trunc(v * 2047.5 + 2047.5)`,
/// into the green, blue and alpha bytes; red is `gloss`.
#[cfg(test)]
pub(super) fn encode_like_the_title(n: [f32; 3], gloss: u8) -> [u8; 4] {
    let l1 = n[0].abs() + n[1].abs() + n[2].abs();
    let folded = (-n[2] / l1).clamp(0.0, 1.0);
    let oct = |c: f32| {
        let v = c / l1;
        v + if v >= 0.0 { folded } else { -folded }
    };
    let q = |v: f32| (v * 2047.5 + 2047.5) as u32;
    let p = q(oct(n[0])) << 12 | q(oct(n[1]));
    [gloss, (p & 0xff) as u8, (p >> 8 & 0xff) as u8, (p >> 16 & 0xff) as u8]
}

#[cfg(test)]
mod tests {
    use super::*;

    const GTA: Kinds = Kinds { oct24: true, rough_channel: 0, gloss: true, specular: 2 };

    fn normalized(n: [f32; 3]) -> [f32; 3] {
        let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        n.map(|c| c / l)
    }

    /// The title's encoding read back as the pass reads it gives the normal again, in every
    /// octant (both halves of the octahedron), to the 12 bits' precision.
    #[test]
    fn the_titles_24_bit_normals_decode_to_what_was_encoded() {
        let mut worst = 0f32;
        for &x in &[-0.9f32, -0.4, -0.05, 0.0, 0.3, 0.8] {
            for &y in &[-0.7f32, -0.2, 0.0, 0.1, 0.6] {
                for &z in &[-0.9f32, -0.3, 0.0, 0.2, 0.95] {
                    if x == 0.0 && y == 0.0 && z == 0.0 {
                        continue;
                    }
                    let n = normalized([x, y, z]);
                    let texel = encode_like_the_title(n, 200);
                    let (decoded, roughness, _) = reference(GTA, texel, texel, [36, 36, 36, 0]);
                    let error = (0..3).map(|i| (decoded[i] - n[i]).abs()).fold(0.0, f32::max);
                    worst = worst.max(error);
                    assert!((roughness - (1.0 - 200.0 / 255.0)).abs() < 1e-6);
                }
            }
        }
        assert!(worst < 2e-3, "worst component error {worst}");
    }

    /// F0 as the title stores it: a dielectric's 0.04 is the 0.14 the pictures showed, and the
    /// specular albedo NVIDIA's function makes of it is near F0 for a smooth surface.
    #[test]
    fn stored_f0_decodes_and_becomes_specular_albedo() {
        let x = ((1.0f32 - (1.0f32 - 0.04).sqrt()).sqrt() * 255.0).round() as u8;
        assert_eq!(x, 36, "0.04 is stored as {x} of 255 (0.14)");
        let only_f0 = Kinds { specular: 2, ..GTA };
        let f0 = {
            let v = f32::from(x) / 255.0;
            v * v * (2.0 - v * v)
        };
        assert!((f0 - 0.04).abs() < 0.003, "{f0}");
        // Smooth (gloss 255): roughness 0.
        let (_, roughness, specular) = reference(only_f0, [255, 0, 0, 0], [255, 0, 0, 0], [x, x, x, 0]);
        assert_eq!(roughness, 0.0);
        assert!(specular.iter().all(|&s| s > 0.03 && s < 0.08), "{specular:?}");
        // Metal-like F0 near one stays near one.
        let (_, _, metal) = reference(only_f0, [255, 0, 0, 0], [255, 0, 0, 0], [250, 250, 250, 0]);
        assert!(metal.iter().all(|&s| s > 0.9), "{metal:?}");
        // Specular albedo as it is: passed through.
        let (_, _, plain) = reference(Kinds { specular: 0, ..GTA }, [0; 4], [0; 4], [51, 102, 153, 0]);
        assert_eq!(plain, [0.2, 0.4, 0.6]);
    }

    #[test]
    fn the_shader_gets_the_maps_defines() {
        let map = Map::parse(super::super::BUILT_IN).unwrap();
        let kinds = Kinds::of(&map);
        assert_eq!(kinds, GTA);
        assert_eq!(
            kinds.defines(),
            "#define OCT24 1\n#define ROUGH_CHANNEL 0\n#define GLOSS 1\n#define SPECULAR 2\n#define UNWRITTEN 0.5\n"
        );
        let packed = Kinds::of(&Map::parse("pass:29/10,albedo:0,specular:0f0,normals:1,roughness:1a").unwrap());
        assert_eq!(packed, Kinds { oct24: false, rough_channel: 3, gloss: false, specular: 1 });
    }

    /// The system's compiler takes the pass for every reading of the inputs a map can ask for.
    /// It refused all of them while the constants were named `Pass`, and the test on the
    /// software adapter did not see it: there DXC compiled the pass, from the Windows SDK.
    #[test]
    fn the_systems_compiler_takes_the_pass_for_every_kind() {
        for oct24 in [false, true] {
            for (rough_channel, gloss) in [(0, false), (0, true), (3, false)] {
                for specular in 0..3 {
                    let kinds = Kinds { oct24, rough_channel, gloss, specular };
                    let source = format!("{}{SOURCE}", kinds.defines());
                    // (Wine's builtin compiler leaves the root signature out, which `hlsl`
                    // refuses in its own words; an "error X" is the system's compiler's.)
                    if let Err((e, messages)) = crate::hlsl::system_compile("Ray Reconstruction guides", &source) {
                        assert!(!messages.contains("error X"), "{kinds:?}: {e}: {messages}");
                    }
                }
            }
        }
    }

    /// The sky is what all three slots left at zero: black geometry has its normal and gloss
    /// (straight down is `0xfff` twice in the title's encoding, not zero), a texel written by a
    /// pass without the F0 slot has them too, and the alpha channels are not asked.
    #[test]
    fn only_a_texel_zero_in_all_three_slots_is_unwritten() {
        assert!(unwritten([0; 4], [0; 4], [0; 4]));
        assert!(unwritten([0, 0, 0, 255], [0, 0, 0, 255], [0, 0, 0, 255]), "alpha is not asked");
        let down = encode_like_the_title([0.0, 0.0, -1.0], 0);
        assert_eq!(down, [0, 0xff, 0xff, 0xff]);
        assert!(!unwritten([0; 4], down, [0; 4]), "black, rough geometry facing down");
        assert!(!unwritten([0; 4], [0, 28, 11, 0], [0; 4]), "a texel of frame 9446 without albedo and F0");
        assert!(!unwritten([1, 0, 0, 0], [0; 4], [0; 4]));
        assert!(!unwritten([0; 4], [0; 4], [0, 0, 24, 0]));
        assert!(!unwritten([0; 4], [7, 0, 0, 0], [0; 4]), "gloss alone");
    }

    /// The pass on the software adapter: GTA VI-encoded texels in, the guides out as the CPU
    /// reads them ([`reference`]), and NVIDIA's values for a texel nothing wrote. Returns early
    /// without a WARP adapter.
    #[test]
    fn the_pass_makes_the_guides_on_warp() {
        use crate::indirect::tests::WarpHarness;
        let Some(mut gpu) = WarpHarness::new() else { return };
        let made = match Made::new(&gpu.device, GTA) {
            Ok(made) => made,
            Err(e) => {
                eprintln!("the pass did not compile here ({e}); nothing checked");
                return;
            }
        };
        const W: u32 = 5;
        let normals = [normalized([0.2, 0.5, 0.8]), normalized([-0.6, 0.1, -0.7]), normalized([0.0, -0.9, 0.1]), normalized([0.7, -0.7, -0.2])];
        // Four texels of geometry (the third black, without F0), then one nothing wrote.
        let mut gbuffer: Vec<[u8; 4]> = normals.iter().zip([10u8, 128, 200, 255]).map(|(&n, g)| encode_like_the_title(n, g)).collect();
        gbuffer.push([0; 4]);
        let albedo = [[255u8, 128, 0, 255], [10, 20, 30, 255], [0, 0, 0, 255], [255, 255, 255, 255], [0; 4]];
        let specular = [[36u8, 36, 36, 0], [250, 200, 150, 0], [0, 0, 0, 0], [128, 128, 128, 0], [0; 4]];
        let (readback, mapped, _) = gpu.shared_buffer(3 * 256);
        // SAFETY: every resource and descriptor stays alive until the harness has waited for
        // the list; the transitions and view formats agree with the resources.
        unsafe {
            let rt = |format: DXGI_FORMAT| {
                let mut texture: Option<ID3D12Resource> = None;
                gpu.device
                    .CreateCommittedResource(
                        &D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
                        D3D12_HEAP_FLAG_NONE,
                        &D3D12_RESOURCE_DESC {
                            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                            Width: u64::from(W),
                            Height: 1,
                            DepthOrArraySize: 1,
                            MipLevels: 1,
                            Format: format,
                            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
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
            // The albedo as the title has it: a typeless texture rendered through an sRGB view.
            let albedo_rt = rt(DXGI_FORMAT_R8G8B8A8_TYPELESS);
            let normal_rt = rt(DXGI_FORMAT_R8G8B8A8_UNORM);
            let specular_rt = rt(DXGI_FORMAT_R8G8B8A8_UNORM);
            let rtvs: ID3D12DescriptorHeap = gpu
                .device
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC { Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV, NumDescriptors: 3, ..Default::default() })
                .unwrap();
            let rtv_step = gpu.device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_RTV) as usize;
            let rtv = |i: usize| D3D12_CPU_DESCRIPTOR_HANDLE { ptr: rtvs.GetCPUDescriptorHandleForHeapStart().ptr + i * rtv_step };
            // Cleared as raw UNORM bytes (the albedo through a UNORM view too: its bytes are
            // what an sRGB view then reads as sRGB).
            let unorm = D3D12_RENDER_TARGET_VIEW_DESC {
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                ViewDimension: D3D12_RTV_DIMENSION_TEXTURE2D,
                ..Default::default()
            };
            for (i, t) in [&albedo_rt, &normal_rt, &specular_rt].iter().enumerate() {
                gpu.device.CreateRenderTargetView(*t, Some(&unorm), rtv(i));
            }
            let l = gpu.list.clone();
            for (i, texels) in [&albedo[..], &gbuffer[..], &specular[..]].iter().enumerate() {
                for (x, texel) in texels.iter().enumerate() {
                    let colour = texel.map(|b| f32::from(b) / 255.0);
                    l.ClearRenderTargetView(
                        rtv(i),
                        &colour,
                        Some(&[windows::Win32::Foundation::RECT { left: x as i32, right: x as i32 + 1, top: 0, bottom: 1 }]),
                    );
                }
            }
            let to_read = |t: &ID3D12Resource| {
                crate::host::transition(t, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATES(0xc0))
            };
            crate::barstat::rb(&l, &[to_read(&albedo_rt), to_read(&normal_rt), to_read(&specular_rt)]);
            let outputs = [texture(&gpu.device, [W, 1]).unwrap(), texture(&gpu.device, [W, 1]).unwrap(), texture(&gpu.device, [W, 1]).unwrap()];
            let inputs = [
                Input { texture: albedo_rt.clone(), view_format: DXGI_FORMAT_R8G8B8A8_UNORM_SRGB.0 as u32 },
                Input { texture: normal_rt.clone(), view_format: 28 },
                Input { texture: normal_rt.clone(), view_format: 28 },
                Input { texture: specular_rt.clone(), view_format: 28 },
            ];
            let heap = views(&gpu.device, &inputs, &outputs).unwrap();
            encode(&l, &made, &heap, &outputs, [W, 1]);
            for (i, output) in outputs.iter().enumerate() {
                crate::barstat::rb(&l, &[crate::host::transition(output, D3D12_RESOURCE_STATES(STATE as i32), D3D12_RESOURCE_STATE_COPY_SOURCE)]);
                let destination = D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::transmute_copy(&readback),
                    Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                        PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                            Offset: i as u64 * 256,
                            Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: FORMAT, Width: W, Height: 1, Depth: 1, RowPitch: 256 },
                        },
                    },
                };
                let source = D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::transmute_copy(output),
                    Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
                };
                l.CopyTextureRegion(&destination, 0, 0, 0, &source, None);
            }
            gpu.submit_and_wait();
            let bytes = std::slice::from_raw_parts(mapped, 3 * 256);
            let half_at = |at: usize| {
                let h = u16::from_le_bytes([bytes[at], bytes[at + 1]]);
                let (sign, exp, man) = (h >> 15, i32::from((h >> 10) & 0x1f), f32::from(h & 0x3ff));
                let v = if exp == 0 { man * 2f32.powi(-24) } else { (1.0 + man / 1024.0) * 2f32.powi(exp - 15) };
                if sign == 1 { -v } else { v }
            };
            let texel = |image: usize, x: usize| [0, 1, 2, 3].map(|c| half_at(image * 256 + x * 8 + c * 2));
            let srgb_to_linear = |b: u8| {
                let c = f32::from(b) / 255.0;
                if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
            };
            assert_eq!(
                (0..W as usize).map(|x| unwritten(albedo[x], gbuffer[x], specular[x])).collect::<Vec<_>>(),
                [false, false, false, false, true]
            );
            for x in 0..W as usize {
                let sky = unwritten(albedo[x], gbuffer[x], specular[x]);
                let (n, roughness, spec) =
                    if sky { ([0.0; 3], 0.0, [0.0; 3]) } else { reference(GTA, gbuffer[x], gbuffer[x], specular[x]) };
                let a = texel(0, x);
                let s = texel(1, x);
                let nr = texel(2, x);
                for c in 0..3 {
                    let linear = if sky { UNWRITTEN } else { srgb_to_linear(albedo[x][c]) };
                    assert!((a[c] - linear).abs() < 4e-3 + linear * 2e-3, "albedo {x}.{c}: {a:?}, wanted {linear}");
                    assert!((nr[c] - n[c]).abs() < 2e-3, "normal {x}.{c}: {nr:?}, wanted {n:?}");
                    assert!((s[c] - spec[c]).abs() < 2e-3 + spec[c] * 2e-3, "specular {x}.{c}: {s:?}, wanted {spec:?}");
                }
                assert!((nr[3] - roughness).abs() < 2e-3, "roughness {x}: {nr:?}, wanted {roughness}");
                eprintln!("guides on WARP, texel {x}: albedo {a:?} specular {s:?} normal+roughness {nr:?}");
            }
        }
    }
}
