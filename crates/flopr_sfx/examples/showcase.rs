use flopr_sfx::{
    PresetKind, SfxSpec, SfxStyle, SurfaceKind, render_preset, render_spec, render_variations,
};
use std::path::PathBuf;
use std::time::Instant;

fn main() {
    let out_dir = PathBuf::from("target/sfx-showcase");
    std::fs::create_dir_all(&out_dir).expect("create showcase dir");

    let start = Instant::now();
    let mut rows = Vec::new();

    for &kind in PresetKind::ALL {
        for style in [SfxStyle::Modern, SfxStyle::Retro] {
            let style_tag = match style {
                SfxStyle::Modern => "modern",
                SfxStyle::Retro => "retro",
            };
            let filename = format!("{}_{}.wav", kind.name(), style_tag);
            let res = render_preset(kind, style, 1337).expect("render preset");
            res.buffer
                .save_wav(&out_dir.join(&filename))
                .expect("save wav");
            rows.push((
                filename,
                res.buffer.duration(),
                res.peak,
                res.rms,
                res.crest_factor,
            ));
        }
    }

    let surfaces = [
        ("grass", SurfaceKind::Grass),
        ("stone", SurfaceKind::Stone),
        ("metal", SurfaceKind::Metal),
        ("wood", SurfaceKind::Wood),
        ("dirt", SurfaceKind::Dirt),
        ("snow", SurfaceKind::Snow),
    ];
    for (name, surface) in surfaces {
        let mut spec = SfxSpec::from_preset(PresetKind::Footstep);
        if let Some(p) = &mut spec.preset {
            p.surface = surface;
        }
        let filename = format!("footstep_{name}.wav");
        let res = render_spec(&spec).expect("render footstep");
        res.buffer
            .save_wav(&out_dir.join(&filename))
            .expect("save footstep wav");
        rows.push((
            filename,
            res.buffer.duration(),
            res.peak,
            res.rms,
            res.crest_factor,
        ));
    }

    let mut hit_spec = SfxSpec::from_preset(PresetKind::Hit);
    hit_spec.variation = 0.25;
    let vars = render_variations(&hit_spec, 3).expect("render variations");
    for (idx, res) in vars.into_iter().enumerate() {
        let filename = format!("hit_var_{}.wav", idx + 1);
        res.buffer
            .save_wav(&out_dir.join(&filename))
            .expect("save var wav");
        rows.push((
            filename,
            res.buffer.duration(),
            res.peak,
            res.rms,
            res.crest_factor,
        ));
    }

    let elapsed = start.elapsed();
    println!(
        "{:<26} {:>8} {:>8} {:>8} {:>8}",
        "File", "Dur(s)", "Peak", "RMS", "Crest"
    );
    println!("{}", "-".repeat(62));
    for (name, dur, peak, rms, crest) in &rows {
        println!(
            "{:<26} {:>8.3} {:>8.3} {:>8.3} {:>8.2}",
            name, dur, peak, rms, crest
        );
    }
    println!(
        "\nGenerated {} WAV files in {:.2} ms -> {}",
        rows.len(),
        elapsed.as_secs_f64() * 1000.0,
        out_dir.display()
    );
}
