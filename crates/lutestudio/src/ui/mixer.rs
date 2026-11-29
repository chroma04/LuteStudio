//! Mixer strips, the room and the master bus.

use super::widgets::{knob, meter};
use crate::app::App;
use crate::theme;
use eframe::egui::{self, vec2, RichText, Ui};
use lute_dsp::reverb::RoomPreset;
use lute_engine::Shared;

pub fn show(app: &mut App, ui: &mut Ui) {
    egui::ScrollArea::horizontal().id_salt("mixer").auto_shrink([false, false]).show(ui, |ui| {
        ui.horizontal_top(|ui| {
            let n = app.doc.project.tracks.len();
            for ti in 0..n {
                strip(app, ui, ti);
                ui.separator();
            }
            master(app, ui);
            ui.separator();
            room(app, ui);
        });
    });
}

fn strip(app: &mut App, ui: &mut Ui, ti: usize) {
    let track = app.doc.project.tracks[ti].clone();
    let peak = app.audio.handle.shared.track(track.id).map(|m| Shared::load(&m.peak)).unwrap_or(0.0);
    ui.vertical(|ui| {
        ui.set_width(96.0);
        let c = theme::track_color(track.color);
        if ui.add(egui::Label::new(RichText::new(&track.name).strong().color(c)).truncate().sense(egui::Sense::click())).clicked() {
            app.ed.track = ti;
        }
        ui.label(RichText::new(&track.instrument.name).small().color(theme::TEXT_DIM));
        let mut vol = track.volume_db;
        let mut pan = track.pan;
        let mut send = track.reverb_send;
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(&mut vol, -40.0..=6.0).vertical().show_value(false).trailing_fill(true));
            ui.vertical(|ui| {
                knob(ui, &mut pan, -1.0..=1.0, 0.0, "Pan", |v| {
                    if v.abs() < 0.02 {
                        "C".into()
                    } else if v < 0.0 {
                        format!("L{:.0}", -v * 100.0)
                    } else {
                        format!("R{:.0}", v * 100.0)
                    }
                });
                knob(ui, &mut send, 0.0..=1.5, 1.0, "Send", |v| format!("{:.0}%", v * 100.0));
            });
        });
        ui.label(RichText::new(format!("{vol:+.1} dB")).small());
        meter(ui, peak, 90.0);
        ui.horizontal(|ui| {
            let mut mute = track.mute;
            let mut solo = track.solo;
            ui.toggle_value(&mut mute, "M");
            ui.toggle_value(&mut solo, "S");
            if mute != track.mute || solo != track.solo {
                app.doc.edit("ms", |p| {
                    p.tracks[ti].mute = mute;
                    p.tracks[ti].solo = solo;
                });
            }
        });
        if vol != track.volume_db || pan != track.pan || send != track.reverb_send {
            app.doc.edit(&format!("mix{ti}"), |p| {
                let t = &mut p.tracks[ti];
                t.volume_db = vol;
                t.pan = pan;
                t.reverb_send = send;
            });
        }
    });
}

fn master(app: &mut App, ui: &mut Ui) {
    let sh = app.audio.handle.shared.clone();
    ui.vertical(|ui| {
        ui.set_width(110.0);
        ui.label(RichText::new("Master").strong().color(theme::ACCENT));
        let mut db = app.doc.project.master_db;
        let mut mix = app.doc.project.reverb_mix;
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(&mut db, -30.0..=6.0).vertical().show_value(false).trailing_fill(true));
            ui.vertical(|ui| {
                knob(ui, &mut mix, 0.0..=0.8, 0.22, "Room mix", |v| format!("{:.0}%", v * 100.0));
            });
        });
        ui.label(RichText::new(format!("{db:+.1} dB")).small());
        meter(ui, Shared::load(&sh.peak_l), 100.0);
        meter(ui, Shared::load(&sh.peak_r), 100.0);
        if db != app.doc.project.master_db || mix != app.doc.project.reverb_mix {
            app.doc.edit("master", |p| {
                p.master_db = db;
                p.reverb_mix = mix;
            });
        }
    });
}

fn room(app: &mut App, ui: &mut Ui) {
    ui.vertical(|ui| {
        ui.label(RichText::new("Room").strong().color(theme::ACCENT));
        let mut preset = app.doc.project.room_preset;
        let mut room = app.doc.project.room;
        ui.horizontal_wrapped(|ui| {
            ui.set_max_width(420.0);
            for p in RoomPreset::ALL {
                if ui.selectable_label(preset == Some(p), p.label()).clicked() {
                    preset = Some(p);
                    room = p.params();
                }
            }
        });
        ui.add_space(4.0);
        let before = room;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            knob(ui, &mut room.size, 0.3..=2.5, 1.0, "Size", |v| format!("{v:.2}"));
            knob(ui, &mut room.decay_s, 0.2..=6.0, 1.2, "Decay", |v| format!("{v:.1} s"));
            knob(ui, &mut room.damping, 0.0..=1.0, 0.45, "Damping", |v| format!("{:.0}%", v * 100.0));
            knob(ui, &mut room.predelay_ms, 0.0..=60.0, 9.0, "Pre-delay", |v| format!("{v:.0} ms"));
            knob(ui, &mut room.early, 0.0..=1.0, 0.6, "Early", |v| format!("{:.0}%", v * 100.0));
            knob(ui, &mut room.width, 0.0..=1.0, 0.9, "Width", |v| format!("{:.0}%", v * 100.0));
        });
        if room != before {
            preset = None;
        }
        if room != app.doc.project.room || preset != app.doc.project.room_preset {
            app.doc.edit("room", |p| {
                p.room = room;
                p.room_preset = preset;
            });
        }
        ui.add_space(6.0);
        ui.label(RichText::new("Project").small().color(theme::TEXT_DIM));
        let mut title = app.doc.project.title.clone();
        let mut composer = app.doc.project.composer.clone();
        ui.horizontal(|ui| {
            ui.label("Title");
            ui.add(egui::TextEdit::singleline(&mut title).desired_width(180.0));
        });
        ui.horizontal(|ui| {
            ui.label("Composer");
            ui.add(egui::TextEdit::singleline(&mut composer).desired_width(150.0));
        });
        if title != app.doc.project.title || composer != app.doc.project.composer {
            app.doc.edit("title", |p| {
                p.title = title;
                p.composer = composer;
            });
        }
    });
}
