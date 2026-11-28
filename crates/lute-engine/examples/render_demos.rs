//! Render every built-in demo to WAV: `cargo run --release -p lute-engine --example render_demos -- <out-dir>`
fn main() {
    let dir = std::env::args().nth(1).unwrap_or_else(|| ".".into());
    std::fs::create_dir_all(&dir).expect("create output dir");
    for (i, d) in lute_model::demo::DEMOS.iter().enumerate() {
        let p = (d.build)();
        let (l, r) = lute_engine::render_project(&p, 48000.0, 3.0, |_| {});
        let path = std::path::Path::new(&dir).join(format!("demo{}.wav", i + 1));
        lute_engine::write_wav(&path, &l, &r, 48000).expect("write wav");
        println!("{} -> {}", d.name, path.display());
    }
}
