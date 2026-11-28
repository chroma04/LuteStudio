//! Custom widgets: knobs, meters, the pluck-point string, bend curve editor, icon buttons.

use crate::theme;
use eframe::egui::{self, pos2, vec2, Color32, CornerRadius, FontId, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui};

#[derive(Clone, Copy)]
pub enum Icon {
    Play,
    Pause,
    Stop,
    Rewind,
    Loop,
    Metronome,
    Plus,
}

pub fn icon_button(ui: &mut Ui, icon: Icon, active: bool, tooltip: &str) -> Response {
    let size = vec2(30.0, 26.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let hovered = resp.hovered();
    let bg = if active {
        Color32::from_rgb(0x3d, 0x33, 0x25)
    } else if hovered {
        theme::BG3
    } else {
        theme::BG2
    };
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(4), bg);
    if active {
        p.rect_stroke(rect, CornerRadius::same(4), Stroke::new(1.0, theme::ACCENT_DIM), StrokeKind::Inside);
    }
    let c = rect.center();
    let col = if active { theme::ACCENT } else if hovered { theme::NOTE } else { theme::TEXT };
    match icon {
        Icon::Play => {
            let pts = vec![c + vec2(-5.0, -7.0), c + vec2(7.0, 0.0), c + vec2(-5.0, 7.0)];
            p.add(Shape::convex_polygon(pts, col, Stroke::NONE));
        }
        Icon::Pause => {
            p.rect_filled(Rect::from_center_size(c + vec2(-4.0, 0.0), vec2(4.0, 13.0)), 1.0, col);
            p.rect_filled(Rect::from_center_size(c + vec2(4.0, 0.0), vec2(4.0, 13.0)), 1.0, col);
        }
        Icon::Stop => {
            p.rect_filled(Rect::from_center_size(c, vec2(12.0, 12.0)), 1.5, col);
        }
        Icon::Rewind => {
            p.rect_filled(Rect::from_center_size(c + vec2(-7.0, 0.0), vec2(2.5, 12.0)), 0.5, col);
            let pts = vec![c + vec2(6.0, -6.5), c + vec2(6.0, 6.5), c + vec2(-5.0, 0.0)];
            p.add(Shape::convex_polygon(pts, col, Stroke::NONE));
        }
        Icon::Loop => {
            let s = Stroke::new(1.8, col);
            let r = Rect::from_center_size(c, vec2(16.0, 10.0));
            p.rect_stroke(r, CornerRadius::same(4), s, StrokeKind::Middle);
            let pts = vec![pos2(r.right() - 1.0, r.top() - 3.5), pos2(r.right() + 3.0, r.top()), pos2(r.right() - 1.0, r.top() + 3.5)];
            p.add(Shape::convex_polygon(pts, col, Stroke::NONE));
        }
        Icon::Metronome => {
            let pts = vec![c + vec2(-6.0, 7.0), c + vec2(6.0, 7.0), c + vec2(2.5, -7.0), c + vec2(-2.5, -7.0)];
            p.add(Shape::closed_line(pts, Stroke::new(1.5, col)));
            p.line_segment([c + vec2(0.0, 5.0), c + vec2(5.0, -6.0)], Stroke::new(1.5, col));
        }
        Icon::Plus => {
            p.line_segment([c + vec2(-6.0, 0.0), c + vec2(6.0, 0.0)], Stroke::new(2.0, col));
            p.line_segment([c + vec2(0.0, -6.0), c + vec2(0.0, 6.0)], Stroke::new(2.0, col));
        }
    }
    resp.on_hover_text(tooltip)
}

/// Rotary knob. Drag vertically; double-click resets to `default`.
pub fn knob(ui: &mut Ui, value: &mut f32, range: std::ops::RangeInclusive<f32>, default: f32, label: &str, fmt: impl Fn(f32) -> String) -> Response {
    let size = vec2(54.0, 62.0);
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let (lo, hi) = (*range.start(), *range.end());
    if resp.dragged() {
        let d = -resp.drag_delta().y / 150.0 * (hi - lo);
        let fine = if ui.input(|i| i.modifiers.shift) { 0.2 } else { 1.0 };
        *value = (*value + d * fine).clamp(lo, hi);
        resp.mark_changed();
    }
    if resp.double_clicked() {
        *value = default;
        resp.mark_changed();
    }
    let p = ui.painter();
    let c = pos2(rect.center().x, rect.top() + 22.0);
    let r = 15.0;
    let t = ((*value - lo) / (hi - lo)).clamp(0.0, 1.0);
    let a0 = std::f32::consts::PI * 0.75;
    let sweep = std::f32::consts::PI * 1.5;
    let arc = |from: f32, to: f32, col: Color32, w: f32| {
        let n = 24;
        let pts: Vec<Pos2> = (0..=n)
            .map(|i| {
                let a = a0 + sweep * (from + (to - from) * i as f32 / n as f32);
                c + vec2(a.cos(), a.sin()) * r
            })
            .collect();
        p.add(Shape::line(pts, Stroke::new(w, col)));
    };
    arc(0.0, 1.0, theme::BG3, 3.5);
    if t > 0.001 {
        arc(0.0, t, theme::ACCENT, 3.5);
    }
    p.circle_filled(c, r - 5.0, if resp.hovered() { theme::BG3 } else { theme::BG2 });
    let a = a0 + sweep * t;
    p.line_segment([c + vec2(a.cos(), a.sin()) * 3.0, c + vec2(a.cos(), a.sin()) * (r - 5.0)], Stroke::new(2.0, theme::NOTE));
    p.text(pos2(rect.center().x, rect.bottom() - 15.0), egui::Align2::CENTER_CENTER, label, FontId::proportional(10.5), theme::TEXT_DIM);
    p.text(pos2(rect.center().x, rect.bottom() - 4.0), egui::Align2::CENTER_CENTER, fmt(*value), FontId::proportional(10.5), theme::TEXT);
    resp
}

/// Horizontal peak meter (linear amplitude input).
pub fn meter(ui: &mut Ui, peak: f32, width: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 8.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 2.0, theme::BG0);
    let db = 20.0 * peak.max(1e-6).log10();
    let t = ((db + 60.0) / 60.0).clamp(0.0, 1.0);
    let col = if db > -1.0 {
        theme::RED
    } else if db > -9.0 {
        theme::ACCENT
    } else {
        theme::GREEN
    };
    let mut r = rect;
    r.set_width(rect.width() * t);
    p.rect_filled(r, 2.0, col);
}

/// The plucking point on a stylised string, with the resulting partial amplitudes.
/// `value` is the fraction of the scale length from the bridge.
pub fn pluck_point(ui: &mut Ui, value: &mut f32, technique_width_mm: f32, scale_mm: f32, mixed: bool) -> Response {
    let w = ui.available_width().max(200.0);
    let (rect, mut resp) = ui.allocate_exact_size(vec2(w, 84.0), Sense::click_and_drag());
    let p = ui.painter();
    p.rect_filled(rect, 4.0, theme::BG0);
    // Map: bridge on the right (as seen by the player), half-string on the left.
    let x0 = rect.left() + 10.0;
    let x1 = rect.right() - 10.0;
    let max = 0.5f32;
    let to_x = |v: f32| x1 - (v / max) * (x1 - x0);
    let from_x = |x: f32| ((x1 - x) / (x1 - x0) * max).clamp(0.03, 0.5);
    if let Some(pos) = resp.interact_pointer_pos() {
        if resp.dragged() || resp.clicked() {
            *value = from_x(pos.x);
            resp.mark_changed();
        }
    }
    let ys = rect.top() + 24.0;
    // Soundhole region and bridge.
    let hole_c = to_x(0.25);
    p.circle_stroke(pos2(hole_c, ys), 11.0, Stroke::new(1.0, theme::LINE));
    p.rect_filled(Rect::from_center_size(pos2(x1 + 2.0, ys), vec2(5.0, 16.0)), 1.0, theme::ROSEWOOD);
    p.line_segment([pos2(x0 - 6.0, ys), pos2(x1, ys)], Stroke::new(1.6, theme::STRING_NYLON));
    let x = to_x(*value);
    let col = if mixed { theme::TEXT_DIM } else { theme::ACCENT };
    p.circle_filled(pos2(x, ys), 5.5, col);
    let label = format!("{:.0} mm from bridge", *value * scale_mm);
    p.text(pos2(rect.left() + 8.0, rect.top() + 4.0), egui::Align2::LEFT_TOP, "sul tasto", FontId::proportional(10.0), theme::TEXT_DIM);
    p.text(pos2(rect.right() - 8.0, rect.top() + 4.0), egui::Align2::RIGHT_TOP, "ponticello", FontId::proportional(10.0), theme::TEXT_DIM);
    p.text(pos2(rect.center().x, rect.top() + 4.0), egui::Align2::CENTER_TOP, label, FontId::proportional(10.5), theme::TEXT);
    // Partial spectrum implied by the pluck geometry (sin(k pi b)/k^2 with contact width roll-off).
    let base = rect.bottom() - 6.0;
    let top = ys + 14.0;
    let n = 24;
    let bw = (rect.width() - 20.0) / n as f32;
    let beta = *value as f64;
    let wn = (technique_width_mm / scale_mm) as f64;
    let mut amps = Vec::with_capacity(n);
    for k in 1..=n {
        let kf = k as f64;
        let a = ((kf * std::f64::consts::PI * beta).sin() / kf).abs() * (-0.5 * (kf * std::f64::consts::PI * wn * 0.5).powi(2)).exp();
        amps.push(a);
    }
    let amax = amps.iter().cloned().fold(1e-9, f64::max);
    for (i, a) in amps.iter().enumerate() {
        let db = 20.0 * (a / amax).max(1e-4).log10();
        let h = ((db + 40.0) / 40.0).clamp(0.02, 1.0) as f32 * (base - top);
        let r = Rect::from_min_max(pos2(rect.left() + 10.0 + i as f32 * bw + 1.0, base - h), pos2(rect.left() + 10.0 + (i + 1) as f32 * bw - 1.0, base));
        p.rect_filled(r, 1.0, theme::TEAL.gamma_multiply(0.75));
    }
    resp
}

/// Small bend-curve editor (breakpoints in fraction-of-note vs semitones). Returns true if edited.
pub fn bend_editor(ui: &mut Ui, points: &mut Vec<(f32, f32)>) -> bool {
    let w = ui.available_width().max(200.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 90.0), Sense::click_and_drag());
    let p = ui.painter();
    p.rect_filled(rect, 4.0, theme::BG0);
    let max_semis = 3.0f32;
    let to_pos = |pt: (f32, f32)| pos2(rect.left() + 8.0 + pt.0 * (rect.width() - 16.0), rect.bottom() - 8.0 - pt.1 / max_semis * (rect.height() - 16.0));
    for s in 0..=6 {
        let y = rect.bottom() - 8.0 - s as f32 * 0.5 / max_semis * (rect.height() - 16.0);
        p.line_segment([pos2(rect.left() + 8.0, y), pos2(rect.right() - 8.0, y)], Stroke::new(if s % 2 == 0 { 0.8 } else { 0.4 }, theme::LINE));
    }
    let pts: Vec<Pos2> = points.iter().map(|&q| to_pos(q)).collect();
    if pts.len() >= 2 {
        p.add(Shape::line(pts.clone(), Stroke::new(2.0, theme::ACCENT)));
    }
    let mut changed = false;
    let drag_id = resp.id.with("pt");
    if resp.drag_started() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let nearest = pts.iter().enumerate().min_by(|a, b| a.1.distance(pos).partial_cmp(&b.1.distance(pos)).unwrap()).map(|(i, _)| i);
            ui.memory_mut(|m| m.data.insert_temp(drag_id, nearest.unwrap_or(0)));
        }
    }
    if resp.dragged() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let i: usize = ui.memory(|m| m.data.get_temp(drag_id).unwrap_or(0));
            if i < points.len() {
                let t = ((pos.x - rect.left() - 8.0) / (rect.width() - 16.0)).clamp(0.0, 1.0);
                let v = ((rect.bottom() - 8.0 - pos.y) / (rect.height() - 16.0) * max_semis).clamp(0.0, max_semis);
                let lo = if i > 0 { points[i - 1].0 } else { 0.0 };
                let hi = if i + 1 < points.len() { points[i + 1].0 } else { 1.0 };
                points[i] = (t.clamp(lo, hi), (v * 4.0).round() / 4.0);
                changed = true;
            }
        }
    }
    for q in points.iter() {
        p.circle_filled(to_pos(*q), 4.0, theme::NOTE);
    }
    p.text(rect.left_top() + vec2(10.0, 6.0), egui::Align2::LEFT_TOP, "semitones ↑   time →", FontId::proportional(10.0), theme::TEXT_DIM);
    changed
}

/// A row of mutually exclusive options.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, options: &[(T, &str)], mixed: bool) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        for (v, label) in options {
            let sel = !mixed && *value == *v;
            if ui.add(egui::Button::new(*label).selected(sel)).clicked() {
                *value = *v;
                changed = true;
            }
        }
    });
    changed
}
