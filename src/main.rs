use std::env;
use std::fs;
use std::io::{self, Read};
use std::path::Path;
use std::process;

use serde_json::json;

use crate::codec::encode_vox;
use crate::palette::compile_spec;
use crate::png_generator::{render_animation, render_posed, render_preview_png, write_image};
use crate::rig::compile_rig;
use crate::scene::{animate, compile_scene};
use crate::types::{RigSpec, SceneSpec, VoxSpec};

mod codec;
mod grid;
mod palette;
mod png_generator;
mod rig;
mod scene;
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

    let invalid = |e: serde_json::Error| format!("JSON invalide : {e}");
    let keys = serde_json::from_str::<serde_json::Value>(&raw).map_err(invalid)?;
    let mut rig = None;
    let mut scene = None;
    let (grid, rgba, mut warnings) = if keys.get("tile").is_some() {
        let spec: SceneSpec = serde_json::from_str(&raw).map_err(invalid)?;
        // Avec "-" le parent est vide : les chemins partent du dossier courant.
        let base = Path::new(&args[1]).parent().unwrap_or(Path::new(""));
        let s = compile_scene(&spec, base)?;
        let out = (s.grid.clone(), s.rgba, Vec::new());
        scene = Some((spec.tile, s));
        out
    } else if keys.get("parts").is_some() {
        let spec: RigSpec = serde_json::from_str(&raw).map_err(invalid)?;
        let (built, warnings) = compile_rig(spec)?;
        let out = (built.assembled.clone(), built.rgba, warnings);
        rig = Some(built);
        out
    } else {
        let spec: VoxSpec = serde_json::from_str(&raw).map_err(invalid)?;
        compile_spec(&spec)?
    };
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
        let tile = scene.as_ref().map(|s| s.0);
        render_preview_png(&grid, &rgba, &args[4], tile)?;
        report["preview"] = json!(args[4]);
    }
    report["warnings"] = json!(warnings);
    if let Some(rig) = rig {
        // Les morceaux vont dans un dossier du nom de la sortie, sans son extension.
        let dir = Path::new(&args[2]).with_extension("");
        if dir == Path::new(&args[2]) {
            return Err("la sortie d'un personnage doit finir par .vox".into());
        }
        let write = |name: String, bytes: &[u8]| {
            let path = dir.join(name);
            fs::write(&path, bytes)
                .map_err(|e| format!("Erreur écriture {} : {e}", path.display()))
        };
        fs::create_dir_all(&dir)
            .map_err(|e| format!("Erreur création {} : {e}", dir.display()))?;
        for piece in &rig.pieces {
            let (cropped, _) = rig::crop(piece)?;
            write(format!("{}.vox", piece.nom), &encode_vox(&cropped, &rgba).0)?;
        }
        write("rig.json".into(), rig::skeleton(&rig)?.to_string().as_bytes())?;
        report["rig"] = json!(dir.join("rig.json"));
        if args.len() == 5 {
            let out = |suffix: String| {
                let path = Path::new(&args[4]).with_extension(suffix);
                path.to_string_lossy().into_owned()
            };
            let mut previews = Vec::new();
            for (name, angles) in &rig.poses {
                let path = out(format!("{name}.png"));
                let (mut images, w, h) = render_posed(&[rig::faces(&rig, angles)], &rgba);
                write_image(&path, images.remove(0), w, h)?;
                previews.push(path);
            }
            report["poses"] = json!(previews);
            let mut animations = Vec::new();
            for (name, anim) in &rig.animations {
                let (steps, delay) = rig::frames(&rig, anim);
                let apng = out(format!("{name}.anim.png"));
                let sheet = out(format!("{name}.planche.png"));
                let faces: Vec<_> = steps.iter().map(|a| rig::faces(&rig, a)).collect();
                let (images, w, h) = render_posed(&faces, &rgba);
                render_animation(&images, (w, h), delay, &apng, &sheet)?;
                animations.push(json!({ "nom": name, "apng": apng, "planche": sheet }));
            }
            report["animations"] = json!(animations);
        }
    }
    if let Some((_, s)) = scene {
        report["taille"] = json!(s.taille);
        report["objets"] = json!(s.objets);
        if args.len() == 5
            && let Some((frames, delay)) = animate(&s)
        {
            let out = |suffix| Path::new(&args[4]).with_extension(suffix);
            let (apng, sheet) = (out("anim.png"), out("planche.png"));
            let (apng, sheet) = (apng.to_string_lossy(), sheet.to_string_lossy());
            let (images, w, h) = render_posed(&frames, &rgba);
            render_animation(&images, (w, h), delay, &apng, &sheet)?;
            report["animations"] = json!([{ "apng": apng, "planche": sheet }]);
        }
    }
    println!("{report}");
    Ok(())
}

fn main() {
    if let Err(err) = run() {
        eprintln!("{err}");
        process::exit(1);
    }
}
