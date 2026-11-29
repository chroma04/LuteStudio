//! LuteStudio — a physically modelled guitar & lute with a tablature-based DAW.
//!
//! Usage:
//!   lutestudio [project.lute]                 open the editor
//!   lutestudio render <project.lute|demo:N> <out.wav> [--sr 48000]
//!   lutestudio bench                          measure real-time performance

mod app;
mod audio;
mod editor;
mod theme;
mod ui;

use lute_model::Project;
use std::path::PathBuf;

fn load(arg: &str) -> Result<Project, String> {
    if let Some(n) = arg.strip_prefix("demo:") {
        let i: usize = n.parse().map_err(|_| format!("bad demo number {n}"))?;
        let d = lute_model::demo::DEMOS.get(i.saturating_sub(1)).ok_or("no such demo")?;
        return Ok((d.build)());
    }
    let s = std::fs::read_to_string(arg).map_err(|e| format!("{arg}: {e}"))?;
    Project::from_json(&s).map_err(|e| format!("{arg}: {e}"))
}

fn render_cli(args: &[String]) -> Result<(), String> {
    let input = args.first().ok_or("usage: lutestudio render <project.lute|demo:N> <out.wav> [--sr 48000]")?;
    let out = args.get(1).ok_or("missing output path")?;
    let mut sr = 48000.0;
    if let Some(i) = args.iter().position(|a| a == "--sr") {
        sr = args.get(i + 1).and_then(|s| s.parse().ok()).ok_or("bad --sr")?;
    }
    let p = load(input)?;
    let start = std::time::Instant::now();
    let (l, r) = lute_engine::render_project(&p, sr, 3.0, |_| {});
    lute_engine::write_wav(std::path::Path::new(out), &l, &r, sr as u32).map_err(|e| e.to_string())?;
    let secs = l.len() as f64 / sr;
    println!("Rendered \"{}\" ({secs:.1} s) to {out} in {:.2} s", p.title, start.elapsed().as_secs_f64());
    Ok(())
}

fn bench() {
    for (i, d) in lute_model::demo::DEMOS.iter().enumerate() {
        let p = (d.build)();
        let start = std::time::Instant::now();
        let (l, _) = lute_engine::render_project(&p, 48000.0, 1.0, |_| {});
        let secs = l.len() as f64 / 48000.0;
        let el = start.elapsed().as_secs_f64();
        println!("demo:{} {:<58} {:6.1}x real time", i + 1, d.name, secs / el);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(|s| s.as_str()) {
        Some("render") => {
            if let Err(e) = render_cli(&args[1..]) {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
            return;
        }
        Some("bench") => {
            bench();
            return;
        }
        Some("--help") | Some("-h") => {
            println!("LuteStudio {}\n\n  lutestudio [project.lute | demo:N]\n  lutestudio render <project.lute|demo:N> <out.wav> [--sr 48000]\n  lutestudio bench", env!("CARGO_PKG_VERSION"));
            return;
        }
        _ => {}
    }
    let (project, path) = match args.first() {
        Some(a) => match load(a) {
            Ok(p) => (p, if a.starts_with("demo:") { None } else { Some(PathBuf::from(a)) }),
            Err(e) => {
                eprintln!("{e}");
                (lute_model::demo::etude(), None)
            }
        },
        None => (lute_model::demo::etude(), None),
    };
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("LuteStudio")
            .with_inner_size([1480.0, 920.0])
            .with_min_inner_size([980.0, 640.0]),
        ..Default::default()
    };
    if let Err(e) = eframe::run_native("LuteStudio", options, Box::new(move |cc| Ok(Box::new(app::App::new(cc, project, path))))) {
        eprintln!("LuteStudio failed to start: {e}");
        std::process::exit(1);
    }
}
