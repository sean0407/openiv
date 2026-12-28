//! egui layout of the main window and the settings window.

use std::sync::atomic::{AtomicBool, Ordering};

use egui::{Align, Color32, CornerRadius, Layout, Margin, RichText, Sense, Stroke, Ui, vec2};

use super::theme::{self, BODY, SECONDARY, TOOLBAR_H, TRAFFIC_LIGHTS_W};
use super::widgets::{self as w, Icon};
use super::{Cmd, Meter, State};
use crate::camera::CamResolution;
use crate::i18n::{Language, t, tf};
use crate::compose::{self, Corner, Place, Scene, Shape};
use crate::look;
use crate::mixer::{MAX_DB, MIN_DB};
use crate::moving;
use crate::settings::CameraLook;
use crate::settings::{FPS, RESOLUTIONS};
use crate::settings::Settings;
use crate::uvc::Control;
use crate::writer::{AudioLayout, Codec};

const RED: Color32 = Color32::from_rgb(0xff, 0x3b, 0x30);
const SIDEBAR_W: f32 = 304.0;

static DRAG: AtomicBool = AtomicBool::new(false);

/// Whether the toolbar asked to drag the window this frame.
pub fn take_drag_request() -> bool {
    DRAG.swap(false, Ordering::Relaxed)
}

static ZOOM: AtomicBool = AtomicBool::new(false);

/// Whether the toolbar was double-clicked this frame.
pub fn take_zoom_request() -> bool {
    ZOOM.swap(false, Ordering::Relaxed)
}

/// A path with the home folder shown as `~`.
fn tilde(p: &std::path::Path) -> String {
    match std::env::var_os("HOME").map(std::path::PathBuf::from) {
        Some(h) if p.starts_with(&h) => format!("~/{}", p.strip_prefix(&h).unwrap().display()),
        _ => p.display().to_string(),
    }
}

fn section(ui: &mut Ui, title: &str) {
    ui.add_space(10.0);
    ui.label(RichText::new(t(title)).font(theme::semibold(SECONDARY)).color(theme::pal(ui).secondary));
    ui.add_space(2.0);
}

/// The window moves with this part of it, as with a title bar.
fn drags(ui: &mut Ui, rect: egui::Rect) {
    let bg = ui.interact(rect, ui.id().with("drag"), Sense::click_and_drag());
    if bg.drag_started() {
        DRAG.store(true, Ordering::Relaxed);
    }
    if bg.double_clicked() {
        ZOOM.store(true, Ordering::Relaxed);
    }
}

/// The same over a page without a toolbar, once the page is there.
pub(super) fn title_strip(ui: &mut Ui) {
    let all = ui.ctx().content_rect();
    drags(ui, all.with_max_y(all.top() + TOOLBAR_H));
}

/// Toolbar strip: empty space drags the window, a double-click zooms it.
pub(super) fn toolbar(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let rect = ui.max_rect();
    drags(ui, rect);
    ui.horizontal_centered(|ui| {
        ui.add_space(TRAFFIC_LIGHTS_W);
        add(ui);
    });
    let p = theme::pal(ui);
    ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, p.separator));
}

fn pill(ui: &mut Ui, text: &str, fill: Color32, fg: Color32) {
    let galley = ui.painter().layout_no_wrap(text.to_string(), theme::semibold(SECONDARY), fg);
    let (rect, _) = ui.allocate_exact_size(galley.size() + vec2(16.0, 6.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(9), fill);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, fg);
}

pub fn main_window(ui: &mut Ui, st: &mut State) {
    if let Some((what, quit)) = st.arrival.shows() {
        moving::show_doing(ui, what, quit, crate::i18n::chinese());
        return title_strip(ui);
    }
    // What came from the previous version, until they have read it.
    if matches!(st.arrival.start, moving::Start::Say(_)) {
        if let Some(a) = moving::show(ui, &st.arrival.start, crate::i18n::chinese()) {
            st.arrival.answer(a, moving::Watch::real);
        }
        return title_strip(ui);
    }
    let p = theme::pal(ui);
    let recording = st.recording.is_some();
    egui::Panel::top("toolbar")
        .exact_size(TOOLBAR_H)
        .frame(egui::Frame::NONE.fill(p.window).inner_margin(Margin::symmetric(12, 0)))
        .show(ui, |ui| {
            toolbar(ui, |ui| {
                ui.label(RichText::new(t("OpenWhy")).font(theme::semibold(BODY)));
                ui.add_space(6.0);
                if st.finishing {
                    pill(ui, t("SAVING…"), p.control, p.secondary);
                } else if st.is_paused() {
                    pill(ui, &tf("PAUSED  {}", &[&st.clock()]), Color32::from_rgb(0xff, 0x95, 0x00), Color32::WHITE);
                } else if recording {
                    pill(ui, &tf("● REC  {}", &[&st.clock()]), RED, Color32::WHITE);
                } else if st.preview.is_some() {
                    pill(ui, t("PREVIEW"), p.control, p.secondary);
                }
                if st.cover.is_some() {
                    ui.add_space(4.0);
                    pill(ui, t("CARD ON"), Color32::from_rgb(0xff, 0x95, 0x00), Color32::WHITE);
                }
                if st.muted_live() {
                    ui.add_space(4.0);
                    pill(ui, t("MIC MUTED"), Color32::from_rgb(0xff, 0x95, 0x00), Color32::WHITE);
                }
                if st.interrupted.is_some() {
                    ui.add_space(4.0);
                    pill(ui, t("SCREEN LOST, RETRYING"), Color32::from_rgb(0xff, 0x95, 0x00), Color32::WHITE);
                }
                if let Some((text, at)) = &st.notice
                    && at.elapsed().as_secs_f32() < 4.0
                {
                    ui.add_space(6.0);
                    // Cut to fit, leaving room for the buttons on the right.
                    let w = (ui.available_width() - 160.0).max(40.0);
                    ui.allocate_ui(vec2(w, ui.available_height()), |ui| {
                        ui.add(egui::Label::new(RichText::new(text).size(SECONDARY).color(p.secondary)).truncate()).on_hover_text(text);
                    });
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button(t("Settings…")).on_hover_text(t("Output, codec, resolution, audio (⌘,)")).clicked() {
                        st.cmds.push(Cmd::ShowSettings);
                    }
                    if ui.button(t("Interview…")).on_hover_text(t("Text and your own notes during an online interview (⌘I)")).clicked() {
                        st.cmds.push(Cmd::ShowInterview);
                    }
                    if let Some(v) = st.update.available.as_ref().filter(|_| !recording && !st.finishing)
                        && ui.button(t(if st.update.waiting { "Update Now" } else { "Update…" })).on_hover_text(tf("{} is available", &[v])).clicked()
                    {
                        st.cmds.push(Cmd::CheckForUpdates);
                    }
                    if !st.hotkey_ok {
                        ui.label(RichText::new(t("⇧⌘R unavailable")).color(p.secondary));
                    }
                });
            });
        });
    egui::Panel::bottom("controls")
        .exact_size(84.0)
        .frame(egui::Frame::NONE.fill(p.window).inner_margin(Margin::symmetric(16, 10)))
        .show(ui, |ui| controls(ui, st));
    egui::Panel::right("sources")
        .exact_size(SIDEBAR_W)
        .frame(egui::Frame::NONE.fill(p.sidebar).stroke(Stroke::new(1.0, p.separator)))
        .show(ui, |ui| {
            // Lay the contents out in a child of exactly the panel's
            // size: a too-wide widget (a long device name) would otherwise
            // widen the panel past the window edge, under the preview.
            let rect = ui.max_rect();
            let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(Layout::top_down(Align::Min)));
            inner.set_clip_rect(rect.intersect(ui.clip_rect()));
            egui::ScrollArea::vertical().auto_shrink(false).show(&mut inner, |ui| {
                // 16 pt gutters; the floating scroll bar sits in the right one.
                egui::Frame::NONE.inner_margin(Margin { left: 16, right: 16, top: 0, bottom: 16 }).show(ui, |ui| {
                    ui.set_max_width(SIDEBAR_W - 32.0);
                    ui.set_min_width(SIDEBAR_W - 32.0);
                    ui.spacing_mut().interact_size.y = 24.0;
                    ui.spacing_mut().button_padding = vec2(10.0, 4.0);
                    sources(ui, st)
                });
            });
        });
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE.fill(p.window).inner_margin(Margin::same(16)))
        .show(ui, |ui| preview(ui, st));
    // Keyboard: ⌘, settings, ⌘W close (handled as hide by the app), space
    // does nothing (avoid accidental recordings).
    if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Comma)) {
        st.cmds.push(Cmd::ShowSettings);
    }
}

fn preview(ui: &mut Ui, st: &mut State) {
    let p = theme::pal(ui);
    if let Some(err) = st.error.clone() {
        egui::Frame::NONE
            .fill(Color32::from_rgba_unmultiplied(0xff, 0x3b, 0x30, 30))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(err).color(p.text));
                    if st.permissions_missing && ui.button(t("Request Permissions")).clicked() {
                        // A test window must not touch the app's real grants.
                        if !super::background() {
                            crate::tcc::request_all(true, true, true, std::time::Duration::from_secs(0));
                        }
                    }
                    if ui.button(t("Dismiss")).clicked() {
                        st.error = None;
                    }
                });
            });
        ui.add_space(10.0);
    }
    let avail = ui.available_size();
    let ppp = ui.ctx().pixels_per_point();
    // The scaler renders frames at exactly this many pixels (aspect kept).
    super::preview::set_target((avail.x * ppp).floor() as u32, (avail.y * ppp).floor() as u32);
    let aspect = st.preview_aspect.max(0.1);
    let mut size = vec2(avail.x, avail.x / aspect);
    if size.y > avail.y {
        size = vec2(avail.y * aspect, avail.y);
    }
    // Show the frame at its own pixel size when it fits (1:1, no second
    // scaling), e.g. always on Retina, except in low-power mode.
    let px = vec2(st.preview_px[0] as f32, st.preview_px[1] as f32) / ppp;
    if px.x > 0.0 && px.x <= avail.x + 0.5 && px.y <= avail.y + 0.5 && !st.settings.preview_low_power {
        size = px;
    }
    ui.vertical_centered(|ui| {
        ui.add_space(((avail.y - size.y) / 2.0).max(0.0));
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        // Snap to the pixel grid so texels land on pixels.
        let rect = egui::Rect::from_min_size(
            egui::pos2((rect.min.x * ppp).round() / ppp, (rect.min.y * ppp).round() / ppp),
            rect.size(),
        );
        // REC_DEBUG_PREVIEW: where the preview is, in window pixels (for
        // comparing it against a screenshot of the screen).
        if std::env::var_os("REC_DEBUG_PREVIEW").is_some() {
            eprintln!(
                "rec: preview rect {} {} {} {}",
                (rect.min.x * ppp).round(),
                (rect.min.y * ppp).round(),
                (rect.width() * ppp).round(),
                (rect.height() * ppp).round()
            );
        }
        // Square and edge to edge: rounded corners would show the backdrop
        // (black corners), and the frame already has the source's shape.
        let r = CornerRadius::ZERO;
        let live = st.recording.is_some() || st.preview.is_some();
        match &st.preview_tex {
            Some(id) if live => {
                egui::Image::new((*id, size)).paint_at(ui, rect);
            }
            _ => {
                ui.painter().rect_filled(rect, CornerRadius::same(10), theme::pal(ui).control);
                let msg = t(if st.finishing { "Saving…" } else { "No preview" });
                ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, msg, egui::FontId::proportional(BODY), Color32::GRAY);
            }
        }
        if st.recording.is_some() {
            let border = if st.is_paused() { Color32::from_rgb(0xff, 0x95, 0x00) } else { RED };
            // Around the picture, not over its edges.
            ui.painter().rect_stroke(rect, r, Stroke::new(2.0, border), egui::StrokeKind::Outside);
        }
        camera_guides(ui, st, rect, live);
        if live && st.settings.scene == Scene::ScreenCam {
            drag_overlay(ui, st, rect);
        }
    });
}

/// The preview-only guides over the camera's part of the preview: zebras
/// (drawn by the preview worker on its copy of the frame) and the
/// rule-of-thirds grid (drawn here). Neither reaches the recording.
fn camera_guides(ui: &mut Ui, st: &State, preview: egui::Rect, live: bool) {
    let look = st.camera_in_use.as_ref().filter(|_| live).map(|(_, name)| st.settings.look(name));
    let spec = st.settings.pip_spec();
    let cam = match (st.settings.scene, &look) {
        (Scene::Cam, Some(_)) => Some((preview, Shape::Rect, 0.0, 0.0)),
        (Scene::ScreenCam, Some(_)) => Some((overlay_ui_rect(st, &spec, preview), spec.shape, spec.roundness, spec.border)),
        _ => None,
    };
    let (Some(look), Some((r, shape, roundness, border))) = (look, cam) else {
        super::preview::set_zebras(None);
        return;
    };
    super::preview::set_zebras(look.zebras.then(|| {
        let f = |v: f32, o: f32, len: f32| ((v - o) / len) as f64;
        super::preview::Zebras {
            rect: [
                f(r.min.x, preview.min.x, preview.width()),
                f(r.min.y, preview.min.y, preview.height()),
                (r.width() / preview.width()) as f64,
                (r.height() / preview.height()) as f64,
            ],
            shape,
            roundness,
            border,
        }
    }));
    if look.grid {
        thirds(ui, r, shape, roundness);
    }
}

/// Rule-of-thirds lines inside `r`, kept inside the overlay's `shape`.
fn thirds(ui: &Ui, r: egui::Rect, shape: Shape, roundness: f64) {
    let (w, h) = (r.width() as f64, r.height() as f64);
    // The part of a line inside the shape, as fractions 0..1 along it.
    let span = |at: &dyn Fn(f64) -> (f64, f64)| {
        if shape == Shape::Rect {
            return Some((0.0, 1.0));
        }
        let inside: Vec<f64> = (0..=64)
            .map(|i| i as f64 / 64.0)
            .filter(|&t| {
                let (x, y) = at(t);
                compose::coverage(shape, w, h, roundness, x, y) > 0.5
            })
            .collect();
        Some((*inside.first()?, *inside.last()?))
    };
    let painter = ui.painter().with_clip_rect(r);
    let light = Stroke::new(1.0, Color32::from_white_alpha(140));
    let dark = Stroke::new(1.0, Color32::from_black_alpha(70));
    for k in [1.0 / 3.0, 2.0 / 3.0] {
        if let Some((a, b)) = span(&|t| (w * k, h * t)) {
            let x = r.left() + (w * k) as f32;
            let ys = r.top() + (h * a) as f32..=r.top() + (h * b) as f32;
            painter.vline(x + 1.0, ys.clone(), dark);
            painter.vline(x, ys, light);
        }
        if let Some((a, b)) = span(&|t| (w * t, h * k)) {
            let y = r.top() + (h * k) as f32;
            let xs = r.left() + (w * a) as f32..=r.left() + (w * b) as f32;
            painter.hline(xs.clone(), y + 1.0, dark);
            painter.hline(xs, y, light);
        }
    }
}

/// Output-pixel frame the overlay geometry is computed in (any size with
/// the preview's aspect ratio; positions are fractions of it).
fn frame_size(st: &State) -> (f64, f64) {
    (3840.0, (3840.0 / st.preview_aspect.max(0.1) as f64).round())
}

fn overlay_ui_rect(st: &State, spec: &compose::PipSpec, preview: egui::Rect) -> egui::Rect {
    let (w, h) = frame_size(st);
    let [x, y, ow, oh] = compose::overlay_rect(spec, w, h, st.cam_aspect);
    let (sx, sy) = (preview.width() as f64 / w, preview.height() as f64 / h);
    egui::Rect::from_min_size(
        preview.min + vec2((x * sx) as f32, (y * sy) as f32),
        vec2((ow * sx) as f32, (oh * sy) as f32),
    )
}

/// Drag the camera overlay in the preview. It moves live (in the preview
/// and the recording) and snaps to a corner when released near one.
fn drag_overlay(ui: &mut Ui, st: &mut State, preview: egui::Rect) {
    const SNAP: f64 = 0.05;
    let spec = st.settings.pip_spec();
    let ov = overlay_ui_rect(st, &spec, preview);
    let resp = ui.interact(ov, ui.id().with("pip-drag"), Sense::drag());
    let accent = theme::accent();
    if resp.hovered() || resp.dragged() {
        ui.ctx().set_cursor_icon(if resp.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
        ui.painter().rect_stroke(ov, CornerRadius::same(4), Stroke::new(1.5, accent), egui::StrokeKind::Outside);
    }
    if resp.dragged() {
        let d = resp.drag_delta();
        let (cx, cy) = ((ov.center().x - preview.min.x) / preview.width(), (ov.center().y - preview.min.y) / preview.height());
        let at = [(cx + d.x / preview.width()).clamp(0.0, 1.0) as f64, (cy + d.y / preview.height()).clamp(0.0, 1.0) as f64];
        st.settings.pip_place = Place::At(at);
        // Show where it would snap.
        let (w, h) = frame_size(st);
        if let Some(c) = compose::snap_corner(&st.settings.pip_spec(), w, h, st.cam_aspect, SNAP) {
            let ghost = overlay_ui_rect(st, &compose::PipSpec { place: Place::Corner(c), ..st.settings.pip_spec() }, preview);
            ui.painter().rect_stroke(ghost, CornerRadius::same(4), Stroke::new(1.0, accent.gamma_multiply(0.7)), egui::StrokeKind::Outside);
        }
        st.apply_pip();
    }
    if resp.drag_stopped() {
        let (w, h) = frame_size(st);
        if let Some(c) = compose::snap_corner(&st.settings.pip_spec(), w, h, st.cam_aspect, SNAP) {
            st.settings.pip_place = Place::Corner(c);
        }
        st.apply_pip();
        let _ = st.settings.save();
    }
}

/// A small icon of `shape` (with the current roundness).
fn shape_icon(ui: &Ui, rect: egui::Rect, shape: Shape, roundness: f64, color: Color32) {
    let c = rect.center();
    let (w, h) = if shape.is_square() { (16.0, 16.0) } else { (22.0, 13.0) };
    let r = egui::Rect::from_center_size(c, vec2(w, h));
    let painter = ui.painter();
    let stroke = Stroke::new(1.5, color);
    match shape {
        Shape::Circle => {
            painter.circle_stroke(c, 8.0, stroke);
        }
        Shape::Squircle => {
            let n = compose::squircle_exponent(roundness);
            let pts: Vec<egui::Pos2> = (0..64)
                .map(|i| {
                    let t = i as f64 / 64.0 * std::f64::consts::TAU;
                    let (ct, s) = (t.cos(), t.sin());
                    let x = ct.signum() * ct.abs().powf(2.0 / n) * 8.0;
                    let y = s.signum() * s.abs().powf(2.0 / n) * 8.0;
                    c + vec2(x as f32, y as f32)
                })
                .collect();
            painter.add(egui::Shape::closed_line(pts, stroke));
        }
        _ => {
            let rad = match shape {
                Shape::Pill => h / 2.0,
                Shape::Rect => 0.0,
                _ => roundness as f32 * h / 2.0,
            };
            painter.rect_stroke(r, CornerRadius::same(rad.round() as u8), stroke, egui::StrokeKind::Middle);
        }
    }
}

/// Camera overlay look and position. Live: also while recording.
fn overlay_controls(ui: &mut Ui, s: &mut Settings) {
    let p = theme::pal(ui);
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let n = Shape::PICKER.len() as f32;
        let bw = ((ui.available_width() - 6.0 * (n - 1.0)) / n).max(28.0);
        for shape in Shape::PICKER {
            let sel = s.pip_shape == shape;
            let (rect, resp) = ui.allocate_exact_size(vec2(bw, 32.0), Sense::click());
            let fill = if sel { theme::accent().gamma_multiply(0.18) } else if resp.hovered() { p.hover } else { Color32::TRANSPARENT };
            ui.painter().rect_filled(rect, CornerRadius::same(7), fill);
            let stroke = if sel { Stroke::new(1.5, theme::accent()) } else { Stroke::new(1.0, p.control_border) };
            ui.painter().rect_stroke(rect, CornerRadius::same(7), stroke, egui::StrokeKind::Inside);
            shape_icon(ui, rect.shrink(2.0), shape, s.pip_roundness, if sel { theme::accent() } else { p.secondary });
            if resp.on_hover_text(t(shape.label())).clicked() {
                s.pip_shape = shape;
            }
        }
    });
    ui.add_space(4.0);
    // Label column, slider, then a fixed-width value so sliders line up.
    const LABEL_W: f32 = 72.0;
    const VALUE_W: f32 = 40.0;
    let slider = |ui: &mut Ui, value: &mut f64, range: std::ops::RangeInclusive<f64>, fmt: &dyn Fn(f64) -> String, enabled: bool, extra: f32| -> bool {
        ui.spacing_mut().slider_width = (ui.available_width() - VALUE_W - extra - 8.0).max(40.0);
        let changed = ui.add_enabled(enabled, egui::Slider::new(value, range).show_value(false)).changed();
        w::slot(ui, VALUE_W, Align::Max, RichText::new(fmt(*value)).size(SECONDARY + 1.0).color(p.secondary));
        changed
    };
    w::field(ui, "Size", LABEL_W, |ui| {
        let mut pct = s.pip_size * 100.0;
        if slider(ui, &mut pct, 10.0..=50.0, &|v| format!("{v:.0}%"), true, 0.0) {
            s.pip_size = pct.round() / 100.0;
        }
    });
    w::field(ui, "Roundness", LABEL_W, |ui| {
        let mut pct = s.pip_roundness * 100.0;
        let on = s.pip_shape.uses_roundness();
        if slider(ui, &mut pct, 0.0..=100.0, &|v| format!("{v:.0}%"), on, 0.0) {
            s.pip_roundness = pct.round() / 100.0;
        }
    });
    w::field(ui, "Border", LABEL_W, |ui| {
        // The color swatch shares the row.
        let mut b = s.pip_border;
        if slider(ui, &mut b, 0.0..=20.0, &|v| format!("{v:.0} px"), true, 30.0) {
            s.pip_border = b.round();
        }
        ui.add_enabled_ui(s.pip_border > 0.0, |ui| {
            ui.spacing_mut().interact_size = vec2(22.0, 18.0);
            ui.color_edit_button_srgb(&mut s.pip_border_color);
        });
    });
    w::field(ui, "Position", LABEL_W, |ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (c, label, tip) in [
            (Corner::TopLeft, "↖", "Top left"),
            (Corner::TopRight, "↗", "Top right"),
            (Corner::BottomLeft, "↙", "Bottom left"),
            (Corner::BottomRight, "↘", "Bottom right"),
        ] {
            let sel = s.pip_place == Place::Corner(c);
            if ui.add(egui::Button::selectable(sel, label).min_size(vec2(28.0, 24.0)).corner_radius(6)).on_hover_text(t(tip)).clicked() {
                s.pip_place = Place::Corner(c);
            }
        }
        if matches!(s.pip_place, Place::At(_)) {
            ui.label(RichText::new(t("custom")).size(SECONDARY).color(p.secondary));
        }
    });
    w::divider(ui);
    w::row(ui, "Shadow", |ui| w::switch(ui, &mut s.pip_shadow, true));
    w::row(ui, "Mirror", |ui| w::switch(ui, &mut s.mirror, true));
    w::divider(ui);
    w::hint(ui, "Drag the camera in the preview to move it; it snaps to corners.");
    ui.add_space(2.0);
}

fn controls(ui: &mut Ui, st: &mut State) {
    let p = theme::pal(ui);
    let recording = st.recording.is_some();
    ui.horizontal_centered(|ui| {
        // Record / stop: a round button like a camera's.
        let (rect, resp) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::click());
        let c = rect.center();
        let painter = ui.painter();
        painter.circle_stroke(c, 21.0, Stroke::new(3.0, if resp.hovered() { p.text } else { p.secondary }));
        if st.finishing {
            painter.circle_filled(c, 15.0, p.tertiary);
        } else if recording {
            painter.rect_filled(egui::Rect::from_center_size(c, vec2(18.0, 18.0)), CornerRadius::same(4), RED);
        } else {
            painter.circle_filled(c, 16.0, RED);
        }
        let tip = if recording { "Stop recording (⇧⌘R)" } else { "Start recording (⇧⌘R)" };
        if resp.on_hover_text(t(tip)).clicked() && !st.finishing {
            st.cmds.push(Cmd::ToggleRecording);
        }
        ui.add_space(6.0);
        let paused = st.is_paused();
        if ui
            .add_enabled(recording, egui::Button::new(t(if paused { "Resume" } else { "Pause" })).min_size(vec2(72.0, 26.0)))
            .clicked()
        {
            st.cmds.push(Cmd::TogglePause);
        }
        ui.add_space(10.0);
        let clock = if recording { st.clock() } else { "00:00".into() };
        let color = if paused { p.secondary } else if recording { RED } else { p.tertiary };
        ui.label(RichText::new(clock).font(egui::FontId::monospace(22.0)).color(color));
        ui.add_space(16.0);
        // The audio mixer: room is left for the buttons on the right.
        let width = (ui.available_width() - 210.0).clamp(250.0, 480.0);
        let mut s = st.settings.clone();
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            channel(ui, t("System"), st.meters[0], s.system_audio, &mut s.system_gain_db, &mut s.system_muted, width);
            channel(ui, t("Mic"), st.meters[1], s.mic_enabled, &mut s.mic_gain_db, &mut s.mic_muted, width);
        });
        if s != st.settings {
            st.settings = s;
            // At once, not on the next tick: the meters and the file follow
            // the fader while it moves.
            st.apply_volumes();
            let _ = st.settings.save();
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.button(t("Open Folder")).clicked() {
                st.cmds.push(Cmd::OpenFolder);
            }
            if st.last_file.is_some() && ui.button(t("Reveal Last")).clicked() {
                st.cmds.push(Cmd::RevealLast);
            }
        });
    });
}

/// One channel of the audio mixer: the source's name, mute, a level meter
/// over its fader, and the level in dB (click to type one).
/// Changes apply live, also while recording.
fn channel(ui: &mut Ui, label: &str, m: Meter, on: bool, db: &mut f32, muted: &mut bool, width: f32) {
    const LABEL_W: f32 = 44.0;
    const VALUE_W: f32 = 62.0;
    let p = theme::pal(ui);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        w::slot(ui, LABEL_W, Align::Min, RichText::new(label).size(SECONDARY).color(p.secondary));
        let tip = tf(if *muted { "Unmute {}" } else { "Mute {}" }, &[&label]);
        w::mute_button(ui, muted, on).on_hover_text(tip);
        let bar = (width - LABEL_W - 22.0 - VALUE_W - 3.0 * 6.0).max(80.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            meter(ui, m, on, *muted, bar);
            w::fader(ui, db, bar, on, !*muted)
                .on_hover_text(tf("{} level: drag, scroll for fine steps, double-click for 0 dB", &[&label]));
        });
        ui.allocate_ui_with_layout(vec2(VALUE_W, 22.0), Layout::right_to_left(Align::Center), |ui| {
            if !on {
                ui.label(RichText::new(t("Off")).size(SECONDARY).color(p.tertiary));
                return;
            }
            ui.spacing_mut().interact_size.x = VALUE_W;
            ui.spacing_mut().button_padding.x = 4.0;
            let value = egui::DragValue::new(db)
                .range(MIN_DB..=MAX_DB)
                .speed(0.1)
                .custom_formatter(|v, _| db_text(v as f32))
                .custom_parser(parse_db);
            ui.add(value).on_hover_text(t("Level in dB: click to type, drag to adjust"));
        });
    });
}

/// A fader level: "-6.0 dB", "+3.0 dB", "-∞ dB" at the bottom.
fn db_text(db: f32) -> String {
    match db {
        d if d <= MIN_DB => "-∞ dB".into(),
        d if d.abs() < 0.05 => "0.0 dB".into(),
        d => format!("{d:+.1} dB"),
    }
}

/// A typed level: "-6", "-6 dB", "+3.5", or "-inf" / "-∞" / "off" for
/// silence (the range clamps the rest).
fn parse_db(text: &str) -> Option<f64> {
    let t = text.trim().to_lowercase().replace('−', "-");
    match t.trim_end_matches("db").trim() {
        "-inf" | "-∞" | "off" => Some(MIN_DB as f64),
        t => t.parse().ok(),
    }
}

/// Horizontal peak meter, -60..0 dBFS, green/yellow/red with a peak tick;
/// grey while the source is muted (it still shows the level).
fn meter(ui: &mut Ui, m: Meter, on: bool, muted: bool, width: f32) {
    let p = theme::pal(ui);
    let (rect, _) = ui.allocate_exact_size(vec2(width, 6.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(2), p.control);
    if !on {
        return;
    }
    let frac = |db: f32| ((db + 60.0) / 60.0).clamp(0.0, 1.0);
    let x = |f: f32| rect.left() + rect.width() * f;
    let level = frac(m.db);
    let zones = if muted {
        [p.tertiary; 3]
    } else {
        [Color32::from_rgb(0x34, 0xc7, 0x59), Color32::from_rgb(0xff, 0xcc, 0x00), RED]
    };
    for (lo, hi, col) in [(0.0, frac(-18.0), zones[0]), (frac(-18.0), frac(-6.0), zones[1]), (frac(-6.0), 1.0, zones[2])] {
        let hi = hi.min(level);
        if hi > lo {
            let r = egui::Rect::from_x_y_ranges(x(lo)..=x(hi), rect.y_range());
            painter.rect_filled(r, CornerRadius::same(2), col);
        }
    }
    if m.peak_db > -60.0 {
        let px = x(frac(m.peak_db));
        painter.vline(px, rect.y_range(), Stroke::new(2.0, if muted { p.secondary } else { p.text }));
    }
}

/// Mic choices; a saved mic that isn't connected stays listed as such.
fn mic_options(st: &State, s: &Settings) -> Vec<(Option<String>, String)> {
    let mut mics: Vec<(Option<String>, String)> = vec![(None, t("Default microphone").into())];
    mics.extend(st.mics.iter().map(|d| (Some(d.id.clone()), d.name.clone())));
    if let Some(id) = &s.mic
        && !st.mics.iter().any(|d| &d.id == id)
    {
        let name = s.mic_name.clone().unwrap_or_else(|| id.clone());
        mics.push((Some(id.clone()), format!("{name}{}", t(" (not connected)"))));
    }
    mics
}

/// Display name of the chosen mic (None for the system default).
fn mic_label(mics: &[(Option<String>, String)], id: &Option<String>) -> Option<String> {
    id.as_ref().and(mics.iter().find(|(v, _)| v == id).map(|(_, l)| l.trim_end_matches(t(" (not connected)")).to_string()))
}

fn combo<T: Clone + PartialEq>(ui: &mut Ui, id: &str, value: &mut T, options: &[(T, String)], enabled: bool) -> bool {
    let current = options.iter().find(|(v, _)| v == value).map(|(_, l)| l.clone()).unwrap_or_default();
    let mut changed = false;
    // An explicit full-width slot: laid out bare, a combo with a short
    // label can come out narrower than the row.
    let full = ui.available_width();
    ui.allocate_ui_with_layout(vec2(full, 24.0), Layout::top_down(Align::Min), |ui| {
        ui.add_enabled_ui(enabled, |ui| {
            let resp = egui::ComboBox::from_id_salt(id)
                .width(full)
                .truncate()
                .icon(w::popup_chevrons)
                .selected_text(current.clone())
                .show_ui(ui, |ui| {
                    for (v, label) in options {
                        if ui.selectable_label(v == value, label).clicked() && v != value {
                            *value = v.clone();
                            changed = true;
                        }
                    }
                });
            // Long names are cut to fit; show the whole one on hover.
            resp.response.on_hover_text(current);
        });
    });
    changed
}

fn sources(ui: &mut Ui, st: &mut State) {
    let p = theme::pal(ui);
    let recording = st.recording.is_some() || st.finishing;
    let idle = !recording;
    let mut s = st.settings.clone();

    w::header(ui, Icon::Scene, "Scene");
    // While recording, only scenes the running session supports.
    let scenes: Vec<(Scene, &str, bool, &str)> = Scene::ALL
        .into_iter()
        .map(|scene| {
            let label = match scene {
                Scene::Screen => "Screen",
                Scene::ScreenCam => "Screen + Cam",
                Scene::Cam => "Camera",
            };
            (scene, label, true, "")
        })
        .collect();
    // A camera scene in a recording without a camera starts the camera
    // first, and the scene changes once it shows a picture.
    if w::segmented(ui, &mut s.scene, &scenes)
        && st.can_switch_live(s.scene)
        && let Some(r) = &st.recording
    {
        r.set_scene(s.scene);
    }
    cover_controls(ui, st, &mut s);

    w::header(ui, Icon::Display, "Screen");
    w::card(ui, |ui| {
        let mut displays: Vec<(usize, String)> = st.displays.iter().enumerate().map(|(i, d)| (i + 1, d.clone())).collect();
        if s.display == 0 {
            displays.push((0, t("Your display (not connected)").into()));
        }
        // Also while recording: it goes on in the same file.
        let pick = st.can_pick_source();
        combo(ui, "display", &mut s.display, &displays, pick);
        let mut targets: Vec<(Option<u32>, String)> = vec![(None, t("Entire display").into())];
        targets.extend(st.windows.iter().filter(|(id, l)| s.window == Some(*id) || !s.hides(*id, l)).map(|(id, l)| (Some(*id), l.clone())));
        ui.horizontal(|ui| {
            let bw = 26.0;
            ui.allocate_ui(vec2(ui.available_width() - bw - ui.spacing().item_spacing.x, 24.0), |ui| {
                combo(ui, "window", &mut s.window, &targets, pick);
            });
            // Tight padding so the button is exactly `bw` wide: a wider row
            // would widen every card below it.
            ui.spacing_mut().button_padding.x = 4.0;
            if ui.add_enabled(pick, egui::Button::new("↻").min_size(vec2(bw, 24.0))).on_hover_text(t("Refresh windows and devices")).clicked() {
                st.refresh_devices = true;
            }
        });
        // Only a display capture can leave things out.
        if s.window.is_none() {
            w::divider(ui);
            // What is hidden goes along with a move, so not in the middle of one.
            ui.add_enabled_ui(!st.is_switching(), |ui| hide_controls(ui, st, &mut s));
        }
    });

    w::header(ui, Icon::Camera, "Camera");
    w::card(ui, |ui| {
        let mut cams: Vec<(Option<String>, String)> = vec![(None, t("Default camera").into())];
        cams.extend(st.cameras.iter().map(|d| (Some(d.id.clone()), d.name.clone())));
        combo(ui, "camera", &mut s.camera, &cams, idle && s.scene.uses_cam());
        if s.scene.uses_cam() {
            w::field(ui, "Resolution", 72.0, |ui| resolution_picker(ui, &mut s.camera_resolution, idle));
        } else {
            w::hint(ui, "Pick a camera scene to use the webcam.");
        }
    });
    if s.scene.uses_cam() {
        w::header(ui, Icon::Adjust, "Camera Adjustments");
        w::card(ui, |ui| camera_adjustments(ui, st, &mut s));
    }
    if s.scene == Scene::ScreenCam {
        w::header(ui, Icon::Overlay, "Camera Overlay");
        w::card(ui, |ui| overlay_controls(ui, &mut s));
    }

    w::header(ui, Icon::Audio, "Audio");
    w::card(ui, |ui| {
        w::row(ui, "System audio", |ui| w::switch(ui, &mut s.system_audio, idle));
        w::divider(ui);
        w::row(ui, "Microphone", |ui| w::switch(ui, &mut s.mic_enabled, idle));
        let mics = mic_options(st, &s);
        if combo(ui, "mic", &mut s.mic, &mics, idle && s.mic_enabled) {
            s.mic_name = mic_label(&mics, &s.mic);
        }
    });

    w::header(ui, Icon::Output, "Output");
    w::card(ui, |ui| {
        let codec = s.codec.map_or(t("Auto").to_string(), |c| format!("{c:?}").replace("H264", "H.264").replace("Hevc", "HEVC").replace("Prores", "ProRes 422"));
        let value = |ui: &mut Ui, text: String| {
            ui.add(egui::Label::new(RichText::new(&text).color(p.secondary)).truncate()).on_hover_text(text);
        };
        w::row(ui, "Format", |ui| value(ui, format!("{} · {} fps", s.resolution.to_uppercase(), s.fps)));
        w::divider(ui);
        w::row(ui, "Codec", |ui| value(ui, format!("{codec} · .{}", s.container)));
        w::divider(ui);
        w::row(ui, "Folder", |ui| value(ui, tilde(&s.output_dir)));
        w::divider(ui);
        if let Some(left) = st.disk_left {
            let low = left < 30.0 * 60.0;
            w::row(ui, "Space for", |ui| {
                let text = if left < 60.0 { t("Disk full").to_string() } else { tf("{} of recording", &[&crate::disk::duration(left)]) };
                ui.label(RichText::new(text).color(if low { RED } else { p.secondary }))
            })
            .on_hover_text(t("At least this long at these settings. A quiet screen takes less room. OpenWhy saves the file and stops before the disk is full."));
            w::divider(ui);
        }
        separate_controls(ui, &mut s, idle);
    });

    replay_controls(ui, st, &mut s);

    if s != st.settings {
        st.settings = s;
        // Camera adjustments and hidden windows follow at once.
        st.apply_camera();
        st.apply_hide();
        let _ = st.settings.save();
    }
}

/// The cards that cover the picture: "Starting soon" and "Be right back".
fn cover_controls(ui: &mut Ui, st: &mut State, s: &mut Settings) {
    use super::Cover;
    let p = theme::pal(ui);
    ui.add_space(8.0);
    w::card(ui, |ui| {
        ui.horizontal(|ui| {
            let width = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
            let soon = matches!(st.cover, Some(Cover::Soon(_)));
            let back = st.cover == Some(Cover::Back);
            for (on, label, tip) in [(soon, "Starting soon", "A card with a countdown"), (back, "Be right back", "A card for a break")] {
                let b = egui::Button::selectable(on, t(label)).frame_when_inactive(true).min_size(vec2(width, 26.0));
                if ui.add_sized(vec2(width, 26.0), b).on_hover_text(t(tip)).clicked() {
                    let next = match (on, label == "Starting soon") {
                        (true, _) => None,
                        (_, true) => Some(st.soon()),
                        (_, false) => Some(Cover::Back),
                    };
                    st.cmds.push(Cmd::Cover(next));
                }
            }
        });
        if st.cover.is_some() {
            w::hint(ui, "The recording shows the card, and your mic is off. Click it again to go back.");
        }
        let edit = egui::CollapsingHeader::new(RichText::new(t("Words and countdown")).size(SECONDARY).color(p.secondary)).id_salt("cards");
        edit.show_unindented(ui, |ui| {
            let line = |ui: &mut Ui, label: &str, text: &mut String, hint: &str| {
                w::field(ui, label, 72.0, |ui| {
                    ui.add(egui::TextEdit::singleline(text).hint_text(t(hint)).char_limit(80).margin(vec2(8.0, 4.0)).desired_width(ui.available_width()));
                });
            };
            line(ui, "Start", &mut s.soon_title, "Starting soon");
            w::field(ui, "Counts", 72.0, |ui| {
                ui.spacing_mut().slider_width = (ui.available_width() - 58.0).max(40.0);
                ui.add(egui::Slider::new(&mut s.soon_minutes, 0..=30).show_value(false));
                let text = if s.soon_minutes == 0 { t("Off").to_string() } else { tf("{} min", &[&s.soon_minutes]) };
                w::slot(ui, 50.0, Align::Max, RichText::new(text).size(SECONDARY + 1.0).color(p.secondary));
            });
            line(ui, "Break", &mut s.back_title, "Be right back");
            line(ui, "", &mut s.back_line, "A line under it (optional)");
        });
    });
}

/// Apps and windows left out of the recording while they stay on screen,
/// such as a script to read from. Changes apply live, also while recording,
/// to the preview and the file.
fn hide_controls(ui: &mut Ui, st: &mut State, s: &mut Settings) {
    use crate::settings::HiddenWindow;
    let p = theme::pal(ui);
    w::subhead(ui, "Hide from recording", None);
    // Every row is drawn, then the one whose Show was clicked goes.
    let mut show_app = None;
    for (i, a) in s.hidden_apps.iter().enumerate() {
        if hidden_row(ui, &a.name, "App", "Every window of this app, and its sound") {
            show_app = Some(i);
        }
    }
    let mut show_window = None;
    for (i, h) in s.hidden_windows.iter().enumerate() {
        if hidden_row(ui, &h.label, "Window", "This window only; its app's sound stays in") {
            show_window = Some(i);
        }
    }
    if let Some(i) = show_app {
        s.hidden_apps.remove(i);
    }
    if let Some(i) = show_window {
        s.hidden_windows.remove(i);
    }
    let apps: Vec<_> = st.hideable_apps.iter().filter(|a| !s.hidden_apps.contains(a)).cloned().collect();
    let windows: Vec<_> =
        st.hideable_windows.iter().filter(|(id, _)| !s.hidden_windows.iter().any(|h| h.id == *id)).cloned().collect();
    let full = ui.available_width();
    let opened = ui
        .allocate_ui_with_layout(vec2(full, 24.0), Layout::top_down(Align::Min), |ui| {
            egui::ComboBox::from_id_salt("hide")
                .width(full)
                .truncate()
                .icon(w::popup_chevrons)
                .selected_text(RichText::new(t("Hide an app or window…")).color(p.secondary))
                .show_ui(ui, |ui| {
                    let group = |ui: &mut Ui, title: &str| {
                        ui.label(RichText::new(t(title)).font(theme::semibold(SECONDARY)).color(p.secondary));
                    };
                    group(ui, "Apps");
                    for a in &apps {
                        if ui.selectable_label(false, &a.name).clicked() {
                            s.hidden_apps.push(a.clone());
                        }
                    }
                    ui.separator();
                    group(ui, "Windows");
                    for (id, label) in &windows {
                        if ui.selectable_label(false, label).clicked() {
                            s.hidden_windows.push(HiddenWindow { id: *id, label: label.clone() });
                        }
                    }
                })
                .response
                .clicked()
        })
        .inner;
    // Opening the menu lists apps and windows opened since the last look.
    if opened {
        st.refresh_devices = true;
    }
    if s.hidden_apps.is_empty() && s.hidden_windows.is_empty() {
        w::hint(ui, "Read a script or notes while you record: what you hide stays on your screen but not in the recording.");
    }
}

/// A hidden app or window: its name, what it is, and Show to record it
/// again. True when Show was clicked.
fn hidden_row(ui: &mut Ui, label: &str, kind: &str, tip: &str) -> bool {
    let width = ui.available_width();
    ui.allocate_ui_with_layout(vec2(width, w::ROW_H), Layout::right_to_left(Align::Center), |ui| {
        ui.set_min_size(vec2(width, w::ROW_H));
        let show = ui.button(t("Show")).on_hover_text(t("Record it again")).clicked();
        w::tag(ui, kind, false, tip);
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            ui.add(egui::Label::new(label).truncate()).on_hover_text(label);
        });
        show
    })
    .inner
}

/// 720p or 1080p from the camera (a new capture session: not while
/// recording).
fn resolution_picker(ui: &mut Ui, res: &mut CamResolution, enabled: bool) -> bool {
    let opts: Vec<(CamResolution, &str, bool, &str)> =
        CamResolution::ALL.iter().map(|r| (*r, r.label(), enabled, "Stop recording to change the camera's resolution")).collect();
    w::segmented(ui, res, &opts)
}

/// A value for the camera sliders: signed, with "0" for neutral.
fn signed(v: f64, decimals: usize, unit: &str) -> String {
    if v.abs() < 0.5 * 10f64.powi(-(decimals as i32)) {
        return format!("0{unit}");
    }
    format!("{v:+.decimals$}{unit}")
}

/// The picture settings of the camera in use (or selected): OpenWhy's software
/// adjustments, the camera's own hardware controls when it has any, the
/// preview guides, and presets. Live: also while recording.
fn camera_adjustments(ui: &mut Ui, st: &State, s: &mut Settings) {
    let p = theme::pal(ui);
    let Some(name) = st.look_camera() else {
        w::hint(ui, "No camera connected.");
        return;
    };
    let saved = s.look(&name);
    let mut lk = saved.clone();
    // The hardware controls belong to the camera that is running.
    let hw = st.uvc.snapshot();
    let running = st.camera_in_use.as_ref().filter(|(id, _)| hw.camera.as_deref() == Some(id.as_str())).is_some();
    const LABEL_W: f32 = 76.0;
    const VALUE_W: f32 = 50.0;
    let slider = |ui: &mut Ui, value: &mut f64, range: std::ops::RangeInclusive<f64>, step: f64, text: String, enabled: bool, tip: &str| -> bool {
        ui.spacing_mut().slider_width = (ui.available_width() - VALUE_W - 8.0).max(40.0);
        let resp = ui.add_enabled(enabled, egui::Slider::new(value, range).step_by(step).show_value(false));
        let resp = if tip.is_empty() {
            resp
        } else if enabled {
            resp.on_hover_text(t(tip))
        } else {
            resp.on_disabled_hover_text(t(tip))
        };
        w::slot(ui, VALUE_W, Align::Max, RichText::new(text).size(SECONDARY + 1.0).color(p.secondary));
        resp.changed()
    };

    w::subhead(ui, "Picture", Some(("OpenWhy", true, "Adjusted by OpenWhy: in the preview and the recording")));
    let a = &mut lk.adjust;
    w::field(ui, "White bal.", LABEL_W, |ui| {
        let t = a.temperature;
        let tip = "White balance in kelvin. 5600 K keeps the camera's color; lower is cooler, higher is warmer, as on a camera.";
        slider(ui, &mut a.temperature, look::KELVIN, 50.0, format!("{t:.0} K"), true, tip)
    });
    w::field(ui, "Tint", LABEL_W, |ui| {
        let t = a.tint;
        slider(ui, &mut a.tint, look::TINT, 1.0, signed(t, 0, ""), true, "Green (left) to magenta (right)")
    });
    w::field(ui, "Exposure", LABEL_W, |ui| {
        let e = a.exposure;
        slider(ui, &mut a.exposure, look::EXPOSURE, 0.1, signed(e, 1, " EV"), true, "In stops, applied by OpenWhy")
    });
    for (label, v) in [("Brightness", &mut a.brightness), ("Contrast", &mut a.contrast), ("Saturation", &mut a.saturation)] {
        w::field(ui, label, LABEL_W, |ui| {
            let x = *v;
            slider(ui, v, look::PERCENT, 1.0, signed(x, 0, ""), true, "")
        });
    }
    w::field(ui, "Sharpness", LABEL_W, |ui| {
        let x = a.sharpness;
        slider(ui, &mut a.sharpness, look::SHARPNESS, 0.5, signed(x, 1, ""), true, "Below 0 softens, above 0 sharpens")
    });
    w::field(ui, "Denoise", LABEL_W, |ui| {
        let x = a.noise_reduction;
        let text = if x == 0.0 { t("Off").into() } else { format!("{x:.1}") };
        slider(ui, &mut a.noise_reduction, look::NOISE, 0.5, text, true, "Noise reduction on top of the camera's own")
    });
    if running && hw.usb {
        w::hint(ui, "OpenWhy can't set shutter speed or ISO over USB. Use Exposure instead.");
    }

    // Hardware controls the camera answers for.
    let mut hw_sets: Vec<(Control, i32)> = vec![];
    // An error (the camera couldn't be opened) shows here too.
    if running && (hw.probing || !hw.controls.is_empty() || hw.error.is_some()) {
        w::divider(ui);
        w::subhead(ui, "Lens", Some(("Camera", false, "Set on the camera itself over USB")));
        if hw.probing {
            w::hint(ui, "Reading the camera's controls…");
        }
        let auto = hw.get(Control::FocusAuto).map(|c| c.range.cur != 0);
        for c in Control::ALL {
            let Some(cs) = hw.get(c) else { continue };
            let r = cs.range;
            let mut v = r.cur as f64;
            let changed = match c {
                Control::FocusAuto => {
                    let mut on = r.cur != 0;
                    let resp = w::row(ui, "Autofocus", |ui| w::switch(ui, &mut on, true));
                    v = if on { 1.0 } else { 0.0 };
                    resp.changed()
                }
                _ => {
                    let (label, text, enabled) = match c {
                        // 100 is 1x on cameras whose zoom starts there.
                        Control::Zoom if r.min > 0 => ("Zoom", format!("{:.1}x", v / r.min as f64), true),
                        Control::Zoom => ("Zoom", format!("{v:.0}"), true),
                        Control::Roll => ("Roll", format!("{v:+.0}°").replace("+0°", "0°"), true),
                        _ => ("Focus", format!("{v:.0}"), auto != Some(true)),
                    };
                    let tip = match c {
                        Control::Focus if enabled => "Manual focus position (experimental)",
                        Control::Focus => "Turn off autofocus to focus by hand",
                        _ => "",
                    };
                    w::field(ui, label, LABEL_W, |ui| slider(ui, &mut v, r.min as f64..=r.max as f64, r.step as f64, text, enabled, tip))
                }
            };
            if changed && v.round() as i32 != r.cur {
                hw_sets.push((c, v.round() as i32));
            }
        }
        if let Some(e) = &hw.error {
            ui.add(egui::Label::new(RichText::new(e).size(SECONDARY).color(RED)).wrap());
        }
    }
    for &(c, v) in &hw_sets {
        st.uvc.set(c, v);
        lk.hardware.insert(c, v);
        if c == Control::FocusAuto && v != 0 {
            lk.hardware.remove(&Control::Focus);
        }
    }

    w::divider(ui);
    w::subhead(ui, "Guides", Some(("Preview", false, "Shown in the preview only, never recorded")));
    w::row(ui, "Zebras", |ui| w::switch(ui, &mut lk.zebras, true)).on_hover_text(t("Stripes over overexposed areas (95% and up)"));
    w::row(ui, "Thirds grid", |ui| w::switch(ui, &mut lk.grid, true));

    w::divider(ui);
    // Presets share a row: the 5600 K one takes what the 5000 K one leaves.
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let small = 64.0;
        let presets = [("Osmo studio (5600K)", 5600.0, ui.available_width() - small - 6.0), ("5000K", 5000.0, small)];
        for (label, k, width) in presets {
            let tip = tf("White balance {} K, sharpness -1, autofocus, zebras and grid on; noise reduction off (OpenWhy can't lower the camera's own). Zoom and roll stay.", &[&k]);
            if ui.add(egui::Button::new(t(label)).min_size(vec2(width, 24.0))).on_hover_text(tip).clicked() {
                lk = lk.osmo_studio(k);
                if running && hw.get(Control::FocusAuto).is_some() {
                    st.uvc.set(Control::FocusAuto, 1);
                }
            }
        }
    });
    let can_reset = lk != CameraLook::default() || (running && !hw.controls.is_empty());
    w::row(ui, "Defaults", |ui| {
        let tip = "Back to the camera's own picture: OpenWhy's adjustments off, the camera's controls to their defaults, guides off";
        if ui.add_enabled(can_reset, egui::Button::new(t("Reset"))).on_hover_text(t(tip)).clicked() {
            lk = CameraLook::default();
            if running {
                st.uvc.reset();
            }
        }
    });
    if lk != saved {
        s.set_look(&name, lk);
    }
}

fn bytes_text(b: usize) -> String {
    if b >= 1 << 30 { format!("{:.1} GB", b as f64 / (1u64 << 30) as f64) } else { format!("{:.0} MB", b as f64 / (1u64 << 20) as f64) }
}

/// Separate files: the screen and the camera each in a file of its own,
/// with the composed video too if wanted. It needs a camera scene.
fn separate_controls(ui: &mut Ui, s: &mut Settings, idle: bool) {
    use crate::separate::Files;
    let cam = s.scene.uses_cam();
    let mut separate = s.files.separate();
    let mut composed = s.files == Files::Both;
    w::row(ui, "Separate files", |ui| w::switch(ui, &mut separate, idle && cam))
        .on_hover_text(t("Record the screen and the camera to two files, in sync, to edit apart"));
    if !cam {
        w::hint(ui, "Pick a camera scene to record the camera separately.");
    } else if separate {
        w::hint(ui, "NAME-screen.mov and NAME-camera.mov start and stop together.");
        w::divider(ui);
        w::row(ui, "Composed video too", |ui| w::switch(ui, &mut composed, idle));
    }
    s.files = match (separate, composed) {
        (false, _) => Files::Composed,
        (true, false) => Files::Separate,
        (true, true) => Files::Both,
    };
}

/// The replay buffer runs with or without a recording.
fn replay_controls(ui: &mut Ui, st: &mut State, s: &mut Settings) {
    let p = theme::pal(ui);
    w::header(ui, Icon::Replay, "Replay Buffer");
    w::card(ui, |ui| {
        w::row(ui, "Keep recent footage", |ui| w::switch(ui, &mut s.replay_enabled, true));
        w::field(ui, "Length", 72.0, |ui| {
            ui.spacing_mut().slider_width = (ui.available_width() - 48.0).max(40.0);
            ui.add(egui::Slider::new(&mut s.replay_secs, 15..=300).step_by(5.0).show_value(false));
            w::slot(ui, 40.0, Align::Max, RichText::new(tf("{} s", &[&s.replay_secs])).size(SECONDARY + 1.0).color(p.secondary));
        });
        if let Some((held, bytes)) = st.replay_stats {
            w::divider(ui);
            ui.horizontal(|ui| {
                let tip = match st.replay_hotkey {
                    Some(true) => "Save the buffer to an MP4 without stopping (⇧⌘S)",
                    _ => "Save the buffer to an MP4 without stopping (⇧⌘S unavailable)",
                };
                if ui.add_enabled(held > 0.0, egui::Button::new(t("Save Replay"))).on_hover_text(t(tip)).clicked() {
                    st.cmds.push(Cmd::SaveReplay);
                }
                ui.label(RichText::new(tf("{} s · {} in memory", &[&format!("{held:.0}"), &bytes_text(bytes)])).size(SECONDARY).color(p.secondary));
            });
        }
    });
}

pub fn settings_window(ui: &mut Ui, st: &mut State) {
    if let Some((what, quit)) = st.arrival.shows() {
        moving::show_doing(ui, what, quit, crate::i18n::chinese());
        return title_strip(ui);
    }
    if let Some(trouble) = st.arrival.failed {
        match moving::show_later(ui, trouble, moving::must_quit(), crate::i18n::chinese()) {
            Some(moving::Answer::Again) => st.cmds.push(Cmd::BringOver),
            Some(moving::Answer::Quit) => st.cmds.push(Cmd::Quit),
            Some(_) => st.arrival.failed = None,
            None => {}
        }
        return title_strip(ui);
    }
    let p = theme::pal(ui);
    let idle = st.recording.is_none() && !st.finishing;
    egui::Panel::top("settings-toolbar")
        .exact_size(TOOLBAR_H)
        .frame(egui::Frame::NONE.fill(p.window).inner_margin(Margin::symmetric(12, 0)))
        .show(ui, |ui| {
            toolbar(ui, |ui| {
                ui.label(RichText::new(t("Settings")).font(theme::semibold(BODY)));
            });
        });
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE.fill(p.window).inner_margin(Margin::symmetric(20, 12)))
        .show(ui, |ui| {
            if !idle {
                ui.label(RichText::new(t("Settings are locked while recording.")).color(p.secondary));
            }
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.add_enabled_ui(idle, |ui| settings_form(ui, st));
                // The overlay stays editable while recording (applied live).
                section(ui, "CAMERA OVERLAY");
                let mut s = st.settings.clone();
                overlay_controls(ui, &mut s);
                if s != st.settings {
                    st.settings = s;
                    st.apply_pip();
                    let _ = st.settings.save();
                }
            });
        });
}

/// The output folder and its Choose… button; true when it was clicked.
fn folder_row(ui: &mut Ui, path: &str) -> bool {
    ui.allocate_ui_with_layout(vec2(ui.available_width(), 24.0), Layout::right_to_left(Align::Center), |ui| {
        let clicked = ui.button(t("Choose…")).clicked();
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            ui.add(egui::Label::new(RichText::new(path).size(SECONDARY)).truncate()).on_hover_text(path);
        });
        clicked
    })
    .inner
}

/// Automatic updates, this version and a newer one.
fn updates(ui: &mut Ui, u: &super::updater::Status, cmds: &mut Vec<Cmd>, grid: &dyn Fn(&mut Ui, &str, &mut dyn FnMut(&mut Ui))) {
    let gray = theme::pal(ui).secondary;
    grid(ui, "updates", &mut |ui| {
        ui.label(t("Automatic updates"));
        let mut auto = u.auto;
        if ui.add_enabled(u.works, egui::Checkbox::new(&mut auto, t("Install new versions in the background"))).changed() {
            cmds.push(Cmd::AutoUpdate(auto));
        }
        ui.end_row();
        ui.label(t("Version"));
        ui.horizontal(|ui| {
            ui.label(super::updater::version());
            let button = if u.waiting { "Update Now" } else if u.available.is_some() { "Update…" } else { "Check Now" };
            if ui.button(t(button)).clicked() {
                cmds.push(Cmd::CheckForUpdates);
            }
        });
        ui.end_row();
        let state = match (&u.available, &u.last_check) {
            _ if u.misplaced => t("Move OpenWhy to the Applications folder to get updates.").to_string(),
            _ if !u.works => t("This build can't update itself. Get new versions from GitHub.").to_string(),
            (Some(v), _) if u.waiting => tf("{} is downloaded and installs when the Mac is idle or OpenWhy quits.", &[v]),
            (Some(v), _) => tf("{} is available", &[v]),
            (None, Some(at)) => tf("Last checked: {}", &[at]),
            (None, None) => t("Not checked yet").to_string(),
        };
        ui.label("");
        ui.add(egui::Label::new(RichText::new(state).size(SECONDARY).color(gray)).wrap());
        ui.end_row();
    });
    w::hint(ui, "Checked at launch and once a day, only by reading the list of versions on GitHub. Updates never interrupt a recording.");
}

fn settings_form(ui: &mut Ui, st: &mut State) {
    let mut s = st.settings.clone();
    let grid = |ui: &mut Ui, id: &str, add: &mut dyn FnMut(&mut Ui)| {
        egui::Grid::new(id).num_columns(2).spacing(vec2(12.0, 8.0)).min_col_width(110.0).show(ui, |ui| add(ui));
    };

    section(ui, "GENERAL");
    grid(ui, "general", &mut |ui| {
        ui.label(t("Language"));
        let opts: Vec<(Language, String)> = Language::ALL.iter().map(|l| (*l, l.label().to_string())).collect();
        if combo(ui, "language", &mut s.language, &opts, true) {
            s.localize_cards();
        }
        ui.end_row();
        // Else it is among the updates.
        if !st.update.listed {
            ui.label(t("Version"));
            ui.label(super::updater::version());
            ui.end_row();
        }
    });

    if let Some(now) = st.offer() {
        let says = moving::offer(crate::i18n::chinese());
        section(ui, says.title);
        w::hint(ui, says.text);
        ui.add_space(4.0);
        if ui.add_enabled(now, egui::Button::new(says.button)).clicked() {
            st.cmds.push(Cmd::BringOver);
        }
        if !now {
            w::hint(ui, says.busy);
        }
    }

    if st.update.listed {
        section(ui, "UPDATES");
        updates(ui, &st.update, &mut st.cmds, &grid);
    }

    section(ui, "OUTPUT");
    grid(ui, "out", &mut |ui| {
        ui.label(t("Folder"));
        if folder_row(ui, &tilde(&s.output_dir))
            && let Some(d) = rfd::FileDialog::new().set_directory(&s.output_dir).pick_folder()
        {
            s.output_dir = d;
        }
        ui.end_row();
        ui.label(t("Format"));
        let opts = [("mov".to_string(), "QuickTime (.mov)".to_string()), ("mp4".to_string(), "MPEG-4 (.mp4)".to_string())];
        combo(ui, "container", &mut s.container, &opts, s.codec != Some(Codec::Prores));
        ui.end_row();
        ui.label(t("Files"));
        use crate::separate::Files;
        let opts = vec![
            (Files::Composed, t("One video (the scene)").to_string()),
            (Files::Separate, t("Screen and camera, separately").to_string()),
            (Files::Both, t("Both: the video and the two files").to_string()),
        ];
        combo(ui, "files", &mut s.files, &opts, st.recording.is_none() && !st.finishing);
        ui.end_row();
        ui.label(t("New file"));
        let opts: Vec<(u32, String)> = [(0, "Never (one file)"), (30, "Every 30 minutes"), (60, "Every hour"), (120, "Every 2 hours"), (240, "Every 4 hours")]
            .iter()
            .map(|(m, l)| (*m, t(l).to_string()))
            .collect();
        combo(ui, "split", &mut s.split_minutes, &opts, st.recording.is_none());
        ui.end_row();
        if s.files.separate() && !s.scene.uses_cam() {
            ui.label("");
            ui.label(RichText::new(t("Separate files need a camera scene.")).size(SECONDARY).color(theme::pal(ui).secondary));
            ui.end_row();
        }
    });

    section(ui, "VIDEO");
    grid(ui, "video", &mut |ui| {
        ui.label(t("Resolution"));
        let opts: Vec<(String, String)> = RESOLUTIONS.iter().map(|(l, v)| (v.to_string(), t(l).to_string())).collect();
        combo(ui, "res", &mut s.resolution, &opts, true);
        ui.end_row();
        ui.label(t("Frame rate"));
        let opts: Vec<(u32, String)> = FPS.iter().map(|f| (*f, format!("{f} fps"))).collect();
        combo(ui, "fps", &mut s.fps, &opts, true);
        ui.end_row();
        ui.label(t("Codec"));
        let opts = vec![
            (None, t("Auto (H.264 ≤1080p, HEVC above)").to_string()),
            (Some(Codec::H264), "H.264".to_string()),
            (Some(Codec::Hevc), "HEVC (H.265)".to_string()),
            (Some(Codec::Prores), "ProRes 422 (.mov)".to_string()),
        ];
        combo(ui, "codec", &mut s.codec, &opts, true);
        ui.end_row();
        ui.label(t("Bitrate"));
        ui.horizontal(|ui| {
            let mut auto = s.bitrate_mbps.is_none();
            if ui.add_enabled(s.codec != Some(Codec::Prores), egui::Checkbox::new(&mut auto, t("Auto"))).changed() {
                s.bitrate_mbps = if auto { None } else { Some(30.0) };
            }
            if let Some(b) = &mut s.bitrate_mbps {
                ui.add(egui::Slider::new(b, 2.0..=200.0).suffix(" Mb/s").logarithmic(true).integer());
            }
        });
        ui.end_row();
        ui.label(t("Cursor"));
        ui.horizontal(|ui| {
            ui.checkbox(&mut s.cursor, t("Show"));
            ui.add_enabled(s.cursor, egui::Checkbox::new(&mut s.clicks, t("Highlight clicks")));
        });
        ui.end_row();
        ui.label(t("Preview"));
        ui.checkbox(&mut s.preview_low_power, t("Low power (half resolution, 15 fps)"));
        ui.end_row();
    });

    section(ui, "AUDIO");
    grid(ui, "audio", &mut |ui| {
        ui.label(t("System audio"));
        ui.checkbox(&mut s.system_audio, t("Record"));
        ui.end_row();
        ui.label(t("Microphone"));
        let mics = mic_options(st, &s);
        ui.horizontal(|ui| {
            ui.checkbox(&mut s.mic_enabled, "");
            if combo(ui, "mic2", &mut s.mic, &mics, s.mic_enabled) {
                s.mic_name = mic_label(&mics, &s.mic);
            }
        });
        ui.end_row();
        ui.label(t("Tracks"));
        let opts = vec![
            (AudioLayout::Both, t("Mix + separate system & mic").to_string()),
            (AudioLayout::Mix, t("Mix only").to_string()),
            (AudioLayout::Stems, t("Separate only").to_string()),
        ];
        combo(ui, "tracks", &mut s.audio_tracks, &opts, true);
        ui.end_row();
        ui.label(t("Levels"));
        ui.label(RichText::new(t("Set with the faders under the preview, also while recording.")).size(SECONDARY).color(theme::pal(ui).secondary));
        ui.end_row();
    });

    section(ui, "REPLAY BUFFER");
    {
        grid(ui, "live", &mut |ui| {
            ui.label(t("Resolution"));
            let opts: Vec<(String, String)> =
                [("720p", "720p"), ("1080p", "1080p"), ("1440p", "1440p"), ("4k", "4K")].iter().map(|(v, l)| (v.to_string(), l.to_string())).collect();
            combo(ui, "live-res", &mut s.live_resolution, &opts, true);
            ui.end_row();
            ui.label(t("Codec"));
            let opts: Vec<(String, String)> = [("h264", "H.264"), ("hevc", "HEVC (H.265)")]
                .iter()
                .map(|(v, l)| (v.to_string(), l.to_string()))
                .collect();
            combo(ui, "live-codec", &mut s.live_codec, &opts, true);
            ui.end_row();
            ui.label(t("Video bitrate"));
            ui.horizontal(|ui| {
                ui.checkbox(&mut s.live_bitrate_auto, t("Automatic"));
                if !s.live_bitrate_auto {
                    ui.add(egui::Slider::new(&mut s.live_bitrate_kbps, 1000..=60_000).suffix(" kb/s").step_by(500.0).logarithmic(true));
                }
            });
            ui.end_row();
            ui.label(t("Rate control"));
            ui.checkbox(&mut s.live_cbr, t("Constant bitrate (CBR)"));
            ui.end_row();
            ui.label(t("Keyframe every"));
            ui.add(egui::Slider::new(&mut s.keyframe_secs, 1.0..=4.0).suffix(t(" s")).step_by(0.5));
            ui.end_row();
            ui.label(t("Audio bitrate"));
            let opts: Vec<(u32, String)> = [96, 128, 160, 192, 256, 320].iter().map(|k| (*k, format!("{k} kb/s"))).collect();
            combo(ui, "live-audio", &mut s.live_audio_kbps, &opts, true);
            ui.end_row();
        });
    }
    // Below the grid: a long line in it would widen the whole column.
    let c = s.live_config();
    w::hint(
        ui,
        &tf(
            "The replay buffer keeps up to {}p at {} Mb/s. The frame keeps its shape and is never larger than the recording.",
            &[&c.height, &format!("{:.1}", c.bitrate as f64 / 1e6)],
        ),
    );

    section(ui, "CAMERA");
    grid(ui, "cam", &mut |ui| {
        ui.label(t("Camera"));
        let mut cams: Vec<(Option<String>, String)> = vec![(None, t("Default camera").into())];
        cams.extend(st.cameras.iter().map(|d| (Some(d.id.clone()), d.name.clone())));
        combo(ui, "cam2", &mut s.camera, &cams, true);
        ui.end_row();
        ui.label(t("Resolution"));
        let opts: Vec<(CamResolution, String)> = CamResolution::ALL.iter().map(|r| (*r, tf("{} (the camera's closest)", &[&r.label()]))).collect();
        combo(ui, "cam-res", &mut s.camera_resolution, &opts, true);
        ui.end_row();
        ui.label("");
        ui.label(RichText::new(t("Adjust the picture in the main window, under Camera Adjustments.")).size(SECONDARY).color(theme::pal(ui).secondary));
        ui.end_row();
    });
    ui.add_space(12.0);
    if ui.button(t("Restore Defaults")).clicked() {
        // Each camera's picture settings have their own Reset.
        s = crate::settings::Settings {
            output_dir: s.output_dir.clone(),
            camera_looks: s.camera_looks.clone(),
            language: s.language,
            ..Default::default()
        };
        s.localize_cards();
    }
    if s != st.settings {
        st.settings = s;
        let _ = st.settings.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The light segments `thirds` draws for a 300x180 camera at (10, 20).
    fn grid_lines(shape: Shape) -> Vec<[egui::Pos2; 2]> {
        let ctx = egui::Context::default();
        let r = egui::Rect::from_min_size(egui::pos2(10.0, 20.0), vec2(300.0, 180.0));
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(400.0, 300.0))), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| thirds(ui, r, shape, 0.5));
        out.textures_delta.clear();
        out.shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::LineSegment { points, stroke } if stroke.color == Color32::from_white_alpha(140) => Some(*points),
                _ => None,
            })
            .collect()
    }

    /// Rule-of-thirds lines sit at a third and two thirds of the camera's
    /// rectangle, and stay inside a round overlay.
    #[test]
    fn thirds_grid() {
        let lines = grid_lines(Shape::Rect);
        assert_eq!(lines.len(), 4);
        let near = |a: f32, b: f32| (a - b).abs() < 0.01;
        let verticals: Vec<f32> = lines.iter().filter(|p| near(p[0].x, p[1].x)).map(|p| p[0].x).collect();
        let horizontals: Vec<f32> = lines.iter().filter(|p| near(p[0].y, p[1].y)).map(|p| p[0].y).collect();
        assert!(verticals.iter().any(|&x| near(x, 110.0)) && verticals.iter().any(|&x| near(x, 210.0)), "{verticals:?}");
        assert!(horizontals.iter().any(|&y| near(y, 80.0)) && horizontals.iter().any(|&y| near(y, 140.0)), "{horizontals:?}");
        for p in &lines {
            let len = (p[1] - p[0]).length();
            assert!(near(len, 180.0) || near(len, 300.0), "full-length lines: {p:?}");
        }
        // In a circle the lines are chords: shorter, still inside the box.
        for p in grid_lines(Shape::Circle) {
            let (len, full) = ((p[1] - p[0]).length(), if near(p[0].x, p[1].x) { 180.0 } else { 300.0 });
            assert!(len > 0.5 * full && len < full - 10.0, "{p:?}");
            assert!(p.iter().all(|q| q.x >= 10.0 && q.x <= 310.0 && q.y >= 20.0 && q.y <= 200.0), "{p:?}");
        }
    }

    /// A long folder path is cut short: it must not push its button, and with
    /// it the whole settings form, past the edge of the window.
    #[test]
    fn a_long_folder_path_fits_the_settings_window() {
        let ctx = egui::Context::default();
        let path = format!("~/{}", "很長的資料夾 long folder name/".repeat(12));
        let mut right = 0.0;
        for _ in 0..3 {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(460.0, 400.0))), ..Default::default() };
            ctx.run_ui(input, |ui| {
                let grid = egui::Grid::new("out").num_columns(2).min_col_width(110.0).show(ui, |ui| {
                    ui.label("Folder");
                    folder_row(ui, &path);
                    ui.end_row();
                });
                right = grid.response.rect.right();
            })
            .textures_delta
            .clear();
        }
        assert!(right > 200.0 && right <= 460.0, "the row ends at {right}");
    }

    #[test]
    fn camera_slider_values() {
        assert_eq!(signed(0.0, 0, ""), "0");
        assert_eq!(signed(-0.04, 1, " EV"), "0 EV");
        assert_eq!(signed(0.3, 1, " EV"), "+0.3 EV");
        assert_eq!(signed(-12.0, 0, ""), "-12");
    }

    #[test]
    fn levels_as_text_and_typed() {
        assert_eq!(db_text(MIN_DB), "-∞ dB");
        assert_eq!(db_text(-6.04), "-6.0 dB");
        assert_eq!(db_text(0.01), "0.0 dB");
        assert_eq!(db_text(3.5), "+3.5 dB");
        for (typed, db) in [("-6", -6.0), ("-6 dB", -6.0), ("−6.5dB", -6.5), ("+3", 3.0), ("4.0 db", 4.0), ("-inf", MIN_DB as f64), ("-∞ dB", MIN_DB as f64), ("Off", MIN_DB as f64)] {
            assert_eq!(parse_db(typed), Some(db), "{typed}");
        }
        assert_eq!(parse_db("loud"), None);
        assert_eq!(parse_db("inf"), Some(f64::INFINITY), "the top of the fader, once clamped");
        // What the field shows parses back.
        for db in [MIN_DB, -6.0, 0.0, 3.5] {
            assert_eq!(parse_db(&db_text(db)), Some(db as f64));
        }
    }
}
