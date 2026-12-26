// --- Character in parts: one .vox per part, a skeleton and preview poses ---

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use crate::{
    grid::VoxelGrid,
    palette::compile_spec,
    png_generator::{Face, grid_faces},
    types::{Animation, Move, Part, RigSpec, VoxSpec},
};

pub type Pose = BTreeMap<String, Move>;

const FPS: f32 = 24.0;

pub struct Piece {
    pub name: String,
    parent: Option<usize>,
    pivot: [f32; 3],
    /// In character space.
    pub grid: VoxelGrid,
}

pub struct Rig {
    pub pieces: Vec<Piece>,
    pub assembled: VoxelGrid,
    pub rgba: [u8; 1024],
    pub poses: BTreeMap<String, Pose>,
    pub animations: BTreeMap<String, Animation>,
}

// Names become file names.
fn check_name(name: &str) -> Result<(), String> {
    let ok = !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    if ok {
        Ok(())
    } else {
        Err(format!("invalid name \"{name}\" (letters, digits, _ and -)"))
    }
}

fn parents(parts: &[Part]) -> Result<Vec<Option<usize>>, String> {
    let mut index = BTreeMap::new();
    for (i, part) in parts.iter().enumerate() {
        check_name(&part.name)?;
        if index.insert(part.name.to_lowercase(), i).is_some() {
            return Err(format!("duplicate part: {}", part.name));
        }
    }
    let parents = parts
        .iter()
        .map(|part| match &part.parent {
            None => Ok(None),
            Some(p) => match index.get(&p.to_lowercase()) {
                Some(&i) if parts[i].name == *p => Ok(Some(i)),
                _ => Err(format!("{}: unknown parent \"{p}\"", part.name)),
            },
        })
        .collect::<Result<Vec<_>, _>>()?;
    for start in 0..parts.len() {
        let mut seen = BTreeSet::new();
        let mut at = Some(start);
        while let Some(i) = at {
            if !seen.insert(i) {
                return Err(format!("parent cycle around {}", parts[i].name));
            }
            at = parents[i];
        }
    }
    Ok(parents)
}

pub fn compile_rig(spec: RigSpec) -> Result<(Rig, Vec<String>), String> {
    if spec.parts.is_empty() {
        return Err("no part in \"parts\"".into());
    }
    let parents = parents(&spec.parts)?;
    for (name, pose) in &spec.poses {
        check_name(name)?;
        if let Some(n) = pose
            .keys()
            .find(|n| spec.parts.iter().all(|p| p.name != **n))
        {
            return Err(format!("pose {name}: unknown part \"{n}\""));
        }
        // Beyond this, the preview image would be oversized.
        if pose.values().any(|m| m.pos.iter().any(|v| v.abs() > 256.0)) {
            return Err(format!("pose {name}: \"pos\" is limited to 256 voxels"));
        }
    }

    for (name, anim) in &spec.animations {
        check_name(name)?;
        if anim.poses.is_empty() {
            return Err(format!("animation {name}: no pose"));
        }
        if let Some(p) = anim.poses.iter().find(|p| !spec.poses.contains_key(*p)) {
            return Err(format!("animation {name}: unknown pose \"{p}\""));
        }
        if !(0.1..=10.0).contains(&anim.duration) {
            return Err(format!("animation {name}: duration must be between 0.1 and 10 s"));
        }
    }

    let mut assembled = VoxelGrid::new(spec.size)?;
    let mut rgba = [0u8; 1024];
    let mut warnings = Vec::new();
    let mut pieces: Vec<Piece> = Vec::new();
    for (part, parent) in spec.parts.into_iter().zip(parents) {
        let name = part.name;
        let pivot = match part.pivot {
            Some(p) => p,
            None if parent.is_none() => {
                [spec.size[0] as f32 / 2.0, spec.size[1] as f32 / 2.0, 0.0]
            }
            None => return Err(format!("{name}: \"pivot\" is required with a parent")),
        };
        let (grid, colors, warned) = compile_spec(&VoxSpec {
            size: spec.size,
            palette: spec.palette.clone(),
            ops: part.ops,
        })
        .map_err(|e| format!("{name}: {e}"))?;
        rgba = colors;
        warnings.extend(warned.into_iter().map(|w| format!("{name}: {w}")));
        if grid.bbox().is_none() {
            return Err(format!("{name}: empty part"));
        }
        for other in &pieces {
            let shared = grid
                .data
                .iter()
                .zip(&other.grid.data)
                .filter(|&(&a, &b)| a != 0 && b != 0)
                .count();
            if shared > 0 {
                warnings.push(format!("{name} overlaps {}: {shared} voxels", other.name));
            }
        }
        for (dst, &src) in assembled.data.iter_mut().zip(&grid.data) {
            if src != 0 {
                *dst = src;
            }
        }
        pieces.push(Piece {
            name,
            parent,
            pivot,
            grid,
        });
    }
    let rig = Rig {
        pieces,
        assembled,
        rgba,
        poses: spec.poses,
        animations: spec.animations,
    };
    Ok((rig, warnings))
}

/// Grid cropped to the part's bounding box, and its minimum corner.
pub fn crop(piece: &Piece) -> Result<(VoxelGrid, [usize; 3]), String> {
    let (lo, hi) = piece.grid.bbox().ok_or("empty part")?;
    let mut out = VoxelGrid::new(std::array::from_fn(|a| hi[a] - lo[a] + 1))?;
    for z in 0..out.sz {
        for y in 0..out.sy {
            for x in 0..out.sx {
                let i = out.idx(x, y, z);
                out.data[i] = piece.grid.get(lo[0] + x, lo[1] + y, lo[2] + z);
            }
        }
    }
    Ok((out, lo))
}

/// Content of rig.json; paths are names of sibling files.
pub fn skeleton(rig: &Rig) -> Result<Value, String> {
    let mut parts = Vec::new();
    for piece in &rig.pieces {
        let (grid, origin) = crop(piece)?;
        let parent = piece.parent.map(|i| &rig.pieces[i]);
        let base = parent.map_or([0.0; 3], |p| p.pivot);
        parts.push(json!({
            "name": piece.name,
            "vox": format!("{}.vox", piece.name),
            "parent": parent.map(|p| &p.name),
            "pivot": piece.pivot,
            "translation": std::array::from_fn::<f32, 3, _>(|a| piece.pivot[a] - base[a]),
            "offset": std::array::from_fn::<f32, 3, _>(|a| origin[a] as f32 - piece.pivot[a]),
            "size": [grid.sx, grid.sy, grid.sz],
        }));
    }
    Ok(json!({ "parts": parts }))
}

/// q = m·p + t
#[derive(Clone, Copy)]
struct Transform {
    m: [[f32; 3]; 3],
    t: [f32; 3],
}

impl Transform {
    fn apply(&self, p: [f32; 3]) -> [f32; 3] {
        std::array::from_fn(|r| (0..3).map(|c| self.m[r][c] * p[c]).sum::<f32>() + self.t[r])
    }

    /// Rotation in degrees around X then Y then Z, centered on `pivot`.
    fn around(pivot: [f32; 3], pose: [f32; 3]) -> Self {
        let [(sx, cx), (sy, cy), (sz, cz)] = pose.map(|a| a.to_radians().sin_cos());
        let m = [
            [cz * cy, cz * sy * sx - sz * cx, cz * sy * cx + sz * sx],
            [sz * cy, sz * sy * sx + cz * cx, sz * sy * cx - cz * sx],
            [-sy, cy * sx, cy * cx],
        ];
        let turned = Transform { m, t: [0.0; 3] }.apply(pivot);
        Transform {
            m,
            t: std::array::from_fn(|a| pivot[a] - turned[a]),
        }
    }

    /// `self` applied after `local`.
    fn compose(&self, local: &Transform) -> Self {
        let m = std::array::from_fn(|r| {
            std::array::from_fn(|c| (0..3).map(|k| self.m[r][k] * local.m[k][c]).sum())
        });
        Transform {
            m,
            t: self.apply(local.t),
        }
    }
}

fn world(rig: &Rig, i: usize, pose: &Pose) -> Transform {
    let piece = &rig.pieces[i];
    let step = pose.get(&piece.name).copied().unwrap_or_default();
    let mut local = Transform::around(piece.pivot, step.rot);
    local.t = std::array::from_fn(|a| local.t[a] + step.pos[a]);
    match piece.parent {
        Some(p) => world(rig, p, pose).compose(&local),
        None => local,
    }
}

/// Pose at time `cycle` (1.0 = one full loop), eased as it nears each pose.
pub fn sample(rig: &Rig, anim: &Animation, cycle: f32) -> Pose {
    let keys = anim.poses.len();
    let t = cycle.fract() * keys as f32;
    let ease = t.fract() * t.fract() * (3.0 - 2.0 * t.fract());
    let from = &rig.poses[&anim.poses[t as usize % keys]];
    let to = &rig.poses[&anim.poses[(t as usize + 1) % keys]];
    rig.pieces
        .iter()
        .map(|piece| {
            let a = from.get(&piece.name).copied().unwrap_or_default();
            let b = to.get(&piece.name).copied().unwrap_or_default();
            let lerp = |a: [f32; 3], b: [f32; 3]| std::array::from_fn(|k| a[k] + (b[k] - a[k]) * ease);
            let mix = Move {
                rot: lerp(a.rot, b.rot),
                pos: lerp(a.pos, b.pos),
            };
            (piece.name.clone(), mix)
        })
        .collect()
}

/// Frames of one cycle and the duration of a frame in ms.
pub fn frames(rig: &Rig, anim: &Animation) -> (Vec<Pose>, u16) {
    let count = ((anim.duration * FPS).round() as usize).max(anim.poses.len());
    let out = (0..count)
        .map(|i| sample(rig, anim, i as f32 / count as f32))
        .collect();
    (out, (anim.duration * 1000.0 / count as f32).round() as u16)
}

/// Visible faces of each part, rotated with it around its pivot.
pub fn faces(rig: &Rig, pose: &Pose) -> Vec<Face> {
    let mut out = Vec::new();
    for (i, piece) in rig.pieces.iter().enumerate() {
        let tf = world(rig, i, pose);
        let turn = Transform { t: [0.0; 3], ..tf };
        out.extend(grid_faces(&piece.grid).into_iter().map(|f| Face {
            corners: f.corners.map(|c| tf.apply(c)),
            normal: turn.apply(f.normal),
            color: f.color,
        }));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rig(parts: Value) -> Result<(Rig, Vec<String>), String> {
        let spec = json!({"size": [4, 4, 4], "palette": {"a": "#ff0000"}, "parts": parts});
        compile_rig(serde_json::from_value(spec).unwrap())
    }

    #[test]
    fn swings_a_limb_forward_around_its_pivot_and_rejects_cycles() {
        let torso = json!({"name": "torso", "ops": [{"op":"voxel","pos":[0,0,0],"color":"a"}]});
        let arm = json!({"name": "arm", "parent": "torso", "pivot": [2.5, 2.5, 2.5],
            "ops": [{"op":"box","min":[2,2,1],"max":[2,2,2],"color":"a"}]});
        let (built, _) = rig(json!([torso, arm])).unwrap();
        let swing = Move {
            rot: [-90.0, 0.0, 0.0],
            pos: [0.0; 3],
        };
        let posed = faces(&built, &Pose::from([("arm".into(), swing)]));
        // Above the torso only the arm remains, now pointing to -Y.
        let front = posed
            .iter()
            .flat_map(|f| f.corners)
            .filter(|c| c[2] > 1.5)
            .fold(f32::MAX, |m, c| m.min(c[1]));
        assert!((front - 1.0).abs() < 1e-3);

        let cycle = json!([{"name":"a","parent":"a","pivot":[0,0,0],"ops":[]}]);
        assert!(rig(cycle).is_err());

        let anim = Animation {
            poses: vec!["a".into(), "b".into()],
            duration: 0.5,
        };
        let mut built = built;
        built.poses = BTreeMap::from([
            ("a".into(), Pose::new()),
            ("b".into(), Pose::from([("arm".into(), swing)])),
        ]);
        let (steps, ms) = frames(&built, &anim);
        assert_eq!((steps.len(), ms), (12, 42));
        assert_eq!(steps[6]["arm"], swing);

        let lifted: Move = serde_json::from_value(json!({"pos": [0, 0, 2]})).unwrap();
        let up = faces(&built, &Pose::from([("torso".into(), lifted)]));
        // The arm, a child of the torso, goes up with it.
        let top = up.iter().flat_map(|f| f.corners).fold(0.0, |m, c| c[2].max(m));
        assert_eq!(top, 5.0);
    }
}
