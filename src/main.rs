use std::env;
use std::fs;
use std::io::{self, Read};
use std::process;

use serde_json::json;

use crate::codec::encode_vox;
use crate::palette::compile_spec;
use crate::png_generator::render_preview_png;
use crate::types::VoxSpec;

mod codec;
mod grid;
mod palette;
mod png_generator;
mod types;

// --- CLI ---

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!("{}", include_str!("help.txt"));
        return Ok(());
    }
    if args.len() != 3 && !(args.len() == 5 && args[3] == "--preview") {
        return Err(format!(
            "Usage: {} <spec.json | -> <output.vox> [--preview <output.png>] (format : --help)",
            args[0]
        ));
    }

    let raw = if args[1] == "-" {
        let mut buf = String::new();
        io::stdin()
            .read_to_string(&mut buf)
            .map_err(|e| format!("Erreur lecture stdin : {e}"))?;
        buf
    } else {
        fs::read_to_string(&args[1]).map_err(|e| format!("Erreur lecture {} : {e}", args[1]))?
    };

    let spec: VoxSpec = serde_json::from_str(&raw).map_err(|e| format!("JSON invalide : {e}"))?;
    let (grid, rgba, mut warnings) = compile_spec(&spec)?;
    let (bytes, voxel_count) = encode_vox(&grid, &rgba);
    fs::write(&args[2], &bytes).map_err(|e| format!("Erreur écriture {} : {e}", args[2]))?;

    let mut report = json!({
        "output": args[2],
        "bytes": bytes.len(),
        "voxels": voxel_count,
    });
    match grid.bbox() {
        Some((min, max)) => report["bbox"] = json!({ "min": min, "max": max }),
        None => warnings.push("modèle vide".into()),
    }
    if args.len() == 5 {
        render_preview_png(&grid, &rgba, &args[4])?;
        report["preview"] = json!(args[4]);
    }
    report["warnings"] = json!(warnings);
    println!("{report}");
    Ok(())
}

fn main() {
    if let Err(err) = run() {
        eprintln!("{err}");
        process::exit(1);
    }
}
