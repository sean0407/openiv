//! macOS-flavoured egui look shared with paper-rs: Inter font, system accent,
//! light/dark palettes that follow the system appearance.

use egui::{
    Color32, CornerRadius, FontData, FontFamily, FontId, Shadow, Stroke,
    vec2,
};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

pub static INTER_REGULAR: &[u8] = include_bytes!("../../assets/fonts/Inter-Regular.ttf");
pub static INTER_MEDIUM: &[u8] = include_bytes!("../../assets/fonts/Inter-Medium.ttf");
pub static INTER_SEMIBOLD: &[u8] = include_bytes!("../../assets/fonts/Inter-SemiBold.ttf");

/// macOS system blue, used when the system accent can't be read.
pub const MAC_BLUE: Color32 = Color32::from_rgb(0x00, 0x7a, 0xff);

/// Body text (13pt) and secondary text (11pt), as in AppKit.
pub const BODY: f32 = 13.0;
pub const SECONDARY: f32 = 11.0;
/// Height of the unified toolbar.
pub const TOOLBAR_H: f32 = 40.0;
/// Traffic lights: left inset and the height of the bar they are centred in (points).
pub const TRAFFIC_LIGHTS: (f64, f64) = (14.0, TOOLBAR_H as f64);
/// Horizontal room the traffic lights need from the window's left edge.
pub const TRAFFIC_LIGHTS_W: f32 = 76.0;

static ACCENT: AtomicU32 = AtomicU32::new(u32::from_be_bytes([0x00, 0x7a, 0xff, 0xff]));

pub fn accent() -> Color32 {
    let [r, g, b, _] = ACCENT.load(Ordering::Relaxed).to_be_bytes();
    Color32::from_rgb(r, g, b)
}

pub fn set_accent(c: Color32) {
    ACCENT.store(
        u32::from_be_bytes([c.r(), c.g(), c.b(), 0xff]),
        Ordering::Relaxed,
    );
}

/// The user's accent colour from System Settings › Appearance (falls back to system blue).
pub fn system_accent() -> Color32 {
    #[cfg(target_os = "macos")]
    {
        // `AppleAccentColor` is absent for the default (blue) and multicolour settings.
        let out = std::process::Command::new("/usr/bin/defaults")
            .args(["read", "-g", "AppleAccentColor"])
            .output();
        if let Ok(o) = out
            && o.status.success()
        {
            return match String::from_utf8_lossy(&o.stdout).trim() {
                "-1" => Color32::from_rgb(0x8c, 0x8c, 0x8c),
                "0" => Color32::from_rgb(0xff, 0x3b, 0x30),
                "1" => Color32::from_rgb(0xff, 0x95, 0x00),
                "2" => Color32::from_rgb(0xff, 0xcc, 0x00),
                "3" => Color32::from_rgb(0x28, 0xcd, 0x41),
                "5" => Color32::from_rgb(0xaf, 0x52, 0xde),
                "6" => Color32::from_rgb(0xff, 0x2d, 0x55),
                _ => MAC_BLUE,
            };
        }
    }
    MAC_BLUE
}

/// Colours for one appearance, loosely after AppKit's semantic colours.
#[derive(Clone, Copy)]
pub struct Palette {
    pub window: Color32,
    pub sidebar: Color32,
    pub inspector: Color32,
    pub control: Color32,
    pub control_border: Color32,
    pub field: Color32,
    pub text: Color32,
    pub secondary: Color32,
    pub tertiary: Color32,
    pub separator: Color32,
    pub hover: Color32,
    pub pressed: Color32,
    pub popover: Color32,
}

pub fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            window: Color32::from_rgb(0x2b, 0x2b, 0x2d),
            sidebar: Color32::from_rgb(0x26, 0x26, 0x28),
            inspector: Color32::from_rgb(0x25, 0x25, 0x27),
            control: Color32::from_rgb(0x3a, 0x3a, 0x3c),
            control_border: Color32::from_white_alpha(22),
            field: Color32::from_rgb(0x1f, 0x1f, 0x21),
            text: Color32::from_rgb(0xec, 0xec, 0xee),
            secondary: Color32::from_rgb(0x98, 0x98, 0x9d),
            tertiary: Color32::from_rgb(0x63, 0x63, 0x66),
            separator: Color32::from_rgb(0x3a, 0x3a, 0x3c),
            hover: Color32::from_white_alpha(16),
            pressed: Color32::from_white_alpha(30),
            popover: Color32::from_rgb(0x32, 0x32, 0x34),
        }
    } else {
        Palette {
            window: Color32::from_rgb(0xf6, 0xf6, 0xf6),
            sidebar: Color32::from_rgb(0xee, 0xee, 0xf0),
            inspector: Color32::from_rgb(0xf6, 0xf6, 0xf6),
            control: Color32::WHITE,
            control_border: Color32::from_black_alpha(30),
            field: Color32::WHITE,
            text: Color32::from_rgb(0x1d, 0x1d, 0x1f),
            secondary: Color32::from_rgb(0x86, 0x86, 0x8b),
            tertiary: Color32::from_rgb(0xb8, 0xb8, 0xbc),
            separator: Color32::from_rgb(0xdc, 0xdc, 0xde),
            hover: Color32::from_black_alpha(12),
            pressed: Color32::from_black_alpha(24),
            popover: Color32::from_rgb(0xfc, 0xfc, 0xfc),
        }
    }
}

pub fn pal(ui: &egui::Ui) -> Palette {
    palette(ui.visuals().dark_mode)
}

/// Inter (Regular/Medium/SemiBold) as the proportional family, egui's fonts
/// and one for other scripts as fallbacks.
pub fn install_fonts(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
}

fn fonts() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    for (name, bytes) in [
        ("Inter", INTER_REGULAR),
        ("Inter-Medium", INTER_MEDIUM),
        ("Inter-SemiBold", INTER_SEMIBOLD),
    ] {
        fonts
            .font_data
            .insert(name.into(), Arc::new(FontData::from_static(bytes)));
    }
    let fallbacks: Vec<String> = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let with = |first: &str| {
        let mut v = vec![first.to_string()];
        v.extend(fallbacks.iter().cloned());
        v
    };
    fonts
        .families
        .insert(FontFamily::Proportional, with("Inter"));
    fonts
        .families
        .insert(FontFamily::Name("medium".into()), with("Inter-Medium"));
    fonts
        .families
        .insert(FontFamily::Name("semibold".into()), with("Inter-SemiBold"));
    if let Some(mono) = fonts.families.get_mut(&FontFamily::Monospace) {
        mono.push("Inter".into());
    }
    // Chinese in the weight of the text around it, then every other script.
    for (family, weight) in [
        (FontFamily::Proportional, "Regular"),
        (FontFamily::Name("medium".into()), "Medium"),
        (FontFamily::Name("semibold".into()), "Semibold"),
        (FontFamily::Monospace, "Regular"),
    ] {
        if let Some(font) = chinese_font(weight) {
            let name = "Chinese-".to_string() + weight;
            fonts.font_data.insert(name.clone(), font);
            // Before egui's own: its emoji font has a heavy "？".
            let list = fonts.families.entry(family).or_default();
            list.insert(list.len().min(1), name);
        }
    }
    if let Some(font) = world_font() {
        fonts.font_data.insert("world".into(), font);
        for list in fonts.families.values_mut() {
            list.push("world".into());
        }
    }
    fonts
}

/// PingFang TC, macOS's own Chinese font, in `weight`; Heiti TC on a Mac
/// without the file.
fn chinese_font(weight: &str) -> Option<Arc<FontData>> {
    type Fonts = Vec<(&'static str, Option<Arc<FontData>>)>;
    static FONTS: std::sync::OnceLock<Fonts> = std::sync::OnceLock::new();
    let fonts = FONTS.get_or_init(|| {
        let pingfang = |name: &str| face(&font_file(name)?, name);
        vec![
            ("Regular", pingfang("PingFangTC-Regular").or_else(|| heiti("Regular"))),
            ("Medium", pingfang("PingFangTC-Medium").or_else(|| heiti("Medium"))),
            ("Semibold", pingfang("PingFangTC-Semibold").or_else(|| heiti("Semibold"))),
        ]
    });
    fonts.iter().find(|(w, _)| *w == weight)?.1.clone()
}

/// Heiti TC in the nearest it has to `weight`.
fn heiti(weight: &str) -> Option<Arc<FontData>> {
    let (file, name) = if weight == "Regular" { ("STHeiti Light.ttc", "STHeitiTC-Light") } else { ("STHeiti Medium.ttc", "STHeitiTC-Medium") };
    face(&Path::new("/System/Library/Fonts").join(file), name)
}

/// The file macOS keeps the font called `name` in.
fn font_file(name: &str) -> Option<PathBuf> {
    use objc2_foundation::{NSString, NSURL};
    let font = objc2_app_kit::NSFont::fontWithName_size(&NSString::from_str(name), 13.0)?;
    let url = font.fontDescriptor().objectForKey(&NSString::from_str("NSCTFontFileURLAttribute"))?;
    Some(url.downcast::<NSURL>().ok()?.path()?.to_string().into())
}

/// The font called `name` in the collection at `path`, if egui can draw it.
fn face(path: &Path, name: &str) -> Option<Arc<FontData>> {
    let bytes = mapped(path)?;
    readable(bytes, face_index(bytes, name)?)
}

/// A file mapped for as long as the app runs: these collections are over
/// 50 MB, of which only the characters in use are read.
fn mapped(path: &Path) -> Option<&'static [u8]> {
    use std::os::fd::AsRawFd;
    let file = std::fs::File::open(path).ok()?;
    let len = usize::try_from(file.metadata().ok()?.len()).ok().filter(|l| *l > 0)?;
    // SAFETY: a private read-only mapping of a font macOS installed, never
    // unmapped. macOS replaces such files, it doesn't write into them.
    unsafe {
        let p = libc::mmap(std::ptr::null_mut(), len, libc::PROT_READ, libc::MAP_PRIVATE, file.as_raw_fd(), 0);
        (p != libc::MAP_FAILED).then(|| std::slice::from_raw_parts(p as *const u8, len))
    }
}

/// The place in a font collection of the font with this PostScript name. None
/// too when its outlines are in a form only macOS draws (`hvgl`).
fn face_index(data: &[u8], name: &str) -> Option<u32> {
    let u16_at = |at: usize| Some(u16::from_be_bytes(data.get(at..at + 2)?.try_into().ok()?) as usize);
    let u32_at = |at: usize| Some(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?) as usize);
    if data.get(..4)? != b"ttcf" {
        return None;
    }
    (0..u32_at(8)?.min(256)).find_map(|i| {
        let font = u32_at(12 + 4 * i)?;
        let table = |tag: &[u8; 4]| {
            let mut records = (0..u16_at(font + 4)?).map(|t| font + 12 + 16 * t);
            u32_at(records.find(|r| data.get(*r..*r + 4) == Some(tag))? + 8)
        };
        table(b"CFF ").or_else(|| table(b"glyf"))?;
        let names = table(b"name")?;
        let text = names + u16_at(names + 4)?;
        // Name 6 is the PostScript name, in one or two bytes a letter.
        let is_it = |r: usize| {
            let start = text + u16_at(r + 10)?;
            let word = data.get(start..start + u16_at(r + 8)?)?;
            Some(u16_at(r + 6)? == 6 && word.iter().copied().filter(|b| *b != 0).eq(name.bytes()))
        };
        (0..u16_at(names + 2)?).any(|n| is_it(names + 6 + 12 * n) == Some(true)).then_some(i as u32)
    })
}

/// Scripts the others don't have, in window, app and device names: a font
/// that comes with macOS.
fn world_font() -> Option<Arc<FontData>> {
    static FONT: std::sync::OnceLock<Option<Arc<FontData>>> = std::sync::OnceLock::new();
    FONT.get_or_init(|| {
        let bytes = mapped(Path::new("/System/Library/Fonts/Supplemental/Arial Unicode.ttf"))?;
        readable(bytes, 0)
    })
    .clone()
}

/// A font for egui, which panics on one it can't read.
fn readable(bytes: &'static [u8], index: u32) -> Option<Arc<FontData>> {
    skrifa::FontRef::from_index(bytes, index).ok()?;
    Some(Arc::new(FontData { index, tweak: unhinted(), ..FontData::from_static(bytes) }))
}

/// Hinting pulls the strokes of Chinese characters onto whole pixels one
/// character at a time: at 1x, neighbours end up at different heights.
fn unhinted() -> egui::FontTweak {
    egui::FontTweak { hinting: Some(false), ..Default::default() }
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

fn style_for(s: &mut egui::Style, dark: bool) {
    use egui::TextStyle as T;
    let p = palette(dark);
    let acc = accent();
    s.visuals = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    s.text_styles = [
        (T::Small, FontId::proportional(SECONDARY)),
        (T::Body, FontId::proportional(BODY)),
        (T::Button, FontId::proportional(BODY)),
        (T::Heading, semibold(BODY)),
        (T::Monospace, FontId::monospace(12.0)),
    ]
    .into();
    s.spacing.item_spacing = vec2(6.0, 4.0);
    s.spacing.button_padding = vec2(8.0, 3.0);
    s.spacing.interact_size = vec2(24.0, 22.0);
    s.spacing.menu_margin = egui::Margin::same(5);
    s.spacing.window_margin = egui::Margin::same(12);
    s.spacing.scroll = egui::style::ScrollStyle {
        bar_width: 7.0,
        handle_min_length: 24.0,
        ..egui::style::ScrollStyle::floating()
    };
    s.interaction.selectable_labels = false;

    let v = &mut s.visuals;
    v.override_text_color = None;
    v.weak_text_color = Some(p.secondary);
    v.hyperlink_color = acc;
    v.panel_fill = p.inspector;
    v.window_fill = p.popover;
    v.faint_bg_color = if dark {
        Color32::from_white_alpha(6)
    } else {
        Color32::from_black_alpha(6)
    };
    v.extreme_bg_color = p.field;
    v.text_edit_bg_color = Some(p.field);
    v.window_stroke = Stroke::new(1.0, p.control_border);
    v.window_corner_radius = CornerRadius::same(10);
    v.menu_corner_radius = CornerRadius::same(10);
    v.window_shadow = Shadow {
        offset: [0, 8],
        blur: 28,
        spread: 0,
        color: Color32::from_black_alpha(if dark { 110 } else { 40 }),
    };
    v.popup_shadow = Shadow {
        offset: [0, 4],
        blur: 16,
        spread: 0,
        color: Color32::from_black_alpha(if dark { 90 } else { 30 }),
    };
    v.selection.bg_fill = acc;
    v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    v.slider_trailing_fill = true;
    v.handle_shape = egui::style::HandleShape::Circle;
    v.indent_has_left_vline = false;
    v.striped = false;
    v.interact_cursor = None;
    v.collapsing_header_frame = false;

    let r6 = CornerRadius::same(6);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = p.inspector;
    w.noninteractive.weak_bg_fill = p.inspector;
    w.noninteractive.bg_stroke = Stroke::new(1.0, p.separator);
    w.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    w.noninteractive.corner_radius = r6;
    w.inactive.bg_fill = p.control;
    w.inactive.weak_bg_fill = p.control;
    w.inactive.bg_stroke = Stroke::new(1.0, p.control_border);
    w.inactive.fg_stroke = Stroke::new(1.0, p.text);
    w.inactive.corner_radius = r6;
    w.inactive.expansion = 0.0;
    w.hovered.bg_fill = p.control;
    w.hovered.weak_bg_fill = blend(p.control, p.hover);
    w.hovered.bg_stroke = Stroke::new(1.0, p.control_border);
    w.hovered.fg_stroke = Stroke::new(1.0, p.text);
    w.hovered.corner_radius = r6;
    w.hovered.expansion = 0.0;
    w.active.bg_fill = blend(p.control, p.pressed);
    w.active.weak_bg_fill = blend(p.control, p.pressed);
    w.active.bg_stroke = Stroke::new(1.0, p.control_border);
    w.active.fg_stroke = Stroke::new(1.0, p.text);
    w.active.corner_radius = r6;
    w.active.expansion = 0.0;
    w.open = w.active;
}

/// `over` composited on `base`.
pub fn blend(base: Color32, over: Color32) -> Color32 {
    let a = over.a() as f32 / 255.0;
    let [or, og, ob, _] = over.to_srgba_unmultiplied();
    let mix = |b: u8, o: u8| (b as f32 * (1.0 - a) + o as f32 * a).round() as u8;
    Color32::from_rgb(mix(base.r(), or), mix(base.g(), og), mix(base.b(), ob))
}

/// Fonts plus light and dark styles. egui picks the one matching the system appearance
/// (reported by egui-winit); headless rendering falls back to light.
pub fn apply(ctx: &egui::Context) {
    install_fonts(ctx);
    ctx.options_mut(|o| {
        o.theme_preference = egui::ThemePreference::System;
        o.fallback_theme = egui::Theme::Light;
        // As slow as the person set it in System Settings.
        o.input_options.max_double_click_delay = objc2_app_kit::NSEvent::doubleClickInterval();
    });
    ctx.style_mut_of(egui::Theme::Light, |s| style_for(s, false));
    ctx.style_mut_of(egui::Theme::Dark, |s| style_for(s, true));
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// macOS switching between light and dark applies the theme again: the
    /// font for Chinese and other scripts must still be there afterwards.
    #[test]
    fn every_script_keeps_its_font_when_the_theme_changes() {
        let ctx = egui::Context::default();
        for round in 0..3 {
            apply(&ctx);
            ctx.run_ui(egui::RawInput::default(), |_| {}).textures_delta.clear();
            assert!(ctx.fonts(|f| f.definitions().font_data.contains_key("world")), "round {round}");
        }
    }

    /// How far apart the middles of two characters may be: Heiti, on a Mac
    /// without PingFang, puts them half a point further off.
    pub fn level() -> f32 {
        let pingfang = |name: &str| face_index(mapped(&font_file(name)?)?, name);
        if pingfang("PingFangTC-Regular").is_some() { 1.0 } else { 1.5 }
    }

    /// The fonts as on a Mac without PingFang.
    pub fn without_pingfang(ctx: &egui::Context) {
        let mut fonts = fonts();
        for weight in ["Regular", "Medium", "Semibold"] {
            fonts.font_data.insert(format!("Chinese-{weight}"), heiti(weight).expect("Heiti TC"));
        }
        ctx.set_fonts(fonts);
    }

    /// Chinese next to Latin text: in its own font, level with it and with
    /// its neighbours.
    #[test]
    fn chinese_is_level_with_the_text_around_it() {
        // A display at 1x shows a pixel's error most.
        // Heiti's own metrics put it half a point further off at 13 points on
        // a 1x display. Moving it up is as much too high at 11 points on 2x.
        for (scale, plain) in [(1.0, false), (2.0, false), (1.0, true), (2.0, true)] {
            let off = if plain { 1.5 } else { level() };
            let ctx = egui::Context::default();
            apply(&ctx);
            if plain {
                without_pingfang(&ctx);
            }
            ctx.set_pixels_per_point(scale);
            for _ in 0..2 {
                ctx.run_ui(egui::RawInput::default(), |_| {}).textures_delta.clear();
            }
            let medium = FontId::new(SECONDARY + 1.0, FontFamily::Name("medium".into()));
            for font in [FontId::proportional(BODY), FontId::proportional(SECONDARY), FontId::proportional(SECONDARY + 1.0), semibold(BODY), semibold(SECONDARY), semibold(SECONDARY + 1.0), medium] {
                let list = ctx.fonts(|f| f.definitions().families[&font.family].clone());
                let place = |n: &str| list.iter().position(|f| f.starts_with(n)).unwrap_or_else(|| panic!("no {n} in {list:?}"));
                assert!(place("Chinese-") < place("world"), "{list:?}");
                assert!(place("Chinese-") < place("NotoEmoji"), "{list:?}");
                // The middle of the character as drawn, and of its row.
                let middles = |c: char| {
                    let galley = ctx.fonts_mut(|f| f.layout_no_wrap(c.to_string(), font.clone(), Color32::BLACK));
                    let g = galley.rows[0].glyphs[0];
                    let top = ((g.pos.y + g.uv_rect.offset.y) * scale).round() / scale;
                    (top + g.uv_rect.size.y / 2.0, galley.size().y / 2.0)
                };
                let (latin, _) = middles('H');
                for c in ['設', '定', '國', '電', '錄', '間'] {
                    let (ink, row) = middles(c);
                    assert!((ink - latin).abs() <= off, "{c} at {ink}, H at {latin}, at {scale}x in {font:?}, Heiti: {plain}");
                    assert!((ink - row).abs() <= off, "{c} at {ink} in a row with its middle at {row}, at {scale}x in {font:?}");
                }
            }
        }
    }

    #[test]
    fn a_broken_font_file_is_passed_over() {
        assert_eq!(face_index(b"", "X"), None);
        assert_eq!(face_index(b"ttcf\0\x01\0\0\xff\xff\xff\xff\xff\xff\xff\xf0", "X"), None);
        assert!(mapped(Path::new("/no/such/font.ttc")).is_none());
        assert!(readable(b"not a font", 0).is_none());
        // A collection that names the font, cut off in its table of contents.
        let mut cut = b"ttcf\0\x01\0\0\0\0\0\x01\0\0\0\x10".to_vec();
        cut.extend(b"\0\0\0\0\0\x09\0\0\0\0\0\0");
        cut.extend(b"glyf\0\0\0\0\0\0\0\0\0\0\0\0name\0\0\0\0\0\0\0\x3c\0\0\0\x20");
        cut.extend(b"\0\0\0\x01\0\x12\0\x01\0\0\0\0\0\x06\0\x01\0\0X");
        assert_eq!(face_index(&cut, "X"), Some(0));
        assert!(readable(cut.leak(), 0).is_none());
    }

    /// Where macOS has PingFang in a form egui can draw, that is what's used,
    /// a weight for each of ours.
    #[test]
    fn chinese_is_pingfang_where_there_is_one() {
        for (weight, name) in [("Regular", "PingFangTC-Regular"), ("Medium", "PingFangTC-Medium"), ("Semibold", "PingFangTC-Semibold")] {
            let used = chinese_font(weight).expect("a Chinese font");
            let Some(index) = font_file(name).and_then(|p| face_index(mapped(&p)?, name)) else { continue };
            eprintln!("{name}: font {index} of {:?}", font_file(name));
            assert_eq!(used.index, index);
            assert_eq!(face_index(&used.font, name), Some(index), "{weight}");
        }
    }
}
