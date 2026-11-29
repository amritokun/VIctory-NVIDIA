//! The look: the Vice City sunset behind everything, and panels of frosted glass over it.
//!
//! egui cannot blur what is behind a panel, so the glass is made the way it looks: each panel
//! draws its own piece of a blurred copy of the background (made once at the start), then a
//! see-through purple over it. Nothing is redrawn behind it, so it costs nothing while playing.

use eframe::egui::{
    self, Color32, ColorImage, CornerRadius, Rect, Stroke, StrokeKind, TextureHandle,
    TextureOptions, Ui, pos2, vec2,
};

pub const ACCENT: Color32 = Color32::from_rgb(0xFF, 0x3D, 0x8B);
pub const ACCENT_2: Color32 = Color32::from_rgb(0xFF, 0x8A, 0x3D);
pub const LIME: Color32 = Color32::from_rgb(0x8B, 0xD1, 0x3A);
pub const MINT: Color32 = Color32::from_rgb(0x4B, 0xE3, 0xB6);
pub const TEXT: Color32 = Color32::from_rgb(0xF6, 0xEE, 0xFF);
pub const MUTED: Color32 = Color32::from_rgb(0xC9, 0xB8, 0xE2);
pub const DIM: Color32 = Color32::from_rgb(0xA9, 0x96, 0xC2);
pub const TRACK: Color32 = Color32::from_rgb(0x1A, 0x10, 0x29);

/// The big panels: about 65% purple over the blurred scene.
pub const GLASS: Color32 = Color32::from_rgba_unmultiplied_const(38, 22, 60, 168);
/// Things inside a panel (segmented controls, inner cards).
pub const SURFACE: Color32 = Color32::from_rgba_unmultiplied_const(78, 52, 116, 120);
pub const EDGE: Color32 = Color32::from_rgba_unmultiplied_const(255, 255, 255, 56);

pub const R_PANEL: u8 = 22;
pub const R_INNER: u8 = 14;

pub struct Look {
    sharp: TextureHandle,
    blurred: TextureHandle,
    aspect: f32,
}

impl Look {
    pub fn new(ctx: &egui::Context) -> Self {
        let img = crate::art::background();
        let (w, h) = img.dimensions();
        let sharp = ctx.load_texture("background", color_image(&img), TextureOptions::LINEAR);
        // Small, then blurred: drawn back at full size it is soft, and making it is quick.
        let small =
            image::imageops::resize(&img, w / 6, h / 6, image::imageops::FilterType::Triangle);
        let soft = image::imageops::blur(&small, 7.0);
        let blurred = ctx.load_texture(
            "background-blurred",
            color_image(&soft),
            TextureOptions::LINEAR,
        );
        Look {
            sharp,
            blurred,
            aspect: w as f32 / h as f32,
        }
    }

    /// The part of the picture that covers `screen` (cropped, never stretched).
    fn cover(&self, screen: Rect) -> Rect {
        let screen_aspect = screen.width() / screen.height().max(1.0);
        if screen_aspect > self.aspect {
            let h = self.aspect / screen_aspect;
            Rect::from_min_max(pos2(0.0, (1.0 - h) * 0.7), pos2(1.0, (1.0 - h) * 0.7 + h))
        } else {
            let w = screen_aspect / self.aspect;
            Rect::from_min_max(pos2((1.0 - w) * 0.5, 0.0), pos2((1.0 - w) * 0.5 + w, 1.0))
        }
    }

    pub fn paint_background(&self, ui: &Ui, screen: Rect) {
        ui.painter()
            .image(self.sharp.id(), screen, self.cover(screen), Color32::WHITE);
        // A little darker at the left, where the menu and the text are.
        let shade = egui::Mesh {
            indices: vec![0, 1, 2, 0, 2, 3],
            vertices: [
                (screen.left_top(), 110),
                (pos2(screen.center().x, screen.top()), 0),
                (pos2(screen.center().x, screen.bottom()), 0),
                (screen.left_bottom(), 110),
            ]
            .into_iter()
            .map(|(pos, a)| egui::epaint::Vertex {
                pos,
                uv: egui::epaint::WHITE_UV,
                color: Color32::from_black_alpha(a),
            })
            .collect(),
            texture_id: egui::TextureId::default(),
        };
        ui.painter().add(shade);
    }

    /// A glass panel over `rect` (the window being `screen`).
    pub fn glass(&self, ui: &Ui, screen: Rect, rect: Rect, radius: u8, tint: Color32) {
        let cover = self.cover(screen);
        let to_uv = |p: egui::Pos2| {
            pos2(
                cover.min.x + (p.x - screen.min.x) / screen.width() * cover.width(),
                cover.min.y + (p.y - screen.min.y) / screen.height() * cover.height(),
            )
        };
        let uv = Rect::from_min_max(to_uv(rect.min), to_uv(rect.max));
        let r = CornerRadius::same(radius);
        egui::Image::from_texture((self.blurred.id(), self.blurred.size_vec2()))
            .uv(uv)
            .corner_radius(r)
            .paint_at(ui, rect);
        let p = ui.painter();
        p.rect_filled(rect, r, tint);
        p.rect_stroke(rect, r, Stroke::new(1.0, EDGE), StrokeKind::Inside);
        // The light along the top edge.
        p.line_segment(
            [
                pos2(rect.left() + radius as f32, rect.top() + 1.0),
                pos2(rect.right() - radius as f32, rect.top() + 1.0),
            ],
            Stroke::new(1.0, Color32::from_white_alpha(46)),
        );
    }
}

fn color_image(img: &image::RgbaImage) -> ColorImage {
    ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw())
}

/// The font families the launcher draws headings and values with.
pub const SEMIBOLD: &str = "semibold";
pub const BOLD: &str = "bold";

pub fn semibold() -> egui::FontFamily {
    egui::FontFamily::Name(SEMIBOLD.into())
}

pub fn bold() -> egui::FontFamily {
    egui::FontFamily::Name(BOLD.into())
}

/// Windows' own Segoe UI, in its three weights, where it is there (it always is on Windows
/// 10 and 11); egui's built-in font otherwise. The families exist either way.
fn fonts(ctx: &egui::Context) {
    let mut defs = egui::FontDefinitions::default();
    let windir = std::env::var_os("WINDIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| "C:\\Windows".into());
    let fonts_dir = windir.join("Fonts");
    let find = |names: &[&str]| -> Option<Vec<u8>> {
        names.iter().find_map(|n| {
            let p = std::path::Path::new(n);
            let path = if p.is_absolute() {
                p.to_path_buf()
            } else {
                fonts_dir.join(n)
            };
            std::fs::read(path).ok()
        })
    };
    // (The Linux paths are for building and checking the window off Windows.)
    let weights = [
        (
            "ui-regular",
            &[
                "segoeui.ttf",
                "/usr/share/fonts/truetype/google-fonts/Poppins-Regular.ttf",
            ][..],
        ),
        (
            "ui-semibold",
            &[
                "seguisb.ttf",
                "/usr/share/fonts/truetype/google-fonts/Poppins-Medium.ttf",
            ][..],
        ),
        (
            "ui-bold",
            &[
                "segoeuib.ttf",
                "/usr/share/fonts/truetype/google-fonts/Poppins-Bold.ttf",
            ][..],
        ),
    ];
    let mut found = Vec::new();
    for (name, files) in weights {
        if let Some(bytes) = find(files) {
            defs.font_data.insert(
                name.to_owned(),
                std::sync::Arc::new(egui::FontData::from_owned(bytes)),
            );
            found.push(name);
        }
    }
    let fallback = defs
        .families
        .get(&egui::FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let family = |name: &str| -> Vec<String> {
        let mut v: Vec<String> = found
            .iter()
            .filter(|f| **f == name)
            .map(|f| (*f).to_owned())
            .collect();
        v.extend(fallback.iter().cloned());
        v
    };
    defs.families
        .insert(egui::FontFamily::Proportional, family("ui-regular"));
    defs.families.insert(semibold(), family("ui-semibold"));
    defs.families.insert(bold(), family("ui-bold"));
    ctx.set_fonts(defs);
}

/// The widgets' colours and shapes.
pub fn style(ctx: &egui::Context) {
    fonts(ctx);
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        let v = &mut s.visuals;
        *v = egui::Visuals::dark();
        v.override_text_color = Some(TEXT);
        v.panel_fill = Color32::TRANSPARENT;
        v.window_fill = Color32::from_rgb(0x2A, 0x1B, 0x42);
        v.window_stroke = Stroke::new(1.0, EDGE);
        v.window_corner_radius = CornerRadius::same(R_INNER);
        v.menu_corner_radius = CornerRadius::same(10);
        v.extreme_bg_color = TRACK;
        v.selection.bg_fill = ACCENT;
        v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
        v.hyperlink_color = Color32::from_rgb(0xFF, 0x9C, 0xC4);
        for (w, fill) in [
            (&mut v.widgets.inactive, SURFACE),
            (
                &mut v.widgets.hovered,
                Color32::from_rgba_unmultiplied(110, 76, 156, 170),
            ),
            (
                &mut v.widgets.active,
                Color32::from_rgba_unmultiplied(130, 90, 180, 200),
            ),
            (
                &mut v.widgets.open,
                Color32::from_rgba_unmultiplied(110, 76, 156, 170),
            ),
        ] {
            w.bg_fill = fill;
            w.weak_bg_fill = fill;
            w.corner_radius = CornerRadius::same(10);
            w.fg_stroke = Stroke::new(1.0, TEXT);
            w.bg_stroke = Stroke::new(1.0, Color32::from_white_alpha(28));
        }
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, Color32::from_white_alpha(24));
        s.spacing.item_spacing = vec2(10.0, 10.0);
        s.spacing.button_padding = vec2(14.0, 8.0);
        s.spacing.interact_size.y = 32.0;
        for (style, size) in [
            (egui::TextStyle::Body, 15.0),
            (egui::TextStyle::Button, 15.0),
            (egui::TextStyle::Small, 12.5),
            (egui::TextStyle::Heading, 22.0),
            (egui::TextStyle::Monospace, 13.0),
        ] {
            if let Some(f) = s.text_styles.get_mut(&style) {
                f.size = size;
            }
        }
    });
}
