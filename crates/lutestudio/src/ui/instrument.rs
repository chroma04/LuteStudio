//! Instrument designer: courses & strings, frets & temperament, body, pickups and sound.

use super::widgets::knob;
use crate::app::App;
use crate::theme;
use eframe::egui::{self, pos2, vec2, Align2, FontId, Rect, RichText, Sense, Shape, Stroke, Ui};
use lute_dsp::amp::AmpParams;
use lute_dsp::body::{BodyKind, BodyModel};
use lute_dsp::material::StringMaterial;
use lute_dsp::VibratoStyle;
use lute_model::instrument::{gauge_for_tension, tension_kg};
use lute_model::pitch::{pitch_class_name, Temperament};
use lute_model::presets::PRESETS;
use lute_model::{CourseDef, InstrumentDef, OutputDef, PickupSelect, StringDef};
use std::sync::Arc;

fn commit(app: &mut App, key: &str, inst: InstrumentDef) {
    let t = app.ed.track;
    if app.doc.project.tracks.get(t).map(|tr| tr.instrument != inst).unwrap_or(false) {
        app.doc.edit(key, |p| p.tracks[t].instrument = inst);
    }
}

pub fn strings_tab(app: &mut App, ui: &mut Ui) {
    let Some(track) = app.current_track() else { return };
    let mut inst = track.instrument.clone();
    let a4 = app.doc.project.a4;
    let mut load_preset: Option<&'static str> = None;
    ui.columns(2, |cols| {
        let ui = &mut cols[0];
        egui::ScrollArea::vertical().id_salt("inst-left").auto_shrink([false, false]).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Instrument").color(theme::TEXT_DIM));
                ui.add(egui::TextEdit::singleline(&mut inst.name).desired_width(180.0));
                ui.menu_button("Load preset ▾", |ui| {
                    for cat in ["Guitars", "Historical", "Lutes", "World"] {
                        ui.label(RichText::new(cat).small().color(theme::TEXT_DIM));
                        for p in PRESETS.iter().filter(|p| p.category == cat) {
                            if ui.button(p.name).clicked() {
                                load_preset = Some(p.id);
                                ui.close();
                            }
                        }
                    }
                });
            });
            theme::section(ui, "Neck");
            egui::Grid::new("neck").num_columns(2).spacing([12.0, 5.0]).show(ui, |ui| {
                ui.label("Scale length");
                ui.add(egui::DragValue::new(&mut inst.scale_mm).range(250.0..=1000.0).speed(1.0).suffix(" mm"));
                ui.end_row();
                ui.label("Fanned frets");
                ui.horizontal(|ui| {
                    let mut fanned = inst.bass_scale_mm.is_some();
                    if ui.checkbox(&mut fanned, "").changed() {
                        inst.bass_scale_mm = if fanned { Some(inst.scale_mm + 25.0) } else { None };
                    }
                    if let Some(b) = inst.bass_scale_mm.as_mut() {
                        ui.add(egui::DragValue::new(b).range(250.0..=1100.0).speed(1.0).prefix("bass ").suffix(" mm"));
                    }
                });
                ui.end_row();
                ui.label("Frets");
                ui.horizontal(|ui| {
                    ui.add_enabled(!inst.fretless, egui::DragValue::new(&mut inst.frets).range(5..=24));
                    ui.checkbox(&mut inst.fretless, "Fretless");
                });
                ui.end_row();
                ui.label("Capo");
                ui.add_enabled(
                    !inst.fretless,
                    egui::DragValue::new(&mut inst.capo).range(0..=12).custom_formatter(|v, _| {
                        if v == 0.0 {
                            "none".into()
                        } else {
                            format!("fret {v}")
                        }
                    }),
                );
                ui.end_row();
                ui.label("Temperament");
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt("temper").width(150.0).selected_text(inst.temperament.label()).show_ui(ui, |ui| {
                        for t in Temperament::ALL {
                            ui.selectable_value(&mut inst.temperament, t, t.label());
                        }
                    });
                    if inst.temperament != Temperament::Equal {
                        egui::ComboBox::from_id_salt("root").width(46.0).selected_text(pitch_class_name(inst.temperament_root)).show_ui(
                            ui,
                            |ui| {
                                for pc in 0..12u8 {
                                    ui.selectable_value(&mut inst.temperament_root, pc, pitch_class_name(pc));
                                }
                            },
                        );
                    }
                });
                ui.end_row();
                ui.label("Course stagger");
                ui.add(egui::Slider::new(&mut inst.course_spread_ms, 0.0..=10.0).suffix(" ms"));
                ui.end_row();
                ui.label("Course detune");
                ui.add(egui::Slider::new(&mut inst.course_detune_cents, 0.0..=8.0).suffix(" ¢"));
                ui.end_row();
                ui.label("Vibrato");
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut inst.vibrato_style, VibratoStyle::Axial, "Axial (±)");
                    ui.selectable_value(&mut inst.vibrato_style, VibratoStyle::Lateral, "Lateral (bend)");
                });
                ui.end_row();
                ui.label("Default pluck point");
                ui.add(
                    egui::Slider::new(&mut inst.default_position, 0.04..=0.4)
                        .custom_formatter(|v, _| format!("{:.0} mm", v * inst.scale_mm as f64)),
                );
                ui.end_row();
            });
            if inst.temperament != Temperament::Equal {
                ui.label(
                    RichText::new("Frets are placed per string to realise the temperament exactly (watch the fretboard).")
                        .small()
                        .color(theme::TEXT_DIM),
                );
            }
        });

        let ui = &mut cols[1];
        theme::section(ui, "Courses (first course = highest)");
        egui::ScrollArea::vertical().id_salt("courses").auto_shrink([false, false]).show(ui, |ui| {
            let mut remove: Option<usize> = None;
            let n = inst.courses.len();
            egui::Grid::new("courses-grid").num_columns(7).striped(true).spacing([8.0, 3.0]).show(ui, |ui| {
                for h in ["#", "Pitch", "Material", "Gauge", "Tension", "Stopped", ""] {
                    ui.label(RichText::new(h).small().color(theme::TEXT_DIM));
                }
                ui.end_row();
                for ci in 0..n {
                    let len = inst.course_scale_mm(ci);
                    let count = inst.courses[ci].strings.len();
                    for si in 0..count {
                        if si == 0 {
                            ui.label(RichText::new(format!("{}", ci + 1)).strong());
                        } else {
                            ui.label("");
                        }
                        let s = &mut inst.courses[ci].strings[si];
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            if ui.small_button("−").clicked() {
                                s.pitch -= 1.0;
                            }
                            ui.label(RichText::new(lute_model::pitch_name(s.pitch)).monospace());
                            if ui.small_button("+").clicked() {
                                s.pitch += 1.0;
                            }
                        });
                        egui::ComboBox::from_id_salt(("mat", ci, si)).width(120.0).selected_text(s.material.label()).show_ui(ui, |ui| {
                            for m in StringMaterial::ALL {
                                ui.selectable_value(&mut s.material, m, m.label());
                            }
                        });
                        ui.add(egui::DragValue::new(&mut s.gauge_mm).range(0.15..=3.5).speed(0.005).fixed_decimals(2).suffix(" mm"));
                        let mut kg = tension_kg(s, len, a4);
                        let col = if !(2.0..=16.0).contains(&kg) { theme::RED } else { theme::TEXT };
                        let dv = egui::DragValue::new(&mut kg).range(1.0..=30.0).speed(0.05).fixed_decimals(1).suffix(" kg");
                        if ui
                            .scope(|ui| {
                                ui.visuals_mut().override_text_color = Some(col);
                                ui.add(dv)
                            })
                            .inner
                            .on_hover_text("Drag to re-gauge the string for a target tension")
                            .changed()
                        {
                            s.gauge_mm = gauge_for_tension(s.material, len, s.pitch, kg, a4);
                        }
                        if si == 0 {
                            let c = &mut inst.courses[ci];
                            ui.horizontal(|ui| {
                                ui.checkbox(&mut c.fretted, "");
                                if !c.fretted {
                                    let mut l = c.length_mm.unwrap_or(inst.scale_mm);
                                    if ui.add(egui::DragValue::new(&mut l).range(300.0..=2000.0).speed(2.0).suffix(" mm")).changed() {
                                        c.length_mm = Some(l);
                                    }
                                }
                            });
                            ui.horizontal(|ui| {
                                if count < 3
                                    && ui.small_button("+str").on_hover_text("Add a string to this course (octave above)").clicked()
                                {
                                    let base = c.strings[0].clone();
                                    let p = base.pitch + 12.0;
                                    let g = gauge_for_tension(base.material, len, p, 3.5, a4);
                                    c.strings.push(StringDef { pitch: p, material: base.material, gauge_mm: g });
                                }
                                if count > 1 && ui.small_button("−str").clicked() {
                                    c.strings.pop();
                                }
                                if n > 1 && ui.small_button("x").on_hover_text("Remove course").clicked() {
                                    remove = Some(ci);
                                }
                            });
                        } else {
                            ui.label("");
                            ui.label("");
                        }
                        ui.end_row();
                    }
                }
            });
            if let Some(r) = remove {
                inst.courses.remove(r);
            }
            ui.horizontal(|ui| {
                if ui.button("+ Treble course").clicked() && inst.courses.len() < 16 {
                    let top = inst.courses[0].strings[0].clone();
                    let p = top.pitch + 5.0;
                    let g = gauge_for_tension(top.material, inst.scale_mm, p, 4.5, a4);
                    inst.courses.insert(
                        0,
                        CourseDef {
                            strings: vec![StringDef { pitch: p, material: top.material, gauge_mm: g }],
                            fretted: true,
                            length_mm: None,
                        },
                    );
                }
                if ui.button("+ Bass course").clicked() && inst.courses.len() < 16 {
                    let last = inst.courses.last().unwrap().clone();
                    let p = last.pitch() - 2.0;
                    let mut c = last.clone();
                    for s in c.strings.iter_mut() {
                        s.pitch -= 2.0;
                    }
                    if !last.fretted {
                        c.length_mm = last.length_mm;
                    }
                    let _ = p;
                    inst.courses.push(c);
                }
                if ui.button("+ Diapason").on_hover_text("Unstopped bass string on an extended neck").clicked() && inst.courses.len() < 16 {
                    let last = inst.courses.last().unwrap().clone();
                    let p = last.pitch() - 2.0;
                    let len = last.length_mm.unwrap_or(inst.scale_mm * 1.6);
                    let mat = StringMaterial::GutWound;
                    let g = gauge_for_tension(mat, len, p, 4.5, a4);
                    inst.courses.push(CourseDef {
                        strings: vec![StringDef { pitch: p, material: mat, gauge_mm: g }],
                        fretted: false,
                        length_mm: Some(len),
                    });
                }
            });
        });
    });
    if let Some(id) = load_preset {
        if let Some(p) = lute_model::presets::preset(id) {
            inst = p;
        }
    }
    commit(app, "instrument", inst);
}

struct Response {
    key: String,
    rad: Vec<f32>,
    adm: Vec<f32>,
    modes: Vec<(f32, f32)>,
}

const PLOT_N: usize = 220;
const F_LO: f64 = 60.0;
const F_HI: f64 = 9000.0;

fn freq_at(i: usize) -> f64 {
    F_LO * (F_HI / F_LO).powf(i as f64 / (PLOT_N - 1) as f64)
}

fn body_response(cfg: &lute_dsp::BodyConfig) -> Response {
    let model = BodyModel::new(cfg, 160);
    let fs: Vec<f64> = (0..PLOT_N).map(freq_at).collect();
    let rad = model.radiation_response(&fs).iter().map(|v| (20.0 * v.max(1e-6).log10()) as f32).collect();
    let adm = fs.iter().map(|&f| model.admittance.re_y(f) as f32).collect();
    let modes = model.modes.iter().take(6).map(|m| (m.freq as f32, m.gain as f32)).collect();
    Response { key: format!("{cfg:?}"), rad, adm, modes }
}

pub fn body_tab(app: &mut App, ui: &mut Ui) {
    let Some(track) = app.current_track() else { return };
    let mut inst = track.instrument.clone();
    ui.columns(2, |cols| {
        let ui = &mut cols[0];
        egui::ScrollArea::vertical().id_salt("body-left").auto_shrink([false, false]).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Body").color(theme::TEXT_DIM));
                egui::ComboBox::from_id_salt("bodykind").width(230.0).selected_text(inst.body.kind.label()).show_ui(ui, |ui| {
                    for k in BodyKind::ALL {
                        ui.selectable_value(&mut inst.body.kind, k, k.label());
                    }
                });
                ui.label(RichText::new(format!("wood #{}", inst.body.seed % 1000)).small().color(theme::TEXT_DIM));
                if ui.button("Another piece of wood").on_hover_text("Re-seed the natural irregularities of the plates").clicked() {
                    inst.body.seed = lute_dsp::util::hash64(inst.body.seed.wrapping_add(1));
                }
            });
            ui.horizontal_wrapped(|ui| {
                let b = &mut inst.body;
                knob(ui, &mut b.size, 0.6..=1.5, 1.0, "Size", |v| format!("{:.0}%", v * 100.0));
                knob(ui, &mut b.top_stiffness, 0.5..=1.8, 1.0, "Stiffness", |v| format!("{v:.2}"));
                knob(ui, &mut b.top_mass, 0.5..=1.8, 1.0, "Top mass", |v| format!("{v:.2}"));
                knob(ui, &mut b.soundhole, 0.0..=2.5, 1.0, "Soundhole", |v| format!("{:.0}%", v * 100.0));
                knob(ui, &mut b.damping, 0.4..=2.5, 1.0, "Damping", |v| format!("{v:.2}"));
                knob(ui, &mut b.brightness, -1.0..=1.0, 0.0, "Brilliance", |v| format!("{v:+.2}"));
            });
            theme::section(ui, "Pickup / microphones");
            let mut electric = matches!(inst.output, OutputDef::Electric { .. });
            ui.horizontal(|ui| {
                if ui.selectable_label(!electric, "Acoustic (microphones)").clicked() {
                    electric = false;
                }
                if ui.selectable_label(electric, "Magnetic pickups + amp").clicked() {
                    electric = true;
                }
            });
            match (&mut inst.output, electric) {
                (OutputDef::Acoustic { .. }, true) => {
                    inst.output = OutputDef::Electric { pickup: PickupSelect::Neck, amp: AmpParams::default() }
                }
                (OutputDef::Electric { .. }, false) => inst.output = OutputDef::default(),
                _ => {}
            }
            match &mut inst.output {
                OutputDef::Acoustic { width, mic_distance } => {
                    ui.horizontal(|ui| {
                        knob(ui, width, 0.0..=1.0, 0.75, "Width", |v| format!("{:.0}%", v * 100.0));
                        knob(ui, mic_distance, 0.0..=1.0, 0.35, "Distance", |v| {
                            if v < 0.3 {
                                "close".into()
                            } else if v < 0.7 {
                                "medium".into()
                            } else {
                                "far".into()
                            }
                        });
                    });
                }
                OutputDef::Electric { pickup, amp } => {
                    egui::ComboBox::from_id_salt("pickup").selected_text(pickup.label()).show_ui(ui, |ui| {
                        for p in PickupSelect::ALL {
                            ui.selectable_value(pickup, p, p.label());
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        knob(ui, &mut amp.drive, 0.0..=1.0, 0.25, "Drive", |v| format!("{:.0}", v * 10.0));
                        knob(ui, &mut amp.bass, 0.0..=1.0, 0.5, "Bass", |v| format!("{:.1}", v * 10.0));
                        knob(ui, &mut amp.mid, 0.0..=1.0, 0.5, "Mid", |v| format!("{:.1}", v * 10.0));
                        knob(ui, &mut amp.treble, 0.0..=1.0, 0.55, "Treble", |v| format!("{:.1}", v * 10.0));
                        knob(ui, &mut amp.level, 0.0..=1.0, 0.6, "Level", |v| format!("{:.1}", v * 10.0));
                    });
                }
            }
            theme::section(ui, "Physical behaviours");
            ui.horizontal_wrapped(|ui| {
                let s = &mut inst.sound;
                knob(ui, &mut s.sympathetic, 0.0..=1.0, 0.6, "Sympathetic", |v| format!("{:.0}%", v * 100.0))
                    .on_hover_text("Undamped strings resonate through the bridge");
                knob(ui, &mut s.fret_noise, 0.0..=1.5, 0.6, "Squeaks", |v| format!("{:.0}%", v * 100.0))
                    .on_hover_text("Squeaks of the fretting hand on wound strings");
                knob(ui, &mut s.attack_noise, 0.0..=1.5, 0.6, "Contact", |v| format!("{:.0}%", v * 100.0))
                    .on_hover_text("Flesh, nail and pick contact sounds");
                knob(ui, &mut s.buzz, 0.0..=1.0, 0.0, "Fret buzz", |v| format!("{:.0}%", v * 100.0))
                    .on_hover_text("Low action: strings rattle against the frets when played hard");
            });
        });

        let ui = &mut cols[1];
        theme::section(ui, "Body response");
        let id = egui::Id::unique("body-response");
        let key = format!("{:?}", inst.body);
        let cached: Option<Arc<Response>> = ui.memory(|m| m.data.get_temp::<Arc<Response>>(id));
        let resp = match cached {
            Some(r) if r.key == key => r,
            _ => {
                let r = Arc::new(body_response(&inst.body));
                ui.memory_mut(|m| m.data.insert_temp(id, r.clone()));
                r
            }
        };
        plot_response(ui, &resp);
    });
    commit(app, "body", inst);
}

fn plot_response(ui: &mut Ui, r: &Response) {
    let w = ui.available_width();
    let h = ui.available_height().clamp(120.0, 260.0);
    let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 4.0, theme::BG0);
    let plot = rect.shrink2(vec2(30.0, 16.0));
    let x_of = |f: f64| plot.left() + ((f / F_LO).ln() / (F_HI / F_LO).ln()) as f32 * plot.width();
    let (db_lo, db_hi) = (-40.0f32, 20.0f32);
    let y_of = |db: f32| plot.bottom() - ((db - db_lo) / (db_hi - db_lo)).clamp(0.0, 1.0) * plot.height();
    for f in [100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0] {
        let x = x_of(f);
        p.line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], Stroke::new(0.5, theme::LINE));
        let label = if f >= 1000.0 { format!("{}k", f / 1000.0) } else { format!("{f}") };
        p.text(pos2(x, plot.bottom() + 3.0), Align2::CENTER_TOP, label, FontId::proportional(9.5), theme::TEXT_DIM);
    }
    for db in [-30.0, -15.0, 0.0, 15.0] {
        let y = y_of(db);
        p.line_segment([pos2(plot.left(), y), pos2(plot.right(), y)], Stroke::new(0.5, theme::LINE));
        p.text(pos2(plot.left() - 4.0, y), Align2::RIGHT_CENTER, format!("{db:.0}"), FontId::proportional(9.0), theme::TEXT_DIM);
    }
    // Admittance (string damping) as a filled area.
    let amax = r.adm.iter().cloned().fold(1e-9, f32::max);
    let mut area = vec![pos2(plot.left(), plot.bottom())];
    for (i, a) in r.adm.iter().enumerate() {
        area.push(pos2(x_of(freq_at(i)), plot.bottom() - a / amax * plot.height() * 0.35));
    }
    area.push(pos2(plot.right(), plot.bottom()));
    let line: Vec<_> = area[1..area.len() - 1].to_vec();
    p.add(Shape::line(line, Stroke::new(1.0, theme::TEAL.gamma_multiply(0.7))));
    // Radiation response.
    let pts: Vec<_> = r.rad.iter().enumerate().map(|(i, db)| pos2(x_of(freq_at(i)), y_of(*db))).collect();
    p.add(Shape::line(pts, Stroke::new(1.6, theme::ACCENT)));
    for (i, (f, _)) in r.modes.iter().take(2).enumerate() {
        let x = x_of(*f as f64);
        p.text(
            pos2(x, plot.top() + 2.0),
            Align2::CENTER_TOP,
            format!("{} {:.0} Hz", if i == 0 { "A0" } else { "T1" }, f),
            FontId::proportional(9.5),
            theme::NOTE,
        );
    }
    p.text(
        rect.right_top() + vec2(-8.0, 4.0),
        Align2::RIGHT_TOP,
        "— radiation (dB)   — bridge admittance",
        FontId::proportional(9.5),
        theme::TEXT_DIM,
    );
    let _ = Rect::NOTHING;
}
