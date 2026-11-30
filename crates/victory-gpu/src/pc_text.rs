//! English text for the PC Settings rows the console build ships without
//! strings, and the hook that serves it to the title.
//!
//! The title's UI looks up every text by key, the joaat of the key's
//! lowercase name, through one function: `0x14375D280` (key -> NUL-terminated
//! UTF-8, or null when none of its loaded dictionaries has the key). The rows
//! VIctory shows (`apps/victory/src/pc_settings.rs`: the Graphics tab, the
//! Video section on the Display tab, Window Mode in adapterIndex's place,
//! the launcher rows in outputIndex's, frameRateLimit's and uiOverlay's, and
//! VIctory's five rows in the hidden members: the console's quality preset,
//! the graphics settings' two hidden enums and the Display structure's two
//! hidden bools)
//! name keys that the console dictionaries lack, so their labels,
//! descriptions and headers would be blank. The patch at that function's
//! first instruction
//! answer as the title's own. When VIctory has no text for the key, the cave
//! runs the title's lookup as before.
//!
//! Four sources answer, in this order:
//!
//! - `TEXT` holds the English for the keys of VIctory's own that the rows
//!   name: the Graphics tab's and its sections' titles, the Video and the
//!   launcher rows, and the keys [`LABELS`] gives the rows built without a
//!   label. It is fixed and built at compile time.
//! - The stock Graphics rows' English is `victory_core::settings::stock_labels`'s
//!   (#1382: the 69 rows with a label ID, the help of the rows without a help
//!   ID, two group headings and the eight nameless rows). `WORDING` holds
//!   the English #1981 wrote for 64 of the rows first, and wins for their IDs,
//!   so the menu reads as it did; every other ID `stock_labels` has is
//!   answered from its tables (`STOCK`, built the first time it is asked
//!   for).
//! - The rows register the names of their values the first time they are
//!   built, one per [`value_key`] ([`register`]): every resolution, refresh
//!   rate, window mode and vSync, and the launcher rows' values (frame
//!   generation levels and types, DLSS models). The rows' steppers show
//!   their value looked up as a text key, and their values are those keys.
//! - The stock Graphics rows' descriptions, with what a change comes to
//!   this run appended ([`stock_rows`]: the next start's, or nothing can
//!   take it), from `STOCK_ROWS`, built once when `apps/victory`'s
//!   `pc_settings` says which it is; the render-scaling row's says too where
//!   the start applied a kept value of it at another share than the one
//!   saved, for the session's output ([`stock_scaling_fitted`]).
//!
//! Every text lookup of the title passes through the hook, the game's own
//! texts included, and most of them are misses here. So a lookup takes no lock
//! and allocates nothing, after the first (which builds `STOCK`): binary
//! searches, then a probe that a free slot ends.
//! (A diagnostics build also logs each key the first time it is asked for.)

use std::ffi::CStr;
use std::io::Write;
use std::ptr;
use std::sync::atomic::{AtomicPtr, AtomicU32, Ordering};
use std::sync::{LazyLock, Mutex, OnceLock, PoisonError};

use victory_core::settings::{stock_labels, Text};

/// The title's text lookup (`GetTextFromKey(cache, key, missPolicy)`), where
/// [`text_cave`] is entered from.
pub const TEXT_SITE_RVA: u32 = 0x0375_d280;

/// The bytes at [`TEXT_SITE_RVA`] in the retail build: the lookup's whole
/// prologue (`push rsi; push rdi; push rbx; sub rsp, 0x40`). The site's jump
/// displaces them and [`text_cave`] runs them again.
pub const TEXT_SITE_STOCK: &[u8] = &[0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x40];

/// The text-key hash computed in pieces, so a key need not be built first
/// ([`value_key`]): joaat over the lowercased bytes, as the title hashes its
/// text keys, or over the bytes as written, as it hashes a setting's name.
#[derive(Clone, Copy)]
struct Joaat(u32);

impl Joaat {
    const fn new() -> Self {
        Joaat(0)
    }

    const fn push(self, byte: u8) -> Self {
        let mut h = self.0.wrapping_add(byte as u32);
        h = h.wrapping_add(h << 10);
        Joaat(h ^ (h >> 6))
    }

    /// Feeds `bytes`, each lowercased first.
    const fn feed(self, bytes: &[u8]) -> Self {
        let mut h = self;
        let mut i = 0;
        while i < bytes.len() {
            h = h.push(bytes[i].to_ascii_lowercase());
            i += 1;
        }
        h
    }

    /// Feeds `bytes` as written.
    const fn feed_as_written(self, bytes: &[u8]) -> Self {
        let mut h = self;
        let mut i = 0;
        while i < bytes.len() {
            h = h.push(bytes[i]);
            i += 1;
        }
        h
    }

    const fn finish(self) -> u32 {
        let mut h = self.0;
        h = h.wrapping_add(h << 3);
        h ^= h >> 11;
        h.wrapping_add(h << 15)
    }
}

/// The text-key hash of `key`: joaat over its lowercased bytes, as the
/// title hashes its text keys.
pub const fn joaat(key: &str) -> u32 {
    Joaat::new().feed(key.as_bytes()).finish()
}

/// The title's hash of a setting's member name: joaat over the name as
/// written, without the lowercasing a text key gets ([`LABELS`]).
pub(crate) const fn member(name: &str) -> u32 {
    Joaat::new().feed_as_written(name.as_bytes()).finish()
}

/// `entries` sorted by hash for [`lookup`]'s binary search. A test
const fn by_hash<const N: usize>(mut entries: [(u32, &'static CStr); N]) -> [(u32, &'static CStr); N] {
    let mut i = 1;
    while i < N {
        let mut j = i;
        while j > 0 && entries[j - 1].0 > entries[j].0 {
            let swap = entries[j - 1];
            entries[j - 1] = entries[j];
            entries[j] = swap;
            j -= 1;
        }
        i += 1;
    }
    entries
}

/// The header key of the section the Display structure's two hidden bools
/// make on the Display tab (the Upscaler and DLSS Quality rows',
/// `apps/victory/src/pc_settings.rs`): the retail image holds the key's
/// hash only (the group's header attribute), not its name.
pub const UPSCALING_HEADER: u32 = 0x6deb_707c;

/// The English for the keys of VIctory's own that the rows name, each hashed
/// from the key's name but the one whose name the retail image does not
/// hold ([`UPSCALING_HEADER`]). The stock Graphics rows' English is
/// [`WORDING`]'s and `stock_labels`'s.
static TEXT: &[(u32, &CStr)] = &by_hash([
    // The Graphics tab's title, and the header of its Graphics section.
    (joaat("pm_scr_graphics"), c"Graphics"),
    (joaat("pm_scr_advanced_graphics"), c"Advanced Graphics"),
    // The video rows' section, which `pc_settings` moves to the Display tab.
    (joaat("pm_pane_vid"), c"Video"),
    // The video rows. adapterIndex's row shows the Window Mode label, and
    // outputIndex's and frameRateLimit's the launcher's rows below. VSync's,
    // Triple Buffering's and Adapter's stock rows are [`WORDING`]'s.
    (joaat("vid_window_mode"), c"Window Mode"),
    (
        joaat("vid_window_mode_desc"),
        c"Choose whether the game is shown in a window, in a borderless window or across the whole display. Applies when Settings is left, at once, without changing the game's own settings.",
    ),
    (joaat("vid_resolution"), c"Resolution"),
    (
        joaat("vid_resolution_desc"),
        c"Choose the resolution the game outputs. A new resolution is saved when Settings is left and applies the next time the game starts.",
    ),
    (joaat("vid_refresh"), c"Refresh Rate"),
    (
        joaat("vid_refresh_desc"),
        c"The refresh rate the display is switched to in Fullscreen, at its current resolution, when Settings is left: at once, without changing the game's own settings. 60 Hz, Windowed and Borderless keep the desktop's refresh rate.",
    ),
    (joaat("vid_framerate_limit"), c"Frame Rate Limit"),
    (joaat("vid_framerate_limit_desc"), c"The highest frame rate the game runs at."),
    // The launcher's own rows: outputIndex's (the Monitor row's member,
    // relabelled), frameRateLimit's and uiOverlay's.
    (joaat("vid_framegen"), c"DLSS Frame Generation"),
    (
        joaat("vid_framegen_desc"),
        c"Generates extra frames between the game's own. Off, or how many frames are shown for each one the game renders; which kind runs is the Frame Generation Type row's. Applies when Settings is left: at once where frame generation was on or made ready at the start, else at the next start.",
    ),
    (joaat("vid_fg_type"), c"Frame Generation Type"),
    (
        joaat("vid_fg_type_desc"),
        c"Which frame generation runs: Auto picks DLSS where the graphics card has it and AMD FSR 3 where it does not; FSR 3 shows 2X whatever the level is. Applies as the DLSS Frame Generation row does; experimental FSR 4, which uses AMD's own upscaler in place of DLSS, at the next start.",
    ),
    (joaat("vid_dlss_model"), c"DLSS Model"),
    (
        joaat("vid_dlss_model_desc"),
        c"The DLSS upscaler's model: Default leaves the choice to the driver; Auto picks it by the DLSS mode (M for Performance, L for Ultra Performance, K for the rest); K, J, M and L name one. Applies when Settings is left, at once while DLSS runs, else at the next start.",
    ),
    // VIctory's five rows on the hidden members: the console's quality
    // preset, the graphics settings' two hidden enums and the Display
    // structure's two hidden bools (`apps/victory/src/pc_settings.rs`).
    (joaat("vid_console"), c"Console"),
    (
        joaat("vid_console_desc"),
        c"Which console the game runs as: Series X, the fuller picture, or Series S, faster and softer. The game reads the console type once, at the start, to choose its renderer, memory heaps and pools, so a change is saved when Settings is left and applies at the next start.",
    ),
    (joaat("vid_series_x_picture"), c"Series X Picture"),
    (
        joaat("vid_series_x_picture_desc"),
        c"The Series X picture: 2560x1440, 3840x2160, or 1080p to 1440p, a 1920x1080 scene the game upscales to 1440p. A change is saved when Settings is left and applies the next time the game starts.",
    ),
    (joaat("vid_series_s_resolution"), c"Series S Render Resolution"),
    (
        joaat("vid_series_s_resolution_desc"),
        c"The size of the scene the Series S profile draws, upscaled to its 1920x1080 picture: the game's own 1280x720, or smaller, faster and softer. Each size is a DLSS mode, which changes with it. A change is saved when Settings is left and applies the next time the game starts.",
    ),
    (joaat("vid_upscaler"), c"Upscaler"),
    (
        joaat("vid_upscaler_desc"),
        c"What upscales the scene to the picture: DLSS, whose mode is the DLSS Quality row's; Title, the game's own upscaler; or Auto. The renderer and NVIDIA's Streamline are set up before the game starts, so a change is saved when Settings is left and applies at the next start.",
    ),
    (joaat("vid_dlss_quality"), c"DLSS Quality"),
    (
        joaat("vid_dlss_quality_desc"),
        c"The DLSS mode: how large a scene DLSS builds the picture from. Quality looks best and Ultra Performance is fastest; DLAA draws the scene at the picture's full size. A change is saved when Settings is left and applies the next time the game starts. On Series S it is the render resolution's mode, and changes with that row.",
    ),
    // The header of the section the two bools make on the Display tab.
    (UPSCALING_HEADER, c"Upscaling"),
    // The Advanced Graphics rows the title builds without a label ([`LABELS`]).
    (joaat("vx_texture_streaming_quality"), c"Texture Streaming Quality"),
    (
        joaat("vx_texture_streaming_quality_desc"),
        c"How much texture detail is streamed in ahead of time. Higher settings use more video memory.",
    ),
    (joaat("vx_lens_flare_resolution"), c"Lens Flare Resolution Divider"),
    (
        joaat("vx_lens_flare_resolution_desc"),
        c"Lens flares are drawn at the screen resolution divided by two to this power. Higher values cost less and look softer.",
    ),
    (joaat("vx_ped_max_texture_quality"), c"Pedestrian Texture Quality"),
    (joaat("vx_ped_max_texture_quality_desc"), c"The highest texture detail of pedestrians."),
    (joaat("vx_sharpen"), c"Sharpening"),
    (joaat("vx_sharpen_desc"), c"Sharpens the picture, as strongly as Sharpening Intensity says."),
    (joaat("vx_water_reflection_width"), c"Water Reflection Width"),
    (joaat("vx_water_reflection_width_desc"), c"The width, in pixels, of the image water reflections are drawn into."),
    (joaat("vx_water_reflection_height"), c"Water Reflection Height"),
    (joaat("vx_water_reflection_height_desc"), c"The height, in pixels, of the image water reflections are drawn into."),
]);

/// #1981's English for the stock Graphics rows, by the IDs their label and
/// description attributes hold in the retail image (the Graphics section's
/// descriptors `0x6C368E0..=0x6C36970`, the Advanced Graphics section's
/// `0x6C370A0..=0x6C37300`; the video rows' keys are known by name), each
/// with the row's member named beside it. A key whose name is known is hashed
/// from that name. The members' names are known only as hashes too, and were
/// matched by hashing candidate names.
///
/// `stock_labels` has English for these rows too, which this wording
/// precedes: an ID here is answered from here, never from [`STOCK`], so the
/// menu reads as it did. To change such a row's English, change it here; to
/// take `stock_labels`'s, delete its entries here. A test keeps the tables
/// apart: every ID here is one `stock_labels` has, and none is in [`TEXT`].
static WORDING: &[(u32, &CStr)] = &by_hash([
    // The Graphics section's rows, in the title's order (by member name).
    (0x6896_de76, c"Ambient Lighting Quality"), // ambientLightingQuality
    (0x0651_dd7e, c"The quality of the soft light that fills areas in shade."),
    (0x19c1_ad65, c"Anisotropic Filtering"), // anisotropicFiltering
    (
        0xbc82_3ad0,
        c"Keeps textures sharp when they are seen at an angle, such as roads stretching into the distance.",
    ),
    (joaat("gfx_desired_fps"), c"Target Frame Rate"), // desiredFPS
    (joaat("gfx_desired_fps_desc"), c"The frame rate the game aims for."),
    (0x8916_3eb1, c"Shadow Quality"), // directionalShadowQuality
    (0x713d_c7eb, c"The quality of shadows cast by the sun and moon."),
    (joaat("gfx_fsr"), c"FSR Quality"), // fsrQuality
    (joaat("gfx_fsr_desc"), c"The quality mode of AMD FidelityFX Super Resolution upscaling."),
    (joaat("gfx_global_illumination_quality"), c"Global Illumination Quality"), // globalIlluminationQuality
    (
        joaat("gfx_global_illumination_quality_desc"),
        c"The quality of light bouncing off surfaces onto their surroundings.",
    ),
    (joaat("gfx_master_quality_preset"), c"Quality Preset"), // graphicsQualityPreset
    (joaat("gfx_master_quality_preset_desc"), c"The overall graphics quality."),
    (joaat("gfx_hair_quality"), c"Hair Quality"), // hairQuality
    (joaat("gfx_hair_quality_desc"), c"The detail of hair."),
    (0x3fd4_5547, c"Lighting Quality"), // lightingQuality
    (0x4c71_6b1d, c"The quality of lights and the light they cast."),
    (0x82cb_a269, c"Local Shadow Quality"), // localShadowQuality
    (
        0x2fe9_195e,
        c"The quality of shadows cast by street lights, headlights and other nearby lights.",
    ),
    (0xb96b_da6d, c"Mirror Quality"), // mirrorQuality
    (0x104a_c344, c"The detail of reflections in mirrors."),
    (0x544b_440f, c"Particle Quality"), // particleQuality
    (0x965f_44b5, c"The detail of particle effects such as smoke, sparks and fire."),
    (0xcd67_6af6, c"Reflection Quality"), // reflectionQuality
    (0xe8f5_471e, c"The quality of reflections on shiny surfaces."),
    (0xfa0f_3db5, c"Subsurface Scattering Quality"), // subsurfaceScatterQuality
    (0x4e4c_6a04, c"The quality of light passing beneath the surface of skin and other soft materials."),
    (joaat("gfx_shader_taa"), c"Temporal Anti-Aliasing"), // taa
    (joaat("gfx_shader_taa_desc"), c"Smooths jagged edges using information from earlier frames."),
    (joaat("gfx_tessellation"), c"Tessellation"), // tessellation
    (joaat("gfx_tessellation_desc"), c"Adds geometric detail to surfaces."),
    (0x78f7_6acc, c"Texture Quality"), // textureQuality
    (0xf3ad_0f6f, c"The resolution of textures. Higher settings use more video memory."),
    (0x893e_9ed3, c"Volumetrics Quality"), // volumetricsQuality
    (0x3591_e44e, c"The quality of volumetric effects such as fog and light shafts."),
    (0xc43d_3b9f, c"Water Quality"), // waterQuality
    (0x0026_e7f8, c"The detail of water and its effects."),
    // The Advanced Graphics section's rows, in the title's order. The rows
    // only `stock_labels` has English for ("Ray tracing BVH quality",
    // "Parallax occlusion mapping", "Upscaling mode" and "Wave simulation
    // quality": label keys 0x328DC9F4, 0x601B87D8, 0x0BF61C5C and
    // 0x4B91C0F1) are answered from it. The members without a label
    // attribute get their keys from `LABELS`.
    (0xd1cc_b6de, c"Async Compute"), // asyncComputeEnabled
    (
        0x133d_df31,
        c"Runs some rendering work alongside the rest on the graphics card, which usually raises the frame rate.",
    ),
    (0x21ea_1218, c"Alpha Transmission"), // alphaTransmission (no description)
    (0x29cb_2e71, c"Damage Models"), // damageModelsEnabled
    (0xa16c_8c72, c"Shows detailed damage on vehicles and objects."),
    (0xc527_c1e7, c"Decal Quality"), // decalQuality
    (0xdbb5_0da8, c"The detail of decals such as bullet holes, scorch marks and blood."),
    (0x32ac_bb73, c"Deep Surface Quality"), // deepsurfaceQuality
    (0x0406_ae28, c"The quality of mud, sand and snow that feet and wheels sink into and leave tracks in."),
    (0x053f_8e3b, c"Screen Space Shadow Quality"), // directionalScreenSpaceShadowQuality
    (0x64b6_7320, c"The quality of the fine contact shadows of the sun and moon, traced on the screen."),
    (0x1e97_cf85, c"FSR Sharpness"), // fsrSharpen
    (0xf45e_fb84, c"How strongly AMD FidelityFX Super Resolution sharpens the upscaled picture."),
    (joaat("gfx_furdisplayquality"), c"Fur Quality"), // furDisplayQuality
    (joaat("gfx_furdisplayquality_desc"), c"The detail of fur on animals and clothing."),
    (joaat("gfx_grass_lod"), c"Grass Level of Detail"), // grassLod
    (joaat("gfx_grass_lod_desc"), c"How far away grass keeps its full detail."),
    (0xf77d_32f9, c"Hair Memory Budget"), // hairGpuMemoryBudget
    (0x75f8_0ed6, c"The video memory set aside for hair. Higher settings keep more hair in full detail."),
    (0x8df8_8222, c"Hair Simulation Quality"), // hairSimulationQuality
    (0x4cad_0abe, c"The quality of hair's movement."),
    (0xb95f_c799, c"Geometry Level of Detail"), // lodScale
    (
        0x3a79_f82a,
        c"How far away objects keep their full detail. Higher settings cost more performance.",
    ),
    (0xd6ce_6581, c"Motion Blur"), // motionBlur
    (0xbe0d_49f4, c"Blurs the picture during fast movement."),
    (0x4d02_1b51, c"Particle Lighting Quality"), // particleLightingQuality
    (0x17ff_61df, c"The quality of lighting on smoke, dust and other particle effects."),
    (joaat("rtdirectionalshadows"), c"Ray-Traced Sun Shadows"), // rtDirectionalShadows (no description)
    (joaat("rtlocalshadows"), c"Ray-Traced Local Shadows"), // rtLocalShadows (no description)
    (joaat("rtlodlightshadows"), c"Ray-Traced Distant Light Shadows"), // rtLODLightShadows (no description)
    (joaat("rtdynamicshadows"), c"Ray-Traced Dynamic Shadows"), // rtDynamicShadows (no description)
    (0x75c7_0485, c"Scattering Volume Quality"), // scatteringVolumeQuality
    (0xd196_8c6c, c"The quality of light scattering through fog and haze."),
    (0xe0b5_f504, c"Alpha Shadow Quality"), // shadowAlphaShadowQuality
    (0xaa79_3d00, c"The quality of the shadows of see-through details such as leaves and fences."),
    (0xe79c_3f8f, c"Tinted Shadows"), // shadowAlphaTintedShadows
    (0x9d5c_3548, c"See-through colored objects, such as stained glass, cast colored shadows."),
    (0x2282_abf1, c"Grass Shadows"), // shadowGrassShadows
    (0xaf06_fc15, c"The quality of the shadows grass casts."),
    (0xe0fd_16f8, c"Long Shadows"), // shadowLongShadows
    (0x29c3_9892, c"Shadows reach further when the sun is low."),
    (0x6834_d987, c"Particle Shadows"), // shadowParticleShadows
    (0x41f7_2f8c, c"Smoke, dust and other particle effects cast shadows."),
    (0x73c2_58a0, c"Soft Shadows"), // shadowSoftShadows
    (0xb520_3db4, c"How soft the edges of shadows are."),
    (0x9fc8_6f40, c"Sharpening Intensity"), // sharpenIntensity
    (0xd822_7d6b, c"How strongly the picture is sharpened."),
    (0x9c47_ea42, c"Terrain Quality"), // terrainQuality
    (0x6aba_c474, c"The detail of the ground and the landscape."),
    (0x0a00_2f12, c"Terrain Shadow Quality"), // terrainShadowQuality
    (0xdb35_8169, c"The quality of the shadows the landscape casts."),
    (0xba2b_2657, c"Tree Quality"), // treeQuality
    (0xffeb_863e, c"The detail of trees."),
    (0xa178_3cb0, c"Tree Tessellation"), // treeTessellationEnabled
    (0x2468_2e0b, c"Adds geometric detail to trees."),
    (0x479c_9364, c"Vehicle Level of Detail"), // vehicleLodBias
    (0x4cc0_bc67, c"How far away vehicles keep their full detail."),
    (0xaadb_87cf, c"Volumetric Lighting Quality"), // volumetricsLightingQuality
    (0x0612_7053, c"The quality of light in fog, smoke and light shafts."),
    (0x8a44_6cc3, c"Volumetric Raymarch Quality"), // volumetricsRaymarchQuality
    (0xd683_24f2, c"How finely fog and light shafts are traced."),
    (0xdaf1_5de8, c"Unlocked Volumetric Raymarch Resolution"), // volumetricsRaymarchResolutionUnclamped
    (0x7be6_9fcf, c"Traces fog and light shafts at full resolution instead of a reduced one."),
    (0x0bd3_a384, c"Water Lighting Quality"), // waterLightingQuality
    (0x70a9_f115, c"The quality of lighting on water."),
    (joaat("gfx_water_reflection_ssr"), c"Water Screen Space Reflections"), // waterReflectionSSR
    (joaat("gfx_water_reflection_ssr_desc"), c"Water also reflects what is on the screen."),
    (0x24cb_1f6c, c"Water Reflection Quality"), // waterReflectionQuality
    (0x4d14_a412, c"The quality of reflections on water."),
    (0x3df5_6743, c"Water Refraction Quality"), // waterRefractionQuality
    (0xcf76_9761, c"The quality of what is seen through water."),
    (0xd5c4_a187, c"Water Physics Quality"), // waterSimulationQuality
    (0xa7f0_9a54, c"The quality of waves and the water's movement."),
    (0xca83_aa05, c"Water Tessellation Quality"), // waterTessellationQuality
    (0x8956_da84, c"The geometric detail of the water's surface."),
    (0xac7d_ca88, c"World Height Shadow Quality"), // worldHeightShadowQuality
    (0x7444_526c, c"The quality of the shadows hills and tall buildings cast over long distances."),
    (0x9781_55a1, c"Map Anti-Aliasing"), // mapMSAA
    (0x8d01_bf56, c"Smooths jagged edges on the map."),
    // The Video section's stock rows, which are the stock Graphics tab's
    // last with a label: Display adapter, Triple buffering and V-Sync, by
    // their keys' names. The Monitor row between the first two is only
    // `stock_labels`'s.
    (joaat("vid_adapter"), c"Adapter"),
    (joaat("vid_adapter_desc"), c"The graphics adapter the game runs on."),
    (joaat("vid_vsync"), c"VSync"),
    (
        joaat("vid_vsync_desc"),
        c"Synchronizes the frame rate with the display's refresh rate to prevent screen tearing.",
    ),
    (joaat("triple_buffer"), c"Triple Buffering"),
    (
        joaat("triple_buffer_desc"),
        c"Lets more finished frames wait for the display: smoother motion with VSync on, at some cost in input latency. On keeps eight buffers, off two. Applies when Settings is left, at once, without changing the game's own settings; frame generation keeps its own buffering.",
    ),
]);

/// The settings rows the title builds without a label or description: the
/// Advanced Graphics members whose attributes name none (`sharpenEnabled`
/// has no attributes at all), and uiOverlay, the DLSS Model row's member.
/// `apps/victory/src/pc_settings.rs` gives their widgets these keys as they
/// are made. Each is `(member name hash, label key, description key)`, in
/// the title's order. A member name hash is the title's hash of the
/// setting's name as written (`member`). The keys are VIctory's own:
/// #1382's for the two rows it named by their place
/// (`pedPropMaxTextureQuality`, `imposterQuality`), answered from
/// `STOCK`; #1981's for the rest, answered by `TEXT`.
pub const LABELS: [(u32, u32, u32); 9] = [
    (member("textureStreamingQuality"), joaat("vx_texture_streaming_quality"), joaat("vx_texture_streaming_quality_desc")),
    (member("lensFlaresScreenResDivExponent"), joaat("vx_lens_flare_resolution"), joaat("vx_lens_flare_resolution_desc")),
    (member("pedMaxTextureQuality"), joaat("vx_ped_max_texture_quality"), joaat("vx_ped_max_texture_quality_desc")),
    (member("pedPropMaxTextureQuality"), joaat("victory_stock_accessory_textures"), joaat("victory_stock_accessory_textures_desc")),
    (member("sharpenEnabled"), joaat("vx_sharpen"), joaat("vx_sharpen_desc")),
    (member("imposterQuality"), joaat("victory_stock_distant_objects"), joaat("victory_stock_distant_objects_desc")),
    (member("waterReflectionResX"), joaat("vx_water_reflection_width"), joaat("vx_water_reflection_width_desc")),
    (member("waterReflectionResY"), joaat("vx_water_reflection_height"), joaat("vx_water_reflection_height_desc")),
    (member("uiOverlay"), joaat("vid_dlss_model"), joaat("vid_dlss_model_desc")),
];

/// The stock rows' extra help, `(row label key, description key)`: the
/// rows whose attributes name a label but no description. `apps/victory`'s
/// settings page gives a widget whose description key is still 0 the
/// matching entry's, so those rows show VIctory's help. The keys are
/// VIctory's own (`victory_stock_*_desc`), answered from [`STOCK`].
pub const EXTRA_HELP: [(u32, u32); 5] = [
    (0x21ea_1218, joaat("victory_stock_alpha_transmission_desc")),
    (0x1501_c237, joaat("victory_stock_rt_sun_shadows_desc")),
    (0x24e6_fd43, joaat("victory_stock_rt_local_shadows_desc")),
    (0x7eb7_28dd, joaat("victory_stock_rt_distant_light_shadows_desc")),
    (0x8ef0_e277, joaat("victory_stock_rt_dynamic_shadows_desc")),
];

/// The untitled stock groups' headings, `(a row label key the group holds,
/// heading key)`: the Display group's scale and preset rows, the Advanced
/// group's frame generation and v-sync rows. `apps/victory`'s settings page
/// writes the matching heading's key into a group that holds one of those
/// rows and has no title of its own. The keys are VIctory's own
/// (`victory_stock_group_*`), answered from [`STOCK`].
pub const HEADINGS: [(u32, u32); 2] = [
    (0xff7f_05de, joaat("victory_stock_group_display")),
    (0xd1cc_b6de, joaat("victory_stock_group_advanced")),
];

/// `table`'s, sorted by hash, text for `hash`.
fn lookup(table: &[(u32, &'static CStr)], hash: u32) -> Option<&'static CStr> {
    table.binary_search_by_key(&hash, |&(key, _)| key).ok().map(|at| table[at].1)
}

/// Every text `stock_labels` has: the stock Graphics rows' names and help,
/// the help of the rows without a help ID, the group headings, and the
/// nameless rows' names and help.
fn stock_english() -> impl Iterator<Item = Text> {
    stock_labels::EN
        .iter()
        .flat_map(|row| row.texts())
        .chain(stock_labels::EN_EXTRA_HELP.iter().map(|extra| extra.help))
        .chain(stock_labels::EN_HEADINGS.iter().map(|group| group.heading))
        .chain(stock_labels::EN_UNNAMED.iter().flat_map(|row| [row.name, row.help]))
}

/// `stock_labels`'s English by ID, sorted. Its strings are `str`s, so each
/// is copied once, NUL-terminated, the first time a key is asked for that
/// neither [`TEXT`] nor [`WORDING`] answers; from then on a lookup is a
/// binary search like theirs.
static STOCK: LazyLock<Vec<(u32, &'static CStr)>> = LazyLock::new(|| {
    let mut table: Vec<_> =
        stock_english().map(|text| (text.id(), terminated(text.english()))).collect();
    table.sort_unstable_by_key(|&(id, _)| id);
    table
});

/// What the stock Graphics rows do with a change, for the run: set by
/// `apps/victory`'s `pc_settings` once it knows the session
/// ([`stock_rows`]), before the title asks for any text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StockRows {
    /// `VICTORY_LIVE_RESETS=1`: the title applies them live, through its
    /// device reset; the descriptions say nothing more.
    Live,
    /// The native output path: the guard keeps a change from SetSettings,
    /// it is saved when Settings is left and written into every settings
    /// store at the next start.
    NextStart,
    /// No native output path (Series S, the stock output): the guard keeps
    /// a change from SetSettings and nothing takes it later.
    ReadOnly,
}

/// What the stock Graphics rows' descriptions say of a change under
/// [`StockRows::NextStart`] and [`StockRows::ReadOnly`], appended to each.
const NEXT_START: &str = "A change is saved when Settings is left and applies the next time the game starts.";
const READ_ONLY: &str = "A change cannot be applied in this configuration: the game keeps its current value.";

/// The render-scaling row's (scalingMode's) description key: the row
/// `stock_labels` names "Upscaling mode", between POMQuality's and
/// scatteringVolumeQuality's in the title's order, as the members follow
/// each other.
const SCALING_DESC: u32 = 0xc463_1129;

/// The stock Graphics rows' descriptions with [`NEXT_START`] or
/// [`READ_ONLY`] appended, by description key — and the render-scaling
/// row's with what a start did to a kept value of it ([`fitted_sentence`])
/// when one was fitted: built once by [`stock_rows`], its strings kept as
/// [`STOCK`]'s are, and answered after every other table. Empty under
/// [`StockRows::Live`] and before [`stock_rows`] ran.
static STOCK_ROWS: OnceLock<Vec<(u32, &'static CStr)>> = OnceLock::new();

/// A kept render-scaling value the start applied at another share than the
/// one saved: the share saved and the share the session's output runs, each
/// as the log writes it (`(2, 3)` is 2/3). Set once by
/// [`stock_scaling_fitted`], read when [`stock_rows`] builds.
static FITTED: OnceLock<((u32, u32), (u32, u32))> = OnceLock::new();

/// `share` as the log writes it: `2/3`.
fn share(share: (u32, u32)) -> String {
    format!("{}/{}", share.0, share.1)
}

/// What the render-scaling row's description says of a kept value the start
/// fitted to the session's output: `fitted` the share saved and the share
/// this output runs.
fn fitted_sentence(fitted: ((u32, u32), (u32, u32))) -> String {
    let (saved, runs) = fitted;
    format!("Saved: {}. This output runs {}: {} applies where its scene has no more pixels than 2560x1440.", share(saved), share(runs), share(saved))
}

/// The Video section's rows `stock_labels` has as its last four (Display
/// adapter, Monitor, Triple buffering and V-Sync), by name ID: members of
/// the video struct, not the Graphics tab's rows — their changes go through
/// SetSettings as the title applies them, or are VIctory's own rows'.
const VIDEO_ROWS: [u32; 4] = [0xff7f_05de, 0x51b0_58b3, 0x4399_8925, 0xfb0e_70c2];

/// The description keys of every stock Graphics row: the help IDs
/// `stock_labels` has (the rows with a help ID, the rows without one, the
/// nameless rows'; not the Video section's) and the nameless rows' keys
/// [`TEXT`] answers ([`LABELS`]'s, but uiOverlay's, the DLSS Model row's
/// member).
fn stock_help_keys() -> impl Iterator<Item = u32> {
    stock_labels::EN
        .iter()
        .filter(|row| !VIDEO_ROWS.contains(&row.name_id))
        .map(|row| row.help_id)
        .chain(stock_labels::EN_EXTRA_HELP.iter().map(|extra| extra.help.id()))
        .chain(stock_labels::EN_UNNAMED.iter().map(|row| row.help.id()))
        .chain(LABELS.iter().map(|&(_, _, desc)| desc).filter(|&desc| desc != joaat("vid_dlss_model_desc")))
        .filter(|&id| id != 0)
}

/// Every stock Graphics row's description, as VIctory answers it, with
/// `sentence` appended — and the render-scaling row's, where `fitted` is
/// Some, with [`fitted_sentence`] after it: `(description key, text)`,
/// sorted, each key once.
fn with_sentence(sentence: &str, fitted: Option<((u32, u32), (u32, u32))>) -> Vec<(u32, &'static CStr)> {
    let mut table: Vec<_> = stock_help_keys()
        .filter_map(|key| {
            let text = static_text(key)?;
            let mut text = format!("{} {sentence}", text.to_string_lossy());
            if key == SCALING_DESC
                && let Some(fitted) = fitted
            {
                text.push(' ');
                text.push_str(&fitted_sentence(fitted));
            }
            Some((key, terminated(&text)))
        })
        .collect();
    table.sort_unstable_by_key(|&(key, _)| key);
    table.dedup_by_key(|entry| entry.0);
    table
}

/// Says the start applied a kept render-scaling value at another share than
/// the one saved, `saved` and `runs` the shares as the log writes them: the
/// row's description says both from [`stock_rows`] on. Set before it; the
/// first setting stands.
pub fn stock_scaling_fitted(saved: (u32, u32), runs: (u32, u32)) {
    let _ = FITTED.set((saved, runs));
}

/// Says what the stock Graphics rows do with a change this run
/// ([`StockRows`]): their descriptions, as VIctory answers them, get
/// [`NEXT_START`] or [`READ_ONLY`] appended from now on, built here once —
/// the render-scaling row's with [`fitted_sentence`] too where
/// [`stock_scaling_fitted`] said a value was fitted. The first setting
/// stands.
pub fn stock_rows(mode: StockRows) {
    let sentence = match mode {
        StockRows::Live => return,
        StockRows::NextStart => NEXT_START,
        StockRows::ReadOnly => READ_ONLY,
    };
    let _ = STOCK_ROWS.set(with_sentence(sentence, FITTED.get().copied()));
}

/// VIctory's fixed text for `hash`: [`TEXT`]'s, else the stock Graphics
/// rows': [`WORDING`]'s where it has the ID, else [`STOCK`]'s, else the
/// stock rows' description with its sentence ([`STOCK_ROWS`]).
fn static_text(hash: u32) -> Option<&'static CStr> {
    lookup(TEXT, hash)
        .or_else(|| lookup(WORDING, hash))
        .or_else(|| lookup(&STOCK[..], hash))
        .or_else(|| STOCK_ROWS.get().and_then(|rows| lookup(rows, hash)))
}

/// Slots of the run-time table. The number is a power of two and far more than
/// the rows register (a few dozen names), so most misses end at their first
/// slot.
const SLOTS: usize = 1 << 10;

/// The run-time table uses open addressing on the hash's low bits with linear
/// probing. A slot is taken by storing its text first and then its key (0
/// marks a free slot). A key never moves or leaves its slot. A text is only
/// ever replaced, and the old string stays alive. Readers load the key and
/// then the text, both with acquire ordering, so any key they see has its
/// text.
static KEYS: [AtomicU32; SLOTS] = [const { AtomicU32::new(0) }; SLOTS];
static TEXTS: [AtomicPtr<u8>; SLOTS] = [const { AtomicPtr::new(ptr::null_mut()) }; SLOTS];

/// The registered text for `hash`, or null.
fn registered_text(hash: u32) -> *const u8 {
    let mut slot = hash as usize & (SLOTS - 1);
    for _ in 0..SLOTS {
        match KEYS[slot].load(Ordering::Acquire) {
            0 => break,
            key if key == hash => return TEXTS[slot].load(Ordering::Acquire),
            _ => slot = (slot + 1) & (SLOTS - 1),
        }
    }
    ptr::null()
}

/// What the title's text lookup answers for `hash` when VIctory has a text
/// for it: a NUL-terminated UTF-8 string that stays alive for the process.
/// Null means the title's own dictionaries are asked. [`text_cave`] calls it
/// on the asking thread, which may hold the title's text lock, so it takes no
/// lock and calls nothing of the title's, and allocates nothing after the
/// first call, which builds `STOCK`.
pub extern "win64" fn victory_text(hash: u32) -> *const u8 {
    let text = match static_text(hash) {
        Some(text) => text.as_ptr().cast(),
        None => registered_text(hash),
    };
    #[cfg(feature = "diagnostics")]
    asked(hash, !text.is_null());
    text
}

/// Diagnostics: logs each key the title asks for, the first time it does,
/// and whether VIctory answers it, so a run shows which keys a screen
/// asks for. A set of the keys seen, laid out as the run-time table; a key
/// seen before costs one probe and no write. The one log line per key
/// allocates, which [`victory_text`] otherwise never does.
#[cfg(feature = "diagnostics")]
fn asked(hash: u32, answered: bool) {
    const SEEN_SLOTS: usize = 1 << 15;
    static SEEN: [AtomicU32; SEEN_SLOTS] = [const { AtomicU32::new(0) }; SEEN_SLOTS];
    if hash == 0 {
        return;
    }
    let mut slot = hash as usize & (SEEN_SLOTS - 1);
    for _ in 0..SEEN_SLOTS {
        let seen = SEEN[slot].load(Ordering::Acquire);
        if seen == hash {
            return;
        }
        if seen == 0 {
            match SEEN[slot].compare_exchange(0, hash, Ordering::AcqRel, Ordering::Acquire) {
                Ok(_) => {
                    let by = if answered { "VIctory answers" } else { "left to the title" };
                    tracing::info!("settings text: {hash:#010x} asked, {by}");
                    return;
                }
                Err(seen) if seen == hash => return,
                Err(_) => {}
            }
        }
        slot = (slot + 1) & (SEEN_SLOTS - 1);
    }
}

/// Makes [`victory_text`] answer `text` for `hash` from now on, for the rest
/// of the process. The rows call it for their values' names, under
/// [`value_key`]. Registering the same text again changes nothing. Another
/// text replaces the old one, which stays alive because a reader may hold it.
/// The title reads a text only up to its first NUL, so anything after one is
/// dropped. Hash 0 (no key), a key `static_text` answers (it answers first)
/// and a full table are refused with a log line.
pub fn register(hash: u32, mut text: String) {
    if hash == 0 || static_text(hash).is_some() {
        tracing::warn!("settings text: nothing is registered under {hash:#010x} (no key, or one of VIctory's own)");
        return;
    }
    if let Some(nul) = text.find('\0') {
        text.truncate(nul);
    }
    // Writers take turns; readers never wait.
    static WRITE: Mutex<()> = Mutex::new(());
    let _one = WRITE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut slot = hash as usize & (SLOTS - 1);
    for _ in 0..SLOTS {
        match KEYS[slot].load(Ordering::Acquire) {
            0 => {
                TEXTS[slot].store(leak(text), Ordering::Release);
                KEYS[slot].store(hash, Ordering::Release);
                return;
            }
            key if key == hash => {
                // SAFETY: a taken slot holds a leaked NUL-terminated string.
                let old = unsafe { CStr::from_ptr(TEXTS[slot].load(Ordering::Acquire).cast()) };
                if old.to_bytes() != text.as_bytes() {
                    TEXTS[slot].store(leak(text), Ordering::Release);
                }
                return;
            }
            _ => slot = (slot + 1) & (SLOTS - 1),
        }
    }
    tracing::warn!("settings text: the table is full, {text:?} is not registered");
}

/// `text`, NUL-terminated and alive for the rest of the process.
fn leak(mut text: String) -> *mut u8 {
    text.push('\0');
    text.leak().as_mut_ptr()
}

/// `english`, NUL-terminated and alive for the rest of the process.
fn terminated(english: &str) -> &'static CStr {
    let text = format!("{english}\0").leak();
    CStr::from_bytes_with_nul(text.as_bytes()).expect("a NUL in the English")
}

/// How many values a row's keys leave room for ([`value_key`]).
pub const ROW_VALUES: u32 = 0x1000;

/// The text key under which [`victory_text`] answers the name of the value at
/// `index` (below [`ROW_VALUES`]) of the row `row`, once the rows have
/// [registered](register) it. `row` is the row's member name hash. A row's
/// keys follow each other, the first key plus the index, because the
/// stepper steps through them as its value: the first is the joaat of
/// `victory_row_<row as 8 hex digits>`, its low 12 bits cleared and moved
/// into `0x4000_0000..0x8000_0000`, so no key is 0 and the stepper's range
/// never crosses a sign. If any key of the row's room is one `static_text`
/// answers, a `_` is appended to the name until none is. No allocation once
/// `STOCK` is built.
pub fn value_key(row: u32, index: u32) -> u32 {
    let mut name = [0u8; 20]; // "victory_row_" + 8
    let mut rest = &mut name[..];
    // Cannot fail: the name fits.
    let _ = write!(rest, "victory_row_{row:08x}");
    let len = 20 - rest.len();
    let mut key = Joaat::new().feed(&name[..len]);
    loop {
        let first = key.finish() & 0x3fff_f000 | 0x4000_0000;
        let room = first..first + ROW_VALUES;
        let tables = [TEXT, WORDING, &STOCK[..]];
        let taken = tables.into_iter().flatten().any(|&(hash, _)| room.contains(&hash));
        if !taken {
            return first + index;
        }
        key = key.feed(b"_");
    }
}

/// The cave the patch at [`TEXT_SITE_RVA`] jumps to. It is written at
/// `cave_va` (within `rel32` reach of the image) for the lookup at `site_va`,
/// and calls `host`, the address of [`victory_text`]. The key (`edx`) goes to
/// `host` in `ecx`. A non-null answer is returned as the lookup's own.
/// Otherwise the lookup runs as it would have: its three arguments are
/// restored, its prologue ([`TEXT_SITE_STOCK`]) runs, and the cave jumps back
/// past it. `rsp` is aligned at the call (three pushes on top of the return
/// address) and has the 32 bytes of shadow space. `host` keeps the
/// non-volatile registers. The cave clobbers only volatile ones, and the
/// lookup reads none of those besides its arguments (it zeroes `r9` itself).
pub fn text_cave(cave_va: usize, site_va: usize, host: usize) -> Vec<u8> {
    let mut c = vec![
        0x51, // push rcx                ; cache
        0x52, // push rdx                ; key
        0x41, 0x50, // push r8           ; miss policy
        0x48, 0x83, 0xec, 0x20, // sub rsp, 0x20
        0x89, 0xd1, // mov ecx, edx      ; key
        0x48, 0xb8, // mov rax, host
    ];
    c.extend((host as u64).to_le_bytes());
    c.extend([
        0xff, 0xd0, // call rax
        0x48, 0x83, 0xc4, 0x20, // add rsp, 0x20
        0x41, 0x58, // pop r8
        0x5a, // pop rdx
        0x59, // pop rcx
        0x48, 0x85, 0xc0, // test rax, rax
        0x74, 0x01, // jz .stock
        0xc3, // ret                     ; VIctory's text
    ]);
    c.extend_from_slice(TEXT_SITE_STOCK); // .stock: the displaced prologue
    let back = (site_va + TEXT_SITE_STOCK.len()) as i64 - (cave_va + c.len() + 5) as i64;
    c.push(0xe9); // jmp past the prologue
    c.extend(i32::try_from(back).expect("text cave out of rel32 reach of the lookup").to_le_bytes());
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The text `victory_text` answers for `hash`, if any.
    fn answer(hash: u32) -> Option<&'static CStr> {
        let text = victory_text(hash);
        // SAFETY: victory_text answers null or a string alive for the process.
        (!text.is_null()).then(|| unsafe { CStr::from_ptr(text.cast()) })
    }

    /// The hash is the title's: these keys' hashes are those that the retail
    /// image holds (the Graphics tab's registration, the rows' label and
    /// description attributes).
    #[test]
    fn keys_hash_as_the_title_does() {
        assert_eq!(joaat("graphics"), 0xbc09_8ed9);
        assert_eq!(joaat("Graphics"), joaat("graphics"));
        assert_eq!(joaat("pm_scr_graphics"), 0x9a46_cdb1);
        assert_eq!(joaat("pm_pane_vid"), 0x28a4_3c76);
        assert_eq!(joaat("vid_window_mode"), 0xe445_328c);
        assert_eq!(joaat("vid_window_mode_desc"), 0xa1c7_1d90);
        assert_eq!(joaat("vid_resolution"), 0xb287_b54a);
        assert_eq!(joaat("vid_refresh_desc"), 0x975c_4ddd);
        assert_eq!(joaat("gfx_master_quality_preset_desc"), 0x07ba_ef5d);
    }

    /// Every entry answers its own text, and no hash appears twice (the binary
    /// search would find only one of them).
    #[test]
    fn every_key_of_the_table_answers_its_text() {
        for table in [TEXT, WORDING] {
            assert!(table.windows(2).all(|pair| pair[0].0 < pair[1].0), "a hash twice in a table");
            for &(hash, text) in table {
                assert_eq!(answer(hash), Some(text), "{hash:#010x}");
            }
        }
        assert_eq!(answer(joaat("pm_scr_graphics")), Some(c"Graphics"));
        assert_eq!(answer(joaat("vid_window_mode")), Some(c"Window Mode"));
        assert_eq!(answer(joaat("pm_scr_display")), None, "the title's own text");
    }

    /// The keys given to the rows without a label answer text, and no
    /// member is named twice. The two #1382 named by their place answer
    /// `stock_labels`'s English under keys of its own.
    #[test]
    fn rows_without_a_label_get_keys_with_text() {
        for (member, label, desc) in LABELS {
            assert!(answer(label).is_some() && answer(desc).is_some(), "{member:#010x}");
            assert_eq!(LABELS.iter().filter(|(m, _, _)| *m == member).count(), 1, "{member:#010x}");
        }
        let row = |name: &str| LABELS.iter().find(|entry| entry.0 == member(name)).expect(name);
        let sharpening = row("sharpenEnabled");
        assert_eq!(answer(sharpening.1), Some(c"Sharpening"));
        let own: Vec<u32> = stock_english().map(|text| text.id()).collect();
        for (name, english) in [
            ("pedPropMaxTextureQuality", "Accessory texture quality"),
            ("imposterQuality", "Distant object quality"),
        ] {
            let &(_, label, desc) = row(name);
            assert!(own.contains(&label) && own.contains(&desc), "{name}: foreign keys");
            assert_eq!(answer(label).map(CStr::to_bytes), Some(english.as_bytes()), "{name}");
        }
    }

    /// The stock Graphics rows' English is `stock_labels`'s, behind #1981's
    /// ([`WORDING`]) where it has the ID: every ID there is one `stock_labels`
    /// has, none of them is in [`TEXT`], and every ID `stock_labels` has
    /// answers #1981's text or its own.
    #[test]
    fn stock_rows_answer_from_stock_labels_behind_the_wording() {
        let stock: Vec<Text> = stock_english().collect();
        for &(hash, _) in WORDING {
            assert!(stock.iter().any(|text| text.id() == hash), "{hash:#010x} is no stock ID");
        }
        for &(hash, _) in TEXT {
            assert!(stock.iter().all(|text| text.id() != hash), "{hash:#010x} is a stock ID");
        }
        assert!(STOCK.windows(2).all(|pair| pair[0].0 < pair[1].0), "an ID twice in stock_labels");
        assert_eq!(STOCK.len(), stock.len());
        for text in stock {
            let id = text.id();
            let got = answer(id).unwrap_or_else(|| panic!("{id:#010x} answers nothing"));
            match lookup(WORDING, id) {
                Some(wording) => assert_eq!(got, wording, "{id:#010x}: #1981's wording wins"),
                None => assert_eq!(got.to_bytes(), text.english().as_bytes(), "{id:#010x}"),
            }
        }
    }

    /// Every stock Graphics row's description gets the sentence appended —
    /// #1981's wording, `stock_labels`' and `TEXT`'s alike — and nothing
    /// else does: no label, no heading, no row of VIctory's.
    #[test]
    fn stock_descriptions_get_the_sentence_appended() {
        let keys: Vec<u32> = stock_help_keys().collect::<std::collections::BTreeSet<_>>().into_iter().collect();
        assert!(keys.len() >= 69, "every stock row with a label has a description: {}", keys.len());
        for named in [joaat("vx_sharpen_desc"), joaat("vx_water_reflection_width_desc"), joaat("victory_stock_alpha_transmission_desc"), 0x0651_dd7e, 0x104a_c344] {
            assert!(keys.contains(&named), "{named:#010x} is a stock row's description");
        }
        for sentence in [NEXT_START, READ_ONLY] {
            let table = with_sentence(sentence, None);
            assert_eq!(table.iter().map(|&(key, _)| key).collect::<Vec<_>>(), keys, "every description key, once, sorted");
            for (key, text) in table {
                let plain = static_text(key).unwrap_or_else(|| panic!("{key:#010x} answers nothing"));
                assert_eq!(text.to_string_lossy(), format!("{} {sentence}", plain.to_string_lossy()), "{key:#010x}");
            }
        }
        for row in stock_labels::EN {
            assert!(!keys.contains(&row.name_id), "{:#010x} is a label", row.name_id);
        }
        for group in stock_labels::EN_HEADINGS {
            assert!(!keys.contains(&group.heading.id()), "a heading");
        }
        for row in stock_labels::EN_UNNAMED {
            assert!(!keys.contains(&row.name.id()), "a nameless row's name");
        }
        assert!(!keys.contains(&joaat("vid_dlss_model_desc")), "the DLSS Model row is not a stock row");
        // The Video section's four rows (the stock table's last) are not the Graphics tab's.
        let video: Vec<_> = stock_labels::EN.iter().filter(|row| VIDEO_ROWS.contains(&row.name_id)).collect();
        assert_eq!(video.len(), 4);
        for row in video {
            assert!(!keys.contains(&row.help_id), "{:#010x} is a Video section row's description", row.help_id);
        }
        // Nothing is set for the run in the tests: the answers stay as they were.
        assert!(STOCK_ROWS.get().is_none());
    }

    /// A kept render-scaling value a start fitted to the session's output is
    /// said in its row's description, after the sentence: the share saved and
    /// the share this output runs, as the log writes them. No other row's
    /// description changes, and nothing is said when nothing was fitted.
    #[test]
    fn a_fitted_render_scaling_is_said_in_its_description() {
        // The row `SCALING_DESC` describes is scalingMode's: `stock_labels`
        // names it "Upscaling mode", between POMQuality's and
        // scatteringVolumeQuality's rows, as the members follow each other.
        let at = stock_labels::EN.iter().position(|row| row.help_id == SCALING_DESC).expect("the render-scaling row");
        assert_eq!(stock_labels::EN[at].name, "Upscaling mode");
        assert_eq!(stock_labels::EN[at + 1].name, "Atmospheric scattering quality");
        let fitted = ((1, 1), (2, 3));
        for sentence in [NEXT_START, READ_ONLY] {
            let plain = with_sentence(sentence, None);
            let noted = with_sentence(sentence, Some(fitted));
            assert_eq!(noted.iter().map(|&(key, _)| key).collect::<Vec<_>>(), plain.iter().map(|&(key, _)| key).collect::<Vec<_>>(), "the same keys, once, sorted");
            for (&(key, was), &(_, is)) in plain.iter().zip(&noted) {
                if key == SCALING_DESC {
                    assert!(was.to_string_lossy().ends_with(sentence), "the normal description otherwise");
                    assert_eq!(
                        is.to_string_lossy(),
                        format!("{} Saved: 1/1. This output runs 2/3: 1/1 applies where its scene has no more pixels than 2560x1440.", was.to_string_lossy()),
                        "the saved and the running shares, after the sentence"
                    );
                } else {
                    assert_eq!(is, was, "{key:#010x}: only the render-scaling row's says it");
                }
            }
        }
        assert_eq!(fitted_sentence(((4, 3), (1, 2))), "Saved: 4/3. This output runs 1/2: 4/3 applies where its scene has no more pixels than 2560x1440.");
        // Nothing is set for the run in the tests.
        assert!(FITTED.get().is_none());
    }

    /// A setting's member name is hashed as written, unlike a text key:
    /// [`member`] gives the member hashes the retail image holds for the
    /// names `LABELS` hashes, in its order.
    #[test]
    fn member_names_hash_as_written() {
        const NAMED: [(&str, u32); 9] = [
            ("textureStreamingQuality", 0xf4e9_3d4c),
            ("lensFlaresScreenResDivExponent", 0x0af3_377d),
            ("pedMaxTextureQuality", 0xa8d2_e681),
            ("pedPropMaxTextureQuality", 0xb449_51e0),
            ("sharpenEnabled", 0x9f90_65ee),
            ("imposterQuality", 0x6cba_1e7f),
            ("waterReflectionResX", 0xe63a_6729),
            ("waterReflectionResY", 0xe071_5b97),
            ("uiOverlay", 0x091f_9f90),
        ];
        let members: Vec<u32> = LABELS.iter().map(|&(member, _, _)| member).collect();
        assert_eq!(members, NAMED.iter().map(|&(_, hash)| hash).collect::<Vec<_>>());
        for (name, hash) in NAMED {
            assert_eq!(member(name), hash, "{name}");
            assert_ne!(joaat(name), hash, "{name}: a text key is lowercased first");
        }
    }

    /// The rows' names answer under their keys. Registering a name again keeps
    /// the first copy, another name replaces it, and the keys of no text and of
    /// the table are refused.
    #[test]
    fn registered_names_answer_under_their_keys() {
        const ROW: u32 = 0x5eed_0001; // no row of the title's: these keys are this test's own
        let key = value_key(ROW, 2);
        assert_eq!(answer(key), None);
        register(key, "2560 x 1440".to_owned());
        let first = victory_text(key);
        assert_eq!(answer(key), Some(c"2560 x 1440"));
        register(key, "2560 x 1440".to_owned());
        assert_eq!(victory_text(key), first, "the same text was copied again");
        register(key, "1920 x 1080\0ignored".to_owned());
        assert_eq!(answer(key), Some(c"1920 x 1080"));
        register(0, "nothing".to_owned());
        assert_eq!(answer(0), None);
        register(joaat("pm_scr_graphics"), "Display".to_owned());
        assert_eq!(answer(joaat("pm_scr_graphics")), Some(c"Graphics"));
    }

    /// A row's value keys follow each other from its first, which its name
    /// hashes to. The keys of the thirteen rows' values are told apart, are
    /// never 0, never shadow a table key and stay below `0x8000_0000`.
    #[test]
    fn value_keys_follow_each_other_per_row() {
        let first = joaat("victory_row_d556d2ea") & 0x3fff_f000 | 0x4000_0000;
        assert_eq!(value_key(0xd556_d2ea, 0), first);
        assert_eq!(value_key(0xd556_d2ea, 3), first + 3);
        let mut keys = std::collections::HashSet::new();
        for row in [
            0xd556_d2ea, 0xf4df_495e, 0x7c9e_4cac, 0xe9e6_7b25, 0x492f_95e8, 0xe666_7002, 0x72a4_5e99, 0x091f_9f90, 0x0ba0_192e,
            0x1d87_d273, 0x1b79_fb20, 0x074c_2278, 0x3854_ffe5,
        ] {
            for index in 0..ROW_VALUES {
                let key = value_key(row, index);
                assert!((0x4000_0000..0x8000_0000).contains(&key), "{row:#x} {index}");
                assert!(static_text(key).is_none(), "{row:#x} {index}");
                assert!(keys.insert(key), "{row:#x} {index}: a key twice");
            }
        }
    }

    /// The cave saves the lookup's arguments, calls the host with the key,
    /// returns a non-null answer, and otherwise replays the prologue and jumps
    /// back past it, wherever the page lies around the lookup.
    #[test]
    fn text_cave_asks_the_host_then_runs_the_lookup() {
        let site = 0x7ff6_4375_d280usize; // the lookup in an image mapped at 0x7ff6_4000_0000
        let host = 0x7ff6_1234_5670usize;
        for cave in [site - 0x2000_0000, site + 0x3000_0000] {
            let c = text_cave(cave, site, host);
            assert_eq!(c.len(), 48);
            assert_eq!(c[..0x0c], [0x51, 0x52, 0x41, 0x50, 0x48, 0x83, 0xec, 0x20, 0x89, 0xd1, 0x48, 0xb8]);
            assert_eq!(c[0x0c..0x14], (host as u64).to_le_bytes());
            assert_eq!(
                c[0x14..0x24],
                [0xff, 0xd0, 0x48, 0x83, 0xc4, 0x20, 0x41, 0x58, 0x5a, 0x59, 0x48, 0x85, 0xc0, 0x74, 0x01, 0xc3]
            );
            assert_eq!(0x21 + 2 + c[0x22] as usize, 0x24, "jz lands on the prologue");
            assert_eq!(&c[0x24..0x2b], TEXT_SITE_STOCK);
            assert_eq!(c[0x2b], 0xe9);
            let rel = i32::from_le_bytes(c[0x2c..0x30].try_into().unwrap());
            assert_eq!((cave as i64 + 0x30 + i64::from(rel)) as usize, site + TEXT_SITE_STOCK.len());
        }
    }
}
