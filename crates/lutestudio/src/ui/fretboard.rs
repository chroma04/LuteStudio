//! The instrument itself: a live, playable fretboard drawn from the instrument definition.
//! Strings vibrate with the physical model's energy; the fretting fingers follow playback;
//! clicking plays (and optionally writes at the cursor), dragging slides or bends.

use crate::app::{App, LiveTouch};
use crate::editor;
use crate::theme;
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Shape, Stroke, Ui};
use lute_dsp::events::{BendShape, StringEvent};
use lute_dsp::material::StringMaterial;
use lute_engine::Shared;
use lute_model::{InstrumentDef, OutputDef};

fn string_color(m: StringMaterial) -> Color32 {
    use StringMaterial::*;
    match m {
        Nylon | Fluorocarbon | Synthetic => theme::STRING_NYLON,
        Gut | GutWound => theme::STRING_GUT,
        NylonWound => theme::STRING_SILVER,
        SteelPlain | NickelWound | FlatWound => theme::STRING_STEEL,
        BronzeWound => theme::STRING_BRONZE,
    }
}

struct Geometry {
    x_nut: f32,
    x_end: f32,
    d_max: f32,
    /// y of each course (centre) and per-string offsets.
    course_y: Vec<f32>,
    fretted: Vec<bool>,
    max_fret: f32,
}

impl Geometry {
    fn x_of_fraction(&self, d: f32) -> f32 {
        self.x_nut + d / self.d_max * (self.x_end - self.x_nut)
    }

    fn fraction_of_x(&self, x: f32) -> f32 {
        ((x - self.x_nut) / (self.x_end - self.x_nut) * self.d_max).max(0.0)
    }
}

fn geometry(inst: &InstrumentDef, rect: Rect) -> Geometry {
    let n = inst.course_count();
    let max_fret = if inst.fretless { 14.0 } else { (inst.frets as f32).min(24.0) };
    let ref_pitch = inst.courses.first().map(|c| c.pitch()).unwrap_or(64.0);
    let d_max = inst.fret_fraction(ref_pitch, max_fret + 1.2);
    let diapasons = n - inst.fretted_courses();
    let x_nut = rect.left() + if diapasons > 0 { 70.0 } else { 34.0 };
    let x_end = rect.right() - 16.0;
    let top = rect.top() + 18.0;
    let bottom = rect.bottom() - 22.0;
    let h = bottom - top;
    let slots = n.max(1) as f32;
    let spacing = (h / slots).min(26.0);
    let total = spacing * (slots - 1.0);
    let y0 = top + (h - total) * 0.5;
    let course_y = (0..n).map(|i| y0 + i as f32 * spacing).collect();
    Geometry { x_nut, x_end, d_max, course_y, fretted: inst.courses.iter().map(|c| c.fretted).collect(), max_fret }
}

#[allow(clippy::needless_range_loop)]
pub fn show(app: &mut App, ui: &mut Ui) {
    let Some(track) = app.current_track().cloned() else { return };
    let inst = &track.instrument;
    let avail = ui.available_rect_before_wrap();
    let info_w = 250.0f32.min(avail.width() * 0.3);
    let neck_rect = Rect::from_min_max(avail.min, pos2(avail.right() - info_w - 10.0, avail.bottom()));
    let info_rect = Rect::from_min_max(pos2(avail.right() - info_w, avail.top()), avail.max);
    let g = geometry(inst, neck_rect);
    let resp = ui.interact(neck_rect, egui::Id::unique("fretboard"), Sense::click_and_drag());
    let painter = ui.painter_at(neck_rect);
    let time = app.frame_time as f32;
    let meters = app.audio.handle.shared.track(track.id);
    let n = inst.course_count();
    let steel = inst.courses.iter().flat_map(|c| c.strings.iter()).any(|s| s.material.is_steel());

    // --- Neck and body ----------------------------------------------------------------------
    painter.rect_filled(neck_rect, 6.0, theme::BG0);
    let fy: Vec<f32> = (0..n).filter(|&c| g.fretted[c]).map(|c| g.course_y[c]).collect();
    if let (Some(&ft), Some(&fb)) = (fy.first(), fy.last()) {
        let taper = 5.0;
        let board =
            vec![pos2(g.x_nut, ft - 10.0 + taper), pos2(g.x_end, ft - 12.0), pos2(g.x_end, fb + 12.0), pos2(g.x_nut, fb + 10.0 - taper)];
        // Body / soundboard beyond the last fret.
        let body_x = g.x_of_fraction(inst.fret_fraction(inst.courses[0].pitch(), g.max_fret + 0.6));
        let top_rect = Rect::from_min_max(pos2(body_x, neck_rect.top() + 4.0), pos2(neck_rect.right() - 4.0, neck_rect.bottom() - 4.0));
        let electric = matches!(inst.output, OutputDef::Electric { .. });
        painter.rect_filled(top_rect, 8.0, if electric { Color32::from_rgb(0x2a, 0x2c, 0x33) } else { theme::SPRUCE.gamma_multiply(0.35) });
        painter.add(Shape::convex_polygon(
            board,
            if inst.fretless { theme::ROSEWOOD } else { theme::EBONY },
            Stroke::new(1.0, Color32::from_rgb(0x40, 0x30, 0x28)),
        ));
        // Rose / soundhole or pickups.
        let cx = (body_x + top_rect.right()) * 0.5 + 30.0;
        let cy = (ft + fb) * 0.5;
        if electric {
            if let OutputDef::Electric { pickup, .. } = inst.output {
                for (frac, w) in pickup.points() {
                    if w > 0.0 {
                        let x = top_rect.right() - 20.0 - (frac as f32 / 0.3) * (top_rect.width() - 40.0) * 0.6;
                        let r = Rect::from_center_size(pos2(x, cy), vec2(14.0, fb - ft + 18.0));
                        painter.rect_filled(r, 3.0, Color32::from_rgb(0x15, 0x15, 0x18));
                        painter.rect_stroke(r, 3.0, Stroke::new(1.0, theme::ACCENT_DIM), egui::StrokeKind::Inside);
                    }
                }
            }
        } else if cx < neck_rect.right() + 40.0 {
            let r = ((fb - ft) * 0.5 + 16.0).min(top_rect.height() * 0.45);
            painter.circle_filled(pos2(cx, cy), r, Color32::from_rgb(0x12, 0x10, 0x0e));
            let rose =
                inst.body.kind.is_bowl() || matches!(inst.body.kind, lute_dsp::BodyKind::Vihuela | lute_dsp::BodyKind::BaroqueGuitar);
            if rose {
                for k in 0..12 {
                    let a = k as f32 / 12.0 * std::f32::consts::TAU;
                    let p1 = pos2(cx + a.cos() * r * 0.25, cy + a.sin() * r * 0.25);
                    let p2 = pos2(cx + a.cos() * r * 0.92, cy + a.sin() * r * 0.92);
                    painter.line_segment([p1, p2], Stroke::new(1.0, theme::SPRUCE.gamma_multiply(0.6)));
                }
                painter.circle_stroke(pos2(cx, cy), r * 0.6, Stroke::new(1.0, theme::SPRUCE.gamma_multiply(0.6)));
            }
            painter.circle_stroke(pos2(cx, cy), r + 3.0, Stroke::new(2.0, theme::ROSEWOOD));
        }
        // Inlays.
        if steel && !inst.fretless {
            for f in [3, 5, 7, 9, 12, 15, 17, 19, 21] {
                if f as f32 > g.max_fret {
                    continue;
                }
                let x = g.x_of_fraction(
                    (inst.fret_fraction(inst.courses[0].pitch(), f as f32 - 1.0) + inst.fret_fraction(inst.courses[0].pitch(), f as f32))
                        * 0.5,
                );
                let c = (ft + fb) * 0.5;
                if f == 12 {
                    painter.circle_filled(pos2(x, c - (fb - ft) * 0.25), 3.5, Color32::from_rgb(0xd8, 0xd0, 0xc0));
                    painter.circle_filled(pos2(x, c + (fb - ft) * 0.25), 3.5, Color32::from_rgb(0xd8, 0xd0, 0xc0));
                } else {
                    painter.circle_filled(pos2(x, c), 3.5, Color32::from_rgb(0xd8, 0xd0, 0xc0));
                }
            }
        }
        // Frets: each fret follows the temperament per course (squiggly frets for meantone).
        let tied = !steel && inst.frets <= 10;
        let fret_col = if tied { Color32::from_rgb(0x9a, 0x80, 0x55) } else { theme::FRET };
        let max_f = g.max_fret as i32;
        for f in 1..=max_f {
            let mut pts = Vec::new();
            for c in 0..n {
                if !g.fretted[c] {
                    continue;
                }
                let x = g.x_of_fraction(inst.fret_fraction(inst.courses[c].pitch(), f as f32));
                pts.push(pos2(x, g.course_y[c]));
            }
            if let (Some(first), Some(last)) = (pts.first().copied(), pts.last().copied()) {
                let mut line = vec![pos2(first.x, ft - 10.0)];
                line.extend(pts.iter().copied());
                line.push(pos2(last.x, fb + 10.0));
                if inst.fretless {
                    // Fretless: only faint position marks.
                    if [2, 3, 5, 7, 10, 12].contains(&f) {
                        painter.add(Shape::dashed_line(&line, Stroke::new(1.0, theme::TEXT_DIM.gamma_multiply(0.35)), 3.0, 4.0));
                    }
                } else {
                    painter.add(Shape::line(line, Stroke::new(if tied { 2.4 } else { 2.0 }, fret_col)));
                }
                let lbl_x = pts.iter().map(|p| p.x).sum::<f32>() / pts.len() as f32;
                if [1, 3, 5, 7, 9, 12, 15, 17, 19].contains(&f) {
                    let glyph = if track.tab_style == lute_model::TabStyle::French {
                        lute_model::TabStyle::French.fret_glyph(f as u8)
                    } else {
                        f.to_string()
                    };
                    painter.text(
                        pos2(lbl_x, neck_rect.bottom() - 9.0),
                        Align2::CENTER_CENTER,
                        glyph,
                        FontId::proportional(10.0),
                        theme::TEXT_DIM,
                    );
                }
            }
        }
        // Nut.
        painter.rect_filled(Rect::from_min_max(pos2(g.x_nut - 5.0, ft - 11.0), pos2(g.x_nut, fb + 11.0)), 1.0, theme::NUT);
        // Capo.
        if inst.capo > 0 && !inst.fretless {
            let x = g.x_of_fraction(inst.fret_fraction(inst.courses[0].pitch(), inst.capo as f32 - 0.35));
            painter.rect_filled(
                Rect::from_center_size(pos2(x, (ft + fb) * 0.5), vec2(9.0, fb - ft + 26.0)),
                3.0,
                Color32::from_rgb(0x30, 0x30, 0x36),
            );
        }
    }

    // --- Strings (with live vibration) -----------------------------------------------------
    let strings_of = inst.course_strings();
    let mut sounding: Vec<(usize, f32, f32)> = Vec::new();
    for c in 0..n {
        let course = &inst.courses[c];
        let cy = g.course_y[c];
        let count = course.strings.len();
        for (si, s) in course.strings.iter().enumerate() {
            let off = (si as f32 - (count as f32 - 1.0) * 0.5) * 4.0;
            let y = cy + off;
            let x_start = if course.fretted { g.x_nut } else { neck_rect.left() + 8.0 };
            let width = (s.gauge_mm * 1.5).clamp(0.8, 3.2);
            let col = string_color(s.material);
            let idx = strings_of[c][si] as usize;
            let (level, fret) =
                meters.map(|m| (Shared::load(&m.level[idx.min(31)]), Shared::load(&m.fret[idx.min(31)]))).unwrap_or((0.0, 0.0));
            let amp = ((level / 0.01).sqrt()).min(1.6) * 3.2;
            let stop_x = if fret > 0.01 && course.fretted {
                g.x_of_fraction(inst.fret_fraction(course.pitch(), fret.round().max(0.0)))
            } else {
                x_start
            };
            if stop_x > x_start + 1.0 {
                painter.line_segment([pos2(x_start, y), pos2(stop_x, y)], Stroke::new(width, col.gamma_multiply(0.55)));
            }
            if amp > 0.15 {
                let segs = 48;
                let freq = 9.0 + (idx as f32 * 1.7) % 6.0;
                let ph = (time * freq * std::f32::consts::TAU).sin();
                let ph2 = (time * freq * 2.03 * std::f32::consts::TAU).sin();
                let pts: Vec<Pos2> = (0..=segs)
                    .map(|i| {
                        let u = i as f32 / segs as f32;
                        let x = stop_x + (g.x_end + 10.0 - stop_x) * u;
                        let disp = amp * ((std::f32::consts::PI * u).sin() * ph + 0.35 * (2.0 * std::f32::consts::PI * u).sin() * ph2);
                        pos2(x, y + disp)
                    })
                    .collect();
                painter.add(Shape::line(pts, Stroke::new(width, col)));
                sounding.push((c, fret, level));
            } else {
                painter.line_segment([pos2(stop_x, y), pos2(g.x_end + 10.0, y)], Stroke::new(width, col));
            }
            if s.material.is_wound() && width > 1.4 {
                painter.add(Shape::dashed_line(
                    &[pos2(stop_x, y), pos2(g.x_end, y)],
                    Stroke::new(0.6, Color32::from_black_alpha(90)),
                    1.0,
                    1.5,
                ));
            }
        }
        // Course label at the left.
        let label = lute_model::pitch_name(course.pitch());
        let lx = if course.fretted { g.x_nut - 10.0 } else { neck_rect.left() + 4.0 };
        let align = if course.fretted { Align2::RIGHT_CENTER } else { Align2::LEFT_BOTTOM };
        let ly = if course.fretted { cy } else { cy - 2.0 };
        painter.text(pos2(lx, ly), align, label, FontId::proportional(9.5), theme::TEXT_DIM);
    }

    // --- Finger positions -------------------------------------------------------------------
    let finger_x = |c: usize, fret: f32| -> f32 {
        let course = &inst.courses[c];
        if !course.fretted || fret <= 0.0 {
            return g.x_nut - 12.0;
        }
        let p = course.pitch();
        if inst.fretless {
            g.x_of_fraction(inst.fret_fraction(p, fret + inst.capo as f32))
        } else {
            let f = fret + inst.capo as f32;
            let a = inst.fret_fraction(p, f - 1.0);
            let b = inst.fret_fraction(p, f);
            g.x_of_fraction(a + (b - a) * 0.7)
        }
    };
    // Notes under the cursor (the chord being edited).
    let cursor_notes: Vec<(usize, u8)> = track
        .notes
        .iter()
        .filter(|nn| nn.tick <= app.ed.cursor_tick && nn.end() > app.ed.cursor_tick)
        .map(|nn| (nn.course as usize, nn.fret))
        .collect();
    if !app.is_playing() {
        for (c, f) in &cursor_notes {
            if *c < n {
                let p = pos2(finger_x(*c, *f as f32), g.course_y[*c]);
                painter.circle_stroke(p, 7.0, Stroke::new(1.5, theme::TEAL));
            }
        }
    }
    for (c, fret, level) in &sounding {
        if inst.courses[*c].fretted && *fret > 0.01 {
            let p = pos2(finger_x(*c, fret.round() - inst.capo as f32), g.course_y[*c]);
            let a = (level / 0.004).min(1.0);
            painter.circle_filled(p, 6.5, theme::ACCENT.gamma_multiply(0.4 + 0.6 * a));
        }
    }
    // Cursor course highlight.
    if app.ed.cursor_course < n {
        let y = g.course_y[app.ed.cursor_course];
        painter.line_segment([pos2(neck_rect.left() + 2.0, y), pos2(neck_rect.left() + 8.0, y)], Stroke::new(3.0, theme::ACCENT));
    }

    // --- Hit testing --------------------------------------------------------------------------
    let hit = |pos: Pos2| -> Option<(usize, f32)> {
        let (c, dy) = g.course_y.iter().enumerate().map(|(c, y)| (c, (y - pos.y).abs())).min_by(|a, b| a.1.partial_cmp(&b.1).unwrap())?;
        if dy > 14.0 {
            return None;
        }
        let course = &inst.courses[c];
        if !course.fretted {
            return Some((c, 0.0));
        }
        if pos.x < g.x_nut + 2.0 {
            return Some((c, 0.0));
        }
        let d = g.fraction_of_x(pos.x);
        let semis = -12.0 * (1.0 - d.min(0.95)).log2();
        let capo = inst.capo as f32;
        if inst.fretless {
            return Some((c, ((semis - capo) * 4.0).round() / 4.0));
        }
        // Fretted: the finger between fret n-1 and n stops at fret n.
        let mut f = 0;
        for k in 1..=(g.max_fret as i32) {
            if inst.fret_fraction(course.pitch(), k as f32) >= d {
                f = k;
                break;
            }
            f = k;
        }
        Some((c, (f as f32 - capo).max(0.0)))
    };
    let hover = resp.hover_pos().and_then(hit);
    if let Some((c, f)) = hover {
        let p = pos2(finger_x(c, f), g.course_y[c]);
        painter.circle_stroke(p, 6.0, Stroke::new(1.0, theme::NOTE.gamma_multiply(0.6)));
        let pitch = inst.note_pitch(c, f, 0.0);
        let hz = lute_dsp::util::midi_to_hz(pitch as f64, app.doc.project.a4);
        resp.clone().on_hover_text_at_pointer(format!("{} · {:.1} Hz · course {} fret {}", lute_model::pitch_name(pitch), hz, c + 1, f));
    }
    if resp.drag_started() || (resp.is_pointer_button_down_on() && app.live.is_none()) {
        if let Some(pos) = resp.interact_pointer_pos() {
            if let Some((c, f)) = hit(pos) {
                let art = app.ed.template.clone();
                app.audition(c, f, &art);
                app.live = Some(LiveTouch { course: c, fret: f, start_y: pos.y, bend: 0.0 });
                app.ed.cursor_course = c;
                if app.ed.write_from_fretboard && !app.is_playing() {
                    editor::enter_fret(&mut app.doc, &mut app.ed, f.round() as u8, "fretboard");
                }
            }
        }
    }
    if let (Some(live), Some(pos)) = (app.live, resp.interact_pointer_pos()) {
        if resp.dragged() {
            // Horizontal: slide the finger. Vertical: bend the string.
            if let Some((c, f)) = hit(pos) {
                if c == live.course && (f - live.fret).abs() > 0.01 && inst.courses[c].fretted {
                    let capo = inst.capo as f32;
                    app.live_event(c, |s| StringEvent::Slide { string: s, fret: f + capo, cents: 0.0, time: 0.05 });
                    app.live = Some(LiveTouch { fret: f, ..live });
                }
            }
            let bend = ((live.start_y - pos.y).abs() / 22.0).min(3.0);
            let bend = (bend * 4.0).round() / 4.0;
            if (bend - live.bend).abs() > 0.01 && live.fret > 0.0 {
                app.live_event(live.course, |s| StringEvent::Bend { string: s, shape: BendShape::from_points(&[(0.0, bend)]) });
                if let Some(l) = app.live.as_mut() {
                    l.bend = bend;
                }
            }
        }
    }
    if resp.drag_stopped() || (app.live.is_some() && !resp.is_pointer_button_down_on() && !resp.dragged()) {
        if let Some(live) = app.live.take() {
            if live.bend > 0.0 {
                app.live_event(live.course, |s| StringEvent::Bend {
                    string: s,
                    shape: BendShape::from_points(&[(0.0, live.bend), (0.12, 0.0)]),
                });
            }
        }
    }

    // --- Info panel -------------------------------------------------------------------------
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(info_rect).layout(egui::Layout::top_down(egui::Align::LEFT)));
    info_panel(app, &mut child, &track);
}

fn info_panel(app: &mut App, ui: &mut Ui, track: &lute_model::Track) {
    let inst = &track.instrument;
    theme::section(ui, "Cursor");
    let (bar, beat, _) = app.doc.project.bbt(app.ed.cursor_tick);
    let c = app.ed.cursor_course.min(inst.course_count().saturating_sub(1));
    ui.label(format!("Bar {bar}, beat {beat} · course {}", c + 1));
    if let Some(id) = editor::note_at_cursor(&app.doc.project, &app.ed) {
        if let Some(n) = track.note(id) {
            let pitch = inst.note_pitch(n.course as usize, n.fret as f32, n.cents);
            let hz = lute_dsp::util::midi_to_hz(pitch as f64, app.doc.project.a4);
            ui.label(RichText::new(format!("{}  ·  {:.2} Hz", lute_model::pitch_name(pitch), hz)).size(16.0).color(theme::ACCENT));
            ui.label(RichText::new(format!("fret {} · {}", n.fret, lute_model::duration_name(n.dur))).color(theme::TEXT_DIM));
        }
    } else {
        ui.label(RichText::new("No note at cursor").color(theme::TEXT_DIM));
    }
    theme::section(ui, "String");
    if let Some(course) = inst.courses.get(c) {
        let len = inst.course_scale_mm(c);
        for s in &course.strings {
            let kg = lute_model::instrument::tension_kg(s, len, app.doc.project.a4);
            ui.label(format!("{} {} · Ø{:.2} mm", lute_model::pitch_name(s.pitch), s.material.label(), s.gauge_mm));
            ui.label(
                RichText::new(format!("{kg:.1} kg on {len:.0} mm{}", if course.fretted { "" } else { " (diapason)" }))
                    .small()
                    .color(theme::TEXT_DIM),
            );
        }
    }
    ui.add_space(6.0);
    ui.checkbox(&mut app.ed.write_from_fretboard, "Clicks write at the cursor");
    ui.checkbox(&mut app.ed.audition, "Audition while editing");
    ui.label(RichText::new("Drag along a string to slide, across it to bend.").small().color(theme::TEXT_DIM));
}
