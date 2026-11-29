//! Document state, undo history and tablature editing operations.

use lute_model::score::*;
use lute_model::InstrumentDef;
use std::collections::BTreeSet;
use std::time::{Duration, Instant};

/// The project plus its undo history and a revision counter the engine sync watches.
pub struct Doc {
    pub project: Project,
    undo: Vec<Project>,
    redo: Vec<Project>,
    last_key: Option<(String, Instant)>,
    pub revision: u64,
    pub dirty: bool,
}

impl Doc {
    pub fn new(project: Project) -> Self {
        Self { project, undo: Vec::new(), redo: Vec::new(), last_key: None, revision: 1, dirty: false }
    }

    pub fn replace(&mut self, project: Project) {
        self.project = project;
        self.undo.clear();
        self.redo.clear();
        self.last_key = None;
        self.revision += 1;
        self.dirty = false;
    }

    /// Record an undo point. Consecutive edits with the same `key` within a short time window
    /// (e.g. dragging a slider) collapse into one step.
    pub fn checkpoint(&mut self, key: &str) {
        let now = Instant::now();
        if let Some((k, t)) = &self.last_key {
            if k == key && now.duration_since(*t) < Duration::from_millis(900) {
                self.last_key = Some((k.clone(), now));
                return;
            }
        }
        self.undo.push(self.project.clone());
        if self.undo.len() > 300 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.last_key = Some((key.to_string(), now));
    }

    /// Mark the project as changed (bumps the engine revision).
    pub fn touch(&mut self) {
        self.revision += 1;
        self.dirty = true;
    }

    pub fn edit<R>(&mut self, key: &str, f: impl FnOnce(&mut Project) -> R) -> R {
        self.checkpoint(key);
        let r = f(&mut self.project);
        self.touch();
        r
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        if let Some(p) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.project, p));
            self.last_key = None;
            self.touch();
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(p) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.project, p));
            self.last_key = None;
            self.touch();
            true
        } else {
            false
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lane {
    Velocity,
    Position,
    Tone,
}

impl Lane {
    pub const ALL: [Lane; 3] = [Lane::Velocity, Lane::Position, Lane::Tone];
    pub fn label(self) -> &'static str {
        match self {
            Lane::Velocity => "Dynamics",
            Lane::Position => "Pluck point",
            Lane::Tone => "Tone",
        }
    }
}

pub struct EditorState {
    pub track: usize,
    pub cursor_tick: i64,
    pub cursor_course: usize,
    /// Base entry duration in ticks.
    pub grid: i64,
    pub dotted: bool,
    pub triplet: bool,
    pub selection: BTreeSet<NoteId>,
    /// Pixels per quarter note.
    pub zoom: f32,
    pub scroll_x: f32,
    pub scroll_y: f32,
    pub last_cursor_tick: i64,
    pub digit: Option<(u8, Instant, i64, usize)>,
    pub clipboard: Vec<Note>,
    /// Articulation used for newly entered notes.
    pub template: Articulation,
    pub lanes: [bool; 3],
    pub follow: bool,
    pub audition: bool,
    pub write_from_fretboard: bool,
}

impl Default for EditorState {
    fn default() -> Self {
        Self {
            track: 0,
            cursor_tick: 0,
            cursor_course: 0,
            grid: PPQ / 2,
            dotted: false,
            triplet: false,
            selection: BTreeSet::new(),
            zoom: 72.0,
            scroll_x: 0.0,
            scroll_y: 0.0,
            last_cursor_tick: 0,
            digit: None,
            clipboard: Vec::new(),
            template: Articulation::default(),
            lanes: [true, false, false],
            follow: true,
            audition: true,
            write_from_fretboard: true,
        }
    }
}

impl EditorState {
    pub fn entry_duration(&self) -> i64 {
        let mut d = self.grid;
        if self.dotted {
            d = d * 3 / 2;
        }
        if self.triplet {
            d = d * 2 / 3;
        }
        d.max(1)
    }

    pub fn clamp(&mut self, project: &Project) {
        if project.tracks.is_empty() {
            self.track = 0;
            return;
        }
        self.track = self.track.min(project.tracks.len() - 1);
        let courses = project.tracks[self.track].instrument.course_count();
        self.cursor_course = self.cursor_course.min(courses.saturating_sub(1));
        self.cursor_tick = self.cursor_tick.max(0);
    }
}

/// Notes affected by an articulation command: the selection, or the note under the cursor.
pub fn targets(project: &Project, ed: &EditorState) -> Vec<NoteId> {
    let Some(track) = project.tracks.get(ed.track) else { return vec![] };
    if !ed.selection.is_empty() {
        return track.notes.iter().filter(|n| ed.selection.contains(&n.id)).map(|n| n.id).collect();
    }
    note_at_cursor(project, ed).into_iter().collect()
}

pub fn note_at_cursor(project: &Project, ed: &EditorState) -> Option<NoteId> {
    let track = project.tracks.get(ed.track)?;
    track
        .notes
        .iter()
        .find(|n| n.course as usize == ed.cursor_course && n.tick == ed.cursor_tick)
        .or_else(|| {
            track.notes.iter().find(|n| n.course as usize == ed.cursor_course && n.tick <= ed.cursor_tick && n.end() > ed.cursor_tick)
        })
        .map(|n| n.id)
}

/// Apply `f` to every target note (one undo step).
pub fn modify_targets(doc: &mut Doc, ed: &EditorState, key: &str, f: impl Fn(&mut Note)) -> usize {
    let ids = targets(&doc.project, ed);
    if ids.is_empty() {
        return 0;
    }
    let t = ed.track;
    doc.edit(key, |p| {
        for n in p.tracks[t].notes.iter_mut() {
            if ids.contains(&n.id) {
                f(n);
            }
        }
    });
    ids.len()
}

/// Write a fret at the cursor: replaces the fret of an existing note there or creates a new one.
pub fn enter_fret(doc: &mut Doc, ed: &mut EditorState, fret: u8, key: &str) -> Option<NoteId> {
    let t = ed.track;
    let track = doc.project.tracks.get(t)?;
    let inst = &track.instrument;
    let course = ed.cursor_course;
    let c = inst.courses.get(course)?;
    let max = if inst.fretless { 36 } else { inst.frets };
    let fret = if c.fretted { fret.min(max) } else { 0 };
    let existing = track.notes.iter().find(|n| n.course as usize == course && n.tick == ed.cursor_tick).map(|n| n.id);
    let tick = ed.cursor_tick;
    let dur = ed.entry_duration();
    let template = ed.template.clone();
    let id = doc.edit(key, |p| {
        let tr = &mut p.tracks[t];
        if let Some(id) = existing {
            if let Some(n) = tr.note_mut(id) {
                n.fret = fret;
            }
            id
        } else {
            let id = p.next_id;
            p.next_id += 1;
            p.tracks[t].notes.push(Note { id, tick, dur, course: course as u8, fret, cents: 0.0, art: template });
            p.tracks[t].sort();
            id
        }
    });
    ed.selection.clear();
    ed.selection.insert(id);
    Some(id)
}

pub fn delete_targets(doc: &mut Doc, ed: &mut EditorState) -> usize {
    let ids = targets(&doc.project, ed);
    if ids.is_empty() {
        return 0;
    }
    let t = ed.track;
    doc.edit("delete", |p| p.tracks[t].notes.retain(|n| !ids.contains(&n.id)));
    ed.selection.clear();
    ids.len()
}

pub fn copy_selection(project: &Project, ed: &mut EditorState) -> usize {
    let Some(track) = project.tracks.get(ed.track) else { return 0 };
    let mut notes: Vec<Note> = track.notes.iter().filter(|n| ed.selection.contains(&n.id)).cloned().collect();
    if notes.is_empty() {
        return 0;
    }
    let t0 = notes.iter().map(|n| n.tick).min().unwrap_or(0);
    for n in notes.iter_mut() {
        n.tick -= t0;
    }
    let count = notes.len();
    ed.clipboard = notes;
    count
}

pub fn paste(doc: &mut Doc, ed: &mut EditorState) -> usize {
    if ed.clipboard.is_empty() || doc.project.tracks.is_empty() {
        return 0;
    }
    let t = ed.track;
    let at = ed.cursor_tick;
    let clip = ed.clipboard.clone();
    let courses = doc.project.tracks[t].instrument.course_count();
    let ids = doc.edit("paste", |p| {
        let mut ids = Vec::new();
        for n in clip {
            if n.course as usize >= courses {
                continue;
            }
            let id = p.alloc_id();
            let tick = n.tick + at;
            p.tracks[t].notes.retain(|m| !(m.course == n.course && m.tick == tick));
            p.tracks[t].notes.push(Note { id, tick, ..n });
            ids.push(id);
        }
        p.tracks[t].sort();
        ids
    });
    let len = ed.clipboard.iter().map(|n| n.end()).max().unwrap_or(0);
    ed.selection = ids.iter().copied().collect();
    ed.cursor_tick = at + len;
    ids.len()
}

/// Move target notes to a neighbouring course while keeping their pitch (re-fingering).
pub fn refinger(doc: &mut Doc, ed: &mut EditorState, dir: i32) -> usize {
    let ids = targets(&doc.project, ed);
    let t = ed.track;
    let Some(track) = doc.project.tracks.get(t) else { return 0 };
    let inst: InstrumentDef = track.instrument.clone();
    let mut changes = Vec::new();
    for n in track.notes.iter().filter(|n| ids.contains(&n.id)) {
        let pitch = inst.note_pitch(n.course as usize, n.fret as f32, 0.0);
        let target = n.course as i32 + dir;
        if target < 0 || target as usize >= inst.course_count() {
            continue;
        }
        if let Some(&(c, f)) = inst.positions_for_pitch(pitch.round()).iter().find(|(c, _)| *c == target as usize) {
            let occupied = track.notes.iter().any(|m| m.id != n.id && m.course as usize == c && m.tick == n.tick);
            if !occupied {
                changes.push((n.id, c as u8, f));
            }
        }
    }
    if changes.is_empty() {
        return 0;
    }
    doc.edit("refinger", |p| {
        for (id, c, f) in &changes {
            if let Some(n) = p.tracks[t].note_mut(*id) {
                n.course = *c;
                n.fret = *f;
            }
        }
    });
    if let Some(&(_, c, _)) = changes.first() {
        ed.cursor_course = c as usize;
    }
    changes.len()
}

/// Insert (positive) or delete (negative) whole measures at the cursor's measure.
pub fn shift_measures(doc: &mut Doc, ed: &EditorState, count: i64) {
    let tpm = doc.project.ticks_per_measure();
    let at = (ed.cursor_tick / tpm) * tpm;
    let t = ed.track;
    let _ = t;
    doc.edit("measures", |p| {
        for tr in p.tracks.iter_mut() {
            if count < 0 {
                let end = at + (-count) * tpm;
                tr.notes.retain(|n| n.tick < at || n.tick >= end);
                tr.knocks.retain(|k| k.tick < at || k.tick >= end);
            }
            for n in tr.notes.iter_mut().filter(|n| n.tick >= at) {
                n.tick += count * tpm;
            }
            for k in tr.knocks.iter_mut().filter(|k| k.tick >= at) {
                k.tick += count * tpm;
            }
        }
    });
}

/// Cycle a bend through the presets: none -> ½ -> full -> bend&release -> none.
pub fn next_bend(current: &Option<Vec<(f32, f32)>>) -> Option<Vec<(f32, f32)>> {
    let order = [BendPreset::Half, BendPreset::Full, BendPreset::BendRelease];
    match current {
        None => Some(order[0].points()),
        Some(pts) => {
            let idx = order.iter().position(|b| b.points() == *pts);
            match idx {
                Some(i) if i + 1 < order.len() => Some(order[i + 1].points()),
                _ => None,
            }
        }
    }
}

/// Short label for a bend curve (½, full, ...).
pub fn bend_label(points: &[(f32, f32)]) -> String {
    let max = points.iter().map(|p| p.1).fold(0.0f32, f32::max);
    let releases = points.last().map(|p| p.1 < max * 0.5).unwrap_or(false);
    let amount = match (max * 2.0).round() as i32 {
        1 => "¼".to_string(),
        2 => "½".to_string(),
        4 => "full".to_string(),
        6 => "1½".to_string(),
        8 => "2".to_string(),
        x => format!("{:.1}", x as f32 / 4.0),
    };
    if releases {
        format!("{amount}↓")
    } else {
        amount
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc() -> (Doc, EditorState) {
        let mut p = Project::new();
        p.add_track(lute_model::presets::classical());
        (Doc::new(p), EditorState::default())
    }

    #[test]
    fn enter_undo_redo() {
        let (mut d, mut ed) = doc();
        ed.cursor_course = 1;
        enter_fret(&mut d, &mut ed, 3, "a");
        assert_eq!(d.project.tracks[0].notes.len(), 1);
        enter_fret(&mut d, &mut ed, 5, "b");
        assert_eq!(d.project.tracks[0].notes[0].fret, 5);
        assert!(d.undo());
        assert_eq!(d.project.tracks[0].notes[0].fret, 3);
        assert!(d.undo());
        assert!(d.project.tracks[0].notes.is_empty());
        assert!(d.redo());
        assert_eq!(d.project.tracks[0].notes.len(), 1);
    }

    #[test]
    fn refinger_keeps_pitch() {
        let (mut d, mut ed) = doc();
        ed.cursor_course = 0; // high E
        enter_fret(&mut d, &mut ed, 5, "a"); // A4
        let before = d.project.tracks[0].instrument.note_pitch(0, 5.0, 0.0);
        assert_eq!(refinger(&mut d, &mut ed, 1), 1);
        let n = &d.project.tracks[0].notes[0];
        assert_eq!(n.course, 1);
        let after = d.project.tracks[0].instrument.note_pitch(1, n.fret as f32, 0.0);
        assert_eq!(before, after);
    }

    #[test]
    fn copy_paste_and_measures() {
        let (mut d, mut ed) = doc();
        enter_fret(&mut d, &mut ed, 1, "a");
        copy_selection(&d.project, &mut ed);
        ed.cursor_tick = PPQ * 4;
        assert_eq!(paste(&mut d, &mut ed), 1);
        assert_eq!(d.project.tracks[0].notes.len(), 2);
        ed.cursor_tick = 0;
        shift_measures(&mut d, &ed, 1);
        assert!(d.project.tracks[0].notes.iter().all(|n| n.tick >= PPQ * 4));
        shift_measures(&mut d, &ed, -1);
        assert_eq!(d.project.tracks[0].notes.iter().map(|n| n.tick).min(), Some(0));
    }
}
