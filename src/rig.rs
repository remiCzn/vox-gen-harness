// --- Personnage en morceaux : un .vox par morceau, un squelette et des poses d'aperçu ---

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use crate::{
    grid::VoxelGrid,
    palette::compile_spec,
    png_generator::{Face, grid_faces},
    types::{Animation, Part, RigSpec, VoxSpec},
};

pub type Angles = BTreeMap<String, [f32; 3]>;

const FPS: f32 = 24.0;

pub struct Piece {
    pub nom: String,
    parent: Option<usize>,
    pivot: [f32; 3],
    /// Dans le repère du personnage.
    pub grid: VoxelGrid,
}

pub struct Rig {
    pub pieces: Vec<Piece>,
    pub assembled: VoxelGrid,
    pub rgba: [u8; 1024],
    pub poses: BTreeMap<String, Angles>,
    pub animations: BTreeMap<String, Animation>,
}

// Les noms deviennent des noms de fichiers.
fn check_name(name: &str) -> Result<(), String> {
    let ok = !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    if ok {
        Ok(())
    } else {
        Err(format!("nom invalide \"{name}\" (lettres, chiffres, _ et -)"))
    }
}

fn parents(parts: &[Part]) -> Result<Vec<Option<usize>>, String> {
    let mut index = BTreeMap::new();
    for (i, part) in parts.iter().enumerate() {
        check_name(&part.nom)?;
        if index.insert(part.nom.to_lowercase(), i).is_some() {
            return Err(format!("morceau en double : {}", part.nom));
        }
    }
    let parents = parts
        .iter()
        .map(|part| match &part.parent {
            None => Ok(None),
            Some(p) => match index.get(&p.to_lowercase()) {
                Some(&i) if parts[i].nom == *p => Ok(Some(i)),
                _ => Err(format!("{} : parent inconnu \"{p}\"", part.nom)),
            },
        })
        .collect::<Result<Vec<_>, _>>()?;
    for start in 0..parts.len() {
        let mut seen = BTreeSet::new();
        let mut at = Some(start);
        while let Some(i) = at {
            if !seen.insert(i) {
                return Err(format!("cycle de parents autour de {}", parts[i].nom));
            }
            at = parents[i];
        }
    }
    Ok(parents)
}

pub fn compile_rig(spec: RigSpec) -> Result<(Rig, Vec<String>), String> {
    if spec.parts.is_empty() {
        return Err("aucun morceau dans \"parts\"".into());
    }
    let parents = parents(&spec.parts)?;
    for (pose, angles) in &spec.poses {
        check_name(pose)?;
        if let Some(n) = angles
            .keys()
            .find(|n| spec.parts.iter().all(|p| p.nom != **n))
        {
            return Err(format!("pose {pose} : morceau inconnu \"{n}\""));
        }
    }

    for (name, anim) in &spec.animations {
        check_name(name)?;
        if anim.poses.is_empty() {
            return Err(format!("animation {name} : aucune pose"));
        }
        if let Some(p) = anim.poses.iter().find(|p| !spec.poses.contains_key(*p)) {
            return Err(format!("animation {name} : pose inconnue \"{p}\""));
        }
        if !(0.1..=10.0).contains(&anim.duree) {
            return Err(format!("animation {name} : duree doit être entre 0.1 et 10 s"));
        }
    }

    let mut assembled = VoxelGrid::new(spec.size)?;
    let mut rgba = [0u8; 1024];
    let mut warnings = Vec::new();
    let mut pieces: Vec<Piece> = Vec::new();
    for (part, parent) in spec.parts.into_iter().zip(parents) {
        let nom = part.nom;
        let pivot = match part.pivot {
            Some(p) => p,
            None if parent.is_none() => {
                [spec.size[0] as f32 / 2.0, spec.size[1] as f32 / 2.0, 0.0]
            }
            None => return Err(format!("{nom} : \"pivot\" obligatoire avec un parent")),
        };
        let (grid, colors, warned) = compile_spec(&VoxSpec {
            size: spec.size,
            palette: spec.palette.clone(),
            ops: part.ops,
        })
        .map_err(|e| format!("{nom} : {e}"))?;
        rgba = colors;
        warnings.extend(warned.into_iter().map(|w| format!("{nom} : {w}")));
        if grid.bbox().is_none() {
            return Err(format!("{nom} : morceau vide"));
        }
        for other in &pieces {
            let shared = grid
                .data
                .iter()
                .zip(&other.grid.data)
                .filter(|&(&a, &b)| a != 0 && b != 0)
                .count();
            if shared > 0 {
                warnings.push(format!("{nom} chevauche {} : {shared} voxels", other.nom));
            }
        }
        for (dst, &src) in assembled.data.iter_mut().zip(&grid.data) {
            if src != 0 {
                *dst = src;
            }
        }
        pieces.push(Piece {
            nom,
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

/// Grille rognée à la boîte englobante du morceau, et son coin minimal.
pub fn crop(piece: &Piece) -> Result<(VoxelGrid, [usize; 3]), String> {
    let (lo, hi) = piece.grid.bbox().ok_or("morceau vide")?;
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

/// Contenu de rig.json ; les chemins sont des noms de fichiers voisins.
pub fn skeleton(rig: &Rig) -> Result<Value, String> {
    let mut parts = Vec::new();
    for piece in &rig.pieces {
        let (grid, origine) = crop(piece)?;
        let parent = piece.parent.map(|i| &rig.pieces[i]);
        let base = parent.map_or([0.0; 3], |p| p.pivot);
        parts.push(json!({
            "nom": piece.nom,
            "vox": format!("{}.vox", piece.nom),
            "parent": parent.map(|p| &p.nom),
            "pivot": piece.pivot,
            "translation": std::array::from_fn::<f32, 3, _>(|a| piece.pivot[a] - base[a]),
            "offset": std::array::from_fn::<f32, 3, _>(|a| origine[a] as f32 - piece.pivot[a]),
            "taille": [grid.sx, grid.sy, grid.sz],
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

    /// Rotation en degrés autour de X puis Y puis Z, centrée sur `pivot`.
    fn around(pivot: [f32; 3], angles: [f32; 3]) -> Self {
        let [(sx, cx), (sy, cy), (sz, cz)] = angles.map(|a| a.to_radians().sin_cos());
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

    /// `self` appliquée après `local`.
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

fn world(rig: &Rig, i: usize, angles: &BTreeMap<String, [f32; 3]>) -> Transform {
    let piece = &rig.pieces[i];
    let angle = angles.get(&piece.nom).copied().unwrap_or_default();
    let local = Transform::around(piece.pivot, angle);
    match piece.parent {
        Some(p) => world(rig, p, angles).compose(&local),
        None => local,
    }
}

/// Angles à l'instant `cycle` (1.0 = un tour complet), amortis à l'approche de chaque pose.
pub fn sample(rig: &Rig, anim: &Animation, cycle: f32) -> Angles {
    let keys = anim.poses.len();
    let t = cycle.fract() * keys as f32;
    let ease = t.fract() * t.fract() * (3.0 - 2.0 * t.fract());
    let from = &rig.poses[&anim.poses[t as usize % keys]];
    let to = &rig.poses[&anim.poses[(t as usize + 1) % keys]];
    rig.pieces
        .iter()
        .map(|piece| {
            let a = from.get(&piece.nom).copied().unwrap_or_default();
            let b = to.get(&piece.nom).copied().unwrap_or_default();
            let mix = std::array::from_fn(|k| a[k] + (b[k] - a[k]) * ease);
            (piece.nom.clone(), mix)
        })
        .collect()
}

/// Images d'un cycle et durée d'une image en ms.
pub fn frames(rig: &Rig, anim: &Animation) -> (Vec<Angles>, u16) {
    let count = ((anim.duree * FPS).round() as usize).max(anim.poses.len());
    let out = (0..count)
        .map(|i| sample(rig, anim, i as f32 / count as f32))
        .collect();
    (out, (anim.duree * 1000.0 / count as f32).round() as u16)
}

/// Faces visibles de chaque morceau, tournées avec lui autour de son pivot.
pub fn faces(rig: &Rig, angles: &Angles) -> Vec<Face> {
    let mut out = Vec::new();
    for (i, piece) in rig.pieces.iter().enumerate() {
        let tf = world(rig, i, angles);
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
        let torso = json!({"nom": "torse", "ops": [{"op":"voxel","pos":[0,0,0],"color":"a"}]});
        let arm = json!({"nom": "bras", "parent": "torse", "pivot": [2.5, 2.5, 2.5],
            "ops": [{"op":"box","min":[2,2,1],"max":[2,2,2],"color":"a"}]});
        let (built, _) = rig(json!([torso, arm])).unwrap();
        let posed = faces(&built, &Angles::from([("bras".into(), [-90.0, 0.0, 0.0])]));
        // Au-dessus du torse il ne reste que le bras, qui pointe désormais vers -Y.
        let front = posed
            .iter()
            .flat_map(|f| f.corners)
            .filter(|c| c[2] > 1.5)
            .fold(f32::MAX, |m, c| m.min(c[1]));
        assert!((front - 1.0).abs() < 1e-3);

        let cycle = json!([{"nom":"a","parent":"a","pivot":[0,0,0],"ops":[]}]);
        assert!(rig(cycle).is_err());

        let anim = Animation {
            poses: vec!["a".into(), "b".into()],
            duree: 0.5,
        };
        let mut built = built;
        built.poses = BTreeMap::from([
            ("a".into(), Angles::new()),
            ("b".into(), Angles::from([("bras".into(), [-90.0, 0.0, 0.0])])),
        ]);
        let (steps, ms) = frames(&built, &anim);
        assert_eq!((steps.len(), ms), (12, 42));
        assert_eq!(steps[6]["bras"], [-90.0, 0.0, 0.0]);
    }
}
