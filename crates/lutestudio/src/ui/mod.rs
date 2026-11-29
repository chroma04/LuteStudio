//! User interface modules.

pub mod fretboard;
pub mod inspector;
pub mod instrument;
pub mod mixer;
pub mod tabview;
pub mod toolbar;
pub mod widgets;

use crate::app::{App, DockTab};
use crate::theme;
use eframe::egui::{self, RichText};

/// The bottom dock: the instrument itself, its construction, and the mix.
pub fn dock(app: &mut App, ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        for (tab, label) in [
            (DockTab::Fretboard, "Fretboard"),
            (DockTab::Strings, "Strings & Frets"),
            (DockTab::Body, "Body & Sound"),
            (DockTab::Mixer, "Mixer & Room"),
        ] {
            let sel = app.dock == tab;
            let text = RichText::new(label).size(13.0).color(if sel { theme::ACCENT } else { theme::TEXT_DIM });
            if ui.add(egui::Button::new(text).selected(sel).frame(sel)).clicked() {
                app.dock = tab;
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if let Some(t) = app.current_track() {
                let c = theme::track_color(t.color);
                ui.label(RichText::new(format!("{} · {}", t.name, t.instrument.name)).color(c).strong());
            }
        });
    });
    ui.separator();
    if app.doc.project.tracks.is_empty() && app.dock != DockTab::Mixer {
        ui.centered_and_justified(|ui| {
            ui.label(RichText::new("Add a track to begin (Track menu or the + button in the score).").color(theme::TEXT_DIM));
        });
        return;
    }
    // Tab content lives in a child of exactly the remaining size, so the panel never grows
    // to fit its content (which would otherwise creep a few pixels every frame).
    let content = ui.available_rect_before_wrap();
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(content).layout(egui::Layout::top_down(egui::Align::Min)));
    child.set_clip_rect(content.expand(2.0));
    match app.dock {
        DockTab::Fretboard => fretboard::show(app, &mut child),
        DockTab::Strings => instrument::strings_tab(app, &mut child),
        DockTab::Body => instrument::body_tab(app, &mut child),
        DockTab::Mixer => mixer::show(app, &mut child),
    }
    ui.allocate_rect(content, egui::Sense::hover());
}

pub fn dialogs(app: &mut App, ctx: &egui::Context) {
    let mut open = app.show_help;
    egui::Window::new("Keyboard shortcuts").open(&mut open).resizable(false).collapsible(false).show(ctx, |ui| {
        egui::Grid::new("keys").num_columns(2).spacing([24.0, 4.0]).striped(true).show(ui, |ui| {
            for (k, v) in SHORTCUTS {
                ui.label(RichText::new(*k).monospace().color(theme::ACCENT));
                ui.label(*v);
                ui.end_row();
            }
        });
    });
    app.show_help = open;

    let mut open = app.show_about;
    egui::Window::new("About LuteStudio").open(&mut open).resizable(false).collapsible(false).show(ctx, |ui| {
        ui.heading("LuteStudio");
        ui.label(format!("Version {}", env!("CARGO_PKG_VERSION")));
        ui.add_space(6.0);
        ui.label("A physically modelled guitar and lute with a tablature-based studio built around it.");
        ui.add_space(6.0);
        ui.label(RichText::new("Strings: stiff, lossy modal strings in two polarisations; analytic plucks; harmonics, slides, bends, vibrato, tension modulation, sympathetic resonance, finger squeaks.").small().color(theme::TEXT_DIM));
        ui.label(RichText::new("Bodies: coupled Helmholtz/top-plate modes, orthotropic plate families and a statistical high-frequency region, with bridge admittance feeding back into string decay.").small().color(theme::TEXT_DIM));
    });
    app.show_about = open;
}

pub const SHORTCUTS: &[(&str, &str)] = &[
    ("Space", "Play / stop"),
    ("F1", "Show this list"),
    ("Arrow keys", "Move the cursor (time / course)"),
    ("Ctrl+Left/Right", "Previous / next bar"),
    ("0–9", "Enter a fret (type two digits quickly for 10+)"),
    ("Del", "Delete note(s)"),
    ("+ / −", "Shorter / longer entry duration"),
    (". /", "Dotted / triplet entry duration"),
    ("H", "Slur (hammer-on / pull-off from previous note)"),
    ("S", "Legato slide from previous note"),
    ("B", "Bend (cycles ½, full, bend & release)"),
    ("V", "Vibrato"),
    ("N / Shift+N", "Natural / artificial harmonic"),
    ("M", "Palm mute"),
    ("X", "Dead note"),
    ("L", "Let ring"),
    ("A / K", "Accent / staccato"),
    ("R", "Rest stroke (apoyando)"),
    ("F", "Cycle right-hand technique"),
    ("D / U", "Strum down / up"),
    ("Y", "Tremolo picking"),
    ("T", "Tie to previous note"),
    ("G", "Golpe (body knock) at cursor"),
    ("Shift+Up/Down", "Louder / softer"),
    ("Ctrl+Up/Down", "Transpose by a fret"),
    ("Alt+Up/Down", "Move to neighbouring course, keeping the pitch"),
    ("Ctrl+I / Ctrl+Shift+I", "Insert / delete a bar"),
    ("Ctrl+C X V", "Copy / cut / paste"),
    ("Ctrl+Z / Ctrl+Y", "Undo / redo"),
    ("Ctrl+S / Ctrl+O", "Save / open"),
    ("Ctrl+E", "Export WAV"),
];
