//! A non-stock SDR display for the supported Series X retail image (the game,
//! 1.0.2.1): the title presents at 3840x2160 on Series X, its scene drawn at
//! a smaller size and scaled up by its own temporal pass. With a non-stock
//! output asked for (`VICTORY_NATIVE_1440P=1` for [`size`]'s: 2560x1440 on a
//! 16:9 monitor, `VICTORY_RENDER_1080P=1` for a 1080-line scene scaled up,
//! or the resolution last chosen in the game's own Settings rows), the
//! title's own settings get what Series S's preset gives them, with that
//! output size, and the UI memory pool and the temporal scene scale are
//! patched before the image is mapped. The SDR display mode stays at stock
//! 3840x2160, as Series S keeps it. The title then makes the output, lays
//! its UI and pause map out on the 3840x2160 size they are authored for,
//! scales them onto the output targets, and runs no 4K pass.
//!
//! The output size is a parameter: it is baked into the pre-map
//! immediates (the UI pool must hold two legacy 3840x2160 surfaces and two
//! output surfaces — the title asserts the leftover at `0x247AF25` — and
//! the temporal scale is the scene's share of the output), so it is fixed
//! for the whole session. The settings store keeps reporting it: the
//! near-page stub `pc_settings::apply` writes after mapping puts the legacy
//! UI values and the session's output size into the settings on every
//! store, so a Resolution-row choice never reaches SetSettings live. The
//! patched image needs that stub: without it the UI setup asserts.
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

use anyhow::{Context, Result, ensure};
use victory_formats::texture::{Dimension, Swizzle, Texture, TextureDesc};
use victory_hle::streamline::Mode;
use victory_loader::PreparedImage;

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

const SDR_MODE: u32 = 0x0615_c100;
const STOCK_SDR_MODE: &str = "abfb5438d8153b6a0b8d08f33f4f0066e5383925b55aacc5f669131f3f51d4cf";
const LEGACY_UI_WIDTH: u32 = 3840;
const LEGACY_UI_HEIGHT: u32 = 2160;
/// The UI memory pool's size in the UI setup at `0x247AD10`: `mov ecx,
/// 0x4000000`, the Series X value (Series S: `0x5200000`, picked by
/// `cmovne` on the title's Series S check).
const UI_POOL: u32 = 0x0247_ad4a;
const TEMPORAL_SCALE: u32 = 0x028f_1e7e;
// The settings collection's copy (`0x1D70750`), which every settings store
// goes through (the init's apply, the runtime updates, the backups): its
// last store of the video block and the `vzeroupper` after it (11 bytes,
// at RVA 0x1D70B98). The video settings start at collection `+0x450`, so
// the legacy UI flag is at `+0x638` (settings `+0x1E8`, byte), the legacy
// UI size at `+0x63C/+0x640` (`+0x1EC/+0x1F0`) and the output size at
// `+0x654/+0x658` (`+0x204/+0x208`). The near-page stub in `pc_settings`
// takes that site's place: the replayed store, then the legacy UI values
// and the session's output size, baked into it when it is written.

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
/// UI targets in one pool, and asserts that no more than 0x1FFFFF of it is
/// left over (`0x247AF25`). Rounded to 2 MiB.
fn ui_pool_size(out_w: u32, out_h: u32) -> Result<u32> {
    Ok(u32::try_from(
        (ui_surface_bytes(LEGACY_UI_WIDTH, LEGACY_UI_HEIGHT)? * 2 + ui_surface_bytes(out_w, out_h)? * 2)
            .next_multiple_of(2 << 20),
    )?)
}

/// The scene's size for an output: the output itself, or with
/// `render_1080p` 1080 lines when the output has more (1920x1080 for a
/// 16:9 output). The title scales both sides by the one temporal scale.
fn scene_size(out_w: u32, out_h: u32, render_1080p: bool) -> (u32, u32) {
    if render_1080p && out_h > 1080 { (out_w * 1080 / out_h, 1080) } else { (out_w, out_h) }
}

/// Patches `image` for an `out_w`x`out_h` output; the scene is drawn at the
/// output's size, or 1080 lines high with `render_1080p` when the output
/// has more. Returns the scene's size. The settings-store stub that goes
/// with it is written after mapping (`pc_settings::apply`).
pub(super) fn prepare(image: &mut PreparedImage, out_w: u32, out_h: u32, render_1080p: bool) -> Result<(u32, u32)> {
    ensure!(
        allow_modded() || image.original_hash.to_hex().as_str() == RETAIL_BUILD,
        "non-stock display output is only known for the retail build {RETAIL_BUILD} (set {ALLOW_MODDED_ENV}=1 to allow a modded copy)"
    );

    // The SDR mode stays at stock 3840x2160: the pause map's targets and the
    // title's screen size follow the layout size, which stays 4K as on
    // Series S. Only checked here.
    ensure!(same(&field::<16>(image, SDR_MODE)?[..], STOCK_SDR_MODE), "unexpected Series X SDR mode");

    // The UI targets are 2560x1440 at every output size (the device setup
    // snaps the output to the nearest mode of the title's table first), so
    // the pool is sized for them: 0x5E00000 (94 MiB). Sized for a wider
    // output (3440x1440: 12.25 MiB more), more than 0x1FFFFF was left over
    // and every start stopped at the pool's check (`int3` at `0x247AF2D`).
    // The stock Series X 64 MiB had no room for the legacy surfaces (the
    // title's allocator asserted, `int3` at `0x56A2AFD`).
    let pool_size = ui_pool_size(DEFAULT.0, DEFAULT.1)?;
    let pool = field::<5>(image, UI_POOL)?;
    ensure!(*pool == [0xb9, 0, 0, 0, 4], "unexpected Series X UI pool size");
    pool[1..].copy_from_slice(&pool_size.to_le_bytes());

    // The output settings as Series S's preset has them (legacy UI flag 1,
    // legacy UI size 3840x2160) are written into the title's settings each
    // time they are stored — by the `pc_settings` near-page stub, which
    // also writes the session's output size into resFS so the game's own
    // Resolution row cannot change it live. The rest of the preset stays
    // Series X.

    let scale = field::<4>(image, TEMPORAL_SCALE)?;
    ensure!(*scale == (2.0f32 / 3.0).to_le_bytes(), "unexpected Series X temporal scene scale");
    let (render_width, render_height) = scene_size(out_w, out_h, render_1080p);
    *scale = (render_height as f32 / out_h as f32).to_le_bytes();
    // The Settings preview panels' viewport (`0x58048D4`) loads the legacy
    // UI size, which is right with the legacy flag set: left stock.
    Ok((render_width, render_height))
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
    if mode != Mode::Quality {
        // The jump leaves the native branch unreached: its load's operand
        // becomes a literal of ours, which the scaled branch loads.
        let literal = NATIVE_LOAD + 4;
        *field::<4>(image, literal)? = mode.scale().to_le_bytes();
        let displacement = literal as i32 - (SCALED_LOAD as i32 + 8);
        *field::<4>(image, SCALED_LOAD + 4)? = displacement.to_le_bytes();
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The pool is two legacy 3840x2160 surfaces and two output surfaces,
    /// rounded up to 2 MiB — for every output size the rows can pick.
    #[test]
    fn ui_pool_covers_two_of_each_surface() {
        for (w, h) in [(1920, 1080), (2560, 1440), (3440, 1440), (3840, 2160)] {
            let surfaces = ui_surface_bytes(LEGACY_UI_WIDTH, LEGACY_UI_HEIGHT).unwrap() * 2
                + ui_surface_bytes(w, h).unwrap() * 2;
            assert_eq!(ui_pool_size(w, h).unwrap(), u32::try_from(surfaces.next_multiple_of(2 << 20)).unwrap());
        }
        // The known 1440p value the stock check was written against.
        assert_eq!(ui_pool_size(DEFAULT.0, DEFAULT.1).unwrap(), 0x05e0_0000);
    }

    /// The scene is the output's size, or 1080 lines with `render_1080p`
    /// when the output has more: one scale for both sides, 3/4 for a 1440p
    /// output (the 1080p-to-1440p image's own).
    #[test]
    fn scene_follows_the_output() {
        for (w, h) in [(1920, 1080), (2560, 1080), (2560, 1440), (3440, 1440), (2560, 1600), (3840, 2160)] {
            assert_eq!(scene_size(w, h, false), (w, h));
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
    /// (not part of the repository): for each output size the pool holds two
    /// legacy 3840x2160 surfaces and two 2560x1440 UI targets, the temporal
    /// scale is the scene's share of the output, and the SDR mode stays stock;
    /// without it, nothing is checked.
    #[test]
    fn patches_the_retail_image_for_each_output_size() {
        let Some(path) = std::env::var_os("VICTORY_DISPLAY_PROFILE_TEST_IMAGE") else {
            return;
        };
        let bytes = std::fs::read(path).unwrap();
        for (out_w, out_h) in [(1920, 1080), (2560, 1440), (3440, 1440), (3840, 2160)] {
            for render_1080p in [false, true] {
                let mut image = victory_loader::prepare(&bytes).unwrap();
                let (rw, rh) = prepare(&mut image, out_w, out_h, render_1080p).unwrap();
                let scene = scene_size(out_w, out_h, render_1080p);
                assert_eq!((rw, rh), scene);
                assert!(same(&field::<16>(&mut image, SDR_MODE).unwrap()[..], STOCK_SDR_MODE));
                let scale = f32::from_le_bytes(*field::<4>(&mut image, TEMPORAL_SCALE).unwrap());
                assert_eq!(scale, rh as f32 / out_h as f32);
                // The UI pool holds two legacy surfaces and two 2560x1440 UI
                // targets, whatever the output.
                let pool = u32::from_le_bytes(*field::<4>(&mut image, UI_POOL + 1).unwrap());
                assert_eq!(pool, ui_pool_size(DEFAULT.0, DEFAULT.1).unwrap());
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
                assert_eq!(f32::from_le_bytes(*field::<4>(&mut image, loaded).unwrap()), mode.scale());
                assert_eq!(f32::from_le_bytes(*field::<4>(&mut image, TEMPORAL_SCALE).unwrap()), mode.scale());
                // The shared constant stays as it was.
                assert_eq!(*field::<4>(&mut image, UPSCALER_SCALE).unwrap(), (2.0f32 / 3.0).to_le_bytes());
                // Patched once, refused.
                assert!(prepare_upscaler(&mut image, mode).is_err());
            }
        }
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
