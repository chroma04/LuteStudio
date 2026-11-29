//! Application state, engine synchronisation, transport and keyboard handling.

use crate::audio::AudioSystem;
use crate::editor::{self, Doc, EditorState};
use crate::theme;
use crate::ui;
use eframe::egui::{self, Key, Modifiers};
use lute_dsp::events::{Pluck, StringEvent};
use lute_dsp::reverb::RoomParams;
use lute_engine::{build_instrument, compile, master_command, track_gain, Command};
use lute_model::score::*;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DockTab {
    Fretboard,
    Strings,
    Body,
    Mixer,
}

#[derive(Default)]
struct SyncState {
    sent_rev: u64,
    inst_hash: HashMap<u64, u64>,
    mix: HashMap<u64, (f32, f32, f32)>,
    master: Option<(f32, f32, RoomParams)>,
    loop_range: Option<Option<(u64, u64)>>,
    metro: Option<bool>,
}

pub struct ExportJob {
    pub progress: Arc<AtomicU32>,
    pub result: Arc<Mutex<Option<Result<String, String>>>>,
}

/// State of a note being played live on the fretboard with the mouse.
#[derive(Clone, Copy, Debug)]
pub struct LiveTouch {
    pub course: usize,
    pub fret: f32,
    pub start_y: f32,
    pub bend: f32,
}

pub struct App {
    pub doc: Doc,
    pub ed: EditorState,
    pub audio: AudioSystem,
    pub path: Option<PathBuf>,
    sync: SyncState,
    pub dock: DockTab,
    pub status: Option<(String, Instant)>,
    pub metronome: bool,
    pub export: Option<ExportJob>,
    pub show_help: bool,
    pub show_about: bool,
    pub live: Option<LiveTouch>,
    pub last_title: String,
    pub frame_time: f64,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, project: Project, path: Option<PathBuf>) -> Self {
        theme::apply(&cc.egui_ctx);
        let audio = AudioSystem::start();
        let mut app = Self {
            doc: Doc::new(project),
            ed: EditorState::default(),
            audio,
            path,
            sync: SyncState::default(),
            dock: DockTab::Fretboard,
            status: None,
            metronome: false,
            export: None,
            show_help: false,
            show_about: false,
            live: None,
            last_title: String::new(),
            frame_time: 0.0,
        };
        app.ed.clamp(&app.doc.project);
        let dev = app.audio.device.clone();
        app.set_status(format!("Audio: {dev} @ {:.0} Hz", app.audio.sample_rate));
        app
    }

    pub fn set_status(&mut self, s: impl Into<String>) {
        self.status = Some((s.into(), Instant::now()));
    }

    pub fn current_track(&self) -> Option<&Track> {
        self.doc.project.tracks.get(self.ed.track)
    }

    pub fn samples_per_tick(&self) -> f64 {
        self.audio.sample_rate * self.doc.project.seconds_per_tick()
    }

    pub fn is_playing(&self) -> bool {
        self.audio.handle.shared.playing.load(Ordering::Relaxed)
    }

    pub fn playhead_tick(&self) -> i64 {
        let s = self.audio.handle.shared.playhead.load(Ordering::Relaxed);
        (s as f64 / self.samples_per_tick()) as i64
    }

    fn send(&mut self, c: Command) {
        if !self.audio.handle.send(c) {
            self.set_status("Audio command queue is full");
        }
    }

    // ----- Transport ------------------------------------------------------------------------

    pub fn play_from(&mut self, tick: i64) {
        self.sync_engine();
        let s = (tick.max(0) as f64 * self.samples_per_tick()) as u64;
        self.send(Command::Seek(s));
        self.send(Command::Play);
    }

    pub fn toggle_play(&mut self) {
        if self.is_playing() {
            self.send(Command::Stop);
        } else {
            let start = match self.doc.project.loop_range {
                Some((a, b)) if self.ed.cursor_tick < a || self.ed.cursor_tick >= b => a,
                _ => self.ed.cursor_tick,
            };
            self.play_from(start);
        }
    }

    pub fn stop(&mut self) {
        if self.is_playing() {
            self.send(Command::Stop);
        } else {
            self.ed.cursor_tick = 0;
            self.send(Command::Seek(0));
        }
    }

    pub fn seek_tick(&mut self, tick: i64) {
        let s = (tick.max(0) as f64 * self.samples_per_tick()) as u64;
        self.send(Command::Seek(s));
    }

    pub fn toggle_loop(&mut self) {
        let tpm = self.doc.project.ticks_per_measure();
        let cur = self.doc.project.loop_range;
        let bar = (self.ed.cursor_tick / tpm) * tpm;
        self.doc.edit("loop", |p| {
            p.loop_range = match cur {
                Some(_) => None,
                None => Some((bar, bar + 2 * tpm)),
            }
        });
    }

    // ----- Audition -------------------------------------------------------------------------

    /// Pluck a course live on the current track (used when entering notes and on the fretboard).
    pub fn audition(&mut self, course: usize, fret: f32, art: &Articulation) {
        let Some(track) = self.current_track() else { return };
        let inst = track.instrument.clone();
        let id = track.id;
        let Some(c) = inst.courses.get(course) else { return };
        let harmonic = match art.harmonic {
            Harmonic::Natural => Some(2f32.powf(-fret / 12.0)),
            Harmonic::Artificial(o) => Some(2f32.powf(-(o as f32) / 12.0)),
            _ => None,
        };
        let stopped = if !c.fretted || art.harmonic == Harmonic::Natural {
            if c.fretted {
                inst.capo as f32
            } else {
                0.0
            }
        } else {
            fret + inst.capo as f32
        };
        let strings = inst.course_strings()[course].clone();
        let pluck = Pluck {
            string: 0,
            fret: stopped,
            cents: 0.0,
            velocity: art.velocity,
            position: art.position.unwrap_or(inst.default_position),
            technique: art.technique.unwrap_or(inst.default_technique),
            angle: if art.stroke == Stroke::Rest { 0.32 } else { 0.8 },
            brightness: art.brightness,
            harmonic,
            dead: art.dead,
            palm_mute: art.palm_mute,
        };
        self.sync_engine();
        for &s in &strings {
            self.send(Command::Live { id, ev: StringEvent::Pluck(Pluck { string: s, ..pluck }) });
        }
        if let Some(v) = art.vibrato {
            let style = inst.vibrato_style;
            for &s in &strings {
                self.send(Command::Live {
                    id,
                    ev: StringEvent::Vibrato { string: s, depth_cents: v.depth_cents, rate_hz: v.rate_hz, delay_s: 0.15, style },
                });
            }
        }
    }

    pub fn live_event(&mut self, course: usize, f: impl Fn(u16) -> StringEvent) {
        let Some(track) = self.current_track() else { return };
        let id = track.id;
        let strings = track.instrument.course_strings().get(course).cloned().unwrap_or_default();
        for s in strings {
            self.send(Command::Live { id, ev: f(s) });
        }
    }

    // ----- Engine synchronisation -----------------------------------------------------------

    pub fn sync_engine(&mut self) {
        self.audio.handle.collect_garbage();
        let sr = self.audio.sample_rate;
        if self.sync.sent_rev != self.doc.revision {
            self.sync.sent_rev = self.doc.revision;
            // Instruments: rebuild only those whose definition changed.
            let mut seen = Vec::new();
            let project = self.doc.project.clone();
            for t in &project.tracks {
                seen.push(t.id);
                let h = instrument_hash(&project, t);
                if self.sync.inst_hash.get(&t.id) != Some(&h) {
                    self.sync.inst_hash.insert(t.id, h);
                    let inst = build_instrument(&project, t, sr);
                    self.send(Command::SetTrack { id: t.id, instrument: inst });
                }
            }
            let gone: Vec<u64> = self.sync.inst_hash.keys().filter(|k| !seen.contains(k)).copied().collect();
            for id in gone {
                self.sync.inst_hash.remove(&id);
                self.sync.mix.remove(&id);
                self.send(Command::RemoveTrack(id));
            }
            let song = compile(&project, sr);
            self.send(Command::SetSong(Box::new(song)));
        }
        // Mixer.
        let mut cmds = Vec::new();
        for t in &self.doc.project.tracks {
            let m = (track_gain(&self.doc.project, t), t.pan, t.reverb_send);
            if self.sync.mix.get(&t.id) != Some(&m) {
                self.sync.mix.insert(t.id, m);
                cmds.push(Command::SetMix { id: t.id, gain: m.0, pan: m.1, send: m.2 });
            }
        }
        let p = &self.doc.project;
        let master = (lute_dsp::util::db_to_gain(p.master_db), p.reverb_mix, p.room);
        if self.sync.master != Some(master) {
            self.sync.master = Some(master);
            cmds.push(master_command(p));
        }
        let spt = self.audio.sample_rate * p.seconds_per_tick();
        let lr = p.loop_range.map(|(a, b)| ((a as f64 * spt) as u64, (b as f64 * spt) as u64));
        if self.sync.loop_range != Some(lr) {
            self.sync.loop_range = Some(lr);
            cmds.push(Command::SetLoop(lr));
        }
        if self.sync.metro != Some(self.metronome) {
            self.sync.metro = Some(self.metronome);
            cmds.push(Command::SetMetronome(self.metronome));
        }
        for c in cmds {
            self.send(c);
        }
    }

    // ----- Files ----------------------------------------------------------------------------

    pub fn new_project(&mut self, preset: &str) {
        let mut p = Project::new();
        if let Some(inst) = lute_model::presets::preset(preset) {
            p.add_track(inst);
        }
        self.load_project(p, None);
    }

    pub fn load_project(&mut self, p: Project, path: Option<PathBuf>) {
        self.send(Command::Stop);
        self.doc.replace(p);
        self.path = path;
        self.ed = EditorState::default();
        self.ed.clamp(&self.doc.project);
    }

    pub fn open_dialog(&mut self) {
        let file = rfd::FileDialog::new().add_filter("LuteStudio project", &["lute", "json"]).pick_file();
        if let Some(path) = file {
            self.open_path(path);
        }
    }

    pub fn open_path(&mut self, path: PathBuf) {
        match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|s| Project::from_json(&s).map_err(|e| e.to_string())) {
            Ok(p) => {
                let name = path.display().to_string();
                self.load_project(p, Some(path));
                self.set_status(format!("Opened {name}"));
            }
            Err(e) => self.set_status(format!("Could not open project: {e}")),
        }
    }

    pub fn save(&mut self, save_as: bool) {
        let path = if save_as || self.path.is_none() {
            let name = format!("{}.lute", sanitize(&self.doc.project.title));
            rfd::FileDialog::new().add_filter("LuteStudio project", &["lute"]).set_file_name(name).save_file()
        } else {
            self.path.clone()
        };
        let Some(path) = path else { return };
        match self.doc.project.to_json().map_err(|e| e.to_string()).and_then(|s| std::fs::write(&path, s).map_err(|e| e.to_string())) {
            Ok(()) => {
                self.doc.dirty = false;
                self.set_status(format!("Saved {}", path.display()));
                self.path = Some(path);
            }
            Err(e) => self.set_status(format!("Save failed: {e}")),
        }
    }

    pub fn export_wav(&mut self) {
        if self.export.is_some() {
            return;
        }
        let name = format!("{}.wav", sanitize(&self.doc.project.title));
        let Some(path) = rfd::FileDialog::new().add_filter("WAV audio", &["wav"]).set_file_name(name).save_file() else { return };
        self.export_wav_to(path);
    }

    pub fn export_wav_to(&mut self, path: PathBuf) {
        let project = self.doc.project.clone();
        let progress = Arc::new(AtomicU32::new(0));
        let result = Arc::new(Mutex::new(None));
        let (p2, r2) = (progress.clone(), result.clone());
        std::thread::spawn(move || {
            let sr = 48000.0;
            let (l, r) = lute_engine::render_project(&project, sr, 3.0, |x| p2.store(x.to_bits(), Ordering::Relaxed));
            let res =
                lute_engine::write_wav(&path, &l, &r, sr as u32).map(|_| format!("Exported {}", path.display())).map_err(|e| e.to_string());
            *r2.lock().unwrap() = Some(res);
        });
        self.export = Some(ExportJob { progress, result });
        self.set_status("Rendering…");
    }

    pub fn export_tab(&mut self) {
        let Some(track) = self.current_track() else { return };
        let text = lute_model::tabtext::export_track(&self.doc.project, track, 4);
        let name = format!("{}.txt", sanitize(&self.doc.project.title));
        if let Some(path) = rfd::FileDialog::new().add_filter("Text tablature", &["txt"]).set_file_name(name).save_file() {
            match std::fs::write(&path, text) {
                Ok(()) => self.set_status(format!("Exported tablature to {}", path.display())),
                Err(e) => self.set_status(format!("Export failed: {e}")),
            }
        }
    }

    pub fn add_track(&mut self, preset: &str) {
        if let Some(inst) = lute_model::presets::preset(preset) {
            let idx = self.doc.edit("add track", |p| p.add_track(inst));
            self.ed.track = idx;
            self.ed.cursor_course = 0;
            self.ed.selection.clear();
        }
    }

    pub fn remove_track(&mut self, idx: usize) {
        if idx < self.doc.project.tracks.len() {
            self.doc.edit("remove track", |p| {
                p.tracks.remove(idx);
            });
            self.ed.selection.clear();
            self.ed.clamp(&self.doc.project);
        }
    }

    // ----- Keyboard -------------------------------------------------------------------------

    fn handle_keys(&mut self, ctx: &egui::Context) {
        // Global commands work even while a text field has focus.
        let cmd = |ctx: &egui::Context, m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_key(m, k));
        if cmd(ctx, Modifiers::COMMAND, Key::S) {
            self.save(false);
        }
        if cmd(ctx, Modifiers::COMMAND | Modifiers::SHIFT, Key::S) {
            self.save(true);
        }
        if cmd(ctx, Modifiers::COMMAND, Key::O) {
            self.open_dialog();
        }
        if cmd(ctx, Modifiers::COMMAND, Key::E) {
            self.export_wav();
        }
        if cmd(ctx, Modifiers::NONE, Key::F1) {
            self.show_help = !self.show_help;
        }
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        if cmd(ctx, Modifiers::COMMAND | Modifiers::SHIFT, Key::Z) || cmd(ctx, Modifiers::COMMAND, Key::Y) {
            self.doc.redo();
        }
        if cmd(ctx, Modifiers::COMMAND, Key::Z) {
            self.doc.undo();
            self.ed.clamp(&self.doc.project);
        }
        if cmd(ctx, Modifiers::COMMAND, Key::A) {
            if let Some(t) = self.current_track() {
                self.ed.selection = t.notes.iter().map(|n| n.id).collect();
            }
        }
        if cmd(ctx, Modifiers::COMMAND, Key::C) {
            let n = editor::copy_selection(&self.doc.project, &mut self.ed);
            self.set_status(format!("Copied {n} notes"));
        }
        if cmd(ctx, Modifiers::COMMAND, Key::X) {
            editor::copy_selection(&self.doc.project, &mut self.ed);
            editor::delete_targets(&mut self.doc, &mut self.ed);
        }
        if cmd(ctx, Modifiers::COMMAND, Key::V) {
            editor::paste(&mut self.doc, &mut self.ed);
        }
        if self.doc.project.tracks.is_empty() {
            if cmd(ctx, Modifiers::NONE, Key::Space) {
                self.toggle_play();
            }
            return;
        }
        let tpm = self.doc.project.ticks_per_measure();
        let step = self.ed.entry_duration();
        let courses = self.current_track().map(|t| t.instrument.course_count()).unwrap_or(1);
        let move_cursor = |app: &mut App, dt: i64, dc: i32, extend: bool| {
            app.ed.cursor_tick = (app.ed.cursor_tick + dt).max(0);
            app.ed.cursor_course = (app.ed.cursor_course as i32 + dc).clamp(0, courses as i32 - 1) as usize;
            app.ed.digit = None;
            if !extend {
                app.ed.selection.clear();
            }
            if let Some(id) = editor::note_at_cursor(&app.doc.project, &app.ed) {
                if extend {
                    app.ed.selection.insert(id);
                }
            }
        };
        if cmd(ctx, Modifiers::NONE, Key::Space) {
            self.toggle_play();
        }
        if cmd(ctx, Modifiers::NONE, Key::Home) {
            self.ed.cursor_tick = 0;
            self.ed.scroll_x = 0.0;
            self.seek_tick(0);
        }
        if cmd(ctx, Modifiers::NONE, Key::End) {
            self.ed.cursor_tick = self.doc.project.end_tick();
        }
        if cmd(ctx, Modifiers::COMMAND, Key::ArrowLeft) {
            let t = ((self.ed.cursor_tick - 1).max(0) / tpm) * tpm;
            move_cursor(self, t - self.ed.cursor_tick, 0, false);
        }
        if cmd(ctx, Modifiers::COMMAND, Key::ArrowRight) {
            let t = (self.ed.cursor_tick / tpm + 1) * tpm;
            move_cursor(self, t - self.ed.cursor_tick, 0, false);
        }
        if cmd(ctx, Modifiers::COMMAND, Key::ArrowUp) {
            self.transpose(1);
        }
        if cmd(ctx, Modifiers::COMMAND, Key::ArrowDown) {
            self.transpose(-1);
        }
        if cmd(ctx, Modifiers::ALT, Key::ArrowUp) {
            editor::refinger(&mut self.doc, &mut self.ed, -1);
        }
        if cmd(ctx, Modifiers::ALT, Key::ArrowDown) {
            editor::refinger(&mut self.doc, &mut self.ed, 1);
        }
        if cmd(ctx, Modifiers::SHIFT, Key::ArrowUp) {
            editor::modify_targets(&mut self.doc, &self.ed, "velocity", |n| n.art.velocity = (n.art.velocity + 0.05).min(1.0));
        }
        if cmd(ctx, Modifiers::SHIFT, Key::ArrowDown) {
            editor::modify_targets(&mut self.doc, &self.ed, "velocity", |n| n.art.velocity = (n.art.velocity - 0.05).max(0.02));
        }
        if cmd(ctx, Modifiers::SHIFT, Key::ArrowLeft) {
            move_cursor(self, -step, 0, true);
        }
        if cmd(ctx, Modifiers::SHIFT, Key::ArrowRight) {
            move_cursor(self, step, 0, true);
        }
        if cmd(ctx, Modifiers::NONE, Key::ArrowLeft) {
            move_cursor(self, -step, 0, false);
        }
        if cmd(ctx, Modifiers::NONE, Key::ArrowRight) {
            move_cursor(self, step, 0, false);
        }
        if cmd(ctx, Modifiers::NONE, Key::ArrowUp) {
            move_cursor(self, 0, -1, false);
        }
        if cmd(ctx, Modifiers::NONE, Key::ArrowDown) {
            move_cursor(self, 0, 1, false);
        }
        if cmd(ctx, Modifiers::NONE, Key::Delete) || cmd(ctx, Modifiers::NONE, Key::Backspace) {
            editor::delete_targets(&mut self.doc, &mut self.ed);
        }
        if cmd(ctx, Modifiers::NONE, Key::Escape) {
            self.ed.selection.clear();
            self.ed.digit = None;
        }
        if cmd(ctx, Modifiers::COMMAND, Key::I) {
            editor::shift_measures(&mut self.doc, &self.ed, 1);
        }
        if cmd(ctx, Modifiers::COMMAND | Modifiers::SHIFT, Key::I) {
            editor::shift_measures(&mut self.doc, &self.ed, -1);
        }
        // Text keys: digits and articulation letters.
        let events = ctx.input(|i| i.events.clone());
        for ev in events {
            if let egui::Event::Text(t) = ev {
                for ch in t.chars() {
                    self.handle_char(ch);
                }
            }
        }
    }

    fn transpose(&mut self, semis: i32) {
        let max = self.current_track().map(|t| t.instrument.frets as i32).unwrap_or(24);
        editor::modify_targets(&mut self.doc, &self.ed, "transpose", |n| n.fret = (n.fret as i32 + semis).clamp(0, max.max(36)) as u8);
    }

    fn handle_char(&mut self, ch: char) {
        use editor::modify_targets as m;
        let now = Instant::now();
        if let Some(d) = ch.to_digit(10) {
            let d = d as u8;
            let mut value = d;
            if let Some((prev, t, tick, course)) = self.ed.digit {
                if now.duration_since(t) < Duration::from_millis(800) && tick == self.ed.cursor_tick && course == self.ed.cursor_course {
                    let combined = prev as u32 * 10 + d as u32;
                    if combined <= 36 {
                        value = combined as u8;
                    }
                }
            }
            self.ed.digit = Some((value, now, self.ed.cursor_tick, self.ed.cursor_course));
            if let Some(id) = editor::enter_fret(&mut self.doc, &mut self.ed, value, "enter") {
                if self.ed.audition {
                    if let Some(n) = self.current_track().and_then(|t| t.note(id)).cloned() {
                        self.audition(n.course as usize, n.fret as f32, &n.art);
                    }
                }
            }
            return;
        }
        let ed = &self.ed;
        let doc = &mut self.doc;
        match ch {
            '+' | '=' => {
                self.ed.grid = (self.ed.grid / 2).max(PPQ / 8);
            }
            '-' | '_' => {
                self.ed.grid = (self.ed.grid * 2).min(PPQ * 4);
            }
            '.' => {
                self.ed.dotted = !self.ed.dotted;
            }
            '/' => {
                self.ed.triplet = !self.ed.triplet;
            }
            'h' | 'H' => {
                m(doc, ed, "slur", |n| n.art.legato = if n.art.legato == Legato::Slur { Legato::None } else { Legato::Slur });
            }
            's' | 'S' => {
                m(doc, ed, "slide", |n| n.art.legato = if n.art.legato == Legato::Slide { Legato::None } else { Legato::Slide });
            }
            'v' | 'V' => {
                m(doc, ed, "vibrato", |n| n.art.vibrato = if n.art.vibrato.is_some() { None } else { Some(Vibrato::default()) });
            }
            'b' | 'B' => {
                m(doc, ed, "bend", |n| n.art.bend = editor::next_bend(&n.art.bend));
            }
            'm' | 'M' => {
                m(doc, ed, "pm", |n| n.art.palm_mute = if n.art.palm_mute > 0.0 { 0.0 } else { 0.5 });
            }
            'x' | 'X' => {
                m(doc, ed, "dead", |n| n.art.dead = !n.art.dead);
            }
            'n' => {
                m(doc, ed, "harm", |n| {
                    n.art.harmonic = if n.art.harmonic == Harmonic::Natural { Harmonic::None } else { Harmonic::Natural }
                });
            }
            'N' => {
                m(doc, ed, "harm", |n| {
                    n.art.harmonic =
                        if matches!(n.art.harmonic, Harmonic::Artificial(_)) { Harmonic::None } else { Harmonic::Artificial(12) }
                });
            }
            'l' | 'L' => {
                m(doc, ed, "ring", |n| n.art.let_ring = !n.art.let_ring);
            }
            'a' | 'A' => {
                m(doc, ed, "accent", |n| n.art.accent = !n.art.accent);
            }
            'k' | 'K' => {
                m(doc, ed, "staccato", |n| n.art.staccato = !n.art.staccato);
            }
            'r' | 'R' => {
                m(doc, ed, "rest", |n| n.art.stroke = if n.art.stroke == Stroke::Rest { Stroke::Free } else { Stroke::Rest });
            }
            'd' | 'D' => {
                m(doc, ed, "strum", |n| n.art.strum = if n.art.strum == Strum::Down { Strum::None } else { Strum::Down });
            }
            'u' | 'U' => {
                m(doc, ed, "strum", |n| n.art.strum = if n.art.strum == Strum::Up { Strum::None } else { Strum::Up });
            }
            't' | 'T' => {
                m(doc, ed, "tie", |n| n.art.tie = !n.art.tie);
            }
            'y' | 'Y' => {
                m(doc, ed, "tremolo", |n| {
                    n.art.tremolo = match n.art.tremolo {
                        0 => 4,
                        4 => 8,
                        _ => 0,
                    }
                });
            }
            'f' | 'F' => {
                use lute_dsp::Technique::*;
                m(doc, ed, "tech", |n| {
                    n.art.technique = match n.art.technique {
                        None => Some(Flesh),
                        Some(Flesh) => Some(Nail),
                        Some(Nail) => Some(Pick),
                        Some(Pick) => Some(Thumb),
                        Some(Thumb) => Some(Rasgueado),
                        Some(Rasgueado) => None,
                    }
                });
            }
            'g' | 'G' => {
                let t = self.ed.track;
                let tick = self.ed.cursor_tick;
                self.doc.edit("knock", |p| {
                    let id = p.alloc_id();
                    let tr = &mut p.tracks[t];
                    if let Some(i) = tr.knocks.iter().position(|k| k.tick == tick) {
                        tr.knocks.remove(i);
                    } else {
                        tr.knocks.push(Knock { id, tick, strength: 0.7 });
                    }
                });
            }
            _ => {}
        }
    }

    fn poll_export(&mut self) {
        let done = self.export.as_ref().and_then(|j| j.result.lock().unwrap().take());
        if let Some(res) = done {
            self.export = None;
            match res {
                Ok(s) => self.set_status(s),
                Err(e) => self.set_status(format!("Export failed: {e}")),
            }
        }
    }
}

fn instrument_hash(p: &Project, t: &Track) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    serde_json::to_string(&t.instrument).unwrap_or_default().hash(&mut h);
    p.a4.to_bits().hash(&mut h);
    (p.quality as u8).hash(&mut h);
    h.finish()
}

pub fn sanitize(s: &str) -> String {
    let s: String = s.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '_' }).collect();
    let s = s.trim().to_string();
    if s.is_empty() {
        "untitled".into()
    } else {
        s
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.frame_time = ctx.input(|i| i.time);
        self.handle_keys(&ctx);
        self.poll_export();
        self.ed.clamp(&self.doc.project);

        let title = format!("{}{} — LuteStudio", if self.doc.dirty { "• " } else { "" }, self.doc.project.title);
        if title != self.last_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.last_title = title;
        }

        egui::Panel::top("menu")
            .frame(egui::Frame::new().fill(theme::BG0).inner_margin(egui::Margin::symmetric(8, 3)))
            .show(ui, |ui| ui::toolbar::menu_bar(self, ui));
        egui::Panel::top("transport")
            .frame(
                egui::Frame::new()
                    .fill(theme::BG1)
                    .inner_margin(egui::Margin::symmetric(10, 6))
                    .stroke(egui::Stroke::new(1.0, theme::LINE)),
            )
            .show(ui, |ui| ui::toolbar::transport(self, ui));
        egui::Panel::bottom("status")
            .exact_size(24.0)
            .frame(egui::Frame::new().fill(theme::BG0).inner_margin(egui::Margin::symmetric(10, 3)))
            .show(ui, |ui| ui::toolbar::status_bar(self, ui));
        let max_dock = (ui.available_height() * 0.62).max(200.0);
        egui::Panel::bottom("dock")
            .resizable(true)
            .default_size(300.0f32.min(max_dock))
            .min_size(160.0)
            .max_size(max_dock)
            .frame(
                egui::Frame::new()
                    .fill(theme::BG1)
                    .inner_margin(egui::Margin::symmetric(10, 6))
                    .stroke(egui::Stroke::new(1.0, theme::LINE)),
            )
            .show(ui, |ui| ui::dock(self, ui));
        egui::Panel::right("inspector")
            .resizable(true)
            .default_size(300.0)
            .min_size(250.0)
            .frame(
                egui::Frame::new()
                    .fill(theme::BG1)
                    .inner_margin(egui::Margin::symmetric(10, 8))
                    .stroke(egui::Stroke::new(1.0, theme::LINE)),
            )
            .show(ui, |ui| ui::inspector::show(self, ui));
        egui::CentralPanel::no_frame().show(ui, |ui| ui::tabview::show(self, ui));

        ui::dialogs(self, &ctx);
        self.sync_engine();

        let ringing = self
            .current_track()
            .and_then(|t| self.audio.handle.shared.track(t.id))
            .map(|m| m.level.iter().any(|l| f32::from_bits(l.load(Ordering::Relaxed)) > 1e-6))
            .unwrap_or(false);
        if self.is_playing() || ringing || self.export.is_some() || self.live.is_some() {
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.audio.handle.send(Command::Stop);
    }
}
