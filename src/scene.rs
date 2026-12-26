// --- Scène : des .vox posés sur une grille de cases de `tile` voxels ---

use std::{collections::BTreeMap, fs, path::Path};

use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    codec::{Model, decode_vox},
    grid::VoxelGrid,
    types::{Placement, SceneSpec, Vec3},
};

const MAX: usize = 256;

pub struct Scene {
    pub grid: VoxelGrid,
    pub rgba: [u8; 1024],
    /// Taille en cases.
    pub taille: [usize; 3],
    pub objets: Vec<Value>,
}

fn load(path: &Path) -> Result<Model, String> {
    let bytes = fs::read(path).map_err(|e| format!("Erreur lecture {} : {e}", path.display()))?;
    decode_vox(&bytes).map_err(|e| format!("{} : {e}", path.display()))
}

/// Emprise en cases après rotation.
fn footprint(model: &Model, tile: usize, rot: i32) -> [i32; 3] {
    let [x, y, z] = model.size.map(|s| (s / tile) as i32);
    if rot % 180 == 0 { [x, y, z] } else { [y, x, z] }
}

/// Coins minimaux, en cases, des copies demandées par un placement.
fn anchors(p: &Placement, foot: [i32; 3], max_cell: i32) -> Result<Vec<Vec3>, String> {
    let (de, a) = match (p.case, p.de, p.a) {
        (Some(c), None, None) => (c, std::array::from_fn(|i| c[i].saturating_add(foot[i] - 1))),
        (None, Some(de), Some(a)) => (de, a),
        _ => return Err("il faut soit \"case\", soit \"de\" et \"a\"".into()),
    };
    if (0..3).any(|i| de[i] < 0 || de[i] > a[i] || a[i] >= max_cell) {
        return Err(format!(
            "cases hors scène : elles vont de 0 à {} par axe (256 voxels), avec \"de\" <= \"a\"",
            max_cell - 1
        ));
    }
    if (0..3).any(|i| (a[i] - de[i] + 1) % foot[i] != 0) {
        return Err(format!(
            "la zone n'est pas un multiple de l'emprise {foot:?} de l'asset"
        ));
    }
    let mut out = Vec::new();
    for z in (de[2]..=a[2]).step_by(foot[2] as usize) {
        for y in (de[1]..=a[1]).step_by(foot[1] as usize) {
            for x in (de[0]..=a[0]).step_by(foot[0] as usize) {
                out.push([x, y, z]);
            }
        }
    }
    Ok(out)
}

/// `base` : dossier auquel sont relatifs les chemins des assets.
pub fn compile_scene(spec: &SceneSpec, base: &Path) -> Result<Scene, String> {
    let tile = spec.tile;
    if !(1..=MAX).contains(&tile) {
        return Err(format!("tile invalide : {tile} (1..=256)"));
    }
    if spec.objets.is_empty() {
        return Err("scène sans objet".into());
    }

    let mut placements = Vec::new();
    for (i, raw) in spec.objets.iter().enumerate() {
        let fail = |e: String| format!("objet #{i} {raw} : {e}");
        let p = Placement::deserialize(raw).map_err(|e| fail(e.to_string()))?;
        if ![0, 90, 180, 270].contains(&p.rot) {
            return Err(fail("rot doit valoir 0, 90, 180 ou 270".into()));
        }
        placements.push(p);
    }

    let mut models = BTreeMap::new();
    let mut rejected = Vec::new();
    for p in &placements {
        if models.contains_key(&p.asset) {
            continue;
        }
        let model = load(&base.join(&p.asset))?;
        if model.size.iter().any(|s| s % tile != 0) {
            rejected.push(format!("{} {:?}", p.asset, model.size));
        }
        models.insert(p.asset.clone(), model);
    }
    if !rejected.is_empty() {
        return Err(format!(
            "Assets dont la taille n'est pas un multiple de tile={tile} : {}",
            rejected.join(", ")
        ));
    }

    let max_cell = (MAX / tile) as i32;
    let mut occupied = BTreeMap::new();
    let mut copies = Vec::new();
    let mut objets = Vec::new();
    let mut taille = [0usize; 3];
    for (i, p) in placements.iter().enumerate() {
        let foot = footprint(&models[&p.asset], tile, p.rot);
        let mut cells = Vec::new();
        for at in anchors(p, foot, max_cell).map_err(|e| format!("objet #{i} ({}) : {e}", p.asset))? {
            for dz in 0..foot[2] {
                for dy in 0..foot[1] {
                    for dx in 0..foot[0] {
                        let cell = [at[0] + dx, at[1] + dy, at[2] + dz];
                        if let Some(j) = occupied.insert(cell, i) {
                            return Err(format!("objets #{j} et #{i} sur la même case {cell:?}"));
                        }
                        for a in 0..3 {
                            taille[a] = taille[a].max(cell[a] as usize + 1);
                        }
                        cells.push(cell);
                    }
                }
            }
            copies.push((&p.asset, at, p.rot));
        }
        objets.push(json!({ "index": i, "asset": p.asset, "cases": cells }));
    }

    let mut grid = VoxelGrid::new(taille.map(|c| c * tile))?;
    let mut rgba = [0u8; 1024];
    let mut colors = 0;
    for (asset, at, rot) in copies {
        place(&mut grid, &mut rgba, &mut colors, &models[asset], at.map(|c| c * tile as i32), rot)?;
    }
    Ok(Scene {
        grid,
        rgba,
        taille,
        objets,
    })
}

/// Recopie un modèle, `pos` étant le coin minimal de son volume tourné.
fn place(
    grid: &mut VoxelGrid,
    rgba: &mut [u8; 1024],
    colors: &mut usize,
    model: &Model,
    pos: Vec3,
    rot: i32,
) -> Result<(), String> {
    let [sx, sy, _] = model.size.map(|s| s as i32);
    let mut mapped = [0u8; 256];
    for &[x, y, z, c] in &model.voxels {
        let c = c as usize;
        if mapped[c] == 0 {
            let color = model.rgba[c - 1];
            let i = match rgba.as_chunks::<4>().0[..*colors].iter().position(|&k| k == color) {
                Some(i) => i,
                None if *colors == 255 => return Err("plus de 255 couleurs au total".into()),
                None => {
                    rgba[*colors * 4..*colors * 4 + 4].copy_from_slice(&color);
                    *colors += 1;
                    *colors - 1
                }
            };
            mapped[c] = (i + 1) as u8;
        }
        let (x, y, z) = (x as i32, y as i32, z as i32);
        let (x, y) = match rot {
            90 => (sy - 1 - y, x),
            180 => (sx - 1 - x, sy - 1 - y),
            270 => (y, sx - 1 - x),
            _ => (x, y),
        };
        grid.set(pos[0] + x, pos[1] + y, pos[2] + z, mapped[c]);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec::encode_vox;

    #[test]
    fn snaps_rotated_assets_to_cells_and_rejects_collisions() {
        let mut grid = VoxelGrid::new([4, 4, 4]).unwrap();
        grid.set(1, 0, 0, 1);
        let dir = std::env::temp_dir();
        fs::write(dir.join("scene-test.vox"), encode_vox(&grid, &[255; 1024]).0).unwrap();
        let scene = |objets: Value| {
            let spec = json!({ "tile": 4, "objets": objets });
            compile_scene(&serde_json::from_value(spec).unwrap(), &dir)
        };
        let one = json!({"asset":"scene-test.vox","case":[1,0,0],"rot":90});
        assert_eq!(scene(json!([one])).unwrap().grid.get(7, 1, 0), 1);
        assert!(scene(json!([one, one])).is_err());
    }
}
