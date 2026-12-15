//! Shared OpenRig dark theme palette and egui visual styling, with toggleable
//! Line 6 Helix / HX Edit (`UiStyle::Helix`) and original (`UiStyle::Classic`) themes.

use eframe::egui::{self, Color32, CornerRadius, Stroke, Visuals};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Active visual theme for the OpenRig interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum UiStyle {
    /// Line 6 Helix / HX Edit-inspired flat dark studio look with square icon signal blocks.
    #[default]
    Helix,
    /// Original OpenRig rounded-card look.
    Classic,
}

static HELIX_ACTIVE: AtomicBool = AtomicBool::new(true);

/// Returns `true` when the Line 6 Helix / HX Edit visual style is active.
pub fn is_helix() -> bool {
    HELIX_ACTIVE.load(Ordering::Relaxed)
}

/// Returns the active [`UiStyle`].
pub fn style() -> UiStyle {
    if is_helix() { UiStyle::Helix } else { UiStyle::Classic }
}

/// Switches the active [`UiStyle`] live, updates `egui::Visuals`, and persists it in [`crate::ui_prefs`].
pub fn set_style(ctx: &egui::Context, next: UiStyle) {
    apply_visuals(ctx, next);
    crate::ui_prefs::update(ctx, |p| p.ui_style = next);
}

// ── Classic OpenRig constants (kept intact for Classic mode & backward compatibility) ───────────
pub const BG: Color32 = Color32::from_rgb(0x12, 0x14, 0x18);
pub const PANEL: Color32 = Color32::from_rgb(0x1a, 0x1d, 0x23);
pub const CARD: Color32 = Color32::from_rgb(0x22, 0x26, 0x2e);
pub const CARD_HOVER: Color32 = Color32::from_rgb(0x2a, 0x2f, 0x39);
pub const LINE: Color32 = Color32::from_rgb(0x33, 0x38, 0x43);
pub const TEXT: Color32 = Color32::from_rgb(0xe6, 0xe8, 0xec);
pub const MUTED: Color32 = Color32::from_rgb(0x8a, 0x91, 0x9e);
pub const OK: Color32 = Color32::from_rgb(0x4c, 0xd1, 0x7a);
pub const WARN: Color32 = Color32::from_rgb(0xf2, 0xb1, 0x3c);
pub const ERR: Color32 = Color32::from_rgb(0xef, 0x5b, 0x5b);
pub const CYAN: Color32 = Color32::from_rgb(75, 215, 235);
pub const HEART: Color32 = Color32::from_rgb(0xe0, 0x3a, 0x3e);

// ── Line 6 Helix / HX Edit studio palette ───────────────────────────────────────────────────────
pub const HX_BG: Color32 = Color32::from_rgb(0x0b, 0x0c, 0x0f);
pub const HX_PANEL: Color32 = Color32::from_rgb(0x13, 0x15, 0x1a);
pub const HX_CARD: Color32 = Color32::from_rgb(0x1a, 0x1d, 0x23);
pub const HX_CARD_HOVER: Color32 = Color32::from_rgb(0x24, 0x28, 0x31);
pub const HX_LINE: Color32 = Color32::from_rgb(0x2b, 0x2f, 0x39);
pub const HX_ACCENT: Color32 = Color32::from_rgb(0xe0, 0x32, 0x2c);
pub const HX_SIGNAL_WIRE: Color32 = Color32::from_rgb(0xa4, 0xae, 0xc0);

/// Style-aware surface helpers (return HX Edit studio colors in Helix mode, Classic otherwise).
pub fn bg_fill() -> Color32 { if is_helix() { HX_BG } else { BG } }
pub fn panel_fill() -> Color32 { if is_helix() { HX_PANEL } else { PANEL } }
pub fn card_fill() -> Color32 { if is_helix() { HX_CARD } else { CARD } }
pub fn card_hover_fill() -> Color32 { if is_helix() { HX_CARD_HOVER } else { CARD_HOVER } }
pub fn line_color() -> Color32 { if is_helix() { HX_LINE } else { LINE } }

/// Applies the current theme (`Visuals`) and installs fallback fonts.
pub fn apply(ctx: &egui::Context) {
    apply_visuals(ctx, style());
    install_fallback_fonts(ctx);
}

/// Applies only the `egui::Visuals` & spacing for `style` (safe to call live on toggle).
pub fn apply_visuals(ctx: &egui::Context, style: UiStyle) {
    HELIX_ACTIVE.store(style == UiStyle::Helix, Ordering::Relaxed);
    let mut v = Visuals::dark();
    match style {
        UiStyle::Helix => {
            v.panel_fill = HX_PANEL;
            v.window_fill = HX_PANEL;
            v.extreme_bg_color = HX_BG;
            v.faint_bg_color = HX_CARD;
            v.override_text_color = Some(TEXT);
            v.selection.bg_fill = Color32::from_rgb(0x3a, 0x22, 0x24);
            v.selection.stroke = Stroke::new(1.2_f32, HX_ACCENT);
            v.widgets.noninteractive.bg_fill = HX_CARD;
            v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, HX_LINE);
            v.widgets.inactive.bg_fill = Color32::from_rgb(0x1f, 0x22, 0x2a);
            v.widgets.inactive.weak_bg_fill = HX_CARD;
            v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, HX_LINE);
            v.widgets.hovered.bg_fill = Color32::from_rgb(0x2a, 0x2f, 0x39);
            v.widgets.hovered.weak_bg_fill = HX_CARD_HOVER;
            v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(0x6e, 0x76, 0x86));
            v.widgets.active.bg_fill = Color32::from_rgb(0x34, 0x3a, 0x46);
            v.widgets.active.bg_stroke = Stroke::new(1.2_f32, Color32::WHITE);
            v.widgets.open.bg_fill = HX_CARD_HOVER;
            v.widgets.open.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(0x78, 0x82, 0x94));
            for w in [
                &mut v.widgets.inactive,
                &mut v.widgets.hovered,
                &mut v.widgets.active,
                &mut v.widgets.open,
            ] {
                w.corner_radius = CornerRadius::same(3);
            }
            v.widgets.noninteractive.corner_radius = CornerRadius::same(3);
            v.window_corner_radius = CornerRadius::same(6);
            v.window_stroke = Stroke::new(1.0_f32, Color32::from_rgb(0x36, 0x3b, 0x46));
            v.slider_trailing_fill = true;
        }
        UiStyle::Classic => {
            v.panel_fill = PANEL;
            v.window_fill = PANEL;
            v.extreme_bg_color = BG;
            v.faint_bg_color = CARD;
            v.override_text_color = Some(TEXT);
            v.selection.bg_fill = Color32::from_rgb(0x3a, 0x6f, 0xd8);
            v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, LINE);
            for w in [
                &mut v.widgets.inactive,
                &mut v.widgets.hovered,
                &mut v.widgets.active,
                &mut v.widgets.open,
            ] {
                w.corner_radius = CornerRadius::same(6);
            }
            v.widgets.inactive.weak_bg_fill = CARD;
            v.widgets.hovered.weak_bg_fill = CARD_HOVER;
            v.window_corner_radius = CornerRadius::same(10);
        }
    }
    ctx.set_theme(egui::Theme::Dark);
    ctx.set_visuals_of(egui::Theme::Dark, v);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.button_padding = if style == UiStyle::Helix {
            egui::vec2(9.0, 4.0)
        } else {
            egui::vec2(10.0, 5.0)
        };
    });
}

/// Finger-sized controls and larger text for touch screens ([`crate::layout`] applies it once,
/// on top of [`apply`]). Text sized explicitly in the views keeps its size; default text, buttons,
/// sliders, check boxes, combo boxes and menus grow.
pub fn apply_touch(ctx: &egui::Context) {
    use egui::{FontFamily, FontId, TextStyle};
    ctx.style_mut(|s| {
        let sp = &mut s.spacing;
        sp.interact_size = egui::vec2(44.0, 36.0);
        sp.button_padding = egui::vec2(12.0, 8.0);
        sp.item_spacing = egui::vec2(8.0, 8.0);
        sp.slider_width = 160.0;
        sp.icon_width = 20.0;
        sp.icon_width_inner = 11.0;
        sp.icon_spacing = 8.0;
        sp.combo_height = 320.0;
        sp.menu_margin = egui::Margin::same(8);
        sp.scroll.bar_width = 8.0;
        sp.scroll.floating_allocated_width = 0.0;
        s.text_styles = [
            (TextStyle::Small, FontId::new(11.0, FontFamily::Proportional)),
            (TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
            (TextStyle::Button, FontId::new(14.0, FontFamily::Proportional)),
            (TextStyle::Heading, FontId::new(20.0, FontFamily::Proportional)),
            (TextStyle::Monospace, FontId::new(13.0, FontFamily::Monospace)),
        ]
        .into();
        // Tooltips need a hover: none on a touch screen.
        s.interaction.show_tooltips_only_when_still = true;
    });
    // A finger moves a little while it taps.
    ctx.options_mut(|o| o.input_options.max_click_dist = 12.0);
}

/// Registers system UI/symbol fallback fonts after egui's bundled `Ubuntu-Light` / `Hack` so
/// arrows (`→`, `↔`), carets (`▾`, `▴`), drag handles (`⋮`), transport icons (`●`, `▶`, `■`),
/// and warning glyphs (`⚠`) render cleanly instead of missing-glyph tofu boxes (`□`).
fn install_fallback_fonts(ctx: &egui::Context) {
    let mut candidates: Vec<(&'static str, PathBuf)> = Vec::new();
    #[cfg(windows)]
    {
        let sys_root = std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        let fonts_dir = sys_root.join("Fonts");
        candidates.push(("openrig_segoe_ui", fonts_dir.join("segoeui.ttf")));
        candidates.push(("openrig_segoe_sym", fonts_dir.join("seguisym.ttf")));
    }
    #[cfg(target_os = "macos")]
    {
        // Present on every macOS since 10.x: arrows, carets, transport and ⌘⌥⇧ glyphs.
        candidates.push(("openrig_apple_symbols", PathBuf::from("/System/Library/Fonts/Apple Symbols.ttf")));
        candidates.push((
            "openrig_arial_unicode",
            PathBuf::from("/System/Library/Fonts/Supplemental/Arial Unicode.ttf"),
        ));
    }
    #[cfg(target_os = "android")]
    {
        // On every Android: Roboto (arrows, punctuation) and Noto's symbol subsets (transport,
        // warning and box glyphs).
        candidates.push(("openrig_android_roboto", PathBuf::from("/system/fonts/Roboto-Regular.ttf")));
        candidates.push(("openrig_android_noto_sym", PathBuf::from("/system/fonts/NotoSansSymbols-Regular-Subsetted.ttf")));
        candidates.push(("openrig_android_noto_sym2", PathBuf::from("/system/fonts/NotoSansSymbols-Regular-Subsetted2.ttf")));
    }
    #[cfg(all(not(windows), not(target_os = "macos"), not(target_os = "android")))]
    {
        for (idx, path) in [
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
            "/usr/share/fonts/truetype/noto/NotoSansSymbols-Regular.ttf",
            "/usr/share/fonts/truetype/noto/NotoSansSymbols2-Regular.ttf",
            "/usr/share/fonts/google-noto/NotoSansSymbols-Regular.ttf",
            "/usr/share/fonts/noto/NotoSansSymbols-Regular.ttf",
            "/usr/share/fonts/noto/NotoSansSymbols2-Regular.ttf",
        ]
        .iter()
        .enumerate()
        {
            candidates.push((
                match idx {
                    0 => "openrig_dejavu_deb",
                    1 => "openrig_dejavu_fed",
                    2 => "openrig_dejavu_arch",
                    3 => "openrig_noto_sym_deb",
                    4 => "openrig_noto_sym2_deb",
                    5 => "openrig_noto_sym_fed",
                    6 => "openrig_noto_sym_arch",
                    _ => "openrig_noto_sym2_arch",
                },
                PathBuf::from(path),
            ));
        }
    }

    let mut fonts = egui::FontDefinitions::default();
    let mut inserted = Vec::new();
    for (name, path) in candidates {
        if let Ok(bytes) = std::fs::read(&path) {
            fonts
                .font_data
                .insert(name.to_owned(), Arc::new(egui::FontData::from_owned(bytes)));
            inserted.push(name.to_owned());
        }
    }
    if inserted.is_empty() {
        return;
    }

    // Insert right after the primary font (index 1) so standard text keeps Ubuntu-Light / Hack
    // metrics while missing Unicode symbols resolve to crisp OS glyphs before emoji fallbacks.
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        if let Some(list) = fonts.families.get_mut(&family) {
            let pos = 1.min(list.len());
            for (offset, name) in inserted.iter().enumerate() {
                list.insert(pos + offset, name.clone());
            }
        }
    }
    ctx.set_fonts(fonts);
}
