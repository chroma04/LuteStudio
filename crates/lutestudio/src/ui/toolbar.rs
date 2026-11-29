//! Menu bar, transport bar and status bar.

use super::widgets::{icon_button, meter, Icon};
use crate::app::App;
use crate::editor;
use crate::theme;
use eframe::egui::{self, RichText};
use lute_dsp::instrument::Quality;
use lute_engine::Shared;
use lute_model::presets::PRESETS;
use lute_model::score::*;
use std::sync::atomic::Ordering;

pub fn menu_bar(app: &mut App, ui: &mut egui::Ui) {
    egui::MenuBar::new().ui(ui, |ui| {
        ui.label(RichText::new("LuteStudio").color(theme::ACCENT).strong());
        ui.add_space(8.0);
        ui.menu_button("File", |ui| {
            ui.menu_button("New project", |ui| {
                for cat in ["Guitars", "Historical", "Lutes", "World"] {
                    ui.label(RichText::new(cat).small().color(theme::TEXT_DIM));
                    for p in PRESETS.iter().filter(|p| p.category == cat) {
                        if ui.button(p.name).clicked() {
                            app.new_project(p.id);
                            ui.close();
                        }
                    }
                }
            });
            ui.menu_button("Open demo", |ui| {
                for d in lute_model::demo::DEMOS {
                    if ui.button(d.name).clicked() {
                        app.load_project((d.build)(), None);
                        ui.close();
                    }
                }
            });
            if ui.button("Open…    Ctrl+O").clicked() {
                ui.close();
                app.open_dialog();
            }
            ui.separator();
            if ui.button("Save    Ctrl+S").clicked() {
                ui.close();
                app.save(false);
            }
            if ui.button("Save as…").clicked() {
                ui.close();
                app.save(true);
            }
            ui.separator();
            if ui.add_enabled(app.export.is_none(), egui::Button::new("Export audio (WAV)…    Ctrl+E")).clicked() {
                ui.close();
                app.export_wav();
            }
            if ui.button("Export tablature (text)…").clicked() {
                ui.close();
                app.export_tab();
            }
            ui.separator();
            if ui.button("Quit").clicked() {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
        });
        ui.menu_button("Edit", |ui| {
            if ui.add_enabled(app.doc.can_undo(), egui::Button::new("Undo    Ctrl+Z")).clicked() {
                app.doc.undo();
                ui.close();
            }
            if ui.add_enabled(app.doc.can_redo(), egui::Button::new("Redo    Ctrl+Y")).clicked() {
                app.doc.redo();
                ui.close();
            }
            ui.separator();
            if ui.button("Copy    Ctrl+C").clicked() {
                editor::copy_selection(&app.doc.project, &mut app.ed);
                ui.close();
            }
            if ui.button("Paste at cursor    Ctrl+V").clicked() {
                editor::paste(&mut app.doc, &mut app.ed);
                ui.close();
            }
            if ui.button("Delete    Del").clicked() {
                editor::delete_targets(&mut app.doc, &mut app.ed);
                ui.close();
            }
            if ui.button("Select all    Ctrl+A").clicked() {
                if let Some(t) = app.current_track() {
                    app.ed.selection = t.notes.iter().map(|n| n.id).collect();
                }
                ui.close();
            }
            ui.separator();
            if ui.button("Insert bar at cursor    Ctrl+I").clicked() {
                editor::shift_measures(&mut app.doc, &app.ed, 1);
                ui.close();
            }
            if ui.button("Delete bar at cursor    Ctrl+Shift+I").clicked() {
                editor::shift_measures(&mut app.doc, &app.ed, -1);
                ui.close();
            }
            ui.separator();
            ui.checkbox(&mut app.ed.audition, "Audition notes while editing");
        });
        ui.menu_button("Track", |ui| {
            ui.menu_button("Add track", |ui| add_track_menu(app, ui));
            if ui.add_enabled(!app.doc.project.tracks.is_empty(), egui::Button::new("Remove current track")).clicked() {
                let t = app.ed.track;
                app.remove_track(t);
                ui.close();
            }
            if ui.add_enabled(!app.doc.project.tracks.is_empty(), egui::Button::new("Duplicate current track")).clicked() {
                let t = app.ed.track;
                app.doc.edit("dup", |p| {
                    let mut tr = p.tracks[t].clone();
                    tr.id = p.alloc_id();
                    tr.name = format!("{} 2", tr.name);
                    for n in tr.notes.iter_mut() {
                        n.id = p.next_id;
                        p.next_id += 1;
                    }
                    p.tracks.insert(t + 1, tr);
                });
                ui.close();
            }
        });
        ui.menu_button("View", |ui| {
            ui.checkbox(&mut app.ed.follow, "Follow playhead");
            ui.separator();
            for (i, lane) in editor::Lane::ALL.iter().enumerate() {
                ui.checkbox(&mut app.ed.lanes[i], format!("{} lane", lane.label()));
            }
            ui.separator();
            if ui.button("Zoom in").clicked() {
                app.ed.zoom = (app.ed.zoom * 1.25).min(600.0);
            }
            if ui.button("Zoom out").clicked() {
                app.ed.zoom = (app.ed.zoom / 1.25).max(25.0);
            }
        });
        ui.menu_button("Help", |ui| {
            if ui.button("Keyboard shortcuts    F1").clicked() {
                app.show_help = true;
                ui.close();
            }
            if ui.button("About LuteStudio").clicked() {
                app.show_about = true;
                ui.close();
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let path = app.path.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "unsaved project".into());
            ui.label(RichText::new(path).small().color(theme::TEXT_DIM));
        });
    });
}

pub fn add_track_menu(app: &mut App, ui: &mut egui::Ui) {
    for cat in ["Guitars", "Historical", "Lutes", "World"] {
        ui.label(RichText::new(cat).small().color(theme::TEXT_DIM));
        for p in PRESETS.iter().filter(|p| p.category == cat) {
            if ui.button(p.name).clicked() {
                app.add_track(p.id);
                ui.close();
            }
        }
    }
}

fn time_display(app: &App, tick: i64) -> (String, String) {
    let (bar, beat, t) = app.doc.project.bbt(tick);
    let secs = app.doc.project.tick_to_seconds(tick);
    (format!("{bar:>3}.{beat}.{:03}", t), format!("{}:{:05.2}", (secs / 60.0) as i64, secs % 60.0))
}

pub fn transport(app: &mut App, ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let playing = app.is_playing();
        if icon_button(ui, Icon::Rewind, false, "Return to start (Home)").clicked() {
            app.ed.cursor_tick = 0;
            app.ed.scroll_x = 0.0;
            app.seek_tick(0);
        }
        if icon_button(ui, if playing { Icon::Pause } else { Icon::Play }, playing, "Play / stop (Space)").clicked() {
            app.toggle_play();
        }
        if icon_button(ui, Icon::Stop, false, "Stop; press again to return to start").clicked() {
            app.stop();
        }
        let looping = app.doc.project.loop_range.is_some();
        if icon_button(ui, Icon::Loop, looping, "Loop (drag in the ruler to set the range)").clicked() {
            app.toggle_loop();
        }
        if icon_button(ui, Icon::Metronome, app.metronome, "Metronome").clicked() {
            app.metronome = !app.metronome;
        }
        ui.add_space(10.0);

        // Position display.
        let tick = if playing { app.playhead_tick() } else { app.ed.cursor_tick };
        let (bbt, clock) = time_display(app, tick);
        egui::Frame::new().fill(theme::BG0).corner_radius(4.0).inner_margin(egui::Margin::symmetric(10, 2)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(bbt).monospace().size(17.0).color(theme::ACCENT));
                ui.label(RichText::new(clock).monospace().size(13.0).color(theme::TEXT_DIM));
            });
        });
        ui.add_space(10.0);

        // Tempo / meter / pitch.
        let mut bpm = app.doc.project.tempo_bpm;
        ui.label(RichText::new("Tempo").color(theme::TEXT_DIM));
        if ui.add(egui::DragValue::new(&mut bpm).range(20.0..=300.0).speed(0.5).fixed_decimals(0)).on_hover_text("Tempo (BPM)").changed() {
            app.doc.edit("tempo", |p| p.tempo_bpm = bpm);
        }
        let (mut num, mut den) = app.doc.project.time_sig;
        let r1 = ui.add(egui::DragValue::new(&mut num).range(1..=15)).on_hover_text("Beats per bar");
        ui.label("/");
        let mut den_changed = false;
        egui::ComboBox::from_id_salt("den").width(36.0).selected_text(den.to_string()).show_ui(ui, |ui| {
            for d in [2u8, 4, 8, 16] {
                den_changed |= ui.selectable_value(&mut den, d, d.to_string()).changed();
            }
        });
        if r1.changed() || den_changed {
            app.doc.edit("meter", |p| p.time_sig = (num, den));
        }
        ui.add_space(8.0);
        let mut a4 = app.doc.project.a4;
        ui.label(RichText::new("A =").color(theme::TEXT_DIM));
        let mut a4_changed = ui
            .add(egui::DragValue::new(&mut a4).range(380.0..=480.0).speed(0.2).fixed_decimals(1).suffix(" Hz"))
            .on_hover_text("Reference pitch")
            .changed();
        egui::ComboBox::from_id_salt("a4presets").width(18.0).selected_text("").show_ui(ui, |ui| {
            for (hz, name) in [
                (440.0, "440 — modern"),
                (415.0, "415 — baroque"),
                (392.0, "392 — French baroque"),
                (430.0, "430 — classical"),
                (466.0, "466 — Venetian / Renaissance"),
            ] {
                if ui.selectable_label(a4 == hz, name).clicked() {
                    a4 = hz;
                    a4_changed = true;
                }
            }
        });
        if a4_changed {
            app.doc.edit("a4", |p| p.a4 = a4);
        }
        ui.add_space(12.0);

        // Entry duration.
        ui.label(RichText::new("Note").color(theme::TEXT_DIM));
        for (d, label, tip) in [
            (PPQ * 4, "1", "Whole"),
            (PPQ * 2, "1/2", "Half"),
            (PPQ, "1/4", "Quarter"),
            (PPQ / 2, "1/8", "Eighth"),
            (PPQ / 4, "1/16", "Sixteenth"),
            (PPQ / 8, "1/32", "Thirty-second"),
        ] {
            if ui.add(egui::Button::new(RichText::new(label).size(12.0)).selected(app.ed.grid == d)).on_hover_text(tip).clicked() {
                app.ed.grid = d;
            }
        }
        ui.toggle_value(&mut app.ed.dotted, "·").on_hover_text("Dotted (.)");
        ui.toggle_value(&mut app.ed.triplet, "3").on_hover_text("Triplet (/)");

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let sh = &app.audio.handle.shared;
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                meter(ui, Shared::load(&sh.peak_l), 110.0);
                meter(ui, Shared::load(&sh.peak_r), 110.0);
            });
            let mut q = app.doc.project.quality;
            egui::ComboBox::from_id_salt("quality").width(90.0).selected_text(format!("{} quality", q.label())).show_ui(ui, |ui| {
                for v in Quality::ALL {
                    ui.selectable_value(&mut q, v, v.label());
                }
            });
            if q != app.doc.project.quality {
                app.doc.edit("quality", |p| p.quality = q);
            }
        });
    });
}

pub fn status_bar(app: &mut App, ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        let sh = &app.audio.handle.shared;
        if let Some(job) = &app.export {
            let p = f32::from_bits(job.progress.load(Ordering::Relaxed));
            ui.add(egui::ProgressBar::new(p).desired_width(160.0).text(format!("Rendering {:.0}%", p * 100.0)));
        } else if let Some((s, t)) = &app.status {
            let age = t.elapsed().as_secs_f32();
            let alpha = if age > 8.0 { 0.45 } else { 1.0 };
            ui.label(RichText::new(s).small().color(theme::TEXT.gamma_multiply(alpha)));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let cpu = Shared::load(&sh.cpu) * 100.0;
            let modes = sh.active_modes.load(Ordering::Relaxed);
            let col = if cpu > 70.0 { theme::RED } else { theme::TEXT_DIM };
            ui.label(RichText::new(format!("DSP {cpu:.0}%")).small().color(col));
            ui.label(RichText::new(format!("{modes} resonators")).small().color(theme::TEXT_DIM));
            ui.label(RichText::new(format!("{} · {:.0} Hz", app.audio.device, app.audio.sample_rate)).small().color(theme::TEXT_DIM));
            ui.label(RichText::new(format!("Entry: {}", duration_name(app.ed.entry_duration()))).small().color(theme::TEXT_DIM));
            if !app.ed.selection.is_empty() {
                ui.label(RichText::new(format!("{} selected", app.ed.selection.len())).small().color(theme::ACCENT));
            }
        });
    });
}
