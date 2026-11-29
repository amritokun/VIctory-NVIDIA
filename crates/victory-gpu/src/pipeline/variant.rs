//! Experimental graphics variant ABI (device slot 55, 0x1b8).
//! The three understood record kinds are small CPU-side state replacements.
//! No shader bytes or GPU resource contents are copied. A cold candidate
//! is refused immediately; the title can use its ordinary stream fallback.
use super::host::GraphicsState;
use std::mem::{offset_of, size_of};
use windows::Win32::Graphics::Direct3D12::*;

const RECORD: usize = 0x14c;
const MAX_RECORDS: usize = 3;
const _: () = {
    assert!(size_of::<D3D12_DEPTH_STENCIL_DESC>() == 52);
    assert!(offset_of!(D3D12_DEPTH_STENCIL_DESC, FrontFace) == 20);
    assert!(offset_of!(D3D12_DEPTH_STENCIL_DESC, BackFace) == 36);
    assert!(size_of::<D3D12_RASTERIZER_DESC>() == 44);
    assert!(size_of::<D3D12_RENDER_TARGET_BLEND_DESC>() == 40);
    assert!(offset_of!(D3D12_RENDER_TARGET_BLEND_DESC, RenderTargetWriteMask) == 36);
    assert!(size_of::<D3D12_BLEND_DESC>() == 328);
    assert!(offset_of!(D3D12_BLEND_DESC, RenderTarget) == 8);
};

type Refusal = &'static str;

#[derive(Default)]
struct Changes {
    depth: Option<D3D12_DEPTH_STENCIL_DESC>,
    raster: Option<D3D12_RASTERIZER_DESC>,
    blend: Option<D3D12_BLEND_DESC>,
}

// Offsets are of the public D3D12 structures. Callers supply one whole
// record, so none of these reads can leave its payload.
fn word(p: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(p[at..at + 4].try_into().unwrap())
}

fn boolean(p: &[u8], at: usize) -> bool {
    word(p, at) <= 1
}

fn depth_ok(p: &[u8]) -> bool {
    [0, 12].into_iter().all(|at| boolean(p, at))
        && word(p, 4) <= 1
        && (1..=8).contains(&word(p, 8))
        && (20..52).step_by(4).all(|at| (1..=8).contains(&word(p, at)))
}

fn raster_ok(p: &[u8]) -> bool {
    matches!(word(p, 0), 2 | 3)
        && (1..=3).contains(&word(p, 4))
        && [8, 24, 28, 32].into_iter().all(|at| boolean(p, at))
        && [16, 20].into_iter().all(|at| f32::from_bits(word(p, at)).is_finite())
        && word(p, 36) == 0 // forced sample count: not yet supported
        && word(p, 40) == 0 // conservative raster: not yet supported
}

fn blend_ok(p: &[u8]) -> bool {
    if !boolean(p, 0) || !boolean(p, 4) {
        return false;
    }
    let factor = |v| matches!(v, 1..=11 | 14 | 15);
    let alpha = |v| factor(v) && !matches!(v, 3 | 4 | 9 | 10);
    (0..8).all(|i| {
        let t = &p[8 + i * 40..8 + (i + 1) * 40];
        boolean(t, 0)
            && word(t, 4) == 0 // logic ops outside this subset
            && factor(word(t, 8)) && factor(word(t, 12))
            && (1..=5).contains(&word(t, 16))
            && alpha(word(t, 20)) && alpha(word(t, 24))
            && (1..=5).contains(&word(t, 28))
            && word(t, 32) <= 15
            && t[36] <= 15
    })
}

fn decode(records: &[u8]) -> Result<Changes, Refusal> {
    if records.is_empty() || records.len() > MAX_RECORDS * RECORD
        || !records.len().is_multiple_of(RECORD)
    {
        return Err("invalid variant record extent");
    }
    let mut result = Changes::default();
    for record in records.chunks_exact(RECORD) {
        let p = &record[4..];
        match word(record, 0) {
            0 if result.depth.is_none() && depth_ok(p) => {
                // SAFETY: full initialized payload; the public Windows
                // struct contains integer wrappers and byte masks only.
                result.depth = Some(unsafe { p.as_ptr().cast::<D3D12_DEPTH_STENCIL_DESC>().read_unaligned() });
            }
            1 if result.raster.is_none() && raster_ok(p) => {
                // SAFETY: full initialized payload; integer wrappers and f32.
                result.raster = Some(unsafe { p.as_ptr().cast::<D3D12_RASTERIZER_DESC>().read_unaligned() });
            }
            2 if result.blend.is_none() && blend_ok(p) => {
                // SAFETY: full initialized payload; integer wrappers and masks.
                result.blend = Some(unsafe { p.as_ptr().cast::<D3D12_BLEND_DESC>().read_unaligned() });
            }
            0..=2 => return Err("duplicate or unsupported graphics state"),
            _ => return Err("unknown variant record kind"),
        }
    }
    Ok(result)
}

// This operates on a caller-owned state, never the live base pipeline.
// Decode and check the whole batch before making any changes.
fn apply(state: &mut GraphicsState, records: &[u8]) -> Result<(), Refusal> {
    let changes = decode(records)?;
    if changes.depth.is_some() && state.depth_bounds {
        return Err("depth bounds variant semantics not established");
    }
    if let Some(v) = changes.depth { state.depth = v; }
    if let Some(v) = changes.raster { state.rasterizer = v; }
    if let Some(v) = changes.blend { state.blend = v; }
    Ok(())
}

// Copy only the small CPU-side state; input element pointers must point
// into the new state's owned names, never into the base pipeline. No
// shader bytes, GPU resources or driver objects are copied here.
fn owned_state(base: &GraphicsState) -> Result<GraphicsState, Refusal> {
    if base.inputs.len() != base.names.len() {
        return Err("base input layout does not own its names");
    }
    let names = base.names.clone();
    let inputs = base.inputs.iter().zip(&names).map(|(e, name)| {
        D3D12_INPUT_ELEMENT_DESC {
            SemanticName: windows::core::PCSTR(name.as_ptr().cast()),
            ..*e
        }
    }).collect();
    Ok(GraphicsState {
        blend: base.blend,
        sample_mask: base.sample_mask,
        rasterizer: base.rasterizer,
        depth: base.depth,
        depth_bounds: base.depth_bounds,
        inputs,
        names,
        strip_cut: base.strip_cut,
        topology: base.topology,
        targets: base.targets,
        depth_format: base.depth_format,
        samples: base.samples,
    })
}

// Candidate construction. A Pending is not proof of a usable
// PSO; no submission, worker admission, or title-facing success here.
fn reconstruct(
    base: &super::Pipeline,
    records: &[u8],
) -> Result<(Vec<std::sync::Arc<super::Shader>>, super::make::Pending), Refusal> {
    let stages: Vec<_> = base.shaders.iter().map(|s| s.stage).collect();
    if !matches!(stages.as_slice(), ["vertex"] | ["vertex", "pixel"] | ["mesh"] | ["mesh", "pixel"]) {
        return Err("unsupported base shader stages");
    }
    let base_state = base.host.graphics.as_deref().ok_or("base has no graphics state")?;
    let mut state = owned_state(base_state)?;
    apply(&mut state, records)?;
    let shaders = base.shaders.clone();
    let pending = super::make::Pending::new(shaders.clone(), Some(Box::new(state)));
    Ok((shaders, pending))
}

use std::sync::{Arc, Mutex, OnceLock, Weak};
use crate::object::{self, E_INVALIDARG, E_NOINTERFACE, E_NOTIMPL, E_POINTER, HRESULT, Iid, This};
use super::{FUNCTIONS, PIPELINE_IIDS, Pipeline, Shader, make};

struct CachedVariant {
    base: Weak<make::Pending>,
    state: String,
    pending: Arc<make::Pending>,
}

// One entry, including any in-flight work. Never wait on this mutex.
// A weak base reference keeps the identity stable without retaining its PSO.
static CACHED: Mutex<Option<CachedVariant>> = Mutex::new(None);

#[cfg(test)]
std::thread_local! {
    static TEST_SWITCH: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// VICTORY_GRAPHICS_VARIANTS=1 is experimental and off by default.
fn enabled() -> bool {
    #[cfg(test)]
    if let Some(on) = TEST_SWITCH.with(|v| v.get()) { return on; }
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_GRAPHICS_VARIANTS").is_some_and(|v| v == "1"))
}

fn readable(ptr: *const u8, bytes: &mut [u8]) -> bool {
    !ptr.is_null() && (ptr as usize).checked_add(bytes.len()).is_some()
        && crate::host::read_into(ptr, bytes)
}

/// The title must retain a live COM reference for the duration of the call.
/// Check the table through the fault-safe reader before treating it as our
/// Pipeline. A table match does not establish liveness of a stale pointer.
fn own_base(base: This) -> bool {
    if !(base as usize).is_multiple_of(std::mem::align_of::<Pipeline>()) {
        return false;
    }
    let mut table = [0u8; size_of::<usize>()];
    readable(base.cast(), &mut table)
        && usize::from_ne_bytes(table) == FUNCTIONS.0.as_ptr() as usize
}

fn accepted(base: &Pipeline, records: &[u8]) -> Result<(Vec<Arc<Shader>>, Arc<make::Pending>), Refusal> {
    if base.builder { return Err("builder variant not supported"); }
    make::variant_ready(&base.host)?;
    let (shaders, pending) = reconstruct(base, records)?;
    let state = pending.graphics.as_deref().ok_or("variant without state")?.describe();
    // Identical effective state is already a real PSO. Do not queue it.
    if state == base.host.graphics.as_deref().ok_or("base without state")?.describe() {
        return Ok((shaders, base.host.clone()));
    }
    let identity = Arc::downgrade(&base.host);
    let mut cache = CACHED.try_lock().map_err(|_| "variant cache busy")?;
    if let Some(entry) = cache.as_ref() {
        if Weak::ptr_eq(&entry.base, &identity) && entry.state == state {
            make::variant_ready(&entry.pending)?;
            return Ok((shaders, entry.pending.clone()));
        }
        if !make::variant_finished(&entry.pending) {
            return Err("one variant already in flight");
        }
    }
    let pending = Arc::new(pending);
    if !make::try_variant_queue(&pending) {
        return Err("no idle worker admission");
    }
    let old = cache.replace(CachedVariant { base: identity, state, pending });
    drop(cache);
    // A retired cached PSO must not release driver objects under our lock.
    drop(old);
    Err("cold variant deferred to worker")
}

/// Device slot 55: base, record count, records, IID, output. The title owns
/// its base reference and writable out pointer until this call returns.
/// Off means the old unsupported result, with no reads of guest arguments.
pub(crate) extern "system" fn create(
    _: This, base: This, count: u32, records: *const u8, iid: *const Iid, out: *mut This,
) -> HRESULT {
    if !enabled() {
        static LOGGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if !LOGGED.swap(true, std::sync::atomic::Ordering::Relaxed) {
            tracing::warn!(slot = "0x1b8", "method not implemented (graphics variants disabled)");
        }
        return E_NOTIMPL;
    }
    if out.is_null() { return E_POINTER; }
    if !(out as usize).is_multiple_of(std::mem::align_of::<This>()) { return E_INVALIDARG; }
    // SAFETY: the caller supplies an aligned writable COM output pointer.
    unsafe { out.write(std::ptr::null()); }
    let count = count as usize;
    if count == 0 || count > MAX_RECORDS { return E_INVALIDARG; }
    let mut id = [0u8; 16];
    if !readable(iid.cast(), &mut id) { return E_INVALIDARG; }
    if !object::is(&id, &PIPELINE_IIDS) { return E_NOINTERFACE; }
    let mut bytes = [0u8; RECORD * MAX_RECORDS];
    let bytes = &mut bytes[..count * RECORD];
    if !readable(records, bytes) || !own_base(base) { return E_INVALIDARG; }
    // SAFETY: caller retains its live COM reference, and the table matched ours.
    let base = unsafe { &*base.cast::<Pipeline>() };
    let Ok((shaders, host)) = accepted(base, bytes) else { return E_NOTIMPL; };
    let pipeline = Box::new(Pipeline {
        object: object::Object::new(&FUNCTIONS), packet: [0; 8], shaders,
        bound: std::sync::atomic::AtomicBool::new(false), host, masked: OnceLock::new(), builder: false,
    });
    // The Pending is the one whose real PSO was accepted above. Do not
    // construct a second Pending or schedule a duplicate pipeline here.
    object::hand_out(object::PIPELINE, pipeline, &id, &PIPELINE_IIDS, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(bytes: &mut [u8], at: usize, v: u32) {
        bytes[at..at + 4].copy_from_slice(&v.to_le_bytes());
    }

    // Construct only synthetic data from public D3D12 enum values. Fill
    // unused bytes with noise to ensure padding/tails are not interpreted.
    fn depth() -> Vec<u8> {
        let mut b = vec![0xa5; RECORD];
        put(&mut b, 0, 0);
        for (i, v) in [1, 0, 4, 1].into_iter().enumerate() {
            put(&mut b, 4 + i * 4, v);
        }
        b[20] = 0x7f;
        b[21] = 0x3f;
        for (i, v) in [1, 2, 3, 4, 5, 6, 7, 8].into_iter().enumerate() {
            put(&mut b, 24 + i * 4, v);
        }
        b
    }

    fn raster() -> Vec<u8> {
        let mut b = vec![0x5a; RECORD];
        put(&mut b, 0, 1);
        for (i, v) in [3, 1, 1, (-7i32) as u32, 0.25f32.to_bits(), 1.5f32.to_bits(), 1, 0, 0, 0, 0].into_iter().enumerate() {
            put(&mut b, 4 + i * 4, v);
        }
        b
    }

    fn blend() -> Vec<u8> {
        let mut b = vec![0xcc; RECORD];
        put(&mut b, 0, 2);
        put(&mut b, 4, 0);
        put(&mut b, 8, 1);
        for i in 0..8 {
            let at = 12 + i * 40;
            for (j, v) in [1, 0, 5, 6, 1, 2, 1, 1, 4].into_iter().enumerate() {
                put(&mut b, at + j * 4, v);
            }
            b[at + 36] = i as u8 + 1;
        }
        b
    }

    #[test]
    fn variant_valid_batch_preserves_unmodified_state() {
        let mut state = GraphicsState::default();
        state.sample_mask = 0x55aa;
        state.topology = D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE;
        state.targets.NumRenderTargets = 2;
        apply(&mut state, &[depth(), raster(), blend()].concat()).unwrap();
        assert_eq!(state.depth.DepthWriteMask.0, 0);
        assert_eq!(state.depth.DepthFunc.0, 4);
        assert_eq!(state.depth.StencilReadMask, 0x7f);
        assert_eq!(state.depth.StencilWriteMask, 0x3f);
        assert_eq!(state.depth.FrontFace.StencilPassOp.0, 3);
        assert_eq!(state.depth.BackFace.StencilFunc.0, 8);
        assert_eq!(state.rasterizer.DepthBias, -7);
        assert_eq!(state.rasterizer.DepthBiasClamp, 0.25);
        assert_eq!(state.rasterizer.SlopeScaledDepthBias, 1.5);
        assert_eq!(state.rasterizer.CullMode.0, 1);
        assert!(state.blend.IndependentBlendEnable.as_bool());
        for (i, t) in state.blend.RenderTarget.iter().enumerate() {
            assert_eq!(t.RenderTargetWriteMask, i as u8 + 1);
            assert_eq!(t.SrcBlend.0, 5);
        }
        assert_eq!(state.sample_mask, 0x55aa);
        assert_eq!(state.topology, D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE);
        assert_eq!(state.targets.NumRenderTargets, 2);
    }

    #[test]
    fn variant_rejects_unknown_and_duplicate_atomically() {
        let mut unknown = vec![0; RECORD];
        put(&mut unknown, 0, 5);
        for records in [[raster(), unknown].concat(), [depth(), depth()].concat()] {
            let mut state = GraphicsState::default();
            let before = state.describe();
            assert!(apply(&mut state, &records).is_err());
            assert_eq!(state.describe(), before);
        }
    }

    #[test]
    fn variant_rejects_bad_extents() {
        for n in [0, 1, RECORD - 1, RECORD + 1, RECORD * 4] {
            assert!(decode(&vec![0; n]).is_err());
        }
    }

    #[test]
    fn variant_rejects_unsupported_fields() {
        let mut d = depth();
        put(&mut d, 12, 99);
        assert!(decode(&d).is_err());
        let mut r = raster();
        put(&mut r, 20, f32::NAN.to_bits());
        assert!(decode(&r).is_err());
        let mut b = blend();
        put(&mut b, 20, 16); // dual-source blending needs stage validation
        assert!(decode(&b).is_err());
        let mut b = blend();
        b[12 + 36] = 16;
        assert!(decode(&b).is_err());
    }

    #[test]
    fn variant_depth_bounds_is_not_silently_changed() {
        let mut state = GraphicsState::default();
        state.depth_bounds = true;
        let before = state.describe();
        assert!(apply(&mut state, &depth()).is_err());
        assert_eq!(state.describe(), before);
        apply(&mut state, &raster()).unwrap();
        assert!(state.depth_bounds);
    }

    #[test]
    fn variant_order_and_unused_bytes_do_not_change_state() {
        let (mut a, mut b) = (GraphicsState::default(), GraphicsState::default());
        let (mut d, mut r) = (depth(), raster());
        d[22..24].fill(0);
        d[56..].fill(0);
        r[48..].fill(0);
        apply(&mut a, &[depth(), raster(), blend()].concat()).unwrap();
        apply(&mut b, &[blend(), r, d].concat()).unwrap();
        assert_eq!(a.describe(), b.describe());
    }

    fn base_pipeline(stages: &[&'static str], graphics: Option<GraphicsState>) -> super::super::Pipeline {
        use std::sync::{Arc, atomic::AtomicBool};
        let shaders: Vec<_> = stages.iter().enumerate().map(|(i, &stage)| {
            // Unique synthetic containers; never sent to the translator.
            let bytes = format!("nv04b-test-only-{i}-{stage}");
            super::super::shader(stage, bytes.as_bytes())
        }).collect();
        let host = Arc::new(super::super::make::Pending::new(shaders.clone(), graphics.map(Box::new)));
        super::super::Pipeline {
            object: super::super::Object::new(&super::super::FUNCTIONS),
            packet: [0; 8],
            shaders,
            bound: AtomicBool::new(false),
            host,
            masked: OnceLock::new(),
            builder: false,
        }
    }

    fn base_state() -> GraphicsState {
        use std::ffi::CString;
        use windows::Win32::Graphics::Dxgi::Common::*;
        let mut g = GraphicsState::default();
        g.topology = D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE;
        g.sample_mask = 0x55aa;
        g.targets.NumRenderTargets = 1;
        g.targets.RTFormats[0] = DXGI_FORMAT_R8G8B8A8_UNORM;
        g.depth_format = DXGI_FORMAT_D32_FLOAT;
        g.names = vec![CString::new("POSITION").unwrap(), CString::new("TEXCOORD").unwrap()];
        g.inputs = g.names.iter().enumerate().map(|(i, name)| D3D12_INPUT_ELEMENT_DESC {
            SemanticName: windows::core::PCSTR(name.as_ptr().cast()),
            SemanticIndex: i as u32,
            Format: DXGI_FORMAT_R32G32_FLOAT,
            InputSlot: 0,
            AlignedByteOffset: 8 * i as u32,
            InputSlotClass: D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA,
            InstanceDataStepRate: 0,
        }).collect();
        g
    }

    #[test]
    fn variant_reconstruction_owns_layout_after_base_drop() {
        let base = base_pipeline(&["vertex", "pixel"], Some(base_state()));
        let old = base.host.graphics.as_deref().unwrap();
        let (_, p) = reconstruct(&base, &raster()).unwrap();
        let g = p.graphics.as_deref().unwrap();
        for ((old_name, new_name), element) in old.names.iter().zip(&g.names).zip(&g.inputs) {
            assert_ne!(old_name.as_ptr(), new_name.as_ptr());
            assert_eq!(element.SemanticName.0, new_name.as_ptr().cast::<u8>());
        }
        drop(base);
        let g = p.graphics.as_deref().unwrap();
        for (e, name) in g.inputs.iter().zip(&g.names) {
            // SAFETY: the reconstructed state owns these live C strings.
            let read = unsafe { std::ffi::CStr::from_ptr(e.SemanticName.0.cast()) };
            assert_eq!(read, name.as_c_str());
        }
        assert_eq!(g.names[0].to_bytes(), b"POSITION");
        assert_eq!(g.names[1].to_bytes(), b"TEXCOORD");
        assert_eq!(g.inputs[1].SemanticIndex, 1);
        assert_eq!(g.inputs[1].AlignedByteOffset, 8);
    }

    #[test]
    fn variant_reconstruction_shares_shaders_and_preserves_base() {
        for stages in [["vertex", "pixel"], ["mesh", "pixel"]] {
            let base = base_pipeline(&stages, Some(base_state()));
            let before = base.host.graphics.as_deref().unwrap().describe();
            let (shaders, p) = reconstruct(&base, &[raster(), blend()].concat()).unwrap();
            assert_eq!(shaders.len(), base.shaders.len());
            for (old, new) in base.shaders.iter().zip(&shaders) {
                assert!(std::sync::Arc::ptr_eq(old, new));
            }
            assert_eq!(super::super::make::hashes(&p), super::super::make::hashes(&base.host));
            let g = p.graphics.as_deref().unwrap();
            assert_eq!(g.rasterizer.DepthBias, -7);
            assert_eq!(g.sample_mask, 0x55aa);
            assert_eq!(base.host.graphics.as_deref().unwrap().describe(), before);
            assert_ne!(p.key(), base.host.key());
        }
    }

    #[test]
    fn variant_reconstruction_keys_are_order_independent() {
        let base = base_pipeline(&["vertex"], Some(base_state()));
        let (_, a) = reconstruct(&base, &[depth(), raster(), blend()].concat()).unwrap();
        let (_, b) = reconstruct(&base, &[blend(), depth(), raster()].concat()).unwrap();
        assert_eq!(a.key(), b.key());
        assert_eq!(a.graphics.as_deref().unwrap().describe(), b.graphics.as_deref().unwrap().describe());
        let (_, c) = reconstruct(&base, &raster()).unwrap();
        assert_ne!(a.key(), c.key());
    }

    #[test]
    fn variant_reconstruction_refuses_bad_bases_and_batches() {
        for stages in [&[][..], &["compute"][..], &["vertex", "geometry"][..]] {
            let base = base_pipeline(stages, Some(base_state()));
            assert!(reconstruct(&base, &raster()).is_err());
        }
        let missing = base_pipeline(&["vertex"], None);
        assert!(reconstruct(&missing, &raster()).is_err());
        let mut broken = base_state();
        broken.names.clear();
        let broken = base_pipeline(&["vertex"], Some(broken));
        assert!(reconstruct(&broken, &raster()).is_err());
        let base = base_pipeline(&["vertex"], Some(base_state()));
        let before = base.host.graphics.as_deref().unwrap().describe();
        let mut unknown = vec![0; RECORD];
        put(&mut unknown, 0, 5);
        assert!(reconstruct(&base, &[raster(), unknown].concat()).is_err());
        assert_eq!(base.host.graphics.as_deref().unwrap().describe(), before);
    }

    // Inject a synthetic, resource-free host shader into a test-only Shader.
    // This exercises the existing HostPipeline builder and native D3D12 PSO
    // creation, not the Xbox shader translator or a guest shader container.
    fn native_test_shader(stage: &'static str, hw: victory_shader::HwStage,
                          source: &str, target: windows::core::PCSTR) -> std::sync::Arc<super::super::Shader> {
        use std::sync::{Arc, OnceLock, atomic::AtomicU8};
        use victory_shader::emit::HostShader;
        let code = crate::host::compile(source, windows::core::s!("main"), target)
            .expect("synthetic host shader compilation");
        let hash = blake3::hash(&code).to_hex()[..16].to_owned();
        let translated = super::super::Translated {
            host: HostShader {
                stage: hw,
                dxil: code,
                user_data: Vec::new(),
                samplers: Vec::new(),
                static_samplers: Vec::new(),
                root_cbvs: Vec::new(),
                root_srvs: Vec::new(),
                root_uavs: Vec::new(),
                root_indexed_views: Vec::new(),
            },
            mesh_requires_link: false,
            threads: None,
            used: Vec::new(),
            tables: crate::draw::TablePlan::new(&[], &[]),
            stores: false,
            stores_by_address: false,
            picks: AtomicU8::new(0),
        };
        Arc::new(super::super::Shader {
            stage,
            hash,
            container: Vec::new(),
            ambient: None,
            translated: OnceLock::from(Some(translated)),
            masked: false,
            masked_twin: OnceLock::new(),
        })
    }

    #[test]
    fn variant_native_graphics_pso_is_accepted_only_after_worker_completion() {
        use std::sync::{Arc, atomic::AtomicBool};
        use windows::Win32::Graphics::Dxgi::Common::*;
        use windows::core::Interface;
        use super::super::{make, Object, Pipeline, FUNCTIONS};
        let host = crate::host::host().expect("D3D12 host required for NV04C1");
        let vs = native_test_shader("vertex", victory_shader::HwStage::Vs,
            "float4 main(uint i : SV_VertexID) : SV_Position { return float4(i == 1 ? 1.0 : -1.0, i == 2 ? 1.0 : -1.0, 0.5, 1.0); }",
            windows::core::s!("vs_5_1"));
        let ps = native_test_shader("pixel", victory_shader::HwStage::Ps,
            "float4 main() : SV_Target0 { return float4(0.25, 0.5, 0.75, 1.0); }",
            windows::core::s!("ps_5_1"));
        let shaders = vec![vs, ps];
        let mut g = GraphicsState::default();
        g.topology = D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE;
        g.targets.NumRenderTargets = 1;
        g.targets.RTFormats[0] = DXGI_FORMAT_R8G8B8A8_UNORM;
        g.depth.DepthEnable = false.into();
        g.depth.DepthWriteMask = D3D12_DEPTH_WRITE_MASK_ZERO;
        g.depth.StencilEnable = false.into();
        let base = Pipeline {
            object: Object::new(&FUNCTIONS),
            packet: [0; 8],
            host: Arc::new(make::Pending::new(shaders.clone(), Some(Box::new(g)))),
            masked: OnceLock::new(),
            builder: false,
            shaders,
            bound: AtomicBool::new(false),
        };
        assert_eq!(make::variant_ready(&base.host).err(), Some("variant not ready"));
        make::variant_test_build(&base.host).expect("base worker completion");
        let base_pso = make::variant_ready(&base.host).expect("base native graphics PSO");
        assert!(!base_pso.compute && !base_pso.mesh);
        assert!(!Interface::as_raw(&base_pso.pso).is_null());
        let before = base.host.graphics.as_deref().unwrap().describe();

        // Use only a supported raster change, without depth bias on a
        // depthless target. Keep the shader objects and their translations.
        let mut record = raster();
        for at in [16, 20, 24] { put(&mut record, at, 0); }
        let (shared, candidate) = reconstruct(&base, &record).expect("variant reconstruction");
        for (a, b) in base.shaders.iter().zip(&shared) {
            assert!(Arc::ptr_eq(a, b));
            assert!(std::ptr::eq(a.translated().unwrap(), b.translated().unwrap()));
        }
        let candidate = Arc::new(candidate);
        assert_ne!(candidate.key(), base.host.key());
        assert_eq!(base.host.graphics.as_deref().unwrap().describe(), before);
        assert_eq!(make::variant_ready(&candidate).err(), Some("variant not ready"));
        drop(base);
        make::variant_test_build(&candidate).expect("variant worker completion");
        let ready = make::variant_ready(&candidate).expect("variant native graphics PSO");
        assert!(!ready.compute && !ready.mesh);
        assert!(!Interface::as_raw(&ready.pso).is_null());
        assert_eq!(candidate.graphics.as_deref().unwrap().rasterizer.CullMode, D3D12_CULL_MODE_NONE);
        assert!(ready.state.contains("cull 1 "), "{}", ready.state);
        assert!(std::ptr::eq(ready, make::variant_ready(&candidate).unwrap()));
        // SAFETY: a plain device status query after worker completion.
        assert!(unsafe { host.device.GetDeviceRemovedReason() }.is_ok());
        eprintln!("NV04C1_NATIVE_GRAPHICS_PSO_PASS");
    }

    #[test]
    fn variant_failed_translation_cannot_be_accepted_as_graphics_pso() {
        use std::sync::Arc;
        use super::super::make;
        let mut base = base_pipeline(&["vertex"], Some(base_state()));
        let failed = super::super::shader("vertex", b"nv04c1-unique-refused-test-stage");
        assert!(failed.translated.set(None).is_ok());
        base.shaders = vec![failed];
        base.host = Arc::new(make::Pending::new(base.shaders.clone(), Some(Box::new(base_state()))));
        let (_, p) = reconstruct(&base, &raster()).unwrap();
        let p = Arc::new(p);
        assert_eq!(make::variant_ready(&p).err(), Some("variant not ready"));
        make::variant_test_build(&p).expect("failed shader worker completion");
        assert_eq!(make::variant_ready(&p).err(), Some("variant host pipeline refused"));
    }

    type VariantAbi = extern "system" fn(This, This, u32, *const u8, *const Iid, *mut This) -> HRESULT;

    // Focused script sets the actual process flag; ordinary cargo test also
    // exercises the bridge without mutating process-wide environment state.
    fn abi_test_switch(on: bool) {
        if enabled() != on { TEST_SWITCH.with(|v| v.set(Some(on))); }
        assert_eq!(enabled(), on);
    }

    fn abi_call() -> VariantAbi {
        crate::object::slot(crate::device::device(), 0x1b8)
    }

    fn abi_base() -> (This, Vec<u8>, Vec<u8>) {
        use windows::Win32::Graphics::Dxgi::Common::*;
        let vs = native_test_shader("vertex", victory_shader::HwStage::Vs,
            "float4 main(uint i : SV_VertexID) : SV_Position { return float4(i == 1 ? 1.0 : -1.0, i == 2 ? 1.0 : -1.0, 0.5, 1.0); }",
            windows::core::s!("vs_5_1"));
        let ps = native_test_shader("pixel", victory_shader::HwStage::Ps,
            "float4 main() : SV_Target0 { return float4(0.25, 0.5, 0.75, 1.0); }",
            windows::core::s!("ps_5_1"));
        let mut g = GraphicsState::default();
        g.topology = D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE;
        g.targets.NumRenderTargets = 1;
        g.targets.RTFormats[0] = DXGI_FORMAT_R8G8B8A8_UNORM;
        g.depth.DepthEnable = false.into();
        g.depth.DepthWriteMask = D3D12_DEPTH_WRITE_MASK_ZERO;
        g.depth.StencilEnable = false.into();
        let mut same = raster();
        for at in [16, 20, 24] { put(&mut same, at, 0); }
        apply(&mut g, &same).unwrap();
        let mut different = same.clone();
        put(&mut different, 8, 3); // D3D12_CULL_MODE_BACK
        let shaders = vec![vs, ps];
        let host = Arc::new(make::Pending::new(shaders.clone(), Some(Box::new(g))));
        make::variant_test_build(&host).expect("base worker");
        make::variant_ready(&host).expect("base PSO");
        let mut out = std::ptr::null();
        let p = Box::new(Pipeline {
            object: object::Object::new(&FUNCTIONS), packet: [0; 8], shaders,
            bound: std::sync::atomic::AtomicBool::new(false), host, masked: OnceLock::new(), builder: false,
        });
        assert_eq!(object::hand_out(object::PIPELINE, p, &PIPELINE_IIDS[0], &PIPELINE_IIDS, &mut out), object::S_OK);
        assert!(!out.is_null());
        (out, same, different)
    }

    fn abi_release(p: This) {
        assert_eq!(object::slot::<extern "system" fn(This) -> u32>(p, 0x10)(p), 0);
    }

    #[test]
    fn variant_abi_rejects_bad_arguments_and_unknown_records() {
        abi_test_switch(true);
        let f = abi_call();
        let (base, same, _) = abi_base();
        let device = crate::device::device();
        let id = &PIPELINE_IIDS[0];
        let mut out = base;
        assert_eq!(f(device, base, 1, same.as_ptr(), id, std::ptr::null_mut()), E_POINTER);
        for count in [0, 4, u32::MAX] {
            out = base;
            assert_eq!(f(device, base, count, same.as_ptr(), id, &mut out), E_INVALIDARG);
            assert!(out.is_null());
        }
        for bad in [std::ptr::null(), 0x10 as *const u8] {
            assert_eq!(f(device, base, 1, bad, id, &mut out), E_INVALIDARG);
            assert!(out.is_null());
        }
        assert_eq!(f(device, device, 1, same.as_ptr(), id, &mut out), E_INVALIDARG);
        assert!(out.is_null());
        assert_eq!(f(device, base, 1, same.as_ptr(), &[0xff; 16], &mut out), E_NOINTERFACE);
        assert!(out.is_null());
        let mut unknown = same.clone();
        put(&mut unknown, 0, 5);
        assert_eq!(f(device, base, 1, unknown.as_ptr(), id, &mut out), E_NOTIMPL);
        assert!(out.is_null());
        abi_release(base);
    }

    #[test]
    fn variant_abi_reuses_ready_identical_state() {
        abi_test_switch(true);
        let (base, same, _) = abi_base();
        let original = super::super::pipeline(base).host.clone();
        let mut out = std::ptr::null();
        assert_eq!(abi_call()(crate::device::device(), base, 1, same.as_ptr(), &PIPELINE_IIDS[0], &mut out), object::S_OK);
        assert!(!out.is_null());
        assert_ne!(base, out);
        assert!(Arc::ptr_eq(&super::super::pipeline(out).host, &original));
        abi_release(base);
        assert!(make::variant_ready(&super::super::pipeline(out).host).is_ok());
        abi_release(out);
    }

    #[test]
    fn variant_abi_cold_fallback_then_worker_ready() {
        use std::time::{Duration, Instant};
        abi_test_switch(true);
        let (base, _, different) = abi_base();
        let mut out = base;
        let deadline = Instant::now() + Duration::from_secs(20);
        while make::waiting() != 0 && Instant::now() < deadline { std::thread::yield_now(); }
        assert_eq!(make::waiting(), 0);
        let f = abi_call();
        let device = crate::device::device();
        let id = &PIPELINE_IIDS[0];
        assert_eq!(f(device, base, 1, different.as_ptr(), id, &mut out), E_NOTIMPL);
        assert!(out.is_null(), "cold ABI call must not return a pending object");
        // Test-only polling simulates another request. No wait inside the ABI.
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let hr = f(device, base, 1, different.as_ptr(), id, &mut out);
            if hr == object::S_OK { break; }
            assert_eq!(hr, E_NOTIMPL);
            assert!(out.is_null());
            assert!(Instant::now() < deadline, "variant worker did not produce a ready PSO");
            std::thread::sleep(Duration::from_millis(2));
        }
        let p = super::super::pipeline(out);
        let old = super::super::pipeline(base);
        assert!(!Arc::ptr_eq(&old.host, &p.host));
        for (a, b) in old.shaders.iter().zip(&p.shaders) { assert!(Arc::ptr_eq(a, b)); }
        assert_eq!(p.host.graphics.as_deref().unwrap().rasterizer.CullMode, D3D12_CULL_MODE_BACK);
        assert_eq!(old.host.graphics.as_deref().unwrap().rasterizer.CullMode, D3D12_CULL_MODE_NONE);
        assert!(make::variant_ready(&p.host).is_ok());
        abi_release(base);
        assert!(make::variant_ready(&super::super::pipeline(out).host).is_ok());
        abi_release(out);
        eprintln!("NV04C2_LIVE_SLOT_ABI_PASS");
    }

    #[test]
    fn abi_disabled_preserves_unsupported_result() {
        abi_test_switch(false);
        let mut out = crate::device::device();
        assert_eq!(abi_call()(crate::device::device(), std::ptr::null(), u32::MAX,
            0x10 as *const u8, std::ptr::null(), &mut out), E_NOTIMPL);
        assert_eq!(out, crate::device::device(), "disabled path must not touch arguments");
    }
}
