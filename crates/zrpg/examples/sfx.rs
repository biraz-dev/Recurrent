//! Write every sound to `target/sfx/` (or the folder given) for auditioning:
//! `cargo run -p zrpg --example sfx [-- FOLDER [SECONDS]]`
//!
//! - `NAME.wav`: each sound effect.
//! - `bed_PLACE.wav`: a minute (or `SECONDS`) of each place's sound bed as
//!   the game plays it, in stereo: its loop at the mixer's level, and its
//!   one-shots when and where the schedule puts them.
//! - `bed_PLACE.txt`: what that minute holds (the loop's length, the
//!   mixer's levels, then every one-shot: when, which, its speed and length,
//!   its peak in each ear).
//! - `bed_PLACE_loop.wav`: the loop alone, once round, as synthesized.
//! - `bed_PLACE_CUE_N.wav`: each one-shot's takes, as synthesized.

use std::fmt::Write as _;
use std::time::Instant;

use zrpg::audio::audition;
use zrpg::synth::{self, Bed};

/// Seconds of each bed to render, unless told otherwise.
const MINUTE: f32 = 60.0;

fn main() -> std::io::Result<()> {
    let mut args = std::env::args().skip(1);
    let dir = args.next().unwrap_or("target/sfx".into());
    let dir = std::path::Path::new(&dir);
    let minute = args.next().and_then(|s| s.parse().ok()).unwrap_or(MINUTE);
    std::fs::create_dir_all(dir)?;
    let secs = |samples: usize| samples as f32 / synth::RATE as f32;
    for (name, samples) in synth::all() {
        let path = dir.join(format!("{name}.wav"));
        std::fs::write(&path, synth::wav(&samples))?;
        println!("{} ({:.2} s)", path.display(), secs(samples.len()));
    }

    println!("\nsound beds:");
    for bed in Bed::ALL {
        let name = bed.name();
        let started = Instant::now();
        let sound = synth::bed(bed);
        let took = started.elapsed();
        std::fs::write(
            dir.join(format!("bed_{name}_loop.wav")),
            synth::wav(&sound.layer),
        )?;
        let mut held = sound.layer.len();
        for cue in &sound.cues {
            for (k, take) in cue.takes.iter().enumerate() {
                held += take.len();
                std::fs::write(
                    dir.join(format!("bed_{name}_{}_{k}.wav", cue.name)),
                    synth::wav(take),
                )?;
            }
        }

        let heard = audition(bed, minute, 7);
        let path = dir.join(format!("bed_{name}.wav"));
        std::fs::write(&path, synth::wav_stereo(&heard.left, &heard.right))?;
        let mut log = format!(
            "loop {:.3}\nmix {} {}\n",
            heard.loop_secs, heard.levels.0, heard.levels.1
        );
        for shot in &heard.shots {
            writeln!(
                log,
                "{:.3} {} {} {:.3} {:.3} {:.5} {:.5}",
                shot.at, shot.cue, shot.take, shot.speed, shot.secs, shot.left, shot.right
            )
            .unwrap();
        }
        std::fs::write(dir.join(format!("bed_{name}.txt")), log)?;
        println!(
            "{} ({minute:.0} s; loop {:.0} s, {} one-shots; {:.1} s of sound held, \
             {:.2} MB as f32; synthesized in {:.0} ms)",
            path.display(),
            heard.loop_secs,
            heard.shots.len(),
            secs(held),
            (held * 4) as f32 / 1e6,
            took.as_secs_f32() * 1000.0,
        );
    }
    Ok(())
}
