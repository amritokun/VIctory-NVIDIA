//! A non-stock SDR display for the supported Series X retail image (the game,
//! 1.0.2.1): the title presents at 3840x2160 on Series X, its scene drawn at
//! a smaller size and scaled up by its own temporal pass. With a native
//! output (the resolution chosen in the game's own Settings rows, else
//! `VICTORY_NATIVE_1440P=1` for [`size`]'s, 2560x1440 on a 16:9 monitor, or
//! `VICTORY_RENDER_1080P=1` for a 1080-line scene scaled up), the title's own
//! settings get what Series S's preset gives them, with that output size,
//! and the UI memory pool and the temporal scene scale are patched before
//! the image is mapped, as is the scene pool (`heap_budget`, for
//! [`scene_pool_units`]). The SDR display mode stays at stock 3840x2160, as
//! Series S keeps it. The title then makes the output, lays its UI and
//! pause map out on the 3840x2160 size they are authored for, scales them
//! onto the output targets, and runs no 4K pass.
//!
//! The pre-map patches hold every output the Resolution row offers, so the
//! output can change live (`pc_settings`): the UI pool (two legacy
//! 3840x2160 surfaces and two output surfaces) and the scene pool are sized
//! for the largest, 3840x2160 (or the starting output, where it is larger),
//! the pool's check of what is left over (`0x247AF25`) no longer stops a
//! smaller output, and the title keeps two output buffers whatever its
//! tripleBuffered setting says (three make three of each surface, more
//! than the pool holds). The session's starting output takes the place of
//! 2560x1440 in the title's own table of display modes, which it snaps its
//! first output size to, and the temporal scale starts at the scene's share
//! of it. The settings store keeps reporting the output: the near-page stub
//! `pc_settings::apply` writes after mapping puts the legacy UI values and
//! the output size into the settings on every store. The patched image
//! needs that stub: without it the UI setup asserts.
//!
//! Series S's preset sets three video settings: the legacy UI flag (1), the
//! legacy UI size (3840x2160) and the output size (1920x1080). Every reader
//! (the UI layout, the title's screen size `0x92D7924`, the pause map's
//! target size) takes what it needs from them. Series X's preset has the flag
//! at 0 and no legacy size, so with a non-4K output its menus and HUD were
//! laid out on the output's stage with their 4K-sized content, too large.
//!
//! Ported from DexNom's fork (DexNom/VIctory, `apps/victory/src/native_1440p.rs`,
//! GPL-3.0-or-later), its native 1440p part only. Every field is checked
//! against the stock bytes first: another build is refused, not patched.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

use anyhow::{Context, Result, ensure};
use victory_formats::texture::{Dimension, Swizzle, Texture, TextureDesc};
use victory_hle::streamline::Mode;
use victory_gpu::pc_rows::{LiveScene, ScenePick};
use victory_loader::PreparedImage;

use super::heap_budget::STOCK_UNITS;

/// Whether `bytes` are the stock ones whose BLAKE3 hash (hex) is `hash`.
/// The stock bytes of each place patched are kept as their hash only: no
/// bytes of the title are in this repository.
pub(super) fn same(bytes: &[u8], hash: &str) -> bool {
    blake3::hash(bytes).to_hex().as_str() == hash
}

pub(super) const RETAIL_BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";
const ALLOW_MODDED_ENV: &str = "VICTORY_ALLOW_MODDED";

fn allow_modded() -> bool {
    std::env::var(ALLOW_MODDED_ENV).as_deref() == Ok("1")
}

/// The output size. `VICTORY_NATIVE_SIZE=WxH` asks for one (1280..=7680 by
/// 720..=4320, multiples of 8). Otherwise it follows the shape of the main
/// monitor: 2560x1440 on a 16:9 one (as before), and on a wider one with
/// at least 1440 lines 1440 lines with the width of that shape, so the title
/// draws a picture of the monitor's shape and nothing is stretched or boxed:
/// 3440x1440 on 21:9, 5120x1440 on 32:9. Any other monitor (fewer lines,
/// or taller than 16:9) gets 2560x1440 (see [`for_monitor`]).
pub(super) fn size() -> (u32, u32) {
    static SIZE: std::sync::OnceLock<(u32, u32)> = std::sync::OnceLock::new();
    *SIZE.get_or_init(|| {
        let asked = std::env::var("VICTORY_NATIVE_SIZE").ok().and_then(|v| {
            let (w, h) = v.trim().split_once(['x', 'X'])?;
            Some((w.trim().parse::<u32>().ok()?, h.trim().parse::<u32>().ok()?))
        });
        match asked {
            Some(size) if usable(size) => size,
            _ => monitor_size().map_or(DEFAULT, for_monitor),
        }
    })
}

/// The output size before this was settable, and still the one for 16:9.
const DEFAULT: (u32, u32) = (2560, 1440);

fn usable((w, h): (u32, u32)) -> bool {
    (1280..=7680).contains(&w) && (720..=4320).contains(&h) && w % 8 == 0 && h % 8 == 0
}

/// The output size for a monitor of `w` by `h` pixels (see [`size`]).
fn for_monitor((w, h): (u32, u32)) -> (u32, u32) {
    if w == 0 || h == 0 {
        return DEFAULT;
    }
    // 16:9 within 1%: as before.
    if (u64::from(w) * 9).abs_diff(u64::from(h) * 16) * 100 <= u64::from(h) * 16 {
        return DEFAULT;
    }
    // Only a wider monitor with room for 1440 lines keeps its shape. Below
    // 1440 lines (1920x1200, 2560x1080, 3840x1080, or a scaled ultrawide:
    // 5120x1440 at 125% reads 4096x1152) and on taller shapes (2560x1600),
    // the title makes smaller UI targets than the 2560x1440 ones the UI pool
    // is sized for, leaves more than 0x1FFFFF of it over and stops at its
    // assert (`int3` at `0x247AF2D`, every start). 2560x1440 starts there.
    if h < DEFAULT.1 || u64::from(w) * 9 < u64::from(h) * 16 {
        return DEFAULT;
    }
    let height = h.min(DEFAULT.1) / 8 * 8;
    let width = (u64::from(height) * u64::from(w) / u64::from(h)) as u32 / 8 * 8;
    let size = (width.min(7680), height);
    if usable(size) { size } else { DEFAULT }
}

/// The main monitor's size in pixels.
#[cfg(windows)]
fn monitor_size() -> Option<(u32, u32)> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
    // SAFETY: plain queries. (The process is not DPI aware yet, so a scaled
    // desktop reports its scaled size; the shape is what counts here.)
    let (w, h) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    Some((u32::try_from(w).ok()?, u32::try_from(h).ok()?))
}

#[cfg(not(windows))]
fn monitor_size() -> Option<(u32, u32)> {
    None
}

/// The stock Series X scene, two thirds of the stock output: the size the
/// title's memory is laid out for, and a display mode of its table
/// ([`MODE_1440`]).
const STOCK_SCENE: (u32, u32) = (2560, 1440);
/// The stock Series X output, whose scene is [`STOCK_SCENE`]; also the
/// largest output the Resolution row offers (`display_settings::modes` keeps
/// to it), which the UI pool and the scene pool are sized for.
pub(super) const STOCK_OUTPUT: (u32, u32) = (3840, 2160);
const SDR_MODE: u32 = 0x0615_c100;
const STOCK_SDR_MODE: &str = "abfb5438d8153b6a0b8d08f33f4f0066e5383925b55aacc5f669131f3f51d4cf";
const LEGACY_UI_WIDTH: u32 = 3840;
const LEGACY_UI_HEIGHT: u32 = 2160;
/// The UI memory pool's size in the UI setup at `0x247AD10`: `mov ecx,
/// 0x4000000`, the Series X value (Series S: `0x5200000`, picked by
/// `cmovne` on the title's Series S check).
const UI_POOL: u32 = 0x0247_ad4a;
/// The UI setup's check of what its pool has left over once its surfaces
/// are made (`cmp rax, 0x1FFFFF; jbe` past an `int3`, 9 bytes): sized for
/// the largest output, the pool leaves more over for a smaller one. Its
/// `jbe` (at +6) becomes a `jmp`.
const UI_POOL_LEFTOVER: u32 = 0x0247_af25;
const STOCK_UI_POOL_LEFTOVER: &str = "a82361972f2771864a7cf22c0b00e9e84aef1572c945d0c5d93dc3a24177f5b2";
/// Where the title takes its count of output buffers from its
/// tripleBuffered setting (`movzx eax, byte [reg+0x20C]; or eax, 2`, 10
/// bytes): the device setup (`0x1E0FB30`) at the start, and the settings'
/// apply (`0x22434A0`), whose count the UI setup makes its surfaces with
/// when the output changes. Three buffers would make three legacy UI
/// surfaces and three output targets, more than the UI pool holds: the
/// count stays two (`mov eax, 2` and a 5-byte NOP). The Triple Buffering
/// row keeps its meaning for VIctory's own swap chain.
const BUFFER_COUNTS: [(u32, &str); 2] = [
    (0x01e0_fc9a, "0de411067ef2251365ad7dad0fdb01c26feea15f095a51e8671ad6e019afc092"),
    (0x0224_35f2, "0b341d47ec5cd5e6ca692556bfe67046b7d575c403e4583d961627a3ba911057"),
];
const TWO_BUFFERS: [u8; 10] = [0xb8, 0x02, 0x00, 0x00, 0x00, 0x0f, 0x1f, 0x44, 0x00, 0x00];
/// The temporal scene scale: the 4-byte immediate of `mov dword [rcx+0x90],
/// imm32` in the temporal pass's scale setter (`0x28F1E70`).
pub(crate) const TEMPORAL_SCALE: u32 = 0x028f_1e7e;
/// The title's display modes, 16 bytes each (width, height, refresh
/// numerator and denominator) from `0x615C0C0` on: 1280x720, 1664x936,
/// 1920x1080, 2560x1440 and 3840x2160 ([`SDR_MODE`]), all at 60 Hz. Its
/// output's mode list is made of them (`0x5A38910`), and the device setup
/// (`0x1E0FB30`) replaces the settings' output size with the nearest
/// (`0x5C46EB0`) before the window and the UI targets are first made. This
/// is the 2560x1440 one. (A later change of the settings' output size is
/// taken as it is: the settings' apply, `0x22434A0`, does not snap.)
const MODE_1440: u32 = 0x0615_c0f0;
// The settings collection's copy (`0x1D70750`), which every settings store
// goes through (the init's apply, the runtime updates, the backups): its
// last store of the video block and the `vzeroupper` after it (11 bytes,
// at RVA 0x1D70B98). The video settings start at collection `+0x450`, so
// the legacy UI flag is at `+0x638` (settings `+0x1E8`, byte), the legacy
// UI size at `+0x63C/+0x640` (`+0x1EC/+0x1F0`) and the output size at
// `+0x654/+0x658` (`+0x204/+0x208`). The near-page stub in `pc_settings`
// takes that site's place: the replayed store, then the legacy UI values
// and the output size, which the page keeps.

/// A display mode as the title's table has it: `width`x`height` at 60 Hz.
fn display_mode(width: u32, height: u32) -> [u8; 16] {
    let mut bytes = [0; 16];
    for (at, value) in bytes.chunks_exact_mut(4).zip([width, height, 60, 1]) {
        at.copy_from_slice(&value.to_le_bytes());
    }
    bytes
}

/// Bytes of one 64 KiB-aligned, 64 KiB-tiled RGBA8 UI surface.
fn ui_surface_bytes(width: u32, height: u32) -> Result<u64> {
    let texture = Texture::new(&TextureDesc {
        dimension: Dimension::Tex2d,
        width,
        height,
        depth_or_array: 1,
        mips: 1,
        format: 28,
        samples: 1,
        swizzle: Swizzle::SW_64KB_D_X,
    })
    .map_err(|error| anyhow::anyhow!("UI surface layout ({width}x{height}): {error:?}"))?;
    Ok(texture.size.next_multiple_of(64 * 1024))
}

/// The UI memory pool's size for an output: with the legacy UI flag set,
/// the UI setup makes two 3840x2160 legacy UI surfaces and two output-size
/// UI targets in one pool. Rounded to 2 MiB.
fn ui_pool_size(out_w: u32, out_h: u32) -> Result<u32> {
    Ok(u32::try_from(
        (ui_surface_bytes(LEGACY_UI_WIDTH, LEGACY_UI_HEIGHT)? * 2 + ui_surface_bytes(out_w, out_h)? * 2)
            .next_multiple_of(2 << 20),
    )?)
}

/// The scene pool's 64 KiB units an output's scene takes at most (its scene
/// is never larger than the output): the stock 710 MiB ([`STOCK_UNITS`],
/// sized for the stock scene), grown with the output's area past
/// 2560x1440's, each side rounded up to whole 256 pixels (the widest edge of
/// a 64 KiB tile). 2560x1600's targets took 722.6 MiB, more than the stock
/// 710 MiB; units not used cost no memory (`XMemAllocatePhysicalPages`
/// reserves).
fn scene_units(out_w: u32, out_h: u32) -> Result<u32> {
    let area = |w: u32, h: u32| u64::from(w.next_multiple_of(256)) * u64::from(h.next_multiple_of(256));
    let grown = (u64::from(STOCK_UNITS) * area(out_w, out_h)).div_ceil(area(STOCK_SCENE.0, STOCK_SCENE.1));
    Ok(u32::try_from(grown.max(u64::from(STOCK_UNITS)))?)
}

/// The scene pool a native output starting at `out_w`x`out_h` needs, in
/// 64 KiB units: room for the scene of every output it can change to — up
/// to the largest the Resolution row offers, [`STOCK_OUTPUT`] — and of the
/// start's, where that is more (`VICTORY_NATIVE_SIZE` may ask for a larger
/// output); 1,597 MiB for 3840x2160. `run` makes the pool that big with
/// `heap_budget::prepare_scene_pool`, which also moves the pool's array of
/// one entry per unit, sized in the title's data for the stock count, to a
/// section of its own: more units ran past it.
pub(super) fn scene_pool_units(out_w: u32, out_h: u32) -> Result<u32> {
    Ok(scene_units(STOCK_OUTPUT.0, STOCK_OUTPUT.1)?.max(scene_units(out_w, out_h)?))
}

/// The scene's size for an output: with `render_1080p` 1080 lines when the
/// output has more (1920x1080 for a 16:9 output), else the stock 2560x1440
/// for the stock 3840x2160 output, as the stock image draws it, else the
/// output itself. The title scales both sides by the one temporal scale.
fn scene_size(out_w: u32, out_h: u32, render_1080p: bool) -> (u32, u32) {
    if render_1080p && out_h > 1080 {
        (out_w * 1080 / out_h, 1080)
    } else if (out_w, out_h) == STOCK_OUTPUT {
        STOCK_SCENE
    } else {
        (out_w, out_h)
    }
}

/// How the scene's size follows the output's: what the temporal scale
/// becomes when the output changes live (`pc_settings`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Scene {
    /// [`scene_size`]'s, with or without `render_1080p`.
    Native { render_1080p: bool },
    /// An upscaler mode's share of any output ([`prepare_upscaler`]).
    Upscaled(f32),
}

impl Scene {
    /// The temporal scale for an `out_w`x`out_h` output: its scene's share
    /// of it.
    pub(crate) fn scale(self, out_w: u32, out_h: u32) -> f32 {
        match self {
            Scene::Native { render_1080p } => scene_size(out_w, out_h, render_1080p).1 as f32 / out_h as f32,
            Scene::Upscaled(scale) => scale,
        }
    }

    /// Whether the scene is the output's full size whatever the output:
    /// DLAA's (scale 1), which the title has no room for past its own
    /// 2560x1440 (`run` keeps DLAA where the starting output allows it).
    pub(crate) fn full_size(self) -> bool {
        matches!(self, Scene::Upscaled(scale) if scale >= 1.0)
    }
}

/// Patches `image` for a native output that starts at `out_w`x`out_h` and
/// can change to any size the Resolution row offers; the scene is drawn as
/// [`scene_size`] has it. Returns the starting scene's size. The
/// settings-store stub that goes with it is written after mapping
/// (`pc_settings::apply`), with what a live change needs, and the scene
/// pool is made bigger by `run` ([`scene_pool_units`]).
pub(super) fn prepare(image: &mut PreparedImage, out_w: u32, out_h: u32, render_1080p: bool) -> Result<(u32, u32)> {
    ensure!(
        allow_modded() || image.original_hash.to_hex().as_str() == RETAIL_BUILD,
        "non-stock display output is only known for the retail build {RETAIL_BUILD} (set {ALLOW_MODDED_ENV}=1 to allow a modded copy)"
    );

    // The SDR mode stays at stock 3840x2160: the pause map's targets and the
    // title's screen size follow the layout size, which stays 4K as on
    // Series S. Only checked here.
    ensure!(same(&field::<16>(image, SDR_MODE)?[..], STOCK_SDR_MODE), "unexpected Series X SDR mode");

    // The pool for the largest output, 0x8000000 (128 MiB) for 3840x2160, or
    // the starting output's where that is more; the stock Series X 64 MiB
    // had no room for the legacy surfaces (the title's allocator asserted,
    // `int3` at `0x56A2AFD`). The UI setup makes it again, with the
    // surfaces, when the output changes.
    let pool_size = ui_pool_size(STOCK_OUTPUT.0, STOCK_OUTPUT.1)?.max(ui_pool_size(out_w, out_h)?);
    let pool = field::<5>(image, UI_POOL)?;
    ensure!(*pool == [0xb9, 0, 0, 0, 4], "unexpected Series X UI pool size");
    pool[1..].copy_from_slice(&pool_size.to_le_bytes());
    let leftover = field::<9>(image, UI_POOL_LEFTOVER)?;
    ensure!(same(&leftover[..], STOCK_UI_POOL_LEFTOVER), "unexpected UI pool check");
    leftover[6] = 0xeb; // jbe -> jmp
    for (rva, hash) in BUFFER_COUNTS {
        let count = field::<10>(image, rva)?;
        ensure!(same(&count[..], hash), "unexpected output buffer count at {rva:#x}");
        *count = TWO_BUFFERS;
    }

    // The UI targets are first made at the display mode the title snaps its
    // output size to, the nearest in its table: 2560x1600 became 2560x1440,
    // whose targets left more of the pool over than the title allowed. The
    // starting output takes 2560x1440's place, so it is matched exactly. A
    // size the table has already (1920x1080) is then in it twice; the match
    // takes the first, the same size.
    let mode = field::<16>(image, MODE_1440)?;
    ensure!(*mode == display_mode(STOCK_SCENE.0, STOCK_SCENE.1), "unexpected Series X display mode table");
    *mode = display_mode(out_w, out_h);

    // The output settings as Series S's preset has them (legacy UI flag 1,
    // legacy UI size 3840x2160) are written into the title's settings each
    // time they are stored — by the `pc_settings` near-page stub, which
    // also writes the output size into resFS. The rest of the preset stays
    // Series X.

    let scale = field::<4>(image, TEMPORAL_SCALE)?;
    ensure!(*scale == (2.0f32 / 3.0).to_le_bytes(), "unexpected Series X temporal scene scale");
    *scale = Scene::Native { render_1080p }.scale(out_w, out_h).to_le_bytes();
    // The Settings preview panels' viewport (`0x58048D4`) loads the legacy
    // UI size, which is right with the legacy flag set: left stock.
    Ok(scene_size(out_w, out_h, render_1080p))
}

/// The title's renderer selection: `mov eax, 6; cmovne eax, ecx` (the
/// title's own temporal pass, or on Series S with the upscaler there the
/// FidelityFX path, 7).
const RENDERER_SELECTION: u32 = 0x007e_9421;
const STOCK_RENDERER_SELECTION: &str = "f0633abf37df17124108b1e37be64645bd4b2412b0524c2f89334f22bd948464";
/// The FidelityFX path's render size: the console check's result (Series S)
/// is noted as the FidelityFX quality mode and picks the scaled branch
/// (`movzx eax, al; mov [r14+0x90], eax; test al, al; jne`), whose scale
/// multiplies the output size.
const UPSCALER_SIZING: u32 = 0x028e_f69a;
const STOCK_UPSCALER_SIZING: &str = "2ae2ac102d12ca003cb218413ef018e4dba68fc2003654a30c1743e13a820ffd";
/// The native branch's load of 1.0, and the scaled branch's of the scale.
const NATIVE_LOAD: u32 = 0x028e_f6a8;
const STOCK_NATIVE_LOAD: &str = "2579c24601d173b086a8136edf54ffd82720e6bf186f9139274bb09a45ddadf5";
const SCALED_LOAD: u32 = 0x028e_f6b2;
const STOCK_SCALED_LOAD: &str = "e218882c95d2e16163a409d55b3451519414eb87c4d6220785dc09852d4e14f4";
/// The scale the scaled branch loads (shared with other code: not written).
const UPSCALER_SCALE: u32 = 0x0615_d95c;
/// The literal the scaled branch's load reads, written for every upscaler
/// mode now that `pc_settings` changes the mode live: the immediate of the
/// native branch's `mov eax, [rip+..]` (`NATIVE_LOAD`'s operand).
pub(crate) const SCALE_LITERAL: u32 = NATIVE_LOAD + 4;
/// The FidelityFX quality mode the sizing notes: the low byte of the
/// `mov eax, imm32` `prepare_upscaler` writes at `UPSCALER_SIZING` (+1).
pub(crate) const FFX_MODE: u32 = UPSCALER_SIZING + 1;
/// The Series S output the settings rows keep: its picture's size.
pub(crate) const SERIES_S_OUTPUT: (u32, u32) = (1920, 1080);

/// `VICTORY_RENDERER_TEMPORAL=1`: the title's own temporal pass (renderer 6)
/// every time, also where it takes its FidelityFX path without DLSS (Series
/// S): the scene stays at the title's own size (720p for 1080p) and its
/// temporal pass scales it up, in place of the shipping FSR4 network, which
/// took about 3.4 ms of an RTX 3060's frame at 720p to 1080p (the title's
/// temporal resolve, 1.6 ms).
pub(super) fn prepare_temporal(image: &mut PreparedImage) -> Result<()> {
    ensure!(
        image.original_hash.to_hex().as_str() == RETAIL_BUILD,
        "the renderer selection is only known for the retail build {RETAIL_BUILD}"
    );
    ensure!(same(&field::<8>(image, RENDERER_SELECTION)?[..], STOCK_RENDERER_SELECTION), "unexpected renderer selection");
    *field::<8>(image, RENDERER_SELECTION)? = [0xb8, 6, 0, 0, 0, 0x90, 0x90, 0x90];
    Ok(())
}

/// Makes the title render through its FidelityFX upscaler path (renderer 7,
/// as Series S does) with the scene at `mode`'s scale of the output, so that
/// DLSS can take its upscale dispatches over (`victory_hle::modules::fidelityfx`).
/// On Series X the stock title uses its own temporal pass instead and never
/// loads its upscaler. The FidelityFX quality mode the title notes is
/// `mode`'s; the temporal scene scale (the title's own pass, and
/// `prepare`'s output-size patch) is set to the same scale, as the stock
/// Series X image pairs them (2/3 each). Every patched instruction is
/// checked against the stock bytes first; nothing is written if one
/// differs.
///
/// From DexNom's fork (DexNom/VIctory, `apps/victory/src/native_1440p.rs`,
/// `prepare_fsr_4k`, GPL-3.0-or-later), there for a 4K output; kept here
/// with the output-size one.
pub(super) fn prepare_upscaler(image: &mut PreparedImage, mode: Mode) -> Result<()> {
    ensure!(
        allow_modded() || image.original_hash.to_hex().as_str() == RETAIL_BUILD,
        "the upscaler path is only known for the retail build {RETAIL_BUILD} (set {ALLOW_MODDED_ENV}=1 to allow a modded copy)"
    );
    ensure!(same(&field::<8>(image, RENDERER_SELECTION)?[..], STOCK_RENDERER_SELECTION), "unexpected renderer selection");
    ensure!(same(&field::<14>(image, UPSCALER_SIZING)?[..], STOCK_UPSCALER_SIZING), "unexpected upscaler render size selection");
    ensure!(same(&field::<10>(image, NATIVE_LOAD)?[..], STOCK_NATIVE_LOAD), "unexpected upscaler native scale load");
    ensure!(same(&field::<8>(image, SCALED_LOAD)?[..], STOCK_SCALED_LOAD), "unexpected upscaler scaled load");
    ensure!(*field::<4>(image, UPSCALER_SCALE)? == (2.0f32 / 3.0).to_le_bytes(), "unexpected upscaler scale");
    let temporal = f32::from_le_bytes(*field::<4>(image, TEMPORAL_SCALE)?);
    ensure!(
        temporal == 2.0 / 3.0 || temporal == 1.0,
        "unexpected temporal scene scale {temporal} (stock 2/3, or 1 with a non-stock output)"
    );
    // Renderer 7 every time it is asked (the console check has run).
    *field::<8>(image, RENDERER_SELECTION)? = [0xb8, 7, 0, 0, 0, 0x90, 0x90, 0x90];
    // `mov eax, mode; mov [r14+0x90], eax; jmp scaled`.
    *field::<14>(image, UPSCALER_SIZING)? = [0xb8, mode.ffx_mode(), 0, 0, 0, 0x41, 0x89, 0x86, 0x90, 0, 0, 0, 0xeb, 0x0a];
    // The jump leaves the native branch unreached: its load's operand
    // becomes a literal of ours, which the scaled branch loads — for every
    // mode, Quality's included, so `pc_settings` can change the mode live
    // (its scene apply writes it again).
    *field::<4>(image, SCALE_LITERAL)? = mode.scale().to_le_bytes();
    let displacement = SCALE_LITERAL as i32 - (SCALED_LOAD as i32 + 8);
    *field::<4>(image, SCALED_LOAD + 4)? = displacement.to_le_bytes();
    *field::<4>(image, TEMPORAL_SCALE)? = mode.scale().to_le_bytes();
    Ok(())
}

/// The scene at the output's size with no upscaler (`VICTORY_NATIVE_4K=1`
/// on Series X, DLSS off): the stock path is left as it is, its own
/// temporal pass still resolves the picture, and only that pass's scene
/// scale goes from 2/3 (a 2560x1440 scene for the 3840x2160 output) to 1.
/// A scene of that size needs `heap_budget`'s room. Checked against the
/// stock value first.
pub(super) fn prepare_native_scene(image: &mut PreparedImage) -> Result<()> {
    ensure!(
        image.original_hash.to_hex().as_str() == RETAIL_BUILD,
        "the full-size scene is only known for the retail build {RETAIL_BUILD}"
    );
    let scale = field::<4>(image, TEMPORAL_SCALE)?;
    ensure!(*scale == (2.0f32 / 3.0).to_le_bytes(), "unexpected Series X temporal scene scale");
    *scale = 1.0f32.to_le_bytes();
    Ok(())
}

fn field<const N: usize>(image: &mut PreparedImage, rva: u32) -> Result<&mut [u8; N]> {
    let offset = image.info.rva_to_file_offset(rva).context("display profile field missing")? as usize;
    image
        .bytes
        .get_mut(offset..offset + N)
        .context("incomplete display profile field")?
        .try_into()
        .context("invalid display profile field length")
}

/// The scene the settings rows' live apply writes into: what the session
/// runs through the title's FidelityFX path (`pc_settings`'s `Parts`), and
/// the page's words it changes. Set once the page's caves are written.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SceneLive {
    /// The session's scene: an upscaler mode's share, or the title's own
    /// temporal pass (the 1080p-to-1440p picture's flips it to 1080 lines).
    pub(crate) scene: Scene,
    /// The DLSS mode the scene is at, for its FidelityFX mode byte and
    /// scale literal; None where the scene is the title's own path's.
    pub(crate) mode: Option<Mode>,
}

/// The scene apply's words, set once the page's caves are written
/// (`pc_settings`'s `SceneWords`): the page's OUTPUT and SCALE words, which
/// stay for the life of the process.
struct SceneWords {
    scale: &'static AtomicU32,
}

static SCENE_WORDS: OnceLock<SceneWords> = OnceLock::new();
/// The session's scene, for the apply.
static SCENE_LIVE: OnceLock<SceneLive> = OnceLock::new();
/// The mapped image's base, for the scene apply's literal writes.
static IMAGE_BASE: AtomicUsize = AtomicUsize::new(0);

/// The settings rows' scene apply, registered with
/// `victory_gpu::settings_accept::set_scene_apply` once the page's caves
/// are written: called on the title's UI thread before SetSettings on both
/// paths (Accept's object and the menu's apply), with `applied` what
/// SetSettings is handed, `current` the current settings and `working` the
/// menu's working copy — settings objects, the video collection at `+0x450`
/// (`RES_FS` `+0x654`, outputIndex `+0x648`). The rows' choice
/// ([`pc_rows::scene_pick`]) over the output `applied`'s resFS names: a
/// live one writes the scene's scale literal and FidelityFX mode byte (the
/// upscaler path's) or the temporal scale (the title's own), and toggles
/// `applied`'s outputIndex — a member the title's apply never reads but
/// its change detector resets the device on — so the reset the settings'
/// apply triggers is the same-size one the scene needs; a next-start one
/// writes nothing. On Accept `applied` is not `working`, so the toggle goes
/// into `working` too: the choice is applied once, and the close's apply —
/// which finds `working` and `current` differing — does not flip the
/// outputIndex back and reset the device a second time.
///
/// # Safety
///
/// `applied`, `current` and `working` are settings objects, this thread's:
/// their `+0x648` and `+0x654` fields readable and `applied`'s and
/// `working`'s writable; the image is mapped and [`IMAGE_BASE`] set.
pub(crate) unsafe fn victory_scene_apply(applied: *mut u8, current: *const u8, working: *mut u8) {
    let (Some(live), Some(words)) = (SCENE_LIVE.get(), SCENE_WORDS.get()) else { return };
    // SAFETY: the caller's promise; the collection's resFS is a `{w, h}`
    // pair of u32s at `+0x654` (`RES_FS`), read unaligned as the cave does.
    let output = unsafe { applied.add(RES_FS).cast::<u64>().read_unaligned() };
    let output = ((output & 0xffff_ffff) as u32, (output >> 32) as u32);
    let pick = victory_gpu::pc_rows::scene_pick(
        output,
        matches!(live.scene, Scene::Upscaled(_)),
        matches!(live.scene, Scene::Native { render_1080p: true }),
    );
    victory_gpu::pc_rows::note_scene_pick(pick);
    let Some(decision) = decide(pick, live.scene, current, applied == working) else { return };
    let base = IMAGE_BASE.load(Ordering::Relaxed);
    if base == 0 {
        return;
    }
    let (toggle, mirror_working) = match &decision {
        SceneDecision::Ffx { toggle, mirror_working, .. } | SceneDecision::Temporal { toggle, mirror_working, .. } => (*toggle, *mirror_working),
    };
    match decision {
        SceneDecision::Ffx { mode, .. } => {
            // The scaled branch's scene share and the FidelityFX mode the
            // sizing notes: the literals `prepare_upscaler` wrote. They sit
            // in the image's code, which is read-execute: written as a
            // patch site is, made writable and put back, the cache flushed.
            #[cfg(windows)]
            {
                let wrote = crate::pc_settings::write_site(base + SCALE_LITERAL as usize, &mode.scale().to_le_bytes())
                    .and_then(|()| crate::pc_settings::write_site(base + FFX_MODE as usize, &[mode.ffx_mode()]));
                if let Err(e) = wrote {
                    println!("settings rows: the scene could not be written into the image ({e}); nothing is applied live");
                    return;
                }
            }
            words.scale.store(mode.scale().to_bits(), Ordering::Relaxed);
        }
        SceneDecision::Temporal { render_1080p, .. } => {
            // The title's own temporal pass at the picture row's scene:
            // the scale its pass reads (`SCALE`, which its store cave
            // feeds).
            let scale = Scene::Native { render_1080p }.scale(output.0, output.1);
            words.scale.store(scale.to_bits(), Ordering::Relaxed);
        }
    }
    // The same-size reset's trigger: outputIndex toggled off the committed
    // value, which the detector's `changed` sees and the apply never reads.
    // SAFETY: the caller's promise; `applied`, `current` and `working` are
    // settings objects whose `+0x648` (outputIndex) is a u32, `applied`'s
    // and `working`'s writable.
    unsafe {
        applied.add(OUTPUT_INDEX).cast::<u32>().write_unaligned(toggle);
        // Accept's object is not the working copy: the same toggle goes
        // into `working`, so the close's apply finds them equal on it and
        // the detector does not reset again. On the menu's own apply
        // `applied` is `working`.
        if mirror_working {
            working.add(OUTPUT_INDEX).cast::<u32>().write_unaligned(toggle);
        }
    }
    // Recorded once the writes landed: a pick equal to it — the pending
    // choice still held until the menu closes — is a no-op next time.
    *APPLIED_SCENE.lock().unwrap_or_else(|e| e.into_inner()) = Some(decision.scene());
    println!("settings rows: the scene is applied live at {}x{} (the settings' apply resets the device same-size)", output.0, output.1);
}

/// What a live scene pick writes into the image's words and `applied`'s
/// outputIndex: the scene itself, the toggle value (off `current`'s
/// committed outputIndex) and whether `working` gets it too (Accept's
/// object is not the working copy).
enum SceneDecision {
    /// The upscaler path's literals: the mode's scale and FidelityFX mode.
    Ffx { mode: Mode, toggle: u32, mirror_working: bool },
    /// The title's own temporal pass at the picture row's scene.
    Temporal { render_1080p: bool, toggle: u32, mirror_working: bool },
}

impl SceneDecision {
    /// The live scene the decision writes, as [`decide`] compared it.
    fn scene(&self) -> LiveScene {
        match *self {
            SceneDecision::Ffx { mode, .. } => LiveScene::Ffx(mode),
            SceneDecision::Temporal { render_1080p, .. } => LiveScene::Temporal(render_1080p),
        }
    }
}

/// The decision [`victory_scene_apply`] acts on, pure over the pick, the
/// session's scene and the settings objects' fields: `None` where nothing
/// is written — the pick is not live, the session's scene cannot take it,
/// or it is the scene the last live apply already wrote (the pending
/// choice outlives the apply that took it until the menu closes, and
/// without this the second SetSettings would toggle outputIndex back and
/// reset the device a second time).
///
/// `same_object` is `applied == working`: the menu's own apply hands
/// SetSettings the working copy itself, where the toggle goes once.
fn decide(
    pick: ScenePick,
    session: Scene,
    current: *const u8,
    same_object: bool,
) -> Option<SceneDecision> {
    let ScenePick::Live(scene) = pick else { return None };
    // The scene the last live apply wrote, or before any the session's own:
    // a pick equal to it is a no-op. Without the second, every apply of the
    // menu — leaving it with nothing changed too — would write the scene the
    // session already draws and reset the device for it.
    {
        let applied_scene = APPLIED_SCENE.lock().unwrap_or_else(|e| e.into_inner());
        let started_with = match (session, scene) {
            (Scene::Upscaled(share), LiveScene::Ffx(mode)) => mode.scale() == share,
            (Scene::Native { render_1080p }, LiveScene::Temporal(want)) => want == render_1080p,
            _ => false,
        };
        if *applied_scene == Some(scene) || (applied_scene.is_none() && started_with) {
            println!("settings rows: the scene is already the one drawn; nothing is written");
            return None;
        }
    }
    // What the pick writes, where the session's scene takes it: the
    // FidelityFX literals on the upscaler path, the temporal scale on the
    // title's own. A pick the session's scene cannot take writes nothing —
    // and triggers no reset.
    let wrote = matches!(
        (session, scene),
        (Scene::Upscaled(_), LiveScene::Ffx(_)) | (Scene::Native { .. }, LiveScene::Temporal(_))
    );
    if !wrote {
        return None;
    }
    // The same-size reset's trigger: outputIndex toggled off the committed
    // value, which the detector's `changed` sees and the apply never reads.
    // SAFETY: the caller's promise; `current` is a settings object whose
    // `+0x648` (outputIndex) is a readable u32.
    let toggle = unsafe {
        let committed = current.add(OUTPUT_INDEX).cast::<u32>().read_unaligned();
        if committed == 0 { u32::MAX } else { 0 }
    };
    let mirror_working = !same_object;
    Some(match scene {
        LiveScene::Ffx(mode) => SceneDecision::Ffx { mode, toggle, mirror_working },
        LiveScene::Temporal(render_1080p) => SceneDecision::Temporal { render_1080p, toggle, mirror_working },
    })
}

/// The scene the last live apply wrote ([`victory_scene_apply`]), so a pick
/// equal to it is a no-op: the pending choice outlives the apply that took
/// it (the menu saves it at its close), and without this the second
/// SetSettings would toggle outputIndex back and reset the device again.
static APPLIED_SCENE: std::sync::Mutex<Option<LiveScene>> = std::sync::Mutex::new(None);

/// Sets the scene apply's words and the image base, once the page's caves
/// are written (`pc_settings`'s `apply`).
pub(crate) fn set_scene_apply_words(scale: &'static AtomicU32, live: SceneLive, image_base: usize) {
    let _ = SCENE_WORDS.set(SceneWords { scale });
    let _ = SCENE_LIVE.set(live);
    IMAGE_BASE.store(image_base, Ordering::Relaxed);
}

/// The settings object's outputIndex, the change detector's same-size
/// reset trigger (`settings_accept`'s `field` names it).
const OUTPUT_INDEX: usize = 0x648;
/// resolutionFullscreen's offset in a settings object (`pc_settings`'s
/// `RES_FS`, the same).
const RES_FS: usize = 0x654;

#[cfg(test)]
mod tests {
    use super::*;

    /// The pool is two legacy 3840x2160 surfaces and two output surfaces,
    /// rounded up to 2 MiB — for every output size the rows can pick.
    #[test]
    fn ui_pool_covers_two_of_each_surface() {
        for (w, h) in [(1920, 1080), (1920, 1200), (2560, 1440), (2560, 1600), (3440, 1440), (3840, 2160)] {
            let surfaces = ui_surface_bytes(LEGACY_UI_WIDTH, LEGACY_UI_HEIGHT).unwrap() * 2
                + ui_surface_bytes(w, h).unwrap() * 2;
            assert_eq!(ui_pool_size(w, h).unwrap(), u32::try_from(surfaces.next_multiple_of(2 << 20)).unwrap());
        }
        // The known 1440p value the stock check was written against, and the
        // largest output's, which the image is patched with.
        assert_eq!(ui_pool_size(DEFAULT.0, DEFAULT.1).unwrap(), 0x05e0_0000);
        assert_eq!(ui_pool_size(STOCK_OUTPUT.0, STOCK_OUTPUT.1).unwrap(), 0x0800_0000);
    }

    /// The scene is the output's size, the stock 2560x1440 for the stock
    /// 3840x2160 output, or 1080 lines with `render_1080p` when the output
    /// has more: one scale for both sides, 3/4 for a 1440p output (the
    /// 1080p-to-1440p image's own).
    #[test]
    fn scene_follows_the_output() {
        for (w, h) in [(1920, 1080), (2560, 1080), (2560, 1440), (3440, 1440), (2560, 1600), (3840, 2160)] {
            let native = if (w, h) == STOCK_OUTPUT { STOCK_SCENE } else { (w, h) };
            assert_eq!(scene_size(w, h, false), native);
            let (sw, sh) = scene_size(w, h, true);
            if h > 1080 {
                assert_eq!((sw, sh), (w * 1080 / h, 1080));
            } else {
                assert_eq!((sw, sh), (w, h), "an output of 1080 lines or fewer is the scene");
            }
        }
        assert_eq!(scene_size(2560, 1440, true), (1920, 1080));
        assert_eq!(scene_size(3440, 1440, true), (2580, 1080));
    }

    /// A live output change takes the scene's share of the new output as
    /// the temporal scale; an upscaler's stays its mode's.
    #[test]
    fn the_temporal_scale_is_the_scenes_share() {
        let native = Scene::Native { render_1080p: false };
        assert_eq!(native.scale(2560, 1600), 1.0);
        assert_eq!(native.scale(1920, 1080), 1.0);
        assert_eq!(native.scale(3840, 2160), 2.0 / 3.0);
        let scene_1080p = Scene::Native { render_1080p: true };
        assert_eq!(scene_1080p.scale(2560, 1440), 0.75);
        assert_eq!(scene_1080p.scale(1920, 1080), 1.0);
        assert_eq!(scene_1080p.scale(3840, 2160), 0.5);
        let upscaled = Scene::Upscaled(Mode::Performance.scale());
        assert_eq!(upscaled.scale(2560, 1600), Mode::Performance.scale());
        assert_eq!(upscaled.scale(1920, 1200), Mode::Performance.scale());
        // Only DLAA's scene is the output's full size whatever the output.
        assert!(Scene::Upscaled(Mode::Dlaa.scale()).full_size());
        assert!(!upscaled.full_size() && !native.full_size() && !scene_1080p.full_size());
    }

    /// A table entry is four little-endian u32s: width, height, then the
    /// refresh rate as 60/1.
    #[test]
    fn display_modes_are_laid_out_as_the_titles_table() {
        let bytes = display_mode(2560, 1440);
        assert_eq!(bytes[..8], [0x00, 0x0a, 0x00, 0x00, 0xa0, 0x05, 0x00, 0x00]);
        assert_eq!(bytes[8..], [60, 0, 0, 0, 1, 0, 0, 0]);
    }

    /// An output's scene takes the stock scene pool up to 2560x1440's area
    /// and more past it: 2560x1600's (722.6 MiB, seen when the stock 710 MiB
    /// asserted) fits. The native path asks for the largest output's, or
    /// the starting output's where that is more.
    #[test]
    fn the_scene_pool_holds_a_larger_scene() {
        for (w, h) in [(1280, 720), (1920, 1080), (1920, 1200), (2048, 1536), (2560, 1440)] {
            assert_eq!(scene_units(w, h).unwrap(), STOCK_UNITS, "{w}x{h}");
        }
        let seen_2560x1600 = 0x2d29_0000_u64.div_ceil(64 << 10);
        assert!(u64::from(scene_units(2560, 1600).unwrap()) > seen_2560x1600);
        assert!(scene_units(3440, 1440).unwrap() > scene_units(2560, 1600).unwrap());
        let largest = scene_units(STOCK_OUTPUT.0, STOCK_OUTPUT.1).unwrap();
        assert_eq!(largest, 25_560, "1,597.5 MiB");
        for (w, h) in [(1920, 1080), (2560, 1440), (3440, 1440), (3840, 2160)] {
            assert_eq!(scene_pool_units(w, h).unwrap(), largest, "{w}x{h}");
        }
        assert_eq!(scene_pool_units(5120, 2160).unwrap(), scene_units(5120, 2160).unwrap());
    }

    #[test]
    fn the_output_follows_the_monitor_shape() {
        assert_eq!(for_monitor((1920, 1080)), (2560, 1440));
        assert_eq!(for_monitor((3840, 2160)), (2560, 1440));
        assert_eq!(for_monitor((3440, 1440)), (3440, 1440));
        assert_eq!(for_monitor((5120, 1440)), (5120, 1440));
        assert_eq!(for_monitor((5120, 2160)), (3408, 1440));
        assert_eq!(for_monitor((3840, 1820)), (3032, 1440));
        assert_eq!(for_monitor((0, 0)), (2560, 1440));
        // Below 1440 lines or taller than 16:9: 2560x1440, which starts.
        assert_eq!(for_monitor((2560, 1080)), (2560, 1440));
        assert_eq!(for_monitor((3840, 1080)), (2560, 1440));
        assert_eq!(for_monitor((4096, 1152)), (2560, 1440));
        assert_eq!(for_monitor((2752, 1152)), (2560, 1440));
        assert_eq!(for_monitor((1920, 1200)), (2560, 1440));
        assert_eq!(for_monitor((2560, 1600)), (2560, 1440));
        assert_eq!(for_monitor((3840, 2400)), (2560, 1440));
    }

    /// With the retail executable named by `VICTORY_DISPLAY_PROFILE_TEST_IMAGE`
    /// (not part of the repository): for each starting output size the UI
    /// pool is the largest output's, the pool's leftover check no longer
    /// stops, the title keeps two output buffers, the temporal scale is the
    /// scene's share of the output, the output is in the display mode table
    /// in 2560x1440's place and the SDR mode stays stock, and the scene pool
    /// is then made bigger as `run` makes it; without it, nothing is checked.
    #[test]
    fn patches_the_retail_image_for_each_output_size() {
        let Some(path) = std::env::var_os("VICTORY_DISPLAY_PROFILE_TEST_IMAGE") else {
            return;
        };
        let bytes = std::fs::read(path).unwrap();
        let sizes = [(1920, 1080), (1920, 1200), (2560, 1440), (2560, 1600), (3440, 1440), (3840, 2160)];
        for (out_w, out_h) in sizes {
            for render_1080p in [false, true] {
                let mut image = victory_loader::prepare(&bytes).unwrap();
                let (rw, rh) = prepare(&mut image, out_w, out_h, render_1080p).unwrap();
                let scene = scene_size(out_w, out_h, render_1080p);
                assert_eq!((rw, rh), scene);
                assert!(same(&field::<16>(&mut image, SDR_MODE).unwrap()[..], STOCK_SDR_MODE));
                assert_eq!(*field::<16>(&mut image, MODE_1440).unwrap(), display_mode(out_w, out_h));
                let scale = f32::from_le_bytes(*field::<4>(&mut image, TEMPORAL_SCALE).unwrap());
                assert_eq!(scale, rh as f32 / out_h as f32);
                // The UI pool holds two legacy surfaces and two of the largest
                // output's targets, whatever is left over of it.
                let pool = u32::from_le_bytes(*field::<4>(&mut image, UI_POOL + 1).unwrap());
                assert_eq!(pool, ui_pool_size(STOCK_OUTPUT.0, STOCK_OUTPUT.1).unwrap());
                assert_eq!(field::<9>(&mut image, UI_POOL_LEFTOVER).unwrap()[6], 0xeb);
                for (rva, _) in BUFFER_COUNTS {
                    assert_eq!(*field::<10>(&mut image, rva).unwrap(), TWO_BUFFERS);
                }
                // None of it is the scene pool's: `heap_budget` finds its
                // places stock.
                super::super::heap_budget::prepare_scene_pool(&mut image, scene_pool_units(out_w, out_h).unwrap()).unwrap();
                // Patched once, the image is no longer the stock one: refused.
                assert!(prepare(&mut image, out_w, out_h, render_1080p).is_err());
            }
        }
    }

    /// With the retail executable (as above): renderer 6 every time, and a
    /// second patch refused (the bytes are no longer the stock ones).
    #[test]
    fn patches_the_renderer_to_its_temporal_pass() {
        let Some(path) = std::env::var_os("VICTORY_DISPLAY_PROFILE_TEST_IMAGE") else {
            return;
        };
        let bytes = std::fs::read(path).unwrap();
        let mut image = victory_loader::prepare(&bytes).unwrap();
        prepare_temporal(&mut image).unwrap();
        assert_eq!(*field::<8>(&mut image, RENDERER_SELECTION).unwrap(), [0xb8, 6, 0, 0, 0, 0x90, 0x90, 0x90]);
        assert!(prepare_temporal(&mut image).is_err());
    }

    /// With the retail executable (as above): the upscaler path at each
    /// scale, alone (4K output) and after the output-size patch; the scaled
    /// branch then loads the mode's scale and the noted mode is its
    /// FidelityFX mode.
    #[test]
    fn patches_the_upscaler_path() {
        let Some(path) = std::env::var_os("VICTORY_DISPLAY_PROFILE_TEST_IMAGE") else {
            return;
        };
        let bytes = std::fs::read(path).unwrap();
        for native in [false, true] {
            for mode in [Mode::Dlaa, Mode::Quality, Mode::Balanced, Mode::Performance, Mode::UltraPerformance] {
                let mut image = victory_loader::prepare(&bytes).unwrap();
                if native {
                    prepare(&mut image, DEFAULT.0, DEFAULT.1, false).unwrap();
                }
                prepare_upscaler(&mut image, mode).unwrap();
                assert_eq!(*field::<8>(&mut image, RENDERER_SELECTION).unwrap(), [0xb8, 7, 0, 0, 0, 0x90, 0x90, 0x90]);
                let sizing = *field::<14>(&mut image, UPSCALER_SIZING).unwrap();
                assert_eq!(sizing[1], mode.ffx_mode());
                assert_eq!(sizing[12..], [0xeb, 0x0a]);
                // The jump lands on the scaled load.
                assert_eq!(UPSCALER_SIZING + 14 + 0x0a, SCALED_LOAD);
                let disp = i32::from_le_bytes(*field::<4>(&mut image, SCALED_LOAD + 4).unwrap());
                let loaded = (SCALED_LOAD + 8).wrapping_add_signed(disp);
                assert_eq!(loaded as u32, SCALE_LITERAL, "the scaled load reads the literal `pc_settings` rewrites live");
                assert_eq!(f32::from_le_bytes(*field::<4>(&mut image, loaded).unwrap()), mode.scale());
                // The live scene apply's two writes land inside the patched
                // instructions: the scale literal and the FidelityFX mode's
                // immediate (`mov eax, mode` at UPSCALER_SIZING).
                assert_eq!(FFX_MODE, UPSCALER_SIZING + 1);
                assert_eq!(SCALE_LITERAL, NATIVE_LOAD + 4);
                assert_eq!(f32::from_le_bytes(*field::<4>(&mut image, TEMPORAL_SCALE).unwrap()), mode.scale());
                // The shared constant stays as it was.
                assert_eq!(*field::<4>(&mut image, UPSCALER_SCALE).unwrap(), (2.0f32 / 3.0).to_le_bytes());
                // Patched once, refused.
                assert!(prepare_upscaler(&mut image, mode).is_err());
            }
        }
    }

    /// The scene apply's decision, over synthetic settings objects: a live
    /// pick writes the scene and toggles outputIndex off the committed
    /// value, mirrored into `working` where `applied` is not it (Accept);
    /// the same pick again — the pending choice still held until the menu
    /// closes — is a no-op, so the close's apply does not toggle outputIndex
    /// back and reset the device a second time.
    #[test]
    fn the_scene_decision_applies_once() {
        // The tests share APPLIED_SCENE: run them one at a time.
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        *APPLIED_SCENE.lock().unwrap_or_else(|e| e.into_inner()) = None;

        let mut current = vec![0u8; 0x700];
        let working = vec![0u8; 0x700];
        let committed = current.as_ptr();
        // current's outputIndex is 0: the toggle is u32::MAX.
        unsafe {
            current.as_mut_ptr().add(OUTPUT_INDEX).cast::<u32>().write_unaligned(0);
        }

        // Accept's object is not the working copy: the toggle mirrors.
        let decision = decide(
            ScenePick::Live(LiveScene::Temporal(true)),
            Scene::Native { render_1080p: false },
            current.as_ptr(),
            false,
        )
        .expect("a live pick the session's scene takes");
        let SceneDecision::Temporal { render_1080p, toggle, mirror_working } = decision else {
            panic!("the temporal pick decides the temporal write");
        };
        assert!(render_1080p && mirror_working && toggle == u32::MAX);
        // Recorded as applied: the same pick again decides nothing.
        *APPLIED_SCENE.lock().unwrap_or_else(|e| e.into_inner()) = Some(LiveScene::Temporal(true));
        assert!(decide(ScenePick::Live(LiveScene::Temporal(true)), Scene::Native { render_1080p: false }, committed, false).is_none());
        // A different pick still applies.
        assert!(decide(ScenePick::Live(LiveScene::Temporal(false)), Scene::Native { render_1080p: false }, committed, false).is_some());
        *APPLIED_SCENE.lock().unwrap_or_else(|e| e.into_inner()) = None;

        // The menu's own apply: `applied` is `working`, no mirror.
        let decision = decide(
            ScenePick::Live(LiveScene::Ffx(Mode::Performance)),
            Scene::Upscaled(Mode::Quality.scale()),
            committed,
            true,
        )
        .expect("a live pick the upscaler path takes");
        let SceneDecision::Ffx { mode, toggle, mirror_working } = decision else {
            panic!("the FidelityFX pick decides the literal write");
        };
        assert_eq!(mode, Mode::Performance);
        assert!(toggle == u32::MAX && !mirror_working);
        // A pick the session's scene cannot take writes nothing.
        assert!(decide(ScenePick::Live(LiveScene::Ffx(Mode::Quality)), Scene::Native { render_1080p: false }, committed, false).is_none());
        assert!(decide(ScenePick::Live(LiveScene::Temporal(true)), Scene::Upscaled(Mode::Quality.scale()), committed, false).is_none());
        // Not a live pick: nothing.
        assert!(decide(ScenePick::NextStart, Scene::Upscaled(Mode::Quality.scale()), committed, false).is_none());
        assert!(decide(ScenePick::None, Scene::Upscaled(Mode::Quality.scale()), committed, false).is_none());
        // Before any live apply, the scene the session started with: leaving
        // the menu with nothing changed writes nothing and resets nothing.
        assert!(decide(ScenePick::Live(LiveScene::Ffx(Mode::Quality)), Scene::Upscaled(Mode::Quality.scale()), committed, true).is_none());
        assert!(decide(ScenePick::Live(LiveScene::Temporal(false)), Scene::Native { render_1080p: false }, committed, true).is_none());
        let _ = working;
    }

    /// With the retail executable (as above): the full-size scene changes
    /// the temporal scene scale alone, and is refused once it is set.
    #[test]
    fn patches_the_native_scene() {
        let Some(path) = std::env::var_os("VICTORY_DISPLAY_PROFILE_TEST_IMAGE") else {
            return;
        };
        let bytes = std::fs::read(path).unwrap();
        let mut image = victory_loader::prepare(&bytes).unwrap();
        let stock = image.bytes.clone();
        prepare_native_scene(&mut image).unwrap();
        assert_eq!(f32::from_le_bytes(*field::<4>(&mut image, TEMPORAL_SCALE).unwrap()), 1.0);
        let changed = stock.iter().zip(&image.bytes).filter(|(a, b)| a != b).count();
        assert!((1..=4).contains(&changed));
        assert!(prepare_native_scene(&mut image).is_err());
    }
}
