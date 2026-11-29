//! Captions for the stock rows observed on the supported Graphics tab.
//!
//! These belong to a presentation-only list. No title setting, value,
//! descriptor, or action is associated with a caption.

use victory_core::settings::Text;

pub(super) const HEADING: Text = Text::own("victory_stock_graphics", "Stock Graphics (read-only)");
pub(super) const HELP: Text = Text::own(
    "victory_stock_graphics_read_only",
    "This game setting is listed for reference.",
);

pub(super) const CAPTIONS: [Text; 77] = [
    Text::title(0x6896_de76, "Ambient lighting quality"),
    Text::title(0x19c1_ad65, "Anisotropic filtering"),
    Text::title(0x1861_e5a6, "Target frame rate"),
    Text::title(0x8916_3eb1, "Sun shadow quality"),
    Text::title(0x0b25_dfcf, "Upscaling quality"),
    Text::title(0x588b_587f, "Global illumination quality"),
    Text::title(0x727f_c65c, "Graphics preset"),
    Text::title(0x3e8c_994e, "Hair quality"),
    Text::title(0x3fd4_5547, "Lighting quality"),
    Text::title(0x82cb_a269, "Local shadow quality"),
    Text::title(0xb96b_da6d, "Mirror quality"),
    Text::title(0x544b_440f, "Particle quality"),
    Text::title(0xcd67_6af6, "Reflection quality"),
    Text::title(0xfa0f_3db5, "Subsurface scattering quality"),
    Text::title(0x949a_6d1e, "Temporal anti-aliasing"),
    Text::title(0x0f98_6bb4, "Tessellation"),
    Text::title(0x78f7_6acc, "Texture quality"),
    Text::title(0x893e_9ed3, "Volumetrics quality"),
    Text::title(0xc43d_3b9f, "Water quality"),
    Text::title(0xd1cc_b6de, "Async compute"),
    Text::title(0x21ea_1218, "Alpha transmission"),
    Text::title(0x328d_c9f4, "Ray tracing BVH quality"),
    Text::title(0x29cb_2e71, "Damage models"),
    Text::title(0xc527_c1e7, "Decal quality"),
    Text::title(0x32ac_bb73, "Deep surface quality"),
    Text::title(0x053f_8e3b, "Screen-space sun shadows"),
    Text::title(0x1e97_cf85, "Upscaling sharpness"),
    Text::title(0x79fb_2767, "Fur quality"),
    Text::title(0x2aa5_adda, "Grass draw distance"),
    Text::title(0xf77d_32f9, "Hair memory budget"),
    Text::title(0x8df8_8222, "Hair simulation quality"),
    Text::title(0xb95f_c799, "Level of detail distance"),
    Text::own("victory_stock_texture_streaming", "Texture streaming quality"),
    Text::own("victory_stock_lens_flare_res", "Lens flare resolution"),
    Text::title(0xd6ce_6581, "Motion blur"),
    Text::title(0x4d02_1b51, "Particle lighting quality"),
    Text::own("victory_stock_character_textures", "Character texture quality"),
    Text::own("victory_stock_accessory_textures", "Accessory texture quality"),
    Text::title(0x601b_87d8, "Parallax occlusion mapping"),
    Text::title(0x1501_c237, "Ray-traced sun shadows"),
    Text::title(0x24e6_fd43, "Ray-traced local shadows"),
    Text::title(0x7eb7_28dd, "Ray-traced distant light shadows"),
    Text::title(0x8ef0_e277, "Ray-traced dynamic shadows"),
    Text::title(0x0bf6_1c5c, "Upscaling mode"),
    Text::title(0x75c7_0485, "Atmospheric scattering quality"),
    Text::title(0xe0b5_f504, "Transparent shadow quality"),
    Text::title(0xe79c_3f8f, "Tinted shadows"),
    Text::title(0x2282_abf1, "Grass shadows"),
    Text::title(0xe0fd_16f8, "Long shadows"),
    Text::title(0x6834_d987, "Particle shadows"),
    Text::title(0x73c2_58a0, "Soft shadows"),
    Text::own("victory_stock_sharpening", "Sharpening"),
    Text::title(0x9fc8_6f40, "Sharpening strength"),
    Text::title(0x9c47_ea42, "Terrain quality"),
    Text::title(0x0a00_2f12, "Terrain shadow quality"),
    Text::title(0xba2b_2657, "Tree quality"),
    Text::title(0xa178_3cb0, "Tree tessellation"),
    Text::own("victory_stock_distant_objects", "Distant object quality"),
    Text::title(0x479c_9364, "Vehicle detail distance"),
    Text::title(0xaadb_87cf, "Vehicle texture quality"),
    Text::title(0x8a44_6cc3, "Volumetric lighting quality"),
    Text::title(0xdaf1_5de8, "Full-resolution volumetrics"),
    Text::title(0x0bd3_a384, "Water lighting quality"),
    Text::own("victory_stock_water_reflection_width", "Water reflection width"),
    Text::own("victory_stock_water_reflection_height", "Water reflection height"),
    Text::title(0x5e40_2366, "Screen-space water reflections"),
    Text::title(0x24cb_1f6c, "Water reflection quality"),
    Text::title(0x3df5_6743, "Water refraction quality"),
    Text::title(0xd5c4_a187, "Water simulation quality"),
    Text::title(0x4b91_c0f1, "Wave simulation quality"),
    Text::title(0xca83_aa05, "Water tessellation"),
    Text::title(0xac7d_ca88, "Terrain height shadows"),
    Text::title(0x9781_55a1, "Map anti-aliasing"),
    Text::title(0xff7f_05de, "Display adapter"),
    Text::title(0x51b0_58b3, "Monitor"),
    Text::title(0x4399_8925, "Triple buffering"),
    Text::title(0xfb0e_70c2, "V-Sync"),
];


// Make at most one small group per visit. The full caption list previously
// exhausted the title's pooled row allocator.
const PAGE_SIZE: usize = 12;

pub(super) fn page() -> Option<(usize, &'static [Text])> {
    static SELECTED: std::sync::OnceLock<Option<(usize, &'static [Text])>> = std::sync::OnceLock::new();
    *SELECTED.get_or_init(|| {
        let number = std::env::var("VICTORY_MENU_STOCK_PAGE").ok()?.parse::<usize>().ok()?;
        page_for(number).map(|captions| (number, captions))
    })
}

fn page_for(number: usize) -> Option<&'static [Text]> {
    CAPTIONS.chunks(PAGE_SIZE).nth(number.checked_sub(1)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_cover_the_catalogue_without_exceeding_the_row_budget() {
        assert!(page_for(0).is_none());
        let pages: Vec<_> = (1..).map_while(page_for).collect();
        assert!(pages.iter().all(|page| page.len() <= PAGE_SIZE));
        assert!(pages.into_iter().flatten().map(|text| text.id()).eq(CAPTIONS.into_iter().map(|text| text.id())));
    }
}