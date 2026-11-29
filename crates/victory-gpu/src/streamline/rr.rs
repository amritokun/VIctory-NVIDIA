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
//! that pass holds what is not known from the layer: nothing names them (the SR tags come from
//! the FidelityFX call). The map ([`Map`]) names the pass by its render targets' formats in slot
//! order, then the slot and encoding of each guide: `VICTORY_RR_GBUFFER`, else [`BUILT_IN`], GTA
//! VI's, read from the title's own G-buffer and lighting shaders. [`gbuffer`] watches the title's
//! `OMSetRenderTargets` for that pass at the render size, and `VICTORY_RR_PROBE=<n>` (also
//! [`gbuffer`]) writes out every pass of `n` frames to find it.
//!
//! A G-buffer that keeps a guide otherwise than NVIDIA takes it (GTA VI's: albedo through an sRGB
//! view, 24-bit octahedral normals, gloss, an encoded F0 and no specular albedo) gets its guides
//! made by a pass of ours just before the upscaling ([`convert`]); one that keeps them as NVIDIA
//! takes them is tagged as it is.
//!
//! Ray Reconstruction runs only when every guide it needs is there, of a format NVIDIA's guide
//! allows, at least as large as the render, in a state a shader reads, and the colour is HDR
//! (the guide: "must be HDR pipeline"). Otherwise the frame is upscaled by DLSS SR as before,
//! and the log says once per change which input is missing and why ([`fallback`]): the switch
//! never looks on while SR does the work. NVIDIA's note "when DLSS-RR is switched on, it
//! completely overrides DLSS (Super Resolution)" is why the two are never evaluated together:
//! a frame is one or the other ([`super::record_guided`]).
//!
//! Not checked: that the G-buffer still holds the frame's values when the upscaling runs. With
//! render targets sharing memory as on the console (F1 > ALIAS TARGETS) a later pass may have
//! written over it; the end-of-frame pictures of 2026-11-29 showed it intact.
//! Not measured in the game that Ray Reconstruction takes the frames: the starts in which this
//! was written did not run the title (2026-11-29).

mod convert;
pub(crate) mod gbuffer;

use std::ffi::{CStr, c_void};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering::*};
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

/// Where roughness is: the normals' alpha, the red channel of a texture of its own, or gloss
/// (smoothness) in a red channel, roughness being one minus it (`roughness:<n>gloss`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Roughness {
    Packed,
    Slot(usize),
    Gloss(usize),
}

/// How the normals' slot holds the normal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Normals {
    /// As NVIDIA takes them: RGB16F or RGB32F (RGBA16F with roughness in alpha).
    Plain,
    /// `normals:<n>oct24`: an octahedral normal of two 12-bit numbers in the green, blue and
    /// alpha bytes of an 8-bit target, read as one 24-bit number `g | b << 8 | a << 16` whose
    /// upper 12 bits are x and lower 12 bits y, each `q / 2047.5 - 1` ([`convert`]). The red
    /// channel is free for something else (GTA VI keeps gloss there).
    Oct24,
}

/// What the specular slot holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Specular {
    /// Specular albedo as NVIDIA takes it (the guide's 4.2.1, already integrated).
    Albedo,
    /// `specular:<n>f0`: the reflectance at normal incidence (F0), linear; the pass makes the
    /// specular albedo of it ([`convert`]).
    F0,
    /// `specular:<n>f0sq`: F0 kept as `x` with `F0 = 1 - (1 - x²)² = x²(2 - x²)`, which spends
    /// the 8 bits where dielectrics are (F0 0.04 is stored as 0.14).
    F0Squared,
}

/// `VICTORY_RR_GBUFFER`: the G-buffer pass and its guides, as
/// `pass:<f0>/<f1>/...,albedo:<slot>,specular:<slot>[f0|f0sq],normals:<slot>[oct24],roughness:<slot>[a|gloss][,specmv:<slot>]`.
/// The formats are the DXGI numbers of the pass's render target views in slot order (`_` for a
/// slot bound with a null view), exactly as `VICTORY_RR_PROBE` prints them; `roughness:<n>a`
/// (the normals' slot) is roughness in the normals' alpha, `roughness:<n>gloss` one minus the
/// red channel. Unset: [`BUILT_IN`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Map {
    pub pass: Vec<u32>,
    pub albedo: usize,
    pub specular: usize,
    pub specular_kind: Specular,
    pub normals: usize,
    pub normals_kind: Normals,
    pub roughness: Roughness,
    pub specular_motion: Option<usize>,
}

/// The G-buffer of GTA VI's Xbox Series build (`game_scarlett_master.exe` of 2026-11), read from
/// the title's own shaders, not guessed from pictures (2026-11-29; the shaders themselves stay
/// outside the repository). The pass is the one `VICTORY_RR_PROBE` found first in the frame at
/// the render size (1706x960 for 2560x1440), six targets with depth f19:
///
/// - slot 0, an sRGB view (f29) of a typeless f27 texture: diffuse albedo. The G-buffer pixel
///   shaders (`PS_DeferredTextured`, `PS_Cable_Deferred`, `PS_DeferredPedTexturedNC`) export
///   base colour times one minus metalness (read in full in the cable's export); the sRGB view
///   makes it linear when read.
/// - slot 1, f28: red is gloss with the shaders' specular anti-aliasing in it; green, blue and
///   alpha the world-space normal, octahedral, 12+12 bits (the export packs
///   `x * 2047.5 + 2047.5` and `y` the same way into 24 bits). The tiled lighting
///   (`TL_PS_PBR_MATERIAL_*`, every variant read) unpacks those 24 bits with `& 0xfff` and
///   `bfe 12, 12`, scales by `1 / 2047.5`, unfolds the octahedron and takes `1 - red` as the
///   roughness. The normal is world space: the same lighting builds the world position from
///   depth with three affine rays and compares its height with a water level, and the normal is
///   used with it unchanged; NVIDIA takes world or view space (guide 4.1.3).
/// - slot 2, f28: F0, encoded `x = sqrt(1 - sqrt(1 - F0))` per channel (the export:
///   `F0 = lerp(0.04 * k, base, metal)`, then the root twice); the lighting reads
///   `x² (2 - x²)`. A dielectric's 0.04 is stored as 0.14, the 0.13 to 0.14 the pictures showed.
/// - slot 3, f28: material parameters per shader (the cable writes 0.5 plus dither, its dither,
///   1, 1); not a guide.
/// - slot 4, RG16F: the title's own motion vectors (the export is current minus previous
///   screen position plus the jitter; TAA's `CS_Disocclusion` and `CS_ReconstructSurfaces`
///   read it). Camera and object motion, not the specular motion vectors of `specmv`.
/// - slot 5, f28: written by some shaders only (nearly black); not a guide.
///
/// shortcut: two passes of fewer targets on the same textures (`pass:29/28/34`: impostor trees
/// `PS_Octa`, `PS_PropFoliageDeferredTo_GBuffer`) write slot 1 with an 8-bit octahedral normal
/// in red and green instead. The lighting reads every pixel as 24 bits, so either their
/// pixels are told apart elsewhere (stencil) or they come out wrong there too; here they come
/// out as the 24-bit reading says. Measured on the target pictures of 2026-11-29 (frame 9446,
/// every other texel, red, green and blue only): of 90,155 written texels the 27,266 with
/// vegetation's F0 (24 of 255) hold a 12-bit y that is an 8-bit number widened (times 4095/255,
/// its top four bits again as the low four) in 99.9%, against 9.6% of the 50,800 with F0 36
/// (6% by chance): 8-bit normals, but in the same 24-bit packing, which this reading takes
/// rightly. Only 44 texels had a normal without albedo and F0 (written by a pass without those
/// slots). A frame with impostors in view, and the alpha byte, are not measured yet.
///
/// A texel nothing wrote (the sky) is zero in every slot and gets NVIDIA's values for it
/// ([`convert`]).
pub(crate) const BUILT_IN: &str = "pass:29/28/28/28/34/28,albedo:0,specular:2f0sq,normals:1oct24,roughness:1gloss";

/// A slot number and what follows it (`2f0sq`: 2, `f0sq`).
fn slot_and_suffix(key: &str, value: &str) -> Result<(usize, String), String> {
    let digits = value.chars().take_while(char::is_ascii_digit).count();
    let slot = value[..digits].parse::<usize>().map_err(|_| format!("{key}: `{value}` is not a slot number"))?;
    Ok((slot, value[digits..].trim().to_ascii_lowercase()))
}

impl Map {
    pub(crate) fn parse(spec: &str) -> Result<Map, String> {
        let mut pass = None;
        let (mut albedo, mut specular, mut normals, mut roughness, mut specular_motion) = (None, None, None, None, None);
        for part in spec.split(',').map(str::trim).filter(|p| !p.is_empty()) {
            let (key, value) = part.split_once(':').ok_or_else(|| format!("`{part}` is not key:value"))?;
            let (key, value) = (key.trim().to_ascii_lowercase(), value.trim());
            let plain = |v: &str| match slot_and_suffix(&key, v)? {
                (n, s) if s.is_empty() => Ok(n),
                (_, s) => Err(format!("{key}: `{s}` after the slot means nothing here")),
            };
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
                "albedo" => albedo = Some(plain(value)?),
                "specular" => {
                    let (n, s) = slot_and_suffix(&key, value)?;
                    let kind = match s.as_str() {
                        "" => Specular::Albedo,
                        "f0" => Specular::F0,
                        "f0sq" => Specular::F0Squared,
                        _ => return Err(format!("specular: `{s}` is not f0 or f0sq")),
                    };
                    specular = Some((n, kind));
                }
                "normals" => {
                    let (n, s) = slot_and_suffix(&key, value)?;
                    let kind = match s.as_str() {
                        "" => Normals::Plain,
                        "oct24" => Normals::Oct24,
                        _ => return Err(format!("normals: `{s}` is not oct24")),
                    };
                    normals = Some((n, kind));
                }
                "roughness" => {
                    let (n, s) = slot_and_suffix(&key, value)?;
                    if !matches!(s.as_str(), "" | "a" | "gloss") {
                        return Err(format!("roughness: `{s}` is not a or gloss"));
                    }
                    roughness = Some((n, s));
                }
                "specmv" => specular_motion = Some(plain(value)?),
                _ => return Err(format!("unknown key `{key}` (pass, albedo, specular, normals, roughness, specmv)")),
            }
        }
        let missing = |name: &str| format!("no {name} (needs pass, albedo, specular, normals, roughness)");
        let pass = pass.ok_or_else(|| missing("pass"))?;
        let albedo = albedo.ok_or_else(|| missing("albedo"))?;
        let (specular, specular_kind) = specular.ok_or_else(|| missing("specular"))?;
        let (normals, normals_kind) = normals.ok_or_else(|| missing("normals"))?;
        let (rough_slot, how) = roughness.ok_or_else(|| missing("roughness"))?;
        let red_free = normals_kind == Normals::Oct24;
        let roughness = match (how.as_str(), rough_slot == normals) {
            ("a", true) if red_free => {
                return Err(format!("roughness:{rough_slot}a: with normals:{normals}oct24 the alpha holds part of the normal"));
            }
            ("a", true) => Roughness::Packed,
            ("a", false) => {
                return Err(format!(
                    "roughness:{rough_slot}a: roughness in an alpha channel is taken only from the normals' slot ({normals}); a texture of its own is read in red"
                ));
            }
            (_, true) if !red_free => {
                return Err(format!("roughness:{rough_slot} is the normals' slot: write roughness:{rough_slot}a for its alpha"));
            }
            ("gloss", _) => Roughness::Gloss(rough_slot),
            _ => Roughness::Slot(rough_slot),
        };
        let map = Map { pass, albedo, specular, specular_kind, normals, normals_kind, roughness, specular_motion };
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
        if let Roughness::Slot(s) | Roughness::Gloss(s) = self.roughness {
            slots.push(("roughness", s));
        }
        if let Some(s) = self.specular_motion {
            slots.push(("specmv", s));
        }
        slots
    }

    /// The slot roughness is read from.
    fn roughness_slot(&self) -> usize {
        match self.roughness {
            Roughness::Packed => self.normals,
            Roughness::Slot(s) | Roughness::Gloss(s) => s,
        }
    }

    /// Whether the guides are made by [`convert`]'s pass: some guide is not as NVIDIA takes it
    /// (an encoding, gloss, F0 in place of specular albedo, an sRGB albedo, roughness in the red
    /// channel of the normals' slot). Otherwise the title's textures are tagged as they are.
    pub(crate) fn converts(&self) -> bool {
        self.normals_kind != Normals::Plain
            || self.specular_kind != Specular::Albedo
            || matches!(self.roughness, Roughness::Gloss(_))
            || self.roughness_slot() == self.normals && self.roughness != Roughness::Packed
            || self.pass.get(self.albedo).is_some_and(|&f| srgb(f))
    }

    /// Why [`convert`]'s pass cannot read the normals from a slot it reads as `format`, if it
    /// cannot: normals kept as NVIDIA takes them (`normals:<n>` without an encoding) are read
    /// as they are, and only the float formats hold a signed normal. The same check the slot
    /// gets when it is tagged as it is ([`refuse`]); a map that goes through the pass for
    /// another reason (an sRGB albedo, F0) skipped it, and 8-bit or 10:10:10:2 normals came out
    /// as their unsigned bytes.
    fn plain_normals_refused(&self, format: u32) -> Option<String> {
        if self.normals_kind != Normals::Plain {
            return None;
        }
        let check = if self.roughness == Roughness::Packed { Check::NormalRoughness } else { Check::Normals };
        refuse(check, format)
    }

    /// Each guide's slot, the Streamline buffer it is tagged as, and the format check it gets
    /// (the title's textures tagged as they are, when nothing [`converts`](Map::converts)).
    fn guides(&self) -> Vec<(usize, u32, Check)> {
        let normals = match self.roughness {
            Roughness::Packed => (self.normals, abi::BUFFER_NORMAL_ROUGHNESS, Check::NormalRoughness),
            _ => (self.normals, abi::BUFFER_NORMALS, Check::Normals),
        };
        let mut guides = vec![
            (self.albedo, abi::BUFFER_ALBEDO, Check::Albedo),
            (self.specular, abi::BUFFER_SPECULAR_ALBEDO, Check::Albedo),
            normals,
        ];
        if let Roughness::Slot(s) | Roughness::Gloss(s) = self.roughness {
            guides.push((s, abi::BUFFER_ROUGHNESS, Check::Any));
        }
        if let Some(s) = self.specular_motion {
            guides.push((s, abi::BUFFER_SPECULAR_MOTION_VECTORS, Check::Motion));
        }
        guides
    }
}

/// The G-buffer map, parsed once: `VICTORY_RR_GBUFFER`, else [`BUILT_IN`]; `None` for
/// `VICTORY_RR_GBUFFER=none` (Ray Reconstruction then never finds its guides).
pub(crate) fn map() -> Option<&'static Result<Map, String>> {
    static MAP: OnceLock<Option<Result<Map, String>>> = OnceLock::new();
    MAP.get_or_init(|| match std::env::var("VICTORY_RR_GBUFFER").ok().map(|v| v.trim().to_owned()) {
        Some(v) if v.eq_ignore_ascii_case("none") => None,
        Some(v) if !v.is_empty() => Some(Map::parse(&v)),
        _ => Some(Map::parse(BUILT_IN)),
    })
    .as_ref()
}

/// Whether the map is the built-in one (for the log).
fn built_in() -> bool {
    std::env::var("VICTORY_RR_GBUFFER").map_or(true, |v| v.trim().is_empty())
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

/// Which upscaler took the last upscaling: 0 none yet, 1 DLSS SR, 2 Ray Reconstruction.
static LAST_TAKEN: AtomicU8 = AtomicU8::new(0);
/// Changes between the two in the run, for the log.
static SWITCHES: AtomicU64 = AtomicU64::new(0);

fn taken_code(by_rr: bool) -> u8 {
    if by_rr { 2 } else { 1 }
}

/// Whether an upscaling by Ray Reconstruction (`by_rr`) or SR follows one by the other: its
/// history is then of another time, and the frame's constants say to start anew (Fable's review
/// of 2026-11-29: a frame going back to SR after minutes of Ray Reconstruction blended the
/// first frames with what SR had seen when it last ran).
pub(super) fn switching(by_rr: bool) -> bool {
    let last = LAST_TAKEN.load(Relaxed);
    last != 0 && last != taken_code(by_rr)
}

/// The upscaling was recorded by Ray Reconstruction (`by_rr`) or SR.
pub(super) fn took(by_rr: bool) {
    let before = LAST_TAKEN.swap(taken_code(by_rr), Relaxed);
    if before != 0 && before != taken_code(by_rr) {
        let switches = SWITCHES.fetch_add(1, Relaxed) + 1;
        // Every change up to 20, then every 100th: a G-buffer seen only in some frames flips often.
        if switches <= 20 || switches.is_multiple_of(100) {
            tracing::info!(
                switches,
                to = if by_rr { "Ray Reconstruction" } else { "DLSS SR" },
                "DLSS: the upscaler changed; its history starts anew (reset in this frame's constants)"
            );
        }
    }
}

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
            "Ray Reconstruction is loaded, but VICTORY_RR_GBUFFER=none names no G-buffer: DLSS SR upscales (VICTORY_RR_PROBE finds it)"
        ),
        Some(Err(why)) => tracing::warn!("Ray Reconstruction: VICTORY_RR_GBUFFER: {why}; DLSS SR upscales"),
        Some(Ok(map)) => tracing::info!(
            ?map,
            built_in = built_in(),
            converted = map.converts(),
            "Ray Reconstruction: the G-buffer (VICTORY_RR_GBUFFER, else the built-in map of GTA VI's Xbox build); converted: a pass of ours makes the guides of it"
        ),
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
    /// [`convert`]'s pass was recorded into the list: the title's state is set again after
    /// the upscaling even when nothing else is recorded ([`Guides::recorded_work`]).
    converted: bool,
    /// The title's textures, held until the upscaling is recorded ([`gather`]).
    _held: Vec<crate::resource::Held>,
}

impl Guides {
    /// Whether gathering recorded work of its own into the list (the conversion pass: it sets
    /// its own pipeline, root signature and descriptor heap).
    pub(super) fn recorded_work(&self) -> bool {
        self.converted
    }
}

/// How many frames old the last binding of the G-buffer pass may be.
const FRESH_FRAMES: u64 = 4;

/// A title texture of the bound G-buffer pass, pinned and prepared as a shader's input in
/// `host`: the host texture and the state it is in. `Err`: why not.
fn prepared(
    host: &crate::host::HostList,
    bound: &gbuffer::Bound,
    slot: usize,
    name: &str,
    held: &mut Vec<crate::resource::Held>,
    render: [u32; 2],
) -> Result<(ID3D12Resource, u32), String> {
    let Some(&resource) = bound.slots.get(slot) else {
        return Err(format!("{name}: slot {slot} is not in the bound pass"));
    };
    // The address is as old as the binding (up to `FRESH_FRAMES` frames, and a list
    // recorded on another thread may reach its upscaling before this frame's G-buffer
    // pass is bound): the title may have released the texture since, and its memory is
    // freed with the last reference. Pinned before anything reads it.
    let Some(pinned) = crate::resource::held_texture(resource) else {
        return Err(format!("{name}: the texture of slot {slot} is gone"));
    };
    let resource = pinned.get();
    held.push(pinned);
    if crate::external::prepare_input(host, resource).is_none() {
        return Err(format!("{name}: the texture of slot {slot} has no host copy"));
    }
    let wanted = plan::input_state(0xc);
    let Some((texture, legal)) = crate::external::host_texture(host, resource, wanted) else {
        return Err(format!("{name}: the texture of slot {slot} has no host copy"));
    };
    if legal != wanted {
        return Err(format!("{name}: the texture of slot {slot} cannot be read by a shader"));
    }
    // SAFETY: a live texture.
    let desc = unsafe { texture.GetDesc() };
    if desc.Width < u64::from(render[0]) || desc.Height < render[1] {
        return Err(format!(
            "{name} (slot {slot}) is {}x{}, smaller than the {}x{} render",
            desc.Width, desc.Height, render[0], render[1]
        ));
    }
    Ok((texture, legal))
}

/// The guides for an upscaling recorded into `host`, prepared as inputs; `None` (said by
/// [`fallback`]) when one is missing, so the upscaling goes to SR. `None` unsaid when Ray
/// Reconstruction is not ready.
pub(super) fn gather(host: &crate::host::HostList, camera: &plan::Camera) -> Option<Guides> {
    if !ready() {
        return None;
    }
    let map = match map() {
        None => return fallback("VICTORY_RR_GBUFFER=none names no G-buffer (albedo, specular albedo, normals, roughness are unknown); VICTORY_RR_PROBE finds it"),
        Some(Err(why)) => return fallback(&format!("VICTORY_RR_GBUFFER: {why}")),
        Some(Ok(map)) => map,
    };
    if camera.flags & plan::FFX_HIGH_DYNAMIC_RANGE == 0 {
        return fallback("the title's colour is not HDR, and Ray Reconstruction takes HDR colour only");
    }
    let now = crate::queue::presented() + 1;
    let Some(bound) = gbuffer::latest() else {
        return fallback(&format!(
            "the G-buffer pass {} was not seen at the render size with its depth in this run",
            gbuffer::pass_key(&map.pass)
        ));
    };
    if now.saturating_sub(bound.frame) > FRESH_FRAMES {
        // (Without the count of frames: it grows with every frame, and each would be said.)
        return fallback(&format!(
            "the G-buffer pass {} was not bound in the last {FRESH_FRAMES} frames",
            gbuffer::pass_key(&map.pass)
        ));
    }
    if bound.size != camera.render {
        return fallback(&format!(
            "the G-buffer pass last bound is {}x{}, not the {}x{} render",
            bound.size[0], bound.size[1], camera.render[0], camera.render[1]
        ));
    }
    let mut held = Vec::new();
    if map.converts() {
        // Each slot prepared once (GTA VI's normals and roughness share one).
        let mut done: Vec<(usize, ID3D12Resource)> = Vec::new();
        let mut input = |slot: usize, name: &str| -> Result<convert::Input, String> {
            let texture = match done.iter().find(|d| d.0 == slot) {
                Some((_, texture)) => texture.clone(),
                None => {
                    let (texture, _) = prepared(host, &bound, slot, name, &mut held, camera.render)?;
                    done.push((slot, texture.clone()));
                    texture
                }
            };
            Ok(convert::Input { texture, view_format: map.pass[slot] })
        };
        let inputs = (|| -> Result<_, String> {
            Ok([
                input(map.albedo, "diffuse albedo")?,
                input(map.normals, "normals")?,
                input(map.roughness_slot(), "roughness")?,
                input(map.specular, "specular")?,
            ])
        })();
        let inputs = match inputs {
            Ok(inputs) => inputs,
            Err(why) => return fallback(&why),
        };
        if let Some(why) = map.plain_normals_refused(convert::view_format(&inputs[1]).0 as u32) {
            return fallback(&format!("normals (slot {}): {why}", map.normals));
        }
        // Specular motion vectors are tagged as the title has them, beside what the pass makes;
        // prepared before the pass is recorded, so that nothing is refused after it.
        let mut specular_motion = None;
        if let Some(slot) = map.specular_motion {
            let name = buffer_name(abi::BUFFER_SPECULAR_MOTION_VECTORS);
            let (texture, legal) = match prepared(host, &bound, slot, name, &mut held, camera.render) {
                Ok(prepared) => prepared,
                Err(why) => return fallback(&why),
            };
            // SAFETY: a live texture.
            let desc = unsafe { texture.GetDesc() };
            if let Some(why) = refuse(Check::Motion, desc.Format.0 as u32) {
                return fallback(&format!("{name} (slot {slot}): {why}"));
            }
            specular_motion = Some((texture, legal, abi::BUFFER_SPECULAR_MOTION_VECTORS));
        }
        let made = match convert::record(host, camera.render, convert::Kinds::of(map), &inputs) {
            Ok(made) => made,
            Err(why) => return fallback(&format!("the conversion pass: {why}")),
        };
        let kinds = [abi::BUFFER_ALBEDO, abi::BUFFER_SPECULAR_ALBEDO, abi::BUFFER_NORMAL_ROUGHNESS];
        let mut textures: Vec<_> = made.into_iter().zip(kinds).map(|(t, kind)| (t, convert::STATE, kind)).collect();
        textures.extend(specular_motion);
        return Some(Guides { textures, packed: true, converted: true, _held: held });
    }
    let mut textures = Vec::new();
    for (slot, kind, check) in map.guides() {
        let name = buffer_name(kind);
        let (texture, legal) = match prepared(host, &bound, slot, name, &mut held, camera.render) {
            Ok(prepared) => prepared,
            Err(why) => return fallback(&why),
        };
        // SAFETY: a live texture.
        let desc = unsafe { texture.GetDesc() };
        if let Some(why) = refuse(check, desc.Format.0 as u32) {
            return fallback(&format!("{name} (slot {slot}): {why}"));
        }
        textures.push((texture, legal, kind));
    }
    Some(Guides { textures, packed: map.roughness == Roughness::Packed, converted: false, _held: held })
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

/// Ray Reconstruction's options for an upscaling it is meant to take: those for `mode` (the one
/// SR picked for the render) are set, and what it refuses without an evaluation is refused here
/// (a render outside its range for the mode, options Streamline does not take).
///
/// Before the frame's constants are set, because they say whether the upscaler that takes the
/// frame starts anew ([`switching`]), and Streamline takes constants once a frame: other ones for
/// the same frame are answered "duplicated constants" (`super::constants_set_again`). A refusal
/// known here leaves the frame to SR with constants set once, for SR.
pub(super) fn prepare(
    viewport: &abi::ViewportHandle,
    mode: u32,
    camera: &plan::Camera,
    pre_exposure: f32,
    guides: &Guides,
) -> Result<(), String> {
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
    Ok(())
}

/// Ray Reconstruction recorded into `list` in place of SR, after [`prepare`] set its options
/// and the frame's constants are set: the evaluation of feature `kFeatureDLSS_RR` with SR's own
/// tags (`base`, the viewport first) and the guides. `Ok(true)` when the card's memory was past
/// its budget ([`super::evaluated`]).
pub(super) fn evaluate(
    sl: &Sl,
    token: *mut abi::FrameToken,
    list: *mut c_void,
    mode: u32,
    camera: &plan::Camera,
    base: &[*const abi::BaseStructure],
    guides: &Guides,
) -> Result<bool, String> {
    let render = camera.render;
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

    /// The built-in map is GTA VI's G-buffer, encodings and all, and it needs the pass.
    #[test]
    fn the_built_in_map_names_gta_vis_g_buffer() {
        let map = Map::parse(BUILT_IN).unwrap();
        assert_eq!(map.pass, vec![29, 28, 28, 28, 34, 28]);
        assert_eq!((map.albedo, map.specular, map.normals), (0, 2, 1));
        assert_eq!((map.normals_kind, map.specular_kind, map.roughness), (Normals::Oct24, Specular::F0Squared, Roughness::Gloss(1)));
        assert_eq!(map.specular_motion, None);
        assert!(map.converts());
        assert_eq!(map.roughness_slot(), 1);
    }

    #[test]
    fn encodings_parse_and_what_cannot_be_is_refused() {
        let map = Map::parse("pass:28/10/28,albedo:0,specular:2f0,normals:1,roughness:1a").unwrap();
        assert_eq!((map.specular_kind, map.roughness), (Specular::F0, Roughness::Packed));
        assert!(map.converts(), "F0 needs the pass");
        // As NVIDIA takes them: tagged as they are.
        let plain = Map::parse("pass:28/10/28,albedo:0,specular:2,normals:1,roughness:1a").unwrap();
        assert!(!plain.converts());
        // An sRGB albedo needs the pass even when nothing else does.
        assert!(Map::parse("pass:29/10/28,albedo:0,specular:2,normals:1,roughness:1a").unwrap().converts());
        // Red of the normals' slot is free only with oct24.
        assert_eq!(Map::parse("pass:28/28,albedo:0,specular:0,normals:1oct24,roughness:1").unwrap().roughness, Roughness::Slot(1));
        let err = |s: &str| Map::parse(s).unwrap_err();
        assert!(err("pass:28/28,albedo:0,specular:0,normals:1oct24,roughness:1a").contains("alpha holds part of the normal"));
        assert!(err("pass:28/10,albedo:0,specular:0,normals:1,roughness:1gloss").contains("write roughness:1a"));
        assert!(err("pass:28/28,albedo:0,specular:0x,normals:1,roughness:1a").contains("not f0 or f0sq"));
        assert!(err("pass:28/28,albedo:0,specular:0,normals:1oct12,roughness:1a").contains("not oct24"));
        assert!(err("pass:28/28,albedo:0,specular:0,normals:1,roughness:1b").contains("not a or gloss"));
        assert!(err("pass:28/28,albedo:0srgb,specular:0,normals:1,roughness:1a").contains("means nothing here"));
    }

    /// Normals kept plain that go through the pass for another reason (an sRGB albedo) get the
    /// format check tagged ones get; encoded normals are the pass's to decode.
    #[test]
    fn plain_normals_through_the_pass_are_checked_like_tagged_ones() {
        let map = Map::parse("pass:29/24/28,albedo:0,specular:2,normals:1,roughness:2").unwrap();
        assert!(map.converts());
        assert!(map.plain_normals_refused(24).unwrap().contains("not RGB16F or RGB32F"));
        assert_eq!(map.plain_normals_refused(10), None);
        let packed = Map::parse("pass:29/10/28,albedo:0,specular:2,normals:1,roughness:1a").unwrap();
        assert_eq!(packed.plain_normals_refused(10), None);
        assert!(packed.plain_normals_refused(6).is_some(), "RGB32F has no alpha for the roughness");
        assert_eq!(Map::parse(BUILT_IN).unwrap().plain_normals_refused(28), None);
    }

    /// Fable's review: going between Ray Reconstruction and SR starts the history anew, once.
    #[test]
    fn a_change_of_upscaler_is_a_reset_once() {
        LAST_TAKEN.store(0, Relaxed);
        assert!(!switching(true) && !switching(false), "nothing before the first");
        took(false);
        assert!(!switching(false));
        assert!(switching(true));
        took(true);
        assert!(!switching(true));
        assert!(switching(false));
        LAST_TAKEN.store(0, Relaxed);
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
