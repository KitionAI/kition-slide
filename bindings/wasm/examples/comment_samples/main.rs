//! Writes Kition Slide's own .pptx files for a matrix of comment scenarios, one file per scenario
//! named after it, for a conformance checker to read (ISO/IEC 29500 §19.4 and [MS-PPTX]). Each
//! scenario drives the engine through its commands (`comment.add`, `comment.reply`,
//! `comment.edit`, `comment.resolve`, `comment.delete`, `comment.move`, slide and shape edits, text
//! edits) as a person or an agent would, then saves; `scenarios.rs` lists them. After writing a
//! file, the generator opens it again and says when its comments differ from what was saved.
//!
//! `cargo run -p kition-slide-kit --example comment_samples -- <out-dir>`: the matrix.
//! `cargo run -p kition-slide-kit --example comment_samples -- <out-dir> --inputs <dir>`: instead,
//! every .pptx in `<dir>` opened, given one new reply, and saved as `roundtrip-<name>.pptx`.
//! `--only <name>,…` writes only the scenarios named.

mod scenarios;

use std::path::{Path, PathBuf};

use scenarios::Sample;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let mut out: Option<PathBuf> = None;
    let mut inputs: Option<PathBuf> = None;
    let mut only: Option<Vec<String>> = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--inputs" => inputs = Some(args.next().ok_or("--inputs needs a folder")?.into()),
            "--only" => only = Some(args.next().ok_or("--only needs names")?.split(',').map(str::to_owned).collect()),
            _ if out.is_none() => out = Some(arg.into()),
            _ => return Err(format!("unexpected argument {arg}").into()),
        }
    }
    let out = out.ok_or("usage: comment_samples <out-dir> [--inputs <dir>] [--only <name>,…]")?;
    std::fs::create_dir_all(&out)?;
    let mut failed = 0;
    if let Some(inputs) = inputs {
        let mut files: Vec<PathBuf> = std::fs::read_dir(&inputs)?
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("pptx")))
            .collect();
        files.sort();
        for path in files {
            let name = path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
            match std::fs::read(&path).map_err(|error| error.to_string()).and_then(|bytes| scenarios::reply_to_input(&name, &bytes)) {
                Ok(sample) => failed += usize::from(!write(&out, &sample)?),
                Err(error) => {
                    eprintln!("{}: {error}", path.display());
                    failed += 1;
                }
            }
        }
    } else {
        for (name, scenario) in scenarios::MATRIX {
            if only.as_ref().is_some_and(|only| !only.iter().any(|o| o == name)) {
                continue;
            }
            let at = std::time::Instant::now();
            match scenario() {
                Ok(samples) => {
                    for sample in &samples {
                        failed += usize::from(!write(&out, sample)?);
                    }
                    eprintln!("  {name}: {:.1} s", at.elapsed().as_secs_f64());
                }
                Err(error) => {
                    eprintln!("{name}: {error}");
                    failed += 1;
                }
            }
        }
    }
    if failed > 0 {
        return Err(format!("{failed} scenarios failed").into());
    }
    Ok(())
}

/// Writes `sample` into `out`; answers whether it reopens with the comments it was saved with.
fn write(out: &Path, sample: &Sample) -> Result<bool, Box<dyn std::error::Error>> {
    let path = out.join(format!("{}.pptx", sample.name));
    std::fs::write(&path, &sample.bytes)?;
    let threads = sample.comments.as_array().map_or(0, Vec::len);
    match scenarios::reopened(sample) {
        Ok(again) if again == sample.comments => {
            println!("wrote {} ({threads} threads)", path.display());
            Ok(true)
        }
        Ok(again) => {
            eprintln!("{}: reopened with other comments\n  saved:    {}\n  reopened: {}", path.display(), sample.comments, again);
            Ok(false)
        }
        Err(error) => {
            eprintln!("{}: does not open again: {error}", path.display());
            Ok(false)
        }
    }
}
