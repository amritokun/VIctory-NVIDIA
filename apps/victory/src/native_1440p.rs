//! Native 1440p and ultrawide SDR output for the supported Series X retail image (the game,
//! 1.0.2.1): the title presents at 3840x2160 on Series X, its scene drawn at
//! 2560x1440 and scaled up by its own temporal pass. With 1440p asked for
//! (`VICTORY_NATIVE_1440P=1`, or `VICTORY_RENDER_1080P=1` for a 1920x1080
//! scene scaled to 1440p), the image's SDR display mode, the scanout
//! reservation, the temporal scene scale and the Settings viewport load are
//! patched before it is mapped: the title then makes a 1440p output, and no
//! 4K pass runs.
//!
//! Ultrawide profiles instead set separate output and interface dimensions
//! in the title's video settings. This lets the game place HUD elements at
//! the wider bounds at the same scale in both directions.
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
fn same(bytes: &[u8], hash: &str) -> bool {
    blake3::hash(bytes).to_hex().as_str() == hash
}

pub(super) const RETAIL_BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";
pub(super) const WIDTH: u32 = 2560;
pub(super) const HEIGHT: u32 = 1440;
const SDR_MODE: u32 = 0x0615_c100;
const STOCK_SDR_MODE: &str = "abfb5438d8153b6a0b8d08f33f4f0066e5383925b55aacc5f669131f3f51d4cf";
const UI_POOL_SIZE: u32 = 0x0247_ad4a;
const UI_POOL_CHECK: u32 = 0x0247_af25;
const STOCK_UI_POOL_CHECK: &str = "a82361972f2771864a7cf22c0b00e9e84aef1572c945d0c5d93dc3a24177f5b2";
const UI_POOL_ALIGNMENT: u64 = 2 << 20;
const TEMPORAL_SCALE: u32 = 0x028f_1e7e;
const UI_VIEWPORT_LOAD: u32 = 0x0580_48d4;

fn surface_bytes([width, height]: [u32; 2]) -> Result<u64> {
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
    .map_err(|error| anyhow::anyhow!("display surface {width}x{height}: {error:?}"))?;
    Ok(texture.size.next_multiple_of(64 * 1024))
}

/// The title lays out its interface in 2160-line coordinates. Give that canvas
/// the output's aspect so horizontal and vertical UI pixels scale equally.
#[derive(Clone, Copy, Debug)]
pub(super) struct Ultrawide {
    pub output: [u32; 2],
    pub layout: [u32; 2],
}

struct UiPool {
    reserved: u32,
    unused_limit: u32,
}

impl Ultrawide {
    pub fn from_setting(value: &str) -> Result<Self> {
        const UI_HEIGHT: u32 = 2160;
        let [width, height] = victory_hle::console::ultrawide_size(value)
            .with_context(|| format!("unknown Series X ultrawide resolution {value}"))?;
        Ok(Self { output: [width, height], layout: [width * UI_HEIGHT / height, UI_HEIGHT] })
    }

    /// At startup the two output targets can still use the Series X 1440p
    /// defaults. Reserve room for either size, with the two legacy surfaces
    /// at the selected HUD size. The game's slack check needs to account for
    /// the difference if it starts with the smaller targets.
    fn ui_pool(self) -> Result<UiPool> {
        let legacy = 2 * surface_bytes(self.layout)?;
        let requested = 2 * surface_bytes(self.output)?;
        let startup = 2 * surface_bytes([WIDTH, HEIGHT])?;
        let minimum_used = legacy + requested.min(startup);
        let reserved = (legacy + requested.max(startup)).next_multiple_of(UI_POOL_ALIGNMENT);
        let unused_limit = (reserved - minimum_used).max(UI_POOL_ALIGNMENT - 1);
        Ok(UiPool {
            reserved: u32::try_from(reserved)?,
            // The comparison sign-extends its 32-bit immediate.
            unused_limit: i32::try_from(unused_limit)? as u32,
        })
    }

    /// Adapted from Remorc-e's settings-copy fix (upstream PR 541). The SDR
    /// mode describes the output and the video settings set the HUD canvas.
    pub fn prepare(self, image: &mut PreparedImage) -> Result<()> {
        ensure!(image.original_hash.to_hex().as_str() == RETAIL_BUILD, "ultrawide needs the supported retail 1.0.2.1 image");
        ensure!(same(&field::<16>(image, SDR_MODE)?[..], STOCK_SDR_MODE), "unexpected Series X SDR mode");
        ensure!(*field::<5>(image, UI_POOL_SIZE)? == [0xb9, 0, 0, 0, 4], "unexpected Series X UI pool");
        ensure!(same(&field::<9>(image, UI_POOL_CHECK)?[..], STOCK_UI_POOL_CHECK), "unexpected UI pool slack check");
        ensure!(*field::<4>(image, TEMPORAL_SCALE)? == (2.0f32 / 3.0).to_le_bytes(), "unexpected temporal scene scale");
        ensure!(same(&field::<SETTINGS_COPY_LEN>(image, SETTINGS_COPY)?[..], STOCK_SETTINGS_COPY), "unexpected video settings copy");
        ensure!(field::<SETTINGS_CAVE_LEN>(image, SETTINGS_CAVE)?.iter().all(|&b| b == 0xcc), "video settings padding in use");

        let pool = self.ui_pool()?;
        let (body, site) = self.settings_code();
        let mode = field::<16>(image, SDR_MODE)?;
        mode[..4].copy_from_slice(&self.output[0].to_le_bytes());
        mode[4..8].copy_from_slice(&self.output[1].to_le_bytes());
        field::<5>(image, UI_POOL_SIZE)?[1..].copy_from_slice(&pool.reserved.to_le_bytes());
        field::<9>(image, UI_POOL_CHECK)?[2..6].copy_from_slice(&pool.unused_limit.to_le_bytes());
        *field::<4>(image, TEMPORAL_SCALE)? = 1.0f32.to_le_bytes();
        field::<SETTINGS_CAVE_LEN>(image, SETTINGS_CAVE)?[..body.len()].copy_from_slice(&body);
        *field::<SETTINGS_COPY_LEN>(image, SETTINGS_COPY)? = site;
        Ok(())
    }

    /// Replace the last video settings store with the equivalent store and
    /// the five UI/output fields. Restore RSI before returning, preserving
    /// every original register, the flags and the stack.
    fn settings_code(self) -> ([u8; SETTINGS_BODY_LEN], [u8; SETTINGS_COPY_LEN]) {
        let mut body = [0_u8; SETTINGS_BODY_LEN];
        body[..14].copy_from_slice(&[
            0x48, 0x8d, 0xb6, 0x38, 0x06, 0, 0, // lea rsi, [rsi+0x638]
            0xc5, 0xfe, 0x7f, 0x06,              // vmovdqu [rsi], ymm0 (original store)
            0xc6, 0x06, 1,                       // legacy UI flag
        ]);
        let fields = [(4, self.layout[0]), (8, self.layout[1]), (28, self.output[0]), (32, self.output[1])];
        for (store, (offset, value)) in body[14..42].as_chunks_mut::<7>().0.iter_mut().zip(fields) {
            store[..3].copy_from_slice(&[0xc7, 0x46, offset]); // mov dword [rsi+offset], value
            store[3..].copy_from_slice(&value.to_le_bytes());
        }
        body[42..53].copy_from_slice(&[
            0x48, 0x8d, 0xb6, 0xc8, 0xf9, 0xff, 0xff, // lea rsi, [rsi-0x638]
            0xc5, 0xf8, 0x77,                         // vzeroupper (original epilogue)
            0xe9,                                     // jmp to next original instruction
        ]);
        let mut site = [0x90; SETTINGS_COPY_LEN];
        site[0] = 0xe9;
        site[1..5].copy_from_slice(&(SETTINGS_CAVE as i32 - (SETTINGS_COPY as i32 + 5)).to_le_bytes());
        let resume = (SETTINGS_COPY as i32 + site.len() as i32) - (SETTINGS_CAVE as i32 + body.len() as i32);
        body[53..].copy_from_slice(&resume.to_le_bytes());
        (body, site)
    }
}

const SETTINGS_COPY: u32 = 0x01d7_0b98;
const STOCK_SETTINGS_COPY: &str = "9d8829e6720f7624fd7004b8905ccfd6e1d9c6610ec186100f8350e091344038";
const SETTINGS_COPY_LEN: usize = 11;
const SETTINGS_CAVE: u32 = 0x055f_f285;
const SETTINGS_CAVE_LEN: usize = 59;
const SETTINGS_BODY_LEN: usize = 57;
const _: () = assert!(SETTINGS_BODY_LEN <= SETTINGS_CAVE_LEN);

/// Patches `image` for a 2560x1440 output; the scene is drawn at 2560x1440,
/// or at 1920x1080 with `render_1080p`. Returns the scene's size.
pub(super) fn prepare(image: &mut PreparedImage, render_1080p: bool) -> Result<(u32, u32)> {
    ensure!(
        image.original_hash.to_hex().as_str() == RETAIL_BUILD,
        "1440p output is only known for the retail build {RETAIL_BUILD}"
    );

    let mode = field::<16>(image, SDR_MODE)?;
    ensure!(same(&mode[..], STOCK_SDR_MODE), "unexpected Series X SDR mode");
    mode[..4].copy_from_slice(&WIDTH.to_le_bytes());
    mode[4..8].copy_from_slice(&HEIGHT.to_le_bytes());

    // Two 64 KiB-aligned, tiled RGBA8 scanout buffers. The reservation is
    // rounded to 2 MiB, matching the title's allocation check.
    let pool_size = u32::try_from((surface_bytes([WIDTH, HEIGHT])? * 2).next_multiple_of(2 << 20))?;
    let reservation = field::<5>(image, UI_POOL_SIZE)?;
    ensure!(*reservation == [0xb9, 0, 0, 0, 4], "unexpected Series X scanout reservation");
    reservation[1..].copy_from_slice(&pool_size.to_le_bytes());

    let scale = field::<4>(image, TEMPORAL_SCALE)?;
    ensure!(*scale == (2.0f32 / 3.0).to_le_bytes(), "unexpected Series X temporal scene scale");
    let (render_width, render_height) = if render_1080p { (1920, 1080) } else { (WIDTH, HEIGHT) };
    *scale = (render_width as f32 / WIDTH as f32).to_le_bytes();

    // Settings lays out its preview panels with a viewport setter of its
    // own that loads the legacy UI size (3840x2160) even when a 1440p UI
    // surface was made: it reads the selected SDR mode instead.
    let viewport = field::<8>(image, UI_VIEWPORT_LOAD)?;
    ensure!(
        *viewport == [0xc5, 0xfb, 0x10, 0x0d, 0x10, 0xf0, 0x13, 0x05],
        "unexpected Settings viewport size load"
    );
    let displacement = (SDR_MODE as i32) - (UI_VIEWPORT_LOAD as i32 + 8);
    viewport[4..].copy_from_slice(&displacement.to_le_bytes());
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

/// Makes the title render through its FidelityFX upscaler path (renderer 7,
/// as Series S does) with the scene at `mode`'s scale of the output, so that
/// DLSS can take its upscale dispatches over (`victory_hle::modules::fidelityfx`).
/// On Series X the stock title uses its own temporal pass instead and never
/// loads its upscaler. The FidelityFX quality mode the title notes is
/// `mode`'s; the temporal scene scale (the title's own pass, and
/// `prepare`'s 1440p patch) is set to the same scale, as the stock Series X
/// image pairs them (2/3 each). Every patched instruction is checked against
/// the stock bytes first; nothing is written if one differs.
///
/// From DexNom's fork (DexNom/VIctory, `apps/victory/src/native_1440p.rs`,
/// `prepare_fsr_4k`, GPL-3.0-or-later), there for a 4K output; kept here
/// with the 1440p one.
pub(super) fn prepare_upscaler(image: &mut PreparedImage, mode: Mode) -> Result<()> {
    ensure!(
        image.original_hash.to_hex().as_str() == RETAIL_BUILD,
        "the upscaler path is only known for the retail build {RETAIL_BUILD}"
    );
    ensure!(same(&field::<8>(image, RENDERER_SELECTION)?[..], STOCK_RENDERER_SELECTION), "unexpected renderer selection");
    ensure!(same(&field::<14>(image, UPSCALER_SIZING)?[..], STOCK_UPSCALER_SIZING), "unexpected upscaler render size selection");
    ensure!(same(&field::<10>(image, NATIVE_LOAD)?[..], STOCK_NATIVE_LOAD), "unexpected upscaler native scale load");
    ensure!(same(&field::<8>(image, SCALED_LOAD)?[..], STOCK_SCALED_LOAD), "unexpected upscaler scaled load");
    ensure!(*field::<4>(image, UPSCALER_SCALE)? == (2.0f32 / 3.0).to_le_bytes(), "unexpected upscaler scale");
    let temporal = f32::from_le_bytes(*field::<4>(image, TEMPORAL_SCALE)?);
    ensure!(
        temporal == 2.0 / 3.0 || temporal == 1.0,
        "unexpected temporal scene scale {temporal} (stock 2/3, or 1 with the 1440p output)"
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

    #[test]
    fn ultrawide_canvas_keeps_square_pixels() {
        for &(preset, _) in victory_hle::console::SERIES_X_PICTURES {
            let Some([width, height]) = victory_hle::console::ultrawide_size(preset) else {
                continue;
            };
            let mode = Ultrawide::from_setting(preset).unwrap();
            assert_eq!(mode.output, [width, height]);
            assert_eq!(mode.layout[0] * height, width * mode.layout[1]);
            assert!(mode.layout[0] <= 7680);
            let pool = mode.ui_pool().unwrap();
            assert_eq!(u64::from(pool.reserved) % UI_POOL_ALIGNMENT, 0);
            for output in [mode.output, [WIDTH, HEIGHT]] {
                let used = 2 * (surface_bytes(mode.layout).unwrap() + surface_bytes(output).unwrap());
                let unused = u64::from(pool.reserved).checked_sub(used).unwrap();
                assert!(unused <= u64::from(pool.unused_limit));
            }
        }
        assert!(Ultrawide::from_setting("1440").is_err());
    }

    #[test]
    fn ultrawide_ui_pool_accepts_1440p_startup_targets() {
        let mode = Ultrawide::from_setting("3440x1440").unwrap();
        let pool = mode.ui_pool().unwrap();
        // Two 5160x2160 HUD surfaces and two 2560x1440 targets consume
        // 0x7520000 bytes. The old check rejected the resulting slack.
        assert_eq!(pool.reserved, 128 << 20);
        assert_eq!(pool.unused_limit, 0xae_0000);
        assert_eq!(pool.reserved - 0x752_0000, pool.unused_limit);
    }

    #[test]
    fn ultrawide_settings_store_uses_both_sizes() {
        let mode = Ultrawide::from_setting("3440x1440").unwrap();
        let (body, site) = mode.settings_code();
        assert_eq!(&body[11..14], &[0xc6, 0x06, 1]);
        let fields = [(4, 5160_u32), (8, 2160), (28, 3440), (32, 1440)];
        for (instruction, (offset, value)) in body[14..42].as_chunks::<7>().0.iter().zip(fields) {
            assert_eq!(&instruction[..3], &[0xc7, 0x46, offset]);
            assert_eq!(instruction[3..], value.to_le_bytes());
        }
        let to = i32::from_le_bytes(site[1..5].try_into().unwrap());
        assert_eq!((SETTINGS_COPY + 5).wrapping_add_signed(to), SETTINGS_CAVE);
        let back = i32::from_le_bytes(body[53..].try_into().unwrap());
        assert_eq!((SETTINGS_CAVE + body.len() as u32).wrapping_add_signed(back), SETTINGS_COPY + site.len() as u32);
    }

    /// With the retail executable named by `VICTORY_DISPLAY_PROFILE_TEST_IMAGE`
    /// (not part of the repository): the four fields hold what a 1440p
    /// output needs, for both scene sizes; without it, nothing is checked.
    #[test]
    fn patches_the_retail_image_for_1440p() {
        let Some(path) = std::env::var_os("VICTORY_DISPLAY_PROFILE_TEST_IMAGE") else {
            return;
        };
        let bytes = std::fs::read(path).unwrap();
        for (render_1080p, scene) in [(false, (2560, 1440)), (true, (1920, 1080))] {
            let mut image = victory_loader::prepare(&bytes).unwrap();
            assert_eq!(prepare(&mut image, render_1080p).unwrap(), scene);
            let mode = *field::<16>(&mut image, SDR_MODE).unwrap();
            assert_eq!(mode[..4], WIDTH.to_le_bytes());
            assert_eq!(mode[4..8], HEIGHT.to_le_bytes());
            let scale = f32::from_le_bytes(*field::<4>(&mut image, TEMPORAL_SCALE).unwrap());
            assert_eq!((WIDTH as f32 * scale) as u32, scene.0);
            let load = *field::<8>(&mut image, UI_VIEWPORT_LOAD).unwrap();
            let disp = i32::from_le_bytes(load[4..].try_into().unwrap());
            assert_eq!(UI_VIEWPORT_LOAD.wrapping_add(8).wrapping_add_signed(disp), SDR_MODE);
            // Patched once, the image is no longer the stock one: refused.
            assert!(prepare(&mut image, render_1080p).is_err());
        }
    }

    /// With the retail executable (as above): the upscaler path at each
    /// scale, alone (4K output) and after the 1440p patch; the scaled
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
                    prepare(&mut image, false).unwrap();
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
}
