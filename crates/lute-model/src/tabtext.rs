//! Plain-text (ASCII) tablature export.

use crate::score::*;

/// Render a track as ASCII tablature, one system of `measures_per_line` measures at a time.
pub fn export_track(project: &Project, track: &Track, measures_per_line: usize) -> String {
    let tpm = project.ticks_per_measure();
    let step = PPQ / 4; // 16th-note grid
    let steps_per_measure = (tpm / step).max(1) as usize;
    let measures = project.measure_count(1) as usize;
    let courses = track.instrument.course_count();
    let mut out = String::new();
    out.push_str(&format!("{} — {}\n", project.title, track.name));
    out.push_str(&format!(
        "{} · tempo {:.0} · {}/{} · A={:.0}\n\n",
        track.instrument.name, project.tempo_bpm, project.time_sig.0, project.time_sig.1, project.a4
    ));

    let names: Vec<String> = track
        .instrument
        .courses
        .iter()
        .map(|c| {
            let n = crate::pitch::pitch_name(c.pitch()).replace('♯', "#").replace('♭', "b");
            n.trim_end_matches(|ch: char| ch.is_ascii_digit() || ch == '-').to_string()
        })
        .collect();
    let name_w = names.iter().map(|n| n.chars().count()).max().unwrap_or(1);

    let mut m0 = 0;
    while m0 < measures {
        let m1 = (m0 + measures_per_line).min(measures);
        let mut lines: Vec<String> = names.iter().map(|n| format!("{:>w$}|", n, w = name_w)).collect();
        for m in m0..m1 {
            for s in 0..steps_per_measure {
                let tick = m as i64 * tpm + s as i64 * step;
                let cells: Vec<String> = (0..courses)
                    .map(|c| {
                        track
                            .notes
                            .iter()
                            .find(|n| n.course as usize == c && n.tick >= tick && n.tick < tick + step)
                            .map(cell)
                            .unwrap_or_default()
                    })
                    .collect();
                let w = cells.iter().map(|c| c.chars().count()).max().unwrap_or(0).max(1) + 1;
                for (line, cell) in lines.iter_mut().zip(cells.iter()) {
                    let pad = w - cell.chars().count();
                    line.push_str(cell);
                    line.push_str(&"-".repeat(pad));
                }
            }
            for l in lines.iter_mut() {
                l.push('|');
            }
        }
        for l in lines {
            out.push_str(&l);
            out.push('\n');
        }
        out.push('\n');
        m0 = m1;
    }
    out.push_str("h/p hammer/pull · / \\ slide · b bend · ~ vibrato · <n> harmonic · x dead · PM palm mute\n");
    out
}

fn cell(n: &Note) -> String {
    let a = &n.art;
    let mut s = String::new();
    match a.legato {
        Legato::Slur => s.push('h'),
        Legato::Slide => s.push('/'),
        Legato::None => {}
    }
    if a.dead {
        s.push('x');
    } else {
        match a.harmonic {
            Harmonic::Natural => s.push_str(&format!("<{}>", n.fret)),
            Harmonic::Artificial(o) => s.push_str(&format!("{}({})", n.fret, n.fret as i32 + o as i32)),
            _ => s.push_str(&n.fret.to_string()),
        }
    }
    if a.bend.is_some() {
        s.push('b');
    }
    if a.vibrato.is_some() {
        s.push('~');
    }
    if a.palm_mute > 0.0 {
        s.push('m');
    }
    match a.slide_out {
        SlideOut::Down => s.push('\\'),
        SlideOut::Up => s.push('/'),
        SlideOut::None => {}
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exports_demo() {
        let p = crate::demo::etude();
        let s = export_track(&p, &p.tracks[0], 4);
        assert!(s.contains("<12>"));
        assert!(s.lines().count() > 10);
    }
}
