//! Articulation inspector: every expressive parameter of the selected notes (or of the
//! template used for new notes), presented in the vocabulary of the player.

use super::widgets::{bend_editor, pluck_point, segmented};
use crate::app::App;
use crate::theme;
use eframe::egui::{self, RichText, Ui};
use lute_dsp::Technique;
use lute_model::score::*;

pub fn dynamic_mark(v: f32) -> &'static str {
    match v {
        x if x < 0.15 => "ppp",
        x if x < 0.28 => "pp",
        x if x < 0.4 => "p",
        x if x < 0.52 => "mp",
        x if x < 0.64 => "mf",
        x if x < 0.76 => "f",
        x if x < 0.88 => "ff",
        _ => "fff",
    }
}

/// Apply an articulation change to the selection, or to the new-note template.
fn set(app: &mut App, key: &str, f: impl Fn(&mut Articulation)) {
    if app.ed.selection.is_empty() {
        f(&mut app.ed.template);
        return;
    }
    let t = app.ed.track;
    let sel = app.ed.selection.clone();
    app.doc.edit(key, |p| {
        for n in p.tracks[t].notes.iter_mut().filter(|n| sel.contains(&n.id)) {
            f(&mut n.art);
        }
    });
}

fn set_note(app: &mut App, key: &str, f: impl Fn(&mut Note)) {
    let t = app.ed.track;
    let sel = app.ed.selection.clone();
    app.doc.edit(key, |p| {
        for n in p.tracks[t].notes.iter_mut().filter(|n| sel.contains(&n.id)) {
            f(n);
        }
        p.tracks[t].sort();
    });
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let Some(track) = app.current_track().cloned() else {
        ui.label(RichText::new("No track").color(theme::TEXT_DIM));
        return;
    };
    // Drop selections that no longer exist.
    app.ed.selection.retain(|id| track.note(*id).is_some());
    let selected: Vec<&Note> = track.notes.iter().filter(|n| app.ed.selection.contains(&n.id)).collect();
    let editing_template = selected.is_empty();
    let first_note = selected.first().map(|n| (*n).clone());
    let art = first_note.as_ref().map(|n| n.art.clone()).unwrap_or_else(|| app.ed.template.clone());
    let mixed = |f: &dyn Fn(&Articulation) -> String| -> bool {
        let mut it = selected.iter().map(|n| f(&n.art));
        match it.next() {
            Some(a) => it.any(|b| b != a),
            None => false,
        }
    };
    let inst = track.instrument.clone();

    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Articulation").heading().color(theme::NOTE));
        });
        if editing_template {
            ui.label(RichText::new("Nothing selected — these settings apply to new notes.").small().color(theme::TEXT_DIM));
        } else {
            ui.label(
                RichText::new(format!("{} note{} selected", selected.len(), if selected.len() == 1 { "" } else { "s" }))
                    .small()
                    .color(theme::ACCENT),
            );
        }

        // ---- Note -------------------------------------------------------------------------
        if let Some(n) = &first_note {
            theme::section(ui, "Note");
            let pitch = inst.note_pitch(n.course as usize, n.fret as f32, n.cents);
            let hz = lute_dsp::util::midi_to_hz(pitch as f64, app.doc.project.a4);
            ui.label(RichText::new(format!("{}   {:.2} Hz", lute_model::pitch_name(pitch), hz)).size(18.0).color(theme::ACCENT));
            egui::Grid::new("note-grid").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
                ui.label("Fret");
                let mut fret = n.fret as i32;
                let max = if inst.fretless { 36 } else { inst.frets as i32 };
                if ui.add(egui::DragValue::new(&mut fret).range(0..=max)).changed() {
                    let f = fret as u8;
                    set_note(app, "fret", move |m| m.fret = f);
                }
                ui.end_row();
                ui.label("Course");
                let mut course = n.course as i32 + 1;
                if ui.add(egui::DragValue::new(&mut course).range(1..=inst.course_count() as i32)).changed() {
                    let c = (course - 1) as u8;
                    set_note(app, "course", move |m| m.course = c);
                }
                ui.end_row();
                ui.label("Duration");
                let mut dur = n.dur;
                egui::ComboBox::from_id_salt("dur").selected_text(duration_name(dur)).show_ui(ui, |ui| {
                    for &(d, _) in DURATIONS {
                        for v in [d, d * 3 / 2, d * 2 / 3] {
                            ui.selectable_value(&mut dur, v, duration_name(v));
                        }
                    }
                });
                if dur != n.dur {
                    set_note(app, "dur", move |m| m.dur = dur);
                }
                ui.end_row();
                if inst.fretless || n.cents != 0.0 {
                    ui.label("Microtone");
                    let mut cents = n.cents;
                    if ui.add(egui::DragValue::new(&mut cents).range(-100.0..=100.0).speed(1.0).suffix(" ¢")).changed() {
                        set_note(app, "cents", move |m| m.cents = cents);
                    }
                    ui.end_row();
                }
            });
        }

        // ---- Right hand -------------------------------------------------------------------
        theme::section(ui, "Right hand");
        ui.horizontal(|ui| {
            let mut v = art.velocity;
            let r = ui.add(egui::Slider::new(&mut v, 0.02..=1.0).show_value(false).text(""));
            ui.label(RichText::new(dynamic_mark(v)).italics().strong().size(15.0).color(theme::ACCENT));
            if r.changed() {
                set(app, "velocity", move |a| a.velocity = v);
            }
        });
        let mut tech = art.technique;
        let mut opts: Vec<(Option<Technique>, &str)> = vec![(None, "Default")];
        opts.extend(Technique::ALL.iter().map(|t| (Some(*t), t.label())));
        if segmented(ui, &mut tech, &opts, mixed(&|a| format!("{:?}", a.technique))) {
            set(app, "technique", move |a| a.technique = tech);
        }
        let mut stroke = art.stroke;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Stroke").color(theme::TEXT_DIM));
            if segmented(
                ui,
                &mut stroke,
                &[(Stroke::Free, "Free (tirando)"), (Stroke::Rest, "Rest (apoyando)")],
                mixed(&|a| format!("{:?}", a.stroke)),
            ) {
                set(app, "stroke", move |a| a.stroke = stroke);
            }
        });
        ui.add_space(2.0);
        let mut pos = art.position.unwrap_or(inst.default_position);
        let width_mm = (art.technique.unwrap_or(inst.default_technique).contact().width_m * 1000.0) as f32;
        let pmix = mixed(&|a| format!("{:?}", a.position));
        if pluck_point(ui, &mut pos, width_mm, inst.scale_mm, pmix).changed() {
            set(app, "position", move |a| a.position = Some(pos));
        }
        ui.horizontal(|ui| {
            let mut def = art.position.is_none();
            if ui.checkbox(&mut def, "Use instrument default").changed() && def {
                set(app, "position", |a| a.position = None);
            }
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("Tone").color(theme::TEXT_DIM));
            let mut b = art.brightness;
            if ui.add(egui::Slider::new(&mut b, -1.0..=1.0).show_value(false)).on_hover_text("dolce ↔ metallico").changed() {
                set(app, "tone", move |a| a.brightness = b);
            }
            ui.label(
                RichText::new(if b < -0.3 {
                    "dolce"
                } else if b > 0.3 {
                    "metallico"
                } else {
                    "ordinario"
                })
                .small()
                .color(theme::TEXT_DIM),
            );
        });

        // ---- Left hand --------------------------------------------------------------------
        theme::section(ui, "Left hand");
        let mut legato = art.legato;
        ui.horizontal(|ui| {
            ui.label(RichText::new("From previous").color(theme::TEXT_DIM));
            if segmented(
                ui,
                &mut legato,
                &[(Legato::None, "Pluck"), (Legato::Slur, "Slur h/p"), (Legato::Slide, "Slide")],
                mixed(&|a| format!("{:?}", a.legato)),
            ) {
                set(app, "legato", move |a| a.legato = legato);
            }
        });
        let mut so = art.slide_out;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Slide out").color(theme::TEXT_DIM));
            if segmented(
                ui,
                &mut so,
                &[(SlideOut::None, "None"), (SlideOut::Down, "Down ↘"), (SlideOut::Up, "Up ↗")],
                mixed(&|a| format!("{:?}", a.slide_out)),
            ) {
                set(app, "slideout", move |a| a.slide_out = so);
            }
        });
        // Vibrato.
        let mut vib_on = art.vibrato.is_some();
        if ui
            .checkbox(
                &mut vib_on,
                format!(
                    "Vibrato ({})",
                    match inst.vibrato_style {
                        lute_dsp::VibratoStyle::Axial => "axial",
                        lute_dsp::VibratoStyle::Lateral => "lateral",
                    }
                ),
            )
            .changed()
        {
            set(app, "vibrato", move |a| a.vibrato = if vib_on { Some(Vibrato::default()) } else { None });
        }
        if let Some(v) = art.vibrato {
            egui::Grid::new("vib").num_columns(2).show(ui, |ui| {
                let mut d = v.depth_cents;
                ui.label("Depth");
                if ui.add(egui::Slider::new(&mut d, 2.0..=80.0).suffix(" ¢")).changed() {
                    set(app, "vibd", move |a| {
                        if let Some(x) = a.vibrato.as_mut() {
                            x.depth_cents = d
                        }
                    });
                }
                ui.end_row();
                let mut r = v.rate_hz;
                ui.label("Rate");
                if ui.add(egui::Slider::new(&mut r, 2.0..=9.0).suffix(" Hz")).changed() {
                    set(app, "vibr", move |a| {
                        if let Some(x) = a.vibrato.as_mut() {
                            x.rate_hz = r
                        }
                    });
                }
                ui.end_row();
                let mut dl = v.delay;
                ui.label("Onset");
                if ui.add(egui::Slider::new(&mut dl, 0.0..=0.8).custom_formatter(|x, _| format!("{:.0}% of note", x * 100.0))).changed() {
                    set(app, "vibdl", move |a| {
                        if let Some(x) = a.vibrato.as_mut() {
                            x.delay = dl
                        }
                    });
                }
                ui.end_row();
            });
        }
        // Bend.
        ui.horizontal(|ui| {
            ui.label(RichText::new("Bend").color(theme::TEXT_DIM));
            let current = art.bend.as_ref().map(|b| crate::editor::bend_label(b)).unwrap_or_else(|| "None".into());
            egui::ComboBox::from_id_salt("bend").selected_text(current).show_ui(ui, |ui| {
                if ui.selectable_label(art.bend.is_none(), "None").clicked() {
                    set(app, "bend", |a| a.bend = None);
                }
                for b in BendPreset::ALL {
                    if ui.selectable_label(false, b.label()).clicked() {
                        let pts = b.points();
                        set(app, "bend", move |a| a.bend = Some(pts.clone()));
                    }
                }
            });
        });
        if let Some(mut pts) = art.bend.clone() {
            if bend_editor(ui, &mut pts) {
                set(app, "bend-edit", move |a| a.bend = Some(pts.clone()));
            }
        }
        // Harmonics.
        let mut h = art.harmonic;
        let artificial = match h {
            Harmonic::Artificial(o) => o,
            _ => 12,
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new("Harmonic").color(theme::TEXT_DIM));
            if segmented(
                ui,
                &mut h,
                &[
                    (Harmonic::None, "None"),
                    (Harmonic::Natural, "Natural"),
                    (Harmonic::Artificial(artificial), "Artificial"),
                    (Harmonic::Pinch, "Pinch"),
                ],
                mixed(&|a| format!("{:?}", a.harmonic)),
            ) {
                set(app, "harmonic", move |a| a.harmonic = h);
            }
        });
        if let Harmonic::Artificial(o) = art.harmonic {
            ui.horizontal(|ui| {
                let mut o = o as i32;
                ui.label("Touch");
                if ui.add(egui::DragValue::new(&mut o).range(3..=24).suffix(" frets above")).changed() {
                    let o = o as i8;
                    set(app, "harm-off", move |a| a.harmonic = Harmonic::Artificial(o));
                }
            });
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new("Palm mute").color(theme::TEXT_DIM));
            let mut pm = art.palm_mute;
            if ui.add(egui::Slider::new(&mut pm, 0.0..=1.0).show_value(false)).changed() {
                set(app, "pm", move |a| a.palm_mute = pm);
            }
        });

        // ---- Sustain ----------------------------------------------------------------------
        theme::section(ui, "Sustain & accents");
        ui.horizontal_wrapped(|ui| {
            let mut v = art.let_ring;
            if ui.checkbox(&mut v, "Let ring").changed() {
                set(app, "ring", move |a| a.let_ring = v);
            }
            let mut v = art.staccato;
            if ui.checkbox(&mut v, "Staccato").changed() {
                set(app, "stacc", move |a| a.staccato = v);
            }
            let mut v = art.accent;
            if ui.checkbox(&mut v, "Accent").changed() {
                set(app, "accent", move |a| a.accent = v);
            }
            let mut v = art.dead;
            if ui.checkbox(&mut v, "Dead (x)").changed() {
                set(app, "dead", move |a| a.dead = v);
            }
            let mut v = art.tie;
            if ui.checkbox(&mut v, "Tie").changed() {
                set(app, "tie", move |a| a.tie = v);
            }
        });

        // ---- Strum & tremolo ----------------------------------------------------------------
        theme::section(ui, "Strum & tremolo");
        let mut st = art.strum;
        if segmented(
            ui,
            &mut st,
            &[(Strum::None, "No strum"), (Strum::Down, "Down ↑"), (Strum::Up, "Up ↓")],
            mixed(&|a| format!("{:?}", a.strum)),
        ) {
            set(app, "strum", move |a| a.strum = st);
        }
        if art.strum != Strum::None {
            let mut ms = art.strum_ms;
            if ui.add(egui::Slider::new(&mut ms, 5.0..=250.0).text("spread").suffix(" ms")).changed() {
                set(app, "strum-ms", move |a| a.strum_ms = ms);
            }
        }
        let mut tr = art.tremolo;
        if segmented(ui, &mut tr, &[(0u8, "No tremolo"), (4u8, "16ths"), (8u8, "32nds")], mixed(&|a| a.tremolo.to_string())) {
            set(app, "tremolo", move |a| a.tremolo = tr);
        }

        // ---- Track performance --------------------------------------------------------------
        theme::section(ui, "Performer (track)");
        let t = app.ed.track;
        let mut hz = track.humanize;
        let mut changed = false;
        egui::Grid::new("human").num_columns(2).show(ui, |ui| {
            ui.label("Timing");
            changed |= ui.add(egui::Slider::new(&mut hz.timing_ms, 0.0..=25.0).suffix(" ms")).changed();
            ui.end_row();
            ui.label("Dynamics");
            changed |= ui.add(egui::Slider::new(&mut hz.velocity, 0.0..=1.0)).changed();
            ui.end_row();
            ui.label("Pluck point");
            changed |= ui.add(egui::Slider::new(&mut hz.position, 0.0..=1.0)).changed();
            ui.end_row();
        });
        if changed {
            app.doc.edit("humanize", |p| p.tracks[t].humanize = hz);
        }
        let mut def_tech = inst.default_technique;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Default technique").color(theme::TEXT_DIM));
            egui::ComboBox::from_id_salt("deftech").selected_text(def_tech.label()).show_ui(ui, |ui| {
                for v in Technique::ALL {
                    ui.selectable_value(&mut def_tech, v, v.label());
                }
            });
        });
        if def_tech != inst.default_technique {
            app.doc.edit("deftech", |p| p.tracks[t].instrument.default_technique = def_tech);
        }
        let mut ring = inst.let_ring_open;
        if ui.checkbox(&mut ring, "Open strings ring on").changed() {
            app.doc.edit("ringopen", |p| p.tracks[t].instrument.let_ring_open = ring);
        }
    });
}
