// --- Scene: .vox files placed on a grid of cells `tile` voxels wide ---

use std::{collections::BTreeMap, fs, path::Path};

use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    codec::{Model, decode_vox},
    grid::VoxelGrid,
    png_generator::{Face, grid_faces},
    rig::{self, Rig, compile_rig},
    types::{Placement, RigSpec, SceneSpec, Vec3},
};

const MAX: usize = 256;

pub struct Scene {
    pub grid: VoxelGrid,
    pub rgba: [u8; 1024],
    /// Size in cells.
    pub size: [usize; 3],
    pub objects: Vec<Value>,
    /// The scene without the animated characters, which are kept apart.
    fixed: VoxelGrid,
    actors: Vec<Actor>,
}

struct Actor {
    rig: Rig,
    anim: String,
    pos: Vec3,
    rot: i32,
    /// Width and depth before rotation.
    size: [f32; 2],
    /// Character palette -> scene palette.
    colors: [u8; 256],
}

fn load_actor(
    path: &Path,
    anim: &str,
    model: &Model,
    pos: Vec3,
    rot: i32,
    rgba: &mut [u8; 1024],
    used: &mut usize,
) -> Result<Actor, String> {
    let fail = |e: String| format!("{}: {e}", path.display());
    let raw = fs::read_to_string(path).map_err(|e| fail(e.to_string()))?;
    let spec: RigSpec = serde_json::from_str(&raw).map_err(|e| fail(e.to_string()))?;
    let (rig, _) = compile_rig(spec).map_err(fail)?;
    if !rig.animations.contains_key(anim) {
        return Err(fail(format!("unknown animation \"{anim}\"")));
    }
    let grid = &rig.assembled;
    if [grid.sx, grid.sy, grid.sz] != model.size {
        return Err(fail("size differs from the .vox, generate it again".into()));
    }
    let mut colors = [0u8; 256];
    for (i, map) in colors.iter_mut().enumerate().skip(1) {
        let color = rig.rgba.as_chunks::<4>().0[i - 1];
        if color != [0; 4] {
            *map = color_index(rgba, used, color)?;
        }
    }
    let size = [grid.sx as f32, grid.sy as f32];
    Ok(Actor {
        rig,
        anim: anim.into(),
        pos,
        rot,
        size,
        colors,
    })
}

fn color_index(rgba: &mut [u8; 1024], used: &mut usize, color: [u8; 4]) -> Result<u8, String> {
    let i = match rgba.as_chunks::<4>().0[..*used].iter().position(|&k| k == color) {
        Some(i) => i,
        None if *used == 255 => return Err("more than 255 colors in total".into()),
        None => {
            rgba[*used * 4..*used * 4 + 4].copy_from_slice(&color);
            *used += 1;
            *used - 1
        }
    };
    Ok((i + 1) as u8)
}

impl Actor {
    /// Same rotation around Z as `place`, in continuous coordinates.
    fn put(&self, face: Face) -> Face {
        let [sx, sy] = self.size;
        let turn = |[x, y, z]: [f32; 3], [sx, sy]: [f32; 2]| match self.rot {
            90 => [sy - y, x, z],
            180 => [sx - x, sy - y, z],
            270 => [y, sx - x, z],
            _ => [x, y, z],
        };
        Face {
            corners: face.corners.map(|c| {
                let p = turn(c, [sx, sy]);
                std::array::from_fn(|a| p[a] + self.pos[a] as f32)
            }),
            normal: turn(face.normal, [0.0, 0.0]),
            color: self.colors[face.color as usize],
        }
    }
}

// shortcut: all frames stay in memory, hence 12 fps; stream them to disk if scenes
// get longer.
const FPS: f32 = 12.0;

/// Frames of one scene loop and the duration of a frame; `None` without an animated character.
pub fn animate(scene: &Scene) -> Option<(Vec<Vec<Face>>, u16)> {
    let duration = |a: &Actor| a.rig.animations[&a.anim].duration;
    let total = scene.actors.iter().map(duration).reduce(f32::max)?;
    let count = ((total * FPS).round() as usize).max(2);
    let fixed = grid_faces(&scene.fixed);
    let frames = (0..count)
        .map(|i| {
            let mut faces = fixed.clone();
            for actor in &scene.actors {
                // A whole number of cycles, so the loop has no jump.
                let cycles = (total / duration(actor)).round().max(1.0);
                let t = i as f32 / count as f32 * cycles;
                let pose = rig::sample(&actor.rig, &actor.rig.animations[&actor.anim], t);
                faces.extend(
                    rig::faces(&actor.rig, &pose)
                        .into_iter()
                        .map(|f| actor.put(f)),
                );
            }
            faces
        })
        .collect();
    Some((frames, (total * 1000.0 / count as f32).round() as u16))
}

fn load(path: &Path) -> Result<Model, String> {
    let bytes = fs::read(path).map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
    decode_vox(&bytes).map_err(|e| format!("{}: {e}", path.display()))
}

/// Footprint in cells after rotation.
fn footprint(model: &Model, tile: usize, rot: i32) -> [i32; 3] {
    let [x, y, z] = model.size.map(|s| (s / tile) as i32);
    if rot % 180 == 0 { [x, y, z] } else { [y, x, z] }
}

/// Minimum corners, in cells, of the copies a placement asks for.
fn anchors(p: &Placement, foot: [i32; 3], max_cell: i32) -> Result<Vec<Vec3>, String> {
    let (from, to) = match (p.cell, p.from, p.to) {
        (Some(c), None, None) => (c, std::array::from_fn(|i| c[i].saturating_add(foot[i] - 1))),
        (None, Some(from), Some(to)) => (from, to),
        _ => return Err("give either \"cell\", or \"from\" and \"to\"".into()),
    };
    if (0..3).any(|i| from[i] < 0 || from[i] > to[i] || to[i] >= max_cell) {
        return Err(format!(
            "cells outside the scene: they go from 0 to {} per axis (256 voxels), with \"from\" <= \"to\"",
            max_cell - 1
        ));
    }
    if (0..3).any(|i| (to[i] - from[i] + 1) % foot[i] != 0) {
        return Err(format!(
            "the area is not a multiple of the asset footprint {foot:?}"
        ));
    }
    let mut out = Vec::new();
    for z in (from[2]..=to[2]).step_by(foot[2] as usize) {
        for y in (from[1]..=to[1]).step_by(foot[1] as usize) {
            for x in (from[0]..=to[0]).step_by(foot[0] as usize) {
                out.push([x, y, z]);
            }
        }
    }
    Ok(out)
}

/// `base`: directory that asset paths are relative to.
pub fn compile_scene(spec: &SceneSpec, base: &Path) -> Result<Scene, String> {
    let tile = spec.tile;
    if !(1..=MAX).contains(&tile) {
        return Err(format!("invalid tile: {tile} (1..=256)"));
    }
    if spec.objects.is_empty() {
        return Err("scene without objects".into());
    }

    let mut placements = Vec::new();
    for (i, raw) in spec.objects.iter().enumerate() {
        let fail = |e: String| format!("object #{i} {raw}: {e}");
        let p = Placement::deserialize(raw).map_err(|e| fail(e.to_string()))?;
        if ![0, 90, 180, 270].contains(&p.rot) {
            return Err(fail("rot must be 0, 90, 180 or 270".into()));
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
            "Assets whose size is not a multiple of tile={tile}: {}",
            rejected.join(", ")
        ));
    }

    let max_cell = (MAX / tile) as i32;
    let mut occupied = BTreeMap::new();
    let mut copies = Vec::new();
    let mut objects = Vec::new();
    let mut size = [0usize; 3];
    for (i, p) in placements.iter().enumerate() {
        let foot = footprint(&models[&p.asset], tile, p.rot);
        let mut cells = Vec::new();
        for at in anchors(p, foot, max_cell).map_err(|e| format!("object #{i} ({}): {e}", p.asset))? {
            for dz in 0..foot[2] {
                for dy in 0..foot[1] {
                    for dx in 0..foot[0] {
                        let cell = [at[0] + dx, at[1] + dy, at[2] + dz];
                        if let Some(j) = occupied.insert(cell, i) {
                            return Err(format!("objects #{j} and #{i} on the same cell {cell:?}"));
                        }
                        for a in 0..3 {
                            size[a] = size[a].max(cell[a] as usize + 1);
                        }
                        cells.push(cell);
                    }
                }
            }
            copies.push((&p.asset, at, p.rot, p.anim.as_deref()));
        }
        objects.push(json!({ "index": i, "asset": p.asset, "cells": cells }));
    }

    let mut grid = VoxelGrid::new(size.map(|c| c * tile))?;
    let mut fixed = grid.clone();
    let mut actors = Vec::new();
    let mut rgba = [0u8; 1024];
    let mut colors = 0;
    for (asset, at, rot, anim) in copies {
        let model = &models[asset];
        let pos = at.map(|c| c * tile as i32);
        place(&mut grid, &mut rgba, &mut colors, model, pos, rot)?;
        match anim {
            Some(anim) => actors.push(load_actor(
                &base.join(asset).with_extension("json"),
                anim,
                model,
                pos,
                rot,
                &mut rgba,
                &mut colors,
            )?),
            None => place(&mut fixed, &mut rgba, &mut colors, model, pos, rot)?,
        }
    }
    Ok(Scene {
        grid,
        rgba,
        size,
        objects,
        fixed,
        actors,
    })
}

/// Copies a model; `pos` is the minimum corner of its rotated volume.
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
            mapped[c] = color_index(rgba, colors, model.rgba[c - 1])?;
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
        let scene = |objects: Value| {
            let spec = json!({ "tile": 4, "objects": objects });
            compile_scene(&serde_json::from_value(spec).unwrap(), &dir)
        };
        let one = json!({"asset":"scene-test.vox","cell":[1,0,0],"rot":90});
        assert_eq!(scene(json!([one])).unwrap().grid.get(7, 1, 0), 1);
        assert!(scene(json!([one, one])).is_err());

        let rig = json!({"size": [4, 4, 4], "palette": {"a": "#ffffff"},
            "parts": [{"name": "p", "ops": [{"op":"voxel","pos":[1,0,0],"color":"a"}]}],
            "poses": {"r": {}}, "animations": {"a": {"poses": ["r"], "duration": 0.5}}});
        fs::write(dir.join("scene-test.json"), rig.to_string()).unwrap();
        let played = json!({"asset":"scene-test.vox","cell":[1,0,0],"rot":90,"anim":"a"});
        let (frames, _) = animate(&scene(json!([played])).unwrap()).unwrap();
        // At rest, the animated character fills exactly voxel (7, 1, 0).
        let corners: Vec<_> = frames[0].iter().flat_map(|f| f.corners).collect();
        assert!(corners.iter().all(|c| (7.0..=8.0).contains(&c[0])));
        assert!(corners.iter().all(|c| (1.0..=2.0).contains(&c[1])));
    }
}
