//! The tablature timeline: ruler, track headers, staves with articulation marks, rhythm, and
//! expression lanes that expose the physical model (dynamics, plucking point, tone).

use crate::app::App;
use crate::editor::{self, Lane};
use crate::theme;
use eframe::egui::{self, pos2, vec2, Align2, CornerRadius, FontId, Id, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui};
use lute_model::score::Stroke as PStroke;
use lute_model::score::*;
use lute_model::Track;
use std::collections::BTreeMap;

const HEADER_W: f32 = 200.0;
const RULER_H: f32 = 30.0;
const MARKS_H: f32 = 30.0;
const RH_ROW_H: f32 = 14.0;
const RHYTHM_H: f32 = 28.0;
const DIAP_H: f32 = 22.0;
const LANE_H: f32 = 42.0;
const TRACK_GAP: f32 = 12.0;

#[derive(Clone, Default)]
enum Drag {
    #[default]
    None,
    Move {
        anchor_tick: i64,
        anchor_course: i32,
        applied: (i64, i32),
    },
    Band {
        start: Pos2,
    },
    Loop {
        start: i64,
    },
}

/// Vertical layout of one track.
struct Layout {
    top: f32,
    staff_top: f32,
    spacing: f32,
    /// Staff line y for each course (None for diapasons drawn below the staff).
    course_y: Vec<Option<f32>>,
    staff_bottom: f32,
    rh_y: f32,
    rhythm_top: f32,
    diap_y: Option<f32>,
    lanes_top: f32,
    lanes: Vec<Lane>,
    bottom: f32,
}

fn layout(track: &Track, top: f32, lanes: &[bool; 3]) -> Layout {
    let inst = &track.instrument;
    let n = inst.course_count();
    let style = track.tab_style;
    let separate_diapasons = style != TabStyle::Numeric && inst.fretted_courses() < n;
    let line_courses: Vec<usize> = (0..n).filter(|&c| !separate_diapasons || inst.courses[c].fretted).collect();
    let n_lines = line_courses.len().max(1);
    let spacing = if n_lines > 8 { 13.0 } else { 15.0 };
    let staff_top = top + MARKS_H;
    let mut course_y = vec![None; n];
    for (i, &c) in line_courses.iter().enumerate() {
        let idx = if style == TabStyle::Italian { n_lines - 1 - i } else { i };
        course_y[c] = Some(staff_top + idx as f32 * spacing);
    }
    let staff_bottom = staff_top + (n_lines - 1) as f32 * spacing;
    let rh_y = staff_bottom + 6.0 + RH_ROW_H * 0.5;
    let rhythm_top = staff_bottom + 6.0 + RH_ROW_H;
    let mut y = rhythm_top + RHYTHM_H;
    let diap_y = if separate_diapasons {
        let d = y + DIAP_H * 0.5;
        y += DIAP_H;
        Some(d)
    } else {
        None
    };
    let lanes_v: Vec<Lane> = Lane::ALL.iter().enumerate().filter(|(i, _)| lanes[*i]).map(|(_, l)| *l).collect();
    let lanes_top = y + 2.0;
    y = lanes_top + lanes_v.len() as f32 * LANE_H;
    Layout { top, staff_top, spacing, course_y, staff_bottom, rh_y, rhythm_top, diap_y, lanes_top, lanes: lanes_v, bottom: y + 8.0 }
}

impl Layout {
    fn y_of(&self, course: usize) -> f32 {
        self.course_y.get(course).copied().flatten().or(self.diap_y).unwrap_or(self.staff_top)
    }

    /// Nearest course to a y coordinate.
    fn course_at(&self, y: f32) -> Option<usize> {
        if let Some(dy) = self.diap_y {
            if (y - dy).abs() < DIAP_H * 0.5 {
                return None;
            }
        }
        self.course_y
            .iter()
            .enumerate()
            .filter_map(|(c, v)| v.map(|v| (c, (v - y).abs())))
            .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap())
            .map(|(c, _)| c)
    }
}

fn note_glyph(track: &Track, n: &Note) -> String {
    let inst = &track.instrument;
    let style = track.tab_style;
    let fretted = inst.courses.get(n.course as usize).map(|c| c.fretted).unwrap_or(true);
    if !fretted && style != TabStyle::Numeric {
        let d = n.course as usize - inst.fretted_courses();
        return match style {
            TabStyle::French if d < 4 => format!("{}a", "/".repeat(d)),
            _ => format!("{}", d + 7),
        };
    }
    let a = &n.art;
    if a.dead {
        return "x".into();
    }
    let mut g = style.fret_glyph(n.fret);
    if n.cents < -1.0 {
        g.push('-');
    } else if n.cents > 1.0 {
        g.push('+');
    }
    match a.harmonic {
        Harmonic::Natural => format!("<{g}>"),
        Harmonic::Artificial(_) => format!("[{g}]"),
        Harmonic::Pinch => format!("{g}*"),
        Harmonic::None if a.tie => format!("({g})"),
        _ => g,
    }
}

fn glyph_rect(center: Pos2, glyph: &str) -> Rect {
    let w = 7.2 * glyph.chars().count() as f32 + 5.0;
    Rect::from_center_size(center, vec2(w.max(12.0), 14.0))
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let full = ui.available_rect_before_wrap();
    ui.painter().rect_filled(full, 0.0, theme::BG0);
    if app.doc.project.tracks.is_empty() {
        empty_state(app, ui, full);
        return;
    }
    let staff_left = full.left() + HEADER_W;
    let ruler = Rect::from_min_max(pos2(staff_left, full.top()), pos2(full.right(), full.top() + RULER_H));
    let area = Rect::from_min_max(pos2(full.left(), full.top() + RULER_H), full.max);
    let staff_area = Rect::from_min_max(pos2(staff_left, area.top()), area.max);

    // ---- Scrolling and zoom --------------------------------------------------------------
    let hover = ui.rect_contains_pointer(area) || ui.rect_contains_pointer(ruler);
    let ppq = PPQ as f32;
    if hover {
        let (delta, zoom, pointer) = ui.input(|i| (i.smooth_scroll_delta(), i.zoom_delta(), i.pointer.hover_pos()));
        if zoom != 1.0 {
            let px = pointer.map(|p| p.x).unwrap_or(staff_left) - staff_left;
            let tick_at = (px + app.ed.scroll_x) / app.ed.zoom;
            app.ed.zoom = (app.ed.zoom * zoom).clamp(25.0, 600.0);
            app.ed.scroll_x = (tick_at * app.ed.zoom - px).max(0.0);
        } else {
            app.ed.scroll_x = (app.ed.scroll_x - delta.x).max(0.0);
            app.ed.scroll_y = (app.ed.scroll_y - delta.y).max(0.0);
        }
    }
    let playing = app.is_playing();
    let playhead = app.playhead_tick();
    let zoom = app.ed.zoom;
    if playing && app.ed.follow {
        let x = playhead as f32 / ppq * zoom - app.ed.scroll_x;
        let w = staff_area.width();
        if x > w - 60.0 || x < 0.0 {
            app.ed.scroll_x = (playhead as f32 / ppq * zoom - 80.0).max(0.0);
        }
    }
    // Keep the editing cursor in view when it moves.
    if app.ed.cursor_tick != app.ed.last_cursor_tick && !playing {
        app.ed.last_cursor_tick = app.ed.cursor_tick;
        let x = app.ed.cursor_tick as f32 / ppq * zoom - app.ed.scroll_x;
        let w = staff_area.width();
        if x > w - 80.0 {
            app.ed.scroll_x = (app.ed.cursor_tick as f32 / ppq * zoom - w * 0.6).max(0.0);
        } else if x < 20.0 {
            app.ed.scroll_x = (app.ed.cursor_tick as f32 / ppq * zoom - w * 0.2).max(0.0);
        }
    }
    let scroll_x = app.ed.scroll_x;
    let x_of = |tick: i64| staff_left + tick as f32 / ppq * zoom - scroll_x;
    let tick_of = |x: f32| (((x - staff_left + scroll_x) / zoom) * ppq) as i64;

    let project = &app.doc.project;
    let tpm = project.ticks_per_measure();
    let tpb = project.ticks_per_beat();
    let measures = project.measure_count(16) + 8;

    // Total content height for vertical scroll clamping.
    let mut total_h = 0.0;
    for t in &project.tracks {
        let l = layout(t, 0.0, &app.ed.lanes);
        total_h += l.bottom + TRACK_GAP;
    }
    total_h += 60.0;
    app.ed.scroll_y = app.ed.scroll_y.min((total_h - area.height()).max(0.0));
    let scroll_y = app.ed.scroll_y;

    let painter = ui.painter_at(area);
    let mut actions: Vec<Act> = Vec::new();
    let mut staff_responses: Vec<(usize, Response, Option<NoteId>)> = Vec::new();
    let drag_id = Id::unique("tab-drag");
    let mut drag: Drag = ui.memory(|m| m.data.get_temp(drag_id).unwrap_or_default());

    // ---- Ruler ------------------------------------------------------------------------------
    {
        let p = ui.painter_at(ruler);
        p.rect_filled(ruler, 0.0, theme::BG1);
        if let Some((a, b)) = project.loop_range {
            let r = Rect::from_min_max(pos2(x_of(a), ruler.top()), pos2(x_of(b), ruler.bottom()));
            p.rect_filled(r, 0.0, theme::ACCENT.gamma_multiply(0.18));
            p.line_segment([pos2(r.left(), ruler.bottom() - 3.0), pos2(r.right(), ruler.bottom() - 3.0)], Stroke::new(3.0, theme::ACCENT));
        }
        for m in 0..measures {
            let x = x_of(m * tpm);
            if x > ruler.right() + 50.0 {
                break;
            }
            if x < ruler.left() - 200.0 {
                continue;
            }
            p.line_segment([pos2(x, ruler.top() + 4.0), pos2(x, ruler.bottom())], Stroke::new(1.0, theme::STAFF));
            p.text(pos2(x + 4.0, ruler.top() + 4.0), Align2::LEFT_TOP, format!("{}", m + 1), FontId::proportional(11.5), theme::TEXT);
            for b in 1..project.time_sig.0 as i64 {
                let xb = x_of(m * tpm + b * tpb);
                p.line_segment([pos2(xb, ruler.bottom() - 7.0), pos2(xb, ruler.bottom())], Stroke::new(1.0, theme::LINE));
            }
        }
        let ph = x_of(if playing { playhead } else { app.ed.cursor_tick });
        let col = if playing { theme::PLAYHEAD } else { theme::ACCENT };
        p.add(Shape::convex_polygon(
            vec![pos2(ph - 6.0, ruler.top() + 16.0), pos2(ph + 6.0, ruler.top() + 16.0), pos2(ph, ruler.bottom())],
            col,
            Stroke::NONE,
        ));
        let resp = ui.interact(ruler, Id::unique("ruler"), Sense::click_and_drag());
        let snap = |t: i64| ((t as f64 / tpb as f64).round() as i64 * tpb).max(0);
        if resp.drag_started() {
            if let Some(pos) = resp.interact_pointer_pos() {
                drag = Drag::Loop { start: snap(tick_of(pos.x)) };
            }
        }
        if let (Drag::Loop { start }, Some(pos)) = (&drag, resp.interact_pointer_pos()) {
            if resp.dragged() {
                let end = snap(tick_of(pos.x));
                let (a, b) = if end < *start { (end, *start) } else { (*start, end) };
                if b - a >= tpb {
                    actions.push(Act::SetLoop(Some((a, b))));
                }
            }
        }
        if resp.drag_stopped() {
            drag = Drag::None;
        }
        if resp.clicked() {
            if let Some(pos) = resp.interact_pointer_pos() {
                let t = ((tick_of(pos.x) as f64 / tpb as f64).floor() as i64 * tpb).max(0);
                actions.push(Act::Seek(t));
            }
        }
        if resp.secondary_clicked() {
            actions.push(Act::SetLoop(None));
        }
        resp.on_hover_text("Click to move the playhead · drag to set the loop · right-click clears the loop");
    }
    // Corner above headers.
    {
        let corner = Rect::from_min_max(full.min, pos2(staff_left, full.top() + RULER_H));
        let p = ui.painter_at(corner);
        p.rect_filled(corner, 0.0, theme::BG1);
        p.text(corner.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, project.title.clone(), FontId::proportional(13.0), theme::TEXT);
    }

    // ---- Tracks ------------------------------------------------------------------------------
    let mut y = area.top() - scroll_y + 6.0;
    let pointer = ui.input(|i| i.pointer.hover_pos());
    let shift = ui.input(|i| i.modifiers.shift);
    let ed_track = app.ed.track;
    for (ti, track) in project.tracks.iter().enumerate() {
        let lay = layout(track, y, &app.ed.lanes);
        let track_rect = Rect::from_min_max(pos2(full.left(), lay.top), pos2(full.right(), lay.bottom));
        y = lay.bottom + TRACK_GAP;
        if track_rect.bottom() < area.top() || track_rect.top() > area.bottom() {
            continue;
        }
        let active = ti == ed_track;
        let tcol = theme::track_color(track.color);
        let staff_rect = Rect::from_min_max(pos2(staff_left, lay.top), pos2(full.right(), lay.bottom));
        painter.rect_filled(staff_rect, CornerRadius::same(3), theme::PAPER);
        if active {
            painter.rect_stroke(staff_rect, CornerRadius::same(3), Stroke::new(1.0, tcol.gamma_multiply(0.45)), StrokeKind::Inside);
        }

        // Loop overlay.
        if let Some((a, b)) = project.loop_range {
            let r = Rect::from_min_max(pos2(x_of(a).max(staff_left), lay.top), pos2(x_of(b).max(staff_left), lay.bottom));
            painter.rect_filled(r, 0.0, theme::ACCENT.gamma_multiply(0.05));
        }

        // Measure and beat lines.
        for m in 0..measures {
            let x = x_of(m * tpm);
            if x > full.right() + 10.0 {
                break;
            }
            if x >= staff_left - 1.0 {
                painter.line_segment([pos2(x, lay.staff_top), pos2(x, lay.staff_bottom)], Stroke::new(1.2, theme::STAFF));
            }
            for b in 1..project.time_sig.0 as i64 {
                let xb = x_of(m * tpm + b * tpb);
                if xb > staff_left {
                    painter.line_segment(
                        [pos2(xb, lay.staff_top), pos2(xb, lay.staff_bottom)],
                        Stroke::new(1.0, theme::LINE.gamma_multiply(0.35)),
                    );
                }
            }
        }
        // Staff lines.
        for c in lay.course_y.iter().flatten() {
            painter.line_segment([pos2(staff_left, *c), pos2(full.right(), *c)], Stroke::new(1.0, theme::STAFF));
        }
        if let Some(dy) = lay.diap_y {
            painter.text(pos2(staff_left + 4.0, dy), Align2::LEFT_CENTER, "diap.", FontId::proportional(9.5), theme::TEXT_DIM);
        }

        // Cursor.
        if active {
            let x = x_of(app.ed.cursor_tick);
            let w = (app.ed.entry_duration() as f32 / ppq * zoom).max(14.0);
            let cy = lay.y_of(app.ed.cursor_course);
            let r = Rect::from_min_size(pos2(x - 7.0, cy - lay.spacing * 0.5), vec2(w, lay.spacing));
            painter.rect_filled(r, 2.0, theme::ACCENT.gamma_multiply(0.14));
            painter.rect_stroke(r, 2.0, Stroke::new(1.2, theme::ACCENT), StrokeKind::Inside);
            painter.line_segment(
                [pos2(x, lay.staff_top - 4.0), pos2(x, lay.staff_bottom + 4.0)],
                Stroke::new(1.0, theme::ACCENT.gamma_multiply(0.4)),
            );
        }

        // Notes, tails and marks.
        let mut note_rects: Vec<(NoteId, Rect)> = Vec::new();
        let mut by_course: Vec<Vec<&Note>> = vec![Vec::new(); track.instrument.course_count()];
        for n in &track.notes {
            if let Some(v) = by_course.get_mut(n.course as usize) {
                v.push(n);
            }
        }
        for v in by_course.iter_mut() {
            v.sort_by_key(|n| n.tick);
        }
        let font = FontId::proportional(13.0);
        let small = FontId::proportional(10.0);
        let view_l = staff_left - 40.0;
        let view_r = full.right() + 40.0;
        for (c, list) in by_course.iter().enumerate() {
            for (k, n) in list.iter().enumerate() {
                let x = x_of(n.tick);
                let xe = x_of(n.end());
                let next_tick = list.get(k + 1).map(|m| m.tick);
                let ring_end = if n.art.let_ring { next_tick.unwrap_or(n.end() + tpm).max(n.end()) } else { n.end() };
                if x_of(ring_end) < view_l || x > view_r {
                    continue;
                }
                let ny = lay.y_of(c);
                let glyph = note_glyph(track, n);
                let gr = glyph_rect(pos2(x, ny), &glyph);
                let selected = app.ed.selection.contains(&n.id) && active;
                // Duration tail.
                let tail_col = tcol.gamma_multiply(if selected { 0.6 } else { 0.28 });
                if xe > gr.right() + 1.0 {
                    painter.line_segment([pos2(gr.right() + 1.0, ny), pos2(xe - 2.0, ny)], Stroke::new(3.0, tail_col));
                }
                if n.art.let_ring && x_of(ring_end) > xe {
                    let mut xx = xe.max(gr.right());
                    let xr = x_of(ring_end) - 2.0;
                    while xx < xr {
                        painter.line_segment([pos2(xx, ny), pos2((xx + 4.0).min(xr), ny)], Stroke::new(1.5, tail_col));
                        xx += 7.0;
                    }
                }
                // Velocity shading: louder notes are brighter.
                let vel = n.art.velocity.clamp(0.0, 1.0);
                painter.rect_filled(gr, 3.0, if selected { theme::ACCENT } else { theme::PAPER });
                let text_col = if selected { theme::BG0 } else { theme::NOTE.gamma_multiply(0.55 + 0.45 * vel) };
                painter.text(pos2(x, ny), Align2::CENTER_CENTER, &glyph, font.clone(), text_col);
                if n.art.accent {
                    painter.text(pos2(x, lay.staff_top - 9.0), Align2::CENTER_CENTER, ">", small.clone(), theme::TEXT);
                }
                if n.art.staccato {
                    painter.circle_filled(pos2(x, lay.staff_top - 4.0), 1.6, theme::TEXT);
                }
                note_rects.push((n.id, gr));

                // Legato marks to the previous note on the course.
                if let (true, Some(prev)) = (n.art.legato != Legato::None, k.checked_sub(1).map(|i| list[i])) {
                    let px = x_of(prev.tick);
                    let up = n.fret >= prev.fret;
                    match n.art.legato {
                        Legato::Slur => {
                            let a = pos2(px + 4.0, ny - 8.0);
                            let b = pos2(x - 4.0, ny - 8.0);
                            let mid = pos2((a.x + b.x) * 0.5, ny - 8.0 - ((b.x - a.x) * 0.18).clamp(4.0, 12.0));
                            let pts: Vec<Pos2> = (0..=12)
                                .map(|i| {
                                    let t = i as f32 / 12.0;
                                    let u = 1.0 - t;
                                    pos2(u * u * a.x + 2.0 * u * t * mid.x + t * t * b.x, u * u * a.y + 2.0 * u * t * mid.y + t * t * b.y)
                                })
                                .collect();
                            painter.add(Shape::line(pts, Stroke::new(1.2, theme::TEXT)));
                            painter.text(
                                pos2(mid.x, mid.y - 6.0),
                                Align2::CENTER_CENTER,
                                if up { "h" } else { "p" },
                                small.clone(),
                                theme::TEXT_DIM,
                            );
                        }
                        Legato::Slide => {
                            let (y0, y1) = if up { (ny + 4.0, ny - 4.0) } else { (ny - 4.0, ny + 4.0) };
                            let pr = glyph_rect(pos2(px, ny), &note_glyph(track, prev));
                            painter.line_segment([pos2(pr.right() + 1.0, y0), pos2(gr.left() - 1.0, y1)], Stroke::new(1.3, theme::TEXT));
                        }
                        Legato::None => {}
                    }
                }
                match n.art.slide_out {
                    SlideOut::Down => {
                        painter.line_segment(
                            [pos2(gr.right() + 1.0, ny - 3.0), pos2(gr.right() + 12.0, ny + 5.0)],
                            Stroke::new(1.3, theme::TEXT),
                        );
                    }
                    SlideOut::Up => {
                        painter.line_segment(
                            [pos2(gr.right() + 1.0, ny + 3.0), pos2(gr.right() + 12.0, ny - 5.0)],
                            Stroke::new(1.3, theme::TEXT),
                        );
                    }
                    SlideOut::None => {}
                }
                // Marks above the staff.
                let my = lay.top + 8.0;
                if n.art.vibrato.is_some() {
                    let xr = xe.max(x + 18.0).min(view_r);
                    let mut pts = Vec::new();
                    let mut xx = x;
                    let mut i = 0;
                    while xx <= xr {
                        pts.push(pos2(xx, my + if i % 2 == 0 { -2.5 } else { 2.5 }));
                        xx += 3.5;
                        i += 1;
                    }
                    if pts.len() > 1 {
                        painter.add(Shape::line(pts, Stroke::new(1.2, theme::TEAL)));
                    }
                }
                if let Some(b) = &n.art.bend {
                    let base = pos2(gr.right() + 2.0, ny - 2.0);
                    let tip = pos2(gr.right() + 12.0, lay.staff_top - 10.0);
                    let ctrl = pos2(tip.x, base.y);
                    let pts: Vec<Pos2> = (0..=10)
                        .map(|i| {
                            let t = i as f32 / 10.0;
                            let u = 1.0 - t;
                            pos2(
                                u * u * base.x + 2.0 * u * t * ctrl.x + t * t * tip.x,
                                u * u * base.y + 2.0 * u * t * ctrl.y + t * t * tip.y,
                            )
                        })
                        .collect();
                    painter.add(Shape::line(pts, Stroke::new(1.3, theme::ACCENT)));
                    painter.add(Shape::convex_polygon(
                        vec![tip + vec2(-3.5, 4.0), tip + vec2(3.5, 4.0), tip + vec2(0.0, -2.0)],
                        theme::ACCENT,
                        Stroke::NONE,
                    ));
                    painter.text(tip + vec2(3.0, -7.0), Align2::LEFT_CENTER, editor::bend_label(b), small.clone(), theme::ACCENT);
                }
                if n.art.tremolo > 0 {
                    let ty = lay.rhythm_top + 10.0;
                    let count = if n.art.tremolo >= 8 { 3 } else { 2 };
                    for i in 0..count {
                        let yy = ty + i as f32 * 3.5;
                        painter.line_segment([pos2(x - 4.0, yy + 2.0), pos2(x + 4.0, yy - 2.0)], Stroke::new(1.4, theme::TEXT));
                    }
                }
                // Right-hand row: technique / stroke when set explicitly.
                let mut rh = String::new();
                if let Some(t) = n.art.technique {
                    rh.push_str(t.short());
                }
                if n.art.stroke == PStroke::Rest {
                    rh.push('^');
                }
                if !rh.is_empty() {
                    painter.text(pos2(x, lay.rh_y), Align2::CENTER_CENTER, rh, FontId::proportional(9.5), theme::TEXT_DIM);
                }
            }
        }
        // Palm-mute brackets: one label per run of muted notes.
        {
            let mut pm: Vec<(i64, i64)> = track.notes.iter().filter(|n| n.art.palm_mute > 0.0).map(|n| (n.tick, n.end())).collect();
            pm.sort();
            let mut runs: Vec<(i64, i64)> = Vec::new();
            for (a, b) in pm {
                match runs.last_mut() {
                    Some(r) if a <= r.1 + PPQ / 8 => r.1 = r.1.max(b),
                    _ => runs.push((a, b)),
                }
            }
            let py = lay.top + 19.0;
            for (a, b) in runs {
                let (xa, xb) = (x_of(a), x_of(b));
                if xb < view_l || xa > view_r {
                    continue;
                }
                painter.text(pos2(xa - 4.0, py), Align2::LEFT_CENTER, "P.M.", FontId::proportional(9.0), theme::TEXT_DIM);
                let mut xx = xa + 22.0;
                while xx < xb - 2.0 {
                    painter.line_segment([pos2(xx, py), pos2((xx + 3.0).min(xb), py)], Stroke::new(1.0, theme::TEXT_DIM));
                    xx += 6.0;
                }
                painter.line_segment([pos2(xb - 1.0, py - 3.0), pos2(xb - 1.0, py + 3.0)], Stroke::new(1.0, theme::TEXT_DIM));
            }
        }
        // Strum arrows.
        let mut chords: BTreeMap<i64, (f32, f32, Strum)> = BTreeMap::new();
        for n in track.notes.iter().filter(|n| n.art.strum != Strum::None) {
            let yy = lay.y_of(n.course as usize);
            let e = chords.entry(n.tick).or_insert((yy, yy, n.art.strum));
            e.0 = e.0.min(yy);
            e.1 = e.1.max(yy);
        }
        for (tick, (y0, y1, dir)) in chords {
            let x = x_of(tick) - 12.0;
            if x < view_l || x > view_r {
                continue;
            }
            let (from, to) = if dir == Strum::Down { (y1 + 5.0, y0 - 5.0) } else { (y0 - 5.0, y1 + 5.0) };
            painter.line_segment([pos2(x, from), pos2(x, to)], Stroke::new(1.3, theme::TEXT));
            let s = if to < from { -1.0 } else { 1.0 };
            painter.add(Shape::convex_polygon(
                vec![pos2(x - 3.5, to - 5.0 * s), pos2(x + 3.5, to - 5.0 * s), pos2(x, to)],
                theme::TEXT,
                Stroke::NONE,
            ));
        }
        // Golpe marks.
        for k in &track.knocks {
            let x = x_of(k.tick);
            let gy = lay.staff_bottom + 9.0;
            painter.add(Shape::convex_polygon(
                vec![pos2(x - 4.0, gy - 3.0), pos2(x + 4.0, gy - 3.0), pos2(x, gy + 4.0)],
                theme::ACCENT,
                Stroke::NONE,
            ));
        }
        // Rhythm.
        draw_rhythm(&painter, track, &lay, &x_of, tpb, view_l, view_r);
        // Expression lanes.
        for (li, lane) in lay.lanes.iter().enumerate() {
            let lr = Rect::from_min_max(
                pos2(staff_left, lay.lanes_top + li as f32 * LANE_H),
                pos2(full.right(), lay.lanes_top + (li + 1) as f32 * LANE_H - 4.0),
            );
            painter.rect_filled(lr, 2.0, theme::BG1);
            painter.text(lr.left_top() + vec2(4.0, 2.0), Align2::LEFT_TOP, lane.label(), FontId::proportional(9.5), theme::TEXT_DIM);
            if *lane == Lane::Tone {
                painter.line_segment([pos2(lr.left(), lr.center().y), pos2(lr.right(), lr.center().y)], Stroke::new(0.5, theme::LINE));
            }
            for n in &track.notes {
                let x = x_of(n.tick) + n.course as f32 * 2.0 - 4.0;
                if x < lr.left() || x > lr.right() {
                    continue;
                }
                let v = lane_value(track, n, *lane);
                let sel = app.ed.selection.contains(&n.id) && active;
                let col = if sel { theme::ACCENT } else { tcol.gamma_multiply(0.8) };
                let (top, bot) = if *lane == Lane::Tone {
                    let c = lr.center().y;
                    let yv = c - v * (lr.height() * 0.5 - 3.0);
                    (yv.min(c), yv.max(c))
                } else {
                    (lr.bottom() - 2.0 - v * (lr.height() - 12.0), lr.bottom() - 2.0)
                };
                painter.line_segment([pos2(x, top), pos2(x, bot)], Stroke::new(2.5, col));
                painter.circle_filled(pos2(x, if *lane == Lane::Tone && v < 0.0 { bot } else { top }), 2.5, col);
            }
            let lresp = ui.interact(lr.intersect(area), Id::unique(("lane", ti, li)), Sense::click_and_drag());
            if lresp.dragged() || lresp.clicked() {
                if let Some(pos) = lresp.interact_pointer_pos() {
                    let v = if *lane == Lane::Tone {
                        ((lr.center().y - pos.y) / (lr.height() * 0.5 - 3.0)).clamp(-1.0, 1.0)
                    } else {
                        ((lr.bottom() - 2.0 - pos.y) / (lr.height() - 12.0)).clamp(0.0, 1.0)
                    };
                    let nearest = track
                        .notes
                        .iter()
                        .map(|n| (n.id, (x_of(n.tick) + n.course as f32 * 2.0 - 4.0 - pos.x).abs()))
                        .filter(|(_, d)| *d < 8.0)
                        .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
                    if let Some((id, _)) = nearest {
                        actions.push(Act::SelectTrack(ti));
                        actions.push(Act::LaneSet { track: ti, id, lane: *lane, value: v });
                    }
                }
            }
        }

        // Interaction on the staff.
        let srect = Rect::from_min_max(pos2(staff_left, lay.top), pos2(full.right(), lay.lanes_top)).intersect(area);
        let resp = ui.interact(srect, Id::unique(("staff", ti)), Sense::click_and_drag());
        let hit = |pos: Pos2| note_rects.iter().find(|(_, r)| r.expand(2.0).contains(pos)).map(|(id, _)| *id);
        let snap = |t: i64| (t.max(0) / app.ed.grid.max(1)) * app.ed.grid.max(1);
        let mut hovered_note = None;
        if let Some(pos) = pointer {
            if srect.contains(pos) {
                hovered_note = hit(pos);
            }
        }
        if resp.clicked() || resp.secondary_clicked() {
            if let Some(pos) = resp.interact_pointer_pos() {
                actions.push(Act::SelectTrack(ti));
                if let Some(id) = hit(pos) {
                    let n = track.note(id).unwrap();
                    actions.push(Act::Cursor { tick: n.tick, course: n.course as usize });
                    if resp.secondary_clicked() {
                        if !app.ed.selection.contains(&id) {
                            actions.push(Act::Select(vec![id], false));
                        }
                    } else {
                        actions.push(Act::Select(vec![id], shift));
                        actions.push(Act::Audition(id));
                    }
                } else if let Some(c) = lay.course_at(pos.y) {
                    actions.push(Act::Cursor { tick: snap(tick_of(pos.x + 7.0)), course: c });
                    if !shift {
                        actions.push(Act::ClearSelection);
                    }
                } else {
                    // Diapason row: put the cursor on the first diapason.
                    let c = track.instrument.fretted_courses();
                    actions.push(Act::Cursor { tick: snap(tick_of(pos.x + 7.0)), course: c });
                }
            }
        }
        if resp.drag_started() {
            if let Some(pos) = resp.interact_pointer_pos() {
                actions.push(Act::SelectTrack(ti));
                if let Some(id) = hit(pos) {
                    if !app.ed.selection.contains(&id) || !active {
                        actions.push(Act::Select(vec![id], shift));
                    }
                    let course = lay.course_at(pos.y).map(|c| c as i32).unwrap_or(0);
                    drag = Drag::Move { anchor_tick: tick_of(pos.x), anchor_course: course, applied: (0, 0) };
                    actions.push(Act::MoveBegin);
                } else {
                    drag = Drag::Band { start: pos };
                }
            }
        }
        if resp.dragged() {
            if let Some(pos) = resp.interact_pointer_pos() {
                match &mut drag {
                    Drag::Move { anchor_tick, anchor_course, applied } => {
                        let g = app.ed.grid.max(1);
                        let dt = ((tick_of(pos.x) - *anchor_tick) as f64 / g as f64).round() as i64 * g;
                        let dc = lay.course_at(pos.y).map(|c| c as i32 - *anchor_course).unwrap_or(applied.1);
                        if (dt, dc) != *applied {
                            actions.push(Act::MoveBy { dt: dt - applied.0, dc: dc - applied.1 });
                            *applied = (dt, dc);
                        }
                    }
                    Drag::Band { start } => {
                        let r = Rect::from_two_pos(*start, pos);
                        painter.rect_filled(r, 0.0, theme::ACCENT.gamma_multiply(0.08));
                        painter.rect_stroke(r, 0.0, Stroke::new(1.0, theme::ACCENT_DIM), StrokeKind::Inside);
                    }
                    _ => {}
                }
            }
        }
        if resp.drag_stopped() {
            if let (Drag::Band { start }, Some(pos)) = (&drag, resp.interact_pointer_pos()) {
                let r = Rect::from_two_pos(*start, pos);
                let ids: Vec<NoteId> = note_rects.iter().filter(|(_, nr)| nr.intersects(r)).map(|(id, _)| *id).collect();
                actions.push(Act::Select(ids, shift));
            }
            drag = Drag::None;
        }
        if resp.double_clicked() {
            if let Some(id) = resp.interact_pointer_pos().and_then(hit) {
                actions.push(Act::Audition(id));
            }
        }
        if let Some(id) = hovered_note {
            if let Some(n) = track.note(id) {
                let pitch = track.instrument.note_pitch(n.course as usize, n.fret as f32, n.cents);
                let hz = lute_dsp::util::midi_to_hz(pitch as f64, project.a4);
                let mut tip = format!(
                    "{} · {:.1} Hz\nCourse {} · fret {} · {}\nDynamic {:.0}%",
                    lute_model::pitch_name(pitch),
                    hz,
                    n.course + 1,
                    n.fret,
                    duration_name(n.dur),
                    n.art.velocity * 100.0
                );
                if let Some(t) = n.art.technique {
                    tip.push_str(&format!(" · {}", t.label()));
                }
                resp.clone().on_hover_text_at_pointer(tip);
            }
        }
        staff_responses.push((ti, resp, hovered_note));

        // Header (drawn last so it covers the scrolled staff).
        let header = Rect::from_min_max(pos2(full.left(), lay.top), pos2(staff_left - 1.0, lay.bottom));
        header_ui(ui, area, header, track, ti, active, &lay, &mut actions);
    }

    // Add-track button below the last track.
    let add_rect = Rect::from_min_size(pos2(full.left() + 10.0, y), vec2(170.0, 26.0));
    if add_rect.top() < area.bottom() {
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(add_rect));
        child.set_clip_rect(area);
        child.menu_button("+ Add track", |ui| super::toolbar::add_track_menu(app, ui));
        let hint = egui::pos2(add_rect.left() + 2.0, add_rect.bottom() + 16.0);
        if hint.y < area.bottom() {
            painter.text(
                hint,
                Align2::LEFT_TOP,
                "Click a string line and type fret numbers · H slur · S slide · B bend · V vibrato · N harmonic · Space play · F1 all shortcuts",
                FontId::proportional(11.0),
                theme::TEXT_DIM.gamma_multiply(0.7),
            );
        }
    }

    // Playhead across the tracks.
    if playing {
        let x = x_of(playhead);
        if x >= staff_left {
            painter.line_segment([pos2(x, area.top()), pos2(x, area.bottom())], Stroke::new(1.5, theme::PLAYHEAD));
        }
    }
    ui.memory_mut(|m| m.data.insert_temp(drag_id, drag));

    // ---- Apply actions ----------------------------------------------------------------------
    for a in actions {
        apply(app, a);
    }
    for (ti, resp, _) in staff_responses {
        resp.context_menu(|ui| {
            if ti == app.ed.track {
                note_context_menu(app, ui);
            }
        });
    }
    ui.allocate_rect(full, Sense::hover());
}

fn lane_value(track: &Track, n: &Note, lane: Lane) -> f32 {
    match lane {
        Lane::Velocity => n.art.velocity,
        Lane::Position => (n.art.position.unwrap_or(track.instrument.default_position) - 0.03) / 0.47,
        Lane::Tone => n.art.brightness,
    }
}

fn draw_rhythm(painter: &egui::Painter, track: &Track, lay: &Layout, x_of: &dyn Fn(i64) -> f32, tpb: i64, view_l: f32, view_r: f32) {
    let mut onsets: BTreeMap<i64, i64> = BTreeMap::new();
    for n in &track.notes {
        let e = onsets.entry(n.tick).or_insert(n.dur);
        *e = (*e).min(n.dur);
    }
    let list: Vec<(i64, i64)> = onsets.into_iter().collect();
    let top = lay.rhythm_top + 2.0;
    let bottom = lay.rhythm_top + RHYTHM_H - 6.0;
    let stroke = Stroke::new(1.2, theme::TEXT_DIM);
    let beams = |d: i64| -> usize {
        let base = [(PPQ / 2, 1), (PPQ / 4, 2), (PPQ / 8, 3), (PPQ / 16, 4)];
        let mut b = 0;
        for (len, count) in base {
            if d <= len * 3 / 2 {
                b = count;
            }
        }
        if d > PPQ / 2 * 3 / 2 {
            0
        } else {
            b.max(1)
        }
    };
    let mut i = 0;
    while i < list.len() {
        let (tick, dur) = list[i];
        // Group beamable notes within one beat.
        let mut j = i + 1;
        if beams(dur) > 0 {
            while j < list.len() {
                let (t2, d2) = list[j];
                let (tp, dp) = list[j - 1];
                if beams(d2) == 0 || t2 / tpb != tick / tpb || t2 > tp + dp {
                    break;
                }
                j += 1;
            }
        }
        let group = &list[i..j];
        let x0 = x_of(group[0].0);
        if x0 > view_r {
            break;
        }
        let xlast = x_of(group[group.len() - 1].0);
        if xlast >= view_l {
            for &(t, d) in group {
                let x = x_of(t);
                if d >= PPQ * 4 {
                    continue;
                }
                let stem_top = if d >= PPQ * 2 { top + 8.0 } else { top };
                painter.line_segment([pos2(x, stem_top), pos2(x, bottom)], stroke);
                // Dots for dotted values.
                let dotted = [PPQ * 3, PPQ * 3 / 2, PPQ * 3 / 4, PPQ * 3 / 8].contains(&d);
                if dotted {
                    painter.circle_filled(pos2(x + 4.0, bottom - 2.0), 1.4, theme::TEXT_DIM);
                }
                let triplet = d % 3 != 0 && (PPQ * 2 / 3 == d || PPQ / 3 == d || PPQ / 6 == d);
                if triplet {
                    painter.text(pos2(x, bottom + 5.0), Align2::CENTER_CENTER, "3", FontId::proportional(8.5), theme::TEXT_DIM);
                }
            }
            if group.len() == 1 {
                let b = beams(dur);
                for k in 0..b {
                    let yy = bottom - k as f32 * 3.5;
                    painter.line_segment([pos2(x0, yy), pos2(x0 + 6.0, yy - 4.0)], stroke);
                }
            } else {
                for k in 0..4usize {
                    // Draw beam level k between consecutive notes that both need it.
                    for w in group.windows(2) {
                        if beams(w[0].1) > k && beams(w[1].1) > k {
                            let yy = bottom - k as f32 * 3.5;
                            painter.line_segment([pos2(x_of(w[0].0), yy), pos2(x_of(w[1].0), yy)], Stroke::new(2.0, theme::TEXT_DIM));
                        } else if k > 0 && beams(w[0].1) > k {
                            let yy = bottom - k as f32 * 3.5;
                            painter.line_segment([pos2(x_of(w[0].0), yy), pos2(x_of(w[0].0) + 6.0, yy)], Stroke::new(2.0, theme::TEXT_DIM));
                        }
                    }
                }
            }
        }
        i = j;
    }
}

#[allow(clippy::too_many_arguments)]
fn header_ui(ui: &mut Ui, area: Rect, header: Rect, track: &Track, ti: usize, active: bool, lay: &Layout, actions: &mut Vec<Act>) {
    let p = ui.painter_at(area);
    let tcol = theme::track_color(track.color);
    p.rect_filled(header, 0.0, if active { theme::BG2 } else { theme::BG1 });
    p.rect_filled(Rect::from_min_size(header.min, vec2(4.0, header.height())), 0.0, tcol);
    // Course labels aligned with the staff lines.
    let inst = &track.instrument;
    for (c, yv) in lay.course_y.iter().enumerate() {
        if let Some(yv) = yv {
            let name = lute_model::pitch_name(inst.courses[c].pitch());
            p.text(pos2(header.right() - 6.0, *yv), Align2::RIGHT_CENTER, name, FontId::proportional(10.0), theme::TEXT_DIM);
        }
    }
    if let Some(dy) = lay.diap_y {
        p.text(
            pos2(header.right() - 6.0, dy),
            Align2::RIGHT_CENTER,
            format!("{} diap.", inst.course_count() - inst.fretted_courses()),
            FontId::proportional(10.0),
            theme::TEXT_DIM,
        );
    }
    let inner = Rect::from_min_max(header.min + vec2(12.0, 6.0), pos2(header.right() - 44.0, header.bottom() - 4.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::top_down(egui::Align::LEFT)));
    child.set_clip_rect(area.intersect(header));
    let ui = &mut child;
    let name = egui::RichText::new(&track.name).strong().size(14.0).color(if active { theme::NOTE } else { theme::TEXT });
    if ui.add(egui::Label::new(name).sense(Sense::click())).clicked() {
        actions.push(Act::SelectTrack(ti));
    }
    ui.label(egui::RichText::new(&track.instrument.name).small().color(theme::TEXT_DIM));
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        let m = egui::Button::new(egui::RichText::new("M").size(11.0).strong()).selected(track.mute).min_size(vec2(22.0, 18.0));
        if ui.add(m).on_hover_text("Mute").clicked() {
            actions.push(Act::Mute(ti, !track.mute));
        }
        let s = egui::Button::new(egui::RichText::new("S").size(11.0).strong()).selected(track.solo).min_size(vec2(22.0, 18.0));
        if ui.add(s).on_hover_text("Solo").clicked() {
            actions.push(Act::Solo(ti, !track.solo));
        }
        let mut style = track.tab_style;
        egui::ComboBox::from_id_salt(("style", ti)).width(70.0).selected_text(style.label()).show_ui(ui, |ui| {
            for s in TabStyle::ALL {
                ui.selectable_value(&mut style, s, s.label());
            }
        });
        if style != track.tab_style {
            actions.push(Act::Style(ti, style));
        }
    });
    let mut vol = track.volume_db;
    if ui
        .add(egui::Slider::new(&mut vol, -40.0..=6.0).show_value(false).trailing_fill(true))
        .on_hover_text(format!("Volume {vol:.1} dB"))
        .changed()
    {
        actions.push(Act::Volume(ti, vol));
    }
}

#[derive(Clone)]
enum Act {
    SelectTrack(usize),
    Cursor { tick: i64, course: usize },
    Select(Vec<NoteId>, bool),
    ClearSelection,
    MoveBegin,
    MoveBy { dt: i64, dc: i32 },
    LaneSet { track: usize, id: NoteId, lane: Lane, value: f32 },
    Seek(i64),
    SetLoop(Option<(i64, i64)>),
    Mute(usize, bool),
    Solo(usize, bool),
    Volume(usize, f32),
    Style(usize, TabStyle),
    Audition(NoteId),
}

fn apply(app: &mut App, a: Act) {
    match a {
        Act::SelectTrack(t) => {
            if app.ed.track != t {
                app.ed.track = t;
                app.ed.selection.clear();
                app.ed.clamp(&app.doc.project);
            }
        }
        Act::Cursor { tick, course } => {
            app.ed.cursor_tick = tick.max(0);
            app.ed.cursor_course = course;
            app.ed.digit = None;
            if !app.is_playing() {
                app.seek_tick(tick);
            }
        }
        Act::Select(ids, add) => {
            if !add {
                app.ed.selection.clear();
            }
            for id in ids {
                if add && app.ed.selection.contains(&id) {
                    app.ed.selection.remove(&id);
                } else {
                    app.ed.selection.insert(id);
                }
            }
        }
        Act::ClearSelection => app.ed.selection.clear(),
        Act::MoveBegin => app.doc.checkpoint("move-notes-drag"),
        Act::MoveBy { dt, dc } => {
            let t = app.ed.track;
            let sel = app.ed.selection.clone();
            let courses = app.doc.project.tracks[t].instrument.course_count() as i32;
            let ok = app.doc.project.tracks[t]
                .notes
                .iter()
                .filter(|n| sel.contains(&n.id))
                .all(|n| n.tick + dt >= 0 && (n.course as i32 + dc) >= 0 && (n.course as i32 + dc) < courses);
            if ok {
                for n in app.doc.project.tracks[t].notes.iter_mut().filter(|n| sel.contains(&n.id)) {
                    n.tick += dt;
                    n.course = (n.course as i32 + dc) as u8;
                }
                app.doc.project.tracks[t].sort();
                app.doc.touch();
                app.ed.cursor_tick = (app.ed.cursor_tick + dt).max(0);
                app.ed.cursor_course = (app.ed.cursor_course as i32 + dc).clamp(0, courses - 1) as usize;
            }
        }
        Act::LaneSet { track, id, lane, value } => {
            // Drawing across the lane sets each note under the pointer, like painting velocities.
            app.doc.edit("lane", |p| {
                for n in p.tracks[track].notes.iter_mut().filter(|n| n.id == id) {
                    match lane {
                        Lane::Velocity => n.art.velocity = value.max(0.02),
                        Lane::Position => n.art.position = Some(0.03 + value * 0.47),
                        Lane::Tone => n.art.brightness = value,
                    }
                }
            });
        }
        Act::Seek(t) => {
            app.ed.cursor_tick = t;
            app.seek_tick(t);
        }
        Act::SetLoop(r) => {
            if app.doc.project.loop_range != r {
                app.doc.edit("loop", |p| p.loop_range = r);
            }
        }
        Act::Mute(t, v) => {
            app.doc.edit("mute", |p| p.tracks[t].mute = v);
        }
        Act::Solo(t, v) => {
            app.doc.edit("solo", |p| p.tracks[t].solo = v);
        }
        Act::Volume(t, v) => {
            app.doc.edit("volume", |p| p.tracks[t].volume_db = v);
        }
        Act::Style(t, s) => {
            app.doc.edit("style", |p| p.tracks[t].tab_style = s);
        }
        Act::Audition(id) => {
            if app.ed.audition && !app.is_playing() {
                if let Some(n) = app.current_track().and_then(|t| t.note(id)).cloned() {
                    app.audition(n.course as usize, n.fret as f32, &n.art);
                }
            }
        }
    }
}

fn note_context_menu(app: &mut App, ui: &mut Ui) {
    use editor::modify_targets as m;
    let ids = editor::targets(&app.doc.project, &app.ed);
    if ids.is_empty() {
        ui.label(egui::RichText::new("No note selected").color(theme::TEXT_DIM));
        if ui.button("Paste here").clicked() {
            editor::paste(&mut app.doc, &mut app.ed);
            ui.close();
        }
        return;
    }
    ui.label(egui::RichText::new(format!("{} note(s)", ids.len())).small().color(theme::TEXT_DIM));
    let toggles: [(&str, NoteFn); 8] = [
        ("Slur (hammer / pull)", |n| n.art.legato = if n.art.legato == Legato::Slur { Legato::None } else { Legato::Slur }),
        ("Legato slide", |n| n.art.legato = if n.art.legato == Legato::Slide { Legato::None } else { Legato::Slide }),
        ("Vibrato", |n| n.art.vibrato = if n.art.vibrato.is_some() { None } else { Some(Vibrato::default()) }),
        ("Natural harmonic", |n| n.art.harmonic = if n.art.harmonic == Harmonic::Natural { Harmonic::None } else { Harmonic::Natural }),
        ("Palm mute", |n| n.art.palm_mute = if n.art.palm_mute > 0.0 { 0.0 } else { 0.5 }),
        ("Dead note", |n| n.art.dead = !n.art.dead),
        ("Let ring", |n| n.art.let_ring = !n.art.let_ring),
        ("Rest stroke", |n| n.art.stroke = if n.art.stroke == PStroke::Rest { PStroke::Free } else { PStroke::Rest }),
    ];
    for (label, f) in toggles {
        if ui.button(label).clicked() {
            m(&mut app.doc, &app.ed, label, f);
            ui.close();
        }
    }
    ui.menu_button("Bend", |ui| {
        for b in BendPreset::ALL {
            if ui.button(b.label()).clicked() {
                let pts = b.points();
                m(&mut app.doc, &app.ed, "bend", move |n| n.art.bend = Some(pts.clone()));
                ui.close();
            }
        }
        if ui.button("None").clicked() {
            m(&mut app.doc, &app.ed, "bend", |n| n.art.bend = None);
            ui.close();
        }
    });
    ui.menu_button("Technique", |ui| {
        for t in lute_dsp::Technique::ALL {
            if ui.button(t.label()).clicked() {
                m(&mut app.doc, &app.ed, "tech", move |n| n.art.technique = Some(t));
                ui.close();
            }
        }
        if ui.button("Track default").clicked() {
            m(&mut app.doc, &app.ed, "tech", |n| n.art.technique = None);
            ui.close();
        }
    });
    ui.menu_button("Strum", |ui| {
        for (s, l) in [(Strum::Down, "Down (bass → treble)"), (Strum::Up, "Up (treble → bass)"), (Strum::None, "None")] {
            if ui.button(l).clicked() {
                m(&mut app.doc, &app.ed, "strum", move |n| n.art.strum = s);
                ui.close();
            }
        }
    });
    ui.separator();
    if ui.button("Move to higher course (keep pitch)").clicked() {
        editor::refinger(&mut app.doc, &mut app.ed, -1);
        ui.close();
    }
    if ui.button("Move to lower course (keep pitch)").clicked() {
        editor::refinger(&mut app.doc, &mut app.ed, 1);
        ui.close();
    }
    ui.separator();
    if ui.button("Copy").clicked() {
        editor::copy_selection(&app.doc.project, &mut app.ed);
        ui.close();
    }
    if ui.button("Delete").clicked() {
        editor::delete_targets(&mut app.doc, &mut app.ed);
        ui.close();
    }
}

fn empty_state(app: &mut App, ui: &mut Ui, full: Rect) {
    let r = Rect::from_center_size(full.center(), vec2(420.0, 200.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r).layout(egui::Layout::top_down(egui::Align::Center)));
    child.label(egui::RichText::new("An empty stage").size(20.0).color(theme::TEXT));
    child.label(egui::RichText::new("Choose an instrument to start writing tablature.").color(theme::TEXT_DIM));
    child.add_space(10.0);
    child.menu_button("+ Add track", |ui| super::toolbar::add_track_menu(app, ui));
    child.add_space(6.0);
    child.menu_button("Open a demo", |ui| {
        for d in lute_model::demo::DEMOS {
            if ui.button(d.name).clicked() {
                app.load_project((d.build)(), None);
                ui.close();
            }
        }
    });
}
type NoteFn = fn(&mut Note);
