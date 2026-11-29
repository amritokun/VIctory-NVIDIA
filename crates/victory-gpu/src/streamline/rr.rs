//! DLSS Ray Reconstruction (Streamline's `sl.dlss_d`, NGX's `nvngx_dlssd.dll`) in place of DLSS
//! Super Resolution: `VICTORY_RR=1` with DLSS on (F1 > RAY RECONSTRUCTION). Off by default.
//!
//! Why it is not simply "on": Ray Reconstruction is DLSS with a denoiser trained on the scene's
//! materials, and it reads more than the title hands its FidelityFX upscaler. The title's
//! `ffxDispatch` gives colour, depth, motion vectors, exposure and a reactive mask (what DLSS SR
//! is fed, [`super::evaluate`]); NVIDIA's guide for 2.14.16 (`ProgrammingGuideDLSS_RR.md`, 4.1)
//! also wants, at the render size:
//!
//! - diffuse albedo (`kBufferTypeAlbedo`), linear, not sRGB;
//! - specular albedo (`kBufferTypeSpecularAlbedo`), linear, not sRGB;
//! - shading normals (`kBufferTypeNormals`, RGB16F or RGB32F), with linear roughness either in a
//!   texture of its own (`kBufferTypeRoughness`, its red channel) or in the normals' alpha
//!   (`kBufferTypeNormalRoughness`, `DLSSDNormalRoughnessMode::ePacked`);
//! - specular motion vectors, or a specular hit distance with two matrices (optional per the
//!   guide's wording, used for reflections in motion; only the vectors can be given here).
//!
//! The title's deferred renderer writes such targets in its G-buffer pass, but which target of
//! that pass holds what is not known from its code: nothing in the layer names them (the SR tags
//! come from the FidelityFX call, `VICTORY_DUMP_TARGETS` only saves pictures of what a frame
//! writes). So the G-buffer is named by the person who measured it, with `VICTORY_RR_GBUFFER`
//! ([`Map`]): the pass by its render targets' formats in slot order, then the slot of each guide.
//! [`gbuffer`] watches the title's `OMSetRenderTargets` for that pass, and `VICTORY_RR_PROBE=<n>`
//! (also [`gbuffer`]) writes out every pass of `n` frames to find it.
//!
//! Ray Reconstruction runs only when every guide it needs is there, of a format NVIDIA's guide
//! allows, at least as large as the render, in a state a shader reads, and the colour is HDR
//! (the guide: "must be HDR pipeline"). Otherwise the frame is upscaled by DLSS SR as before,
//! and the log says once per change which input is missing and why ([`fallback`]): the switch
//! never looks on while SR does the work. NVIDIA's note "when DLSS-RR is switched on, it
//! completely overrides DLSS (Super Resolution)" is why the two are never evaluated together:
//! a frame is one or the other ([`super::record_guided`]).
//!
//! Not built (said where it would matter): a pass that turns normals of another encoding
//! (10:10:10:2, octahedral, signed 8-bit) into RGB16F, and one that makes a specular albedo
//! (`EnvBRDFApprox2` of the guide's 4.2.1) from base colour, metalness and roughness. A title
//! whose G-buffer holds neither as NVIDIA wants them falls back to SR with that reason, until
//! such a pass exists. Nor is it checked that the G-buffer still holds the frame's values when
//! the upscaling runs: with render targets sharing memory as on the console (F1 > ALIAS TARGETS),
//! a later pass may have written over it; the probe's file and the pictures of the targets tell.
//! Not measured in the game: the start in which this was written did not
//! run the title (the person was playing).

pub(crate) mod gbuffer;

use std::ffi::{CStr, c_void};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::*};
use std::sync::{Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::ID3D12Resource;
use windows::core::Interface;

use super::{Sl, abi, plan};

/// `VICTORY_RR=1`: Ray Reconstruction is asked for (on only when the value is `1`).
pub(crate) fn asked() -> bool {
    static ASKED: OnceLock<bool> = OnceLock::new();
    *ASKED.get_or_init(|| std::env::var_os("VICTORY_RR").is_some_and(|v| v == "1"))
}

/// The two files Streamline's Ray Reconstruction loads from the plugin folder.
pub(crate) const FILES: [&str; 2] = ["sl.dlss_d.dll", "nvngx_dlssd.dll"];

/// Where roughness is: the normals' alpha, or the red channel of a texture of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Roughness {
    Packed,
    Slot(usize),
}

/// `VICTORY_RR_GBUFFER`: the G-buffer pass and its guides, as
/// `pass:<f0>/<f1>/...,albedo:<slot>,specular:<slot>,normals:<slot>,roughness:<slot>[a][,specmv:<slot>]`.
/// The formats are the DXGI numbers of the pass's render target views in slot order (`_` for a
/// slot bound with a null view), exactly as `VICTORY_RR_PROBE` prints them; `roughness:<n>a`
/// (the normals' slot) is roughness in the normals' alpha.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Map {
    pub pass: Vec<u32>,
    pub albedo: usize,
    pub specular: usize,
    pub normals: usize,
    pub roughness: Roughness,
    pub specular_motion: Option<usize>,
}

impl Map {
    pub(crate) fn parse(spec: &str) -> Result<Map, String> {
        let mut pass = None;
        let (mut albedo, mut specular, mut normals, mut roughness, mut specular_motion) = (None, None, None, None, None);
        for part in spec.split(',').map(str::trim).filter(|p| !p.is_empty()) {
            let (key, value) = part.split_once(':').ok_or_else(|| format!("`{part}` is not key:value"))?;
            let (key, value) = (key.trim().to_ascii_lowercase(), value.trim());
            let slot = |v: &str| v.parse::<usize>().map_err(|_| format!("{key}: `{v}` is not a slot number"));
            match key.as_str() {
                "pass" => {
                    let formats = value
                        .split('/')
                        .map(|f| match f.trim() {
                            "_" => Ok(0),
                            f => f.parse::<u32>().map_err(|_| format!("pass: `{f}` is not a format number")),
                        })
                        .collect::<Result<Vec<_>, _>>()?;
                    pass = Some(formats);
                }
                "albedo" => albedo = Some(slot(value)?),
                "specular" => specular = Some(slot(value)?),
                "normals" => normals = Some(slot(value)?),
                "roughness" => {
                    roughness = Some(match value.strip_suffix(['a', 'A']) {
                        Some(n) => (slot(n)?, true),
                        None => (slot(value)?, false),
                    })
                }
                "specmv" => specular_motion = Some(slot(value)?),
                _ => return Err(format!("unknown key `{key}` (pass, albedo, specular, normals, roughness, specmv)")),
            }
        }
        let missing = |name: &str| format!("no {name} (needs pass, albedo, specular, normals, roughness)");
        let pass = pass.ok_or_else(|| missing("pass"))?;
        let albedo = albedo.ok_or_else(|| missing("albedo"))?;
        let specular = specular.ok_or_else(|| missing("specular"))?;
        let normals = normals.ok_or_else(|| missing("normals"))?;
        let (rough_slot, in_alpha) = roughness.ok_or_else(|| missing("roughness"))?;
        let roughness = match (in_alpha, rough_slot == normals) {
            (true, true) => Roughness::Packed,
            (true, false) => {
                return Err(format!(
                    "roughness:{rough_slot}a: roughness in an alpha channel is taken only from the normals' slot ({normals}); a texture of its own is read in red"
                ));
            }
            (false, true) => return Err(format!("roughness:{rough_slot} is the normals' slot: write roughness:{rough_slot}a for its alpha")),
            (false, false) => Roughness::Slot(rough_slot),
        };
        let map = Map { pass, albedo, specular, normals, roughness, specular_motion };
        for (name, slot) in map.slots() {
            match map.pass.get(slot) {
                None => return Err(format!("{name}:{slot}: the pass has {} slots", map.pass.len())),
                Some(0) => return Err(format!("{name}:{slot}: that slot is bound with a null view")),
                Some(_) => {}
            }
        }
        Ok(map)
    }

    /// Each guide and its slot.
    fn slots(&self) -> Vec<(&'static str, usize)> {
        let mut slots = vec![("albedo", self.albedo), ("specular", self.specular), ("normals", self.normals)];
        if let Roughness::Slot(s) = self.roughness {
            slots.push(("roughness", s));
        }
        if let Some(s) = self.specular_motion {
            slots.push(("specmv", s));
        }
        slots
    }

    /// Each guide's slot, the Streamline buffer it is tagged as, and the format check it gets.
    fn guides(&self) -> Vec<(usize, u32, Check)> {
        let normals = match self.roughness {
            Roughness::Packed => (self.normals, abi::BUFFER_NORMAL_ROUGHNESS, Check::NormalRoughness),
            Roughness::Slot(_) => (self.normals, abi::BUFFER_NORMALS, Check::Normals),
        };
        let mut guides = vec![
            (self.albedo, abi::BUFFER_ALBEDO, Check::Albedo),
            (self.specular, abi::BUFFER_SPECULAR_ALBEDO, Check::Albedo),
            normals,
        ];
        if let Roughness::Slot(s) = self.roughness {
            guides.push((s, abi::BUFFER_ROUGHNESS, Check::Any));
        }
        if let Some(s) = self.specular_motion {
            guides.push((s, abi::BUFFER_SPECULAR_MOTION_VECTORS, Check::Motion));
        }
        guides
    }
}

/// `VICTORY_RR_GBUFFER`, parsed once (`None`: unset).
pub(crate) fn map() -> Option<&'static Result<Map, String>> {
    static MAP: OnceLock<Option<Result<Map, String>>> = OnceLock::new();
    MAP.get_or_init(|| {
        std::env::var("VICTORY_RR_GBUFFER").ok().filter(|v| !v.trim().is_empty()).map(|v| Map::parse(&v))
    })
    .as_ref()
}

/// What a guide's texture format must be (`ProgrammingGuideDLSS_RR.md`, 4.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Check {
    /// Linear colour: not sRGB, not typeless.
    Albedo,
    /// RGB16F or RGB32F (signed: a normal has negative parts).
    Normals,
    /// Normals with roughness in alpha: RGBA16F or RGBA32F.
    NormalRoughness,
    /// RG16F or RG32F, as the motion vectors.
    Motion,
    /// Anything a shader reads (not typeless).
    Any,
}

/// DXGI typeless formats: Streamline makes its views in the resource's own format.
fn typeless(format: u32) -> bool {
    matches!(format, 1 | 5 | 9 | 15 | 19 | 22 | 23 | 27 | 33 | 39 | 44 | 48 | 53 | 60 | 70 | 73 | 76 | 79 | 82 | 90 | 92 | 94 | 97)
}

fn srgb(format: u32) -> bool {
    matches!(format, 29 | 72 | 75 | 78 | 91 | 93 | 99)
}

/// Why `format` cannot be the guide `check` is for, if it cannot.
fn refuse(check: Check, format: u32) -> Option<String> {
    if typeless(format) {
        return Some(format!("its texture is typeless (format {format})"));
    }
    match check {
        Check::Albedo if srgb(format) => Some(format!("it is sRGB (format {format}); NVIDIA takes linear albedo only")),
        Check::Normals if !matches!(format, 2 | 6 | 10) => Some(format!(
            "it is format {format}, not RGB16F or RGB32F; turning other normal encodings into those needs a pass that is not built"
        )),
        Check::NormalRoughness if !matches!(format, 2 | 10) => Some(format!(
            "it is format {format}, not RGBA16F or RGBA32F with roughness in alpha; a conversion pass is not built"
        )),
        Check::Motion if !matches!(format, 16 | 34) => Some(format!("it is format {format}, not RG16F or RG32F")),
        _ => None,
    }
}

fn buffer_name(kind: u32) -> &'static str {
    match kind {
        abi::BUFFER_ALBEDO => "diffuse albedo",
        abi::BUFFER_SPECULAR_ALBEDO => "specular albedo",
        abi::BUFFER_NORMALS => "normals",
        abi::BUFFER_ROUGHNESS => "roughness",
        abi::BUFFER_NORMAL_ROUGHNESS => "normals with roughness",
        abi::BUFFER_SPECULAR_MOTION_VECTORS => "specular motion vectors",
        abi::BUFFER_DEPTH => "depth",
        abi::BUFFER_MOTION_VECTORS => "motion vectors",
        abi::BUFFER_SCALING_INPUT_COLOR => "colour",
        abi::BUFFER_SCALING_OUTPUT_COLOR => "output",
        abi::BUFFER_EXPOSURE => "exposure",
        abi::BUFFER_HUDLESS_COLOR => "colour without the interface",
        abi::BUFFER_BIAS_CURRENT_COLOR_HINT => "bias hint",
        _ => "another buffer",
    }
}

/// Ray Reconstruction's functions, once the device is set and the feature is supported.
struct Functions {
    optimal: abi::SlDlssdGetOptimalSettings,
    set_options: abi::SlDlssdSetOptions,
}

static FUNCTIONS: OnceLock<Functions> = OnceLock::new();
/// Supported by the driver and the card (`slIsFeatureSupported`).
static SUPPORTED: AtomicBool = AtomicBool::new(false);
/// Given up for the run: Streamline refused [`GIVE_UP_AFTER`] evaluations in a row.
static GIVEN_UP: AtomicBool = AtomicBool::new(false);
static FAILED_IN_A_ROW: AtomicU64 = AtomicU64::new(0);
const GIVE_UP_AFTER: u64 = 30;
/// Upscalings done by Ray Reconstruction, and by SR because it could not, in the whole run.
static USED: AtomicU64 = AtomicU64::new(0);
static FELL_BACK: AtomicU64 = AtomicU64::new(0);

/// Whether the feature is loaded (`load_and_init`): asked, with DLSS, and its files in `dir`.
/// Says why not.
pub(super) fn loads(dlss: bool, dir: &std::path::Path) -> bool {
    if !asked() {
        return false;
    }
    if !dlss {
        tracing::warn!("Ray Reconstruction (VICTORY_RR=1) stays off: it is a mode of DLSS, and DLSS is off (F1 > DLSS)");
        return false;
    }
    for file in FILES {
        let path = dir.join(file);
        if !path.is_file() {
            tracing::warn!(
                folder = %dir.display(),
                "Ray Reconstruction stays off: no {file} in NVIDIA's folder (VICTORY_STREAMLINE_DIR); scripts\\get-nvidia-sdks.ps1 -RayReconstruction fetches it from NVIDIA"
            );
            return false;
        }
        if let Err(why) = super::verify_signature(&path) {
            tracing::warn!(file = %path.display(), "Ray Reconstruction stays off: {why}");
            return false;
        }
    }
    match map() {
        None => tracing::warn!(
            "Ray Reconstruction is loaded, but VICTORY_RR_GBUFFER does not name the G-buffer: DLSS SR upscales until it does (VICTORY_RR_PROBE finds it)"
        ),
        Some(Err(why)) => tracing::warn!("Ray Reconstruction: VICTORY_RR_GBUFFER: {why}; DLSS SR upscales"),
        Some(Ok(map)) => tracing::info!(?map, "Ray Reconstruction: the G-buffer as VICTORY_RR_GBUFFER names it"),
    }
    true
}

/// After `slInit`: whether the driver supports the feature (logged with its requirements, and
/// the tags Streamline itself lists as required).
pub(super) fn check(sl: &Sl, supported: Result<(), Option<i32>>) {
    let ok = super::report("DLSS Ray Reconstruction", abi::FEATURE_DLSS_RR, supported, sl).is_ok();
    let mut requirements = super::unsafe_zeroed_requirements();
    // SAFETY: a structure to fill; the tag list it points at belongs to the plugin, which stays loaded.
    let code = unsafe { (sl.get_feature_requirements)(abi::FEATURE_DLSS_RR, &mut requirements) };
    if code == abi::RESULT_OK && !requirements.required_tags.is_null() {
        // SAFETY: `num_required_tags` entries, as the plugin filled them.
        let tags = unsafe { std::slice::from_raw_parts(requirements.required_tags, requirements.num_required_tags as usize) };
        let named: Vec<String> = tags.iter().map(|&t| format!("{t} {}", buffer_name(t))).collect();
        tracing::info!(required = ?named, "DLSS Ray Reconstruction: the tags Streamline says it requires");
    }
    SUPPORTED.store(ok, Release);
}

/// With the device set: the feature's functions (`slDLSSDGetOptimalSettings`, `slDLSSDSetOptions`).
pub(super) fn fetch(sl: &Sl, function: &dyn Fn(u32, &CStr) -> Option<*mut c_void>) {
    if !SUPPORTED.load(Acquire) {
        return;
    }
    let optimal = function(abi::FEATURE_DLSS_RR, c"slDLSSDGetOptimalSettings");
    let set_options = function(abi::FEATURE_DLSS_RR, c"slDLSSDSetOptions");
    super::log_version(sl, abi::FEATURE_DLSS_RR, "DLSS Ray Reconstruction");
    if let (Some(optimal), Some(set_options)) = (optimal, set_options) {
        // SAFETY: the functions of those names have the header's signatures (`sl_dlss_d.h`).
        let functions = unsafe {
            Functions {
                optimal: std::mem::transmute::<*mut c_void, abi::SlDlssdGetOptimalSettings>(optimal),
                set_options: std::mem::transmute::<*mut c_void, abi::SlDlssdSetOptions>(set_options),
            }
        };
        let _ = FUNCTIONS.set(functions);
        tracing::info!("DLSS Ray Reconstruction is ready: it takes the upscalings whose G-buffer guides are all found");
    } else {
        tracing::warn!("DLSS Ray Reconstruction stays off: Streamline gave not both of its functions");
    }
}

/// Ready to be tried on an upscaling.
pub(super) fn ready() -> bool {
    FUNCTIONS.get().is_some() && !GIVEN_UP.load(Relaxed)
}

/// The guides of one upscaling, as host textures in the states Streamline is told.
pub(super) struct Guides {
    textures: Vec<(ID3D12Resource, u32, u32)>,
    packed: bool,
    /// The title's textures, held until the upscaling is recorded ([`gather`]).
    _held: Vec<crate::resource::Held>,
}

/// How many frames old the last binding of the G-buffer pass may be.
const FRESH_FRAMES: u64 = 4;

/// The guides for an upscaling recorded into `host`, prepared as inputs; `None` (said by
/// [`fallback`]) when one is missing, so the upscaling goes to SR. `None` unsaid when Ray
/// Reconstruction is not ready.
pub(super) fn gather(host: &crate::host::HostList, camera: &plan::Camera) -> Option<Guides> {
    if !ready() {
        return None;
    }
    let map = match map() {
        None => return fallback("VICTORY_RR_GBUFFER does not name the G-buffer (albedo, specular albedo, normals, roughness are unknown); VICTORY_RR_PROBE finds it"),
        Some(Err(why)) => return fallback(&format!("VICTORY_RR_GBUFFER: {why}")),
        Some(Ok(map)) => map,
    };
    if camera.flags & plan::FFX_HIGH_DYNAMIC_RANGE == 0 {
        return fallback("the title's colour is not HDR, and Ray Reconstruction takes HDR colour only");
    }
    let now = crate::queue::presented() + 1;
    let Some(bound) = gbuffer::latest() else {
        return fallback(&format!("the G-buffer pass {} was not seen in this run", gbuffer::pass_key(&map.pass)));
    };
    if now.saturating_sub(bound.frame) > FRESH_FRAMES {
        // (Without the count of frames: it grows with every frame, and each would be said.)
        return fallback(&format!(
            "the G-buffer pass {} was not bound in the last {FRESH_FRAMES} frames",
            gbuffer::pass_key(&map.pass)
        ));
    }
    let mut textures = Vec::new();
    let mut held = Vec::new();
    for (slot, kind, check) in map.guides() {
        let name = buffer_name(kind);
        let Some(&resource) = bound.slots.get(slot) else {
            return fallback(&format!("{name}: slot {slot} is not in the bound pass"));
        };
        // The address is as old as the binding (up to `FRESH_FRAMES` frames, and a list
        // recorded on another thread may reach its upscaling before this frame's G-buffer
        // pass is bound): the title may have released the texture since, and its memory is
        // freed with the last reference. Pinned before anything reads it.
        let Some(pinned) = crate::resource::held_texture(resource) else {
            return fallback(&format!("{name}: the texture of slot {slot} is gone"));
        };
        let resource = pinned.get();
        held.push(pinned);
        if crate::external::prepare_input(host, resource).is_none() {
            return fallback(&format!("{name}: the texture of slot {slot} has no host copy"));
        }
        let wanted = plan::input_state(0xc);
        let Some((texture, legal)) = crate::external::host_texture(host, resource, wanted) else {
            return fallback(&format!("{name}: the texture of slot {slot} has no host copy"));
        };
        if legal != wanted {
            return fallback(&format!("{name}: the texture of slot {slot} cannot be read by a shader"));
        }
        // SAFETY: a live texture.
        let desc = unsafe { texture.GetDesc() };
        if let Some(why) = refuse(check, desc.Format.0 as u32) {
            return fallback(&format!("{name} (slot {slot}): {why}"));
        }
        if desc.Width < u64::from(camera.render[0]) || desc.Height < camera.render[1] {
            return fallback(&format!(
                "{name} (slot {slot}) is {}x{}, smaller than the {}x{} render",
                desc.Width, desc.Height, camera.render[0], camera.render[1]
            ));
        }
        textures.push((texture, legal, kind));
    }
    Some(Guides { textures, packed: map.roughness == Roughness::Packed, _held: held })
}

/// Says (once per change of reason) why this upscaling goes to SR; always `None`.
fn fallback(why: &str) -> Option<Guides> {
    FELL_BACK.fetch_add(1, Relaxed);
    static LAST: Mutex<String> = Mutex::new(String::new());
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if *last != why {
        tracing::warn!(
            used = USED.load(Relaxed),
            fell_back = FELL_BACK.load(Relaxed),
            "Ray Reconstruction: {why}; DLSS Super Resolution upscales this frame"
        );
        why.clone_into(&mut last);
    }
    None
}

/// An evaluation Streamline refused: SR takes the frame, and after [`GIVE_UP_AFTER`] in a row
/// Ray Reconstruction is off for the run.
pub(super) fn failed(why: &str) {
    let _ = fallback(&format!("Streamline refused it: {why}"));
    if FAILED_IN_A_ROW.fetch_add(1, Relaxed) + 1 >= GIVE_UP_AFTER && !GIVEN_UP.swap(true, Relaxed) {
        tracing::warn!("Ray Reconstruction: {GIVE_UP_AFTER} evaluations in a row refused; off for this run, DLSS SR upscales");
    }
}

/// Evaluations of Ray Reconstruction the driver's NGX refused ([`refused_by_ngx`]), in the run.
static NGX_REFUSED: AtomicU64 = AtomicU64::new(0);

/// Whether a line of Streamline's log is NGX refusing an evaluation of Ray Reconstruction:
/// sl.common says `[sl.dlss_d] NGX evaluate feature failed 0x...`, with the plugin it ran for
/// (`evaluateNGXFeature`, `commonEntry.cpp` of 2.14.16).
pub(super) fn refusal_is_ours(text: &str) -> bool {
    text.contains("NGX evaluate feature failed") && text.contains("[sl.dlss_d]")
}

/// NGX refused an evaluation of Ray Reconstruction (said in Streamline's log, from its log
/// thread: [`refusal_is_ours`]). `slEvaluateFeature` answered ok all the same (sl.dlss_d drops
/// NGX's answer, `dlss_dEntry.cpp`), so [`evaluate`] took the frame as done and [`failed`] never
/// counted it, while the output kept what it had. Counted here instead, apart from DLSS SR's
/// own refusals (`super::ngx_evaluate_failed`, which gives up DLSS and frame generation for the
/// run once nearly every evaluation fails: with these counted there, a Ray Reconstruction the
/// driver refuses took DLSS SR and frame generation down with it after 90 black frames). After
/// [`GIVE_UP_AFTER`] of them Ray Reconstruction is off for the run and DLSS SR upscales. Not in
/// a row: an evaluation NGX took is not said, and the log comes later than the frame.
pub(super) fn refused_by_ngx(text: &str) {
    let refused = NGX_REFUSED.fetch_add(1, Relaxed) + 1;
    if refused >= GIVE_UP_AFTER && !GIVEN_UP.swap(true, Relaxed) {
        tracing::warn!(
            refused,
            used = USED.load(Relaxed),
            last = text,
            "Ray Reconstruction: the driver (NGX) refused {GIVE_UP_AFTER} of its evaluations, which leaves the picture as it was; off for this run, DLSS SR upscales"
        );
    }
}

/// What DLSS RR answered for a mode and output: its render range (`[optimal, min, max]`).
static OPTIMAL: Mutex<Vec<(u32, [u32; 2], Option<[[u32; 2]; 3]>)>> = Mutex::new(Vec::new());

/// Ray Reconstruction recorded into `list` in place of SR: the options for `mode` (the one SR
/// picked for the render), then the evaluation of feature `kFeatureDLSS_RR` with SR's own tags
/// (`base`, the viewport first) and the guides. `Ok(true)` when the card's memory was past its
/// budget ([`super::evaluated`]).
#[allow(clippy::too_many_arguments)]
pub(super) fn evaluate(
    sl: &Sl,
    token: *mut abi::FrameToken,
    viewport: &abi::ViewportHandle,
    list: *mut c_void,
    mode: u32,
    camera: &plan::Camera,
    pre_exposure: f32,
    base: &[*const abi::BaseStructure],
    guides: &Guides,
) -> Result<bool, String> {
    let functions = FUNCTIONS.get().ok_or("Ray Reconstruction is not ready")?;
    let normal_roughness =
        if guides.packed { abi::DLSSD_NORMAL_ROUGHNESS_PACKED } else { abi::DLSSD_NORMAL_ROUGHNESS_UNPACKED };
    let mut options = abi::DlssdOptions::new(mode, camera.output, normal_roughness);
    options.pre_exposure = pre_exposure;
    let range = {
        let mut optimal = OPTIMAL.lock().unwrap_or_else(|e| e.into_inner());
        match optimal.iter().find(|(m, o, _)| *m == mode && *o == camera.output) {
            Some(&(_, _, range)) => range,
            None => {
                let mut settings = abi::DlssOptimalSettings {
                    base: abi::BaseStructure::new(abi::DLSSD_OPTIMAL_SETTINGS, 1),
                    ..Default::default()
                };
                // SAFETY: filled options and a structure of `DLSSDOptimalSettings`' layout to fill.
                let code = unsafe { (functions.optimal)(&options, &mut settings) };
                let range = (code == 0 && settings.optimal_render_width > 0).then_some([
                    [settings.optimal_render_width, settings.optimal_render_height],
                    [settings.render_width_min, settings.render_height_min],
                    [settings.render_width_max, settings.render_height_max],
                ]);
                tracing::info!(
                    mode = plan::sl_mode_name(mode),
                    output = ?camera.output,
                    result = abi::result_name(code),
                    ?range,
                    "DLSS Ray Reconstruction: slDLSSDGetOptimalSettings ([optimal, min, max])"
                );
                optimal.push((mode, camera.output, range));
                range
            }
        }
    };
    let render = camera.render;
    if let Some([_, min, max]) = range
        && !(min[0] <= render[0] && min[1] <= render[1] && render[0] <= max[0] && render[1] <= max[1])
    {
        return Err(format!("a {render:?} render is outside its range {min:?}..{max:?} for this mode"));
    }
    // SAFETY: filled options for our viewport.
    let code = unsafe { (functions.set_options)(viewport, &options) };
    if code != 0 {
        return Err(format!("slDLSSDSetOptions: {} ({code})", abi::result_name(code)));
    }
    let mut resources: Vec<abi::Resource> =
        guides.textures.iter().map(|(t, state, _)| abi::Resource::texture(t.as_raw(), *state)).collect();
    let mut tags: Vec<abi::ResourceTag> = resources
        .iter_mut()
        .zip(&guides.textures)
        .map(|(r, (_, _, kind))| abi::ResourceTag::new(r, *kind, abi::VALID_UNTIL_EVALUATE, abi::Extent::sized(render)))
        .collect();
    let mut inputs = base.to_vec();
    inputs.extend(tags.iter_mut().map(|t| std::ptr::from_ref(&t.base)));
    // SAFETY: an open command list; inputs (ours and the caller's) that live through the call.
    let code = unsafe { (sl.evaluate_feature)(abi::FEATURE_DLSS_RR, token, inputs.as_ptr(), inputs.len() as u32, list) };
    let over_budget = super::evaluated(code).ok_or_else(|| format!("slEvaluateFeature: {} ({code})", abi::result_name(code)))?;
    FAILED_IN_A_ROW.store(0, Relaxed);
    if USED.fetch_add(1, Relaxed) == 0 {
        let formats: Vec<(&str, i32)> = guides
            .textures
            .iter()
            // SAFETY: live textures.
            .map(|(t, _, kind)| (buffer_name(*kind), unsafe { t.GetDesc() }.Format.0))
            .collect();
        tracing::info!(
            mode = plan::sl_mode_name(mode),
            render = ?render,
            output = ?camera.output,
            packed_roughness = guides.packed,
            guides = ?formats,
            "DLSS Ray Reconstruction: first upscaling recorded in place of DLSS SR"
        );
    }
    Ok(over_budget)
}

/// The title's upscaler is gone: what Ray Reconstruction made for the viewport goes too.
pub(super) fn free(sl: &Sl, viewport: &abi::ViewportHandle) {
    if FUNCTIONS.get().is_none() {
        return;
    }
    // SAFETY: our viewport; nothing that names it is in flight (the caller waited).
    let code = unsafe { (sl.free_resources)(abi::FEATURE_DLSS_RR, viewport) };
    if code != 0 {
        tracing::debug!(code, "DLSS Ray Reconstruction: slFreeResources: {}", abi::result_name(code));
    }
    OPTIMAL.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_map_parses_with_packed_roughness() {
        let err = Map::parse("pass:28/24/10/_/87, albedo:0, specular:1").unwrap_err();
        assert!(err.contains("no normals"), "{err}");
        let map = Map::parse("pass:28/24/10/_/87,albedo:0,specular:4,normals:2,roughness:2a,specmv:1").unwrap();
        assert_eq!(map.pass, vec![28, 24, 10, 0, 87]);
        assert_eq!((map.albedo, map.specular, map.normals), (0, 4, 2));
        assert_eq!(map.roughness, Roughness::Packed);
        assert_eq!(map.specular_motion, Some(1));
        let kinds: Vec<u32> = map.guides().iter().map(|g| g.1).collect();
        assert_eq!(
            kinds,
            [abi::BUFFER_ALBEDO, abi::BUFFER_SPECULAR_ALBEDO, abi::BUFFER_NORMAL_ROUGHNESS, abi::BUFFER_SPECULAR_MOTION_VECTORS]
        );
    }

    #[test]
    fn roughness_of_its_own_is_tagged_apart_from_the_normals() {
        let map = Map::parse("PASS:10/10/28/41,Albedo:2,specular:1,normals:0,roughness:3").unwrap();
        assert_eq!(map.roughness, Roughness::Slot(3));
        let guides = map.guides();
        assert_eq!(guides[2], (0, abi::BUFFER_NORMALS, Check::Normals));
        assert_eq!(guides[3], (3, abi::BUFFER_ROUGHNESS, Check::Any));
    }

    #[test]
    fn maps_that_cannot_be_right_are_refused_with_the_reason() {
        let err = |s: &str| Map::parse(s).unwrap_err();
        assert!(err("pass:10/28,albedo:1,specular:1,normals:0,roughness:1a").contains("only from the normals' slot"));
        assert!(err("pass:10/28,albedo:1,specular:1,normals:0,roughness:0").contains("write roughness:0a"));
        assert!(err("pass:10/28,albedo:5,specular:1,normals:0,roughness:0a").contains("the pass has 2 slots"));
        assert!(err("pass:10/_,albedo:1,specular:1,normals:0,roughness:0a").contains("null view"));
        assert!(err("pass:10/x,albedo:1").contains("not a format number"));
        assert!(err("albedo:1,specular:1,normals:0,roughness:0a").contains("no pass"));
        assert!(err("pass:10,colour:0").contains("unknown key"));
        assert!(err("pass").contains("not key:value"));
    }

    #[test]
    fn formats_are_checked_as_nvidias_guide_asks() {
        // RGBA8 linear albedo is fine, its sRGB twin and its typeless parent are not.
        assert_eq!(refuse(Check::Albedo, 28), None);
        assert!(refuse(Check::Albedo, 29).unwrap().contains("sRGB"));
        assert!(refuse(Check::Albedo, 27).unwrap().contains("typeless"));
        // Normals: RGBA16F and RGB32F; 10:10:10:2 and RGBA8 SNORM need a conversion.
        assert_eq!(refuse(Check::Normals, 10), None);
        assert_eq!(refuse(Check::Normals, 6), None);
        assert!(refuse(Check::Normals, 24).unwrap().contains("not built"));
        assert!(refuse(Check::Normals, 31).unwrap().contains("not built"));
        // Packed roughness needs an alpha: RGB32F has none.
        assert!(refuse(Check::NormalRoughness, 6).is_some());
        assert_eq!(refuse(Check::NormalRoughness, 10), None);
        assert_eq!(refuse(Check::Motion, 34), None);
        assert!(refuse(Check::Motion, 10).is_some());
        assert_eq!(refuse(Check::Any, 61), None);
    }

    /// sl.common names the plugin an evaluation ran for (`[%s] NGX evaluate feature failed 0x%x`):
    /// Ray Reconstruction's refusals are told from DLSS SR's, which give up DLSS for the run.
    #[test]
    fn ngx_refusals_of_ray_reconstruction_are_told_from_dlss_srs() {
        assert!(refusal_is_ours("[12-01-02][streamline][error]commonEntry.cpp:792[evaluateNGXFeature] [sl.dlss_d] NGX evaluate feature failed 0xbad00005"));
        assert!(!refusal_is_ours("[12-01-02][streamline][error]commonEntry.cpp:792[evaluateNGXFeature] [sl.dlss] NGX evaluate feature failed 0xbad00005"));
        assert!(!refusal_is_ours("[sl.dlss_g] NGX evaluate feature failed 0xbad00005"));
        assert!(!refusal_is_ours("[sl.dlss_d] Missing DLSSDContext inputs"));
    }

    #[test]
    fn nvidias_two_files_and_the_buffer_names() {
        assert_eq!(FILES, ["sl.dlss_d.dll", "nvngx_dlssd.dll"]);
        assert_eq!(buffer_name(abi::BUFFER_NORMAL_ROUGHNESS), "normals with roughness");
    }
}
