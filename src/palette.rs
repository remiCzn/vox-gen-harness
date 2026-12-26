use std::collections::BTreeMap;

use crate::{
    grid::VoxelGrid,
    types::{Vec3, VoxOp, VoxSpec},
};
use serde::Deserialize;

pub fn parse_hex(hex: &str) -> Result<[u8; 4], String> {
    let clean = hex.trim_start_matches('#');
    if (clean.len() != 6 && clean.len() != 8) || !clean.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("Couleur hex invalide : {hex}"));
    }
    let byte = |i| u8::from_str_radix(&clean[i..i + 2], 16).map_err(|e| e.to_string());
    let r = byte(0)?;
    let g = byte(2)?;
    let b = byte(4)?;
    let a = if clean.len() == 8 { byte(6)? } else { 255 };
    Ok([r, g, b, a])
}

pub type Compiled = (VoxelGrid, [u8; 1024], Vec<String>);

/// Étendue des voxels visés par l'op, avant découpe par la grille.
fn extent(op: &VoxOp) -> Option<(Vec3, Vec3)> {
    match *op {
        VoxOp::Box { min, max, .. }
        | VoxOp::HollowBox { min, max, .. }
        | VoxOp::Subtract { min, max } => Some((
            std::array::from_fn(|i| min[i].min(max[i])),
            std::array::from_fn(|i| min[i].max(max[i])),
        )),
        VoxOp::Cylinder {
            center: [cx, cy],
            z_min,
            z_max,
            radius,
            ..
        } => Some((
            [(cx - radius).ceil() as i32, (cy - radius).ceil() as i32, z_min.min(z_max)],
            [(cx + radius).floor() as i32, (cy + radius).floor() as i32, z_min.max(z_max)],
        )),
        VoxOp::Sphere { center, radius, .. } => Some((
            center.map(|c| (c - radius).ceil() as i32),
            center.map(|c| (c + radius).floor() as i32),
        )),
        VoxOp::Voxel { pos, .. } => Some((pos, pos)),
        VoxOp::Mirror { .. } => None,
    }
}

pub fn compile_spec(spec: &VoxSpec) -> Result<Compiled, String> {
    if spec.palette.len() > 255 {
        return Err("La palette .vox ne peut pas dépasser 255 couleurs.".into());
    }

    let mut grid = VoxelGrid::new(spec.size)?;
    let mut color_to_idx = BTreeMap::new();
    let mut rgba = [0u8; 256 * 4];

    for (i, (name, hex)) in spec.palette.iter().enumerate() {
        let color_idx = (i + 1) as u8;
        color_to_idx.insert(name.as_str(), color_idx);
        let [r, g, b, a] = parse_hex(hex)?;
        rgba[i * 4..i * 4 + 4].copy_from_slice(&[r, g, b, a]);
    }

    let resolve = |name: &str| -> Result<u8, String> {
        color_to_idx
            .get(name)
            .copied()
            .ok_or_else(|| format!("Couleur inconnue dans la palette : \"{name}\""))
    };

    let mut warnings = Vec::new();
    for (i, raw) in spec.ops.iter().enumerate() {
        let fail = |e: String| format!("op #{i} {raw} : {e}");
        let op = VoxOp::deserialize(raw).map_err(|e| fail(e.to_string()))?;
        let resolve = |name: &str| resolve(name).map_err(fail);

        if let VoxOp::HollowBox { thickness, .. } = op
            && thickness < 1
        {
            return Err(fail("thickness doit être >= 1".into()));
        }
        if let VoxOp::Cylinder { radius, .. } | VoxOp::Sphere { radius, .. } = op
            && radius < 0.0
        {
            return Err(fail("radius doit être >= 0".into()));
        }
        if let Some((lo, hi)) = extent(&op) {
            let size = [grid.sx, grid.sy, grid.sz];
            if (0..3).any(|a| lo[a] < 0 || hi[a] >= size[a] as i32) {
                warnings.push(format!("op #{i} dépasse la grille (découpée) : {raw}"));
            }
        }

        match &op {
            VoxOp::Box { min, max, color } => grid.fill_box(*min, *max, resolve(color)?),
            VoxOp::HollowBox {
                min,
                max,
                color,
                thickness,
            } => grid.hollow_box(*min, *max, resolve(color)?, *thickness),
            VoxOp::Cylinder {
                center,
                z_min,
                z_max,
                radius,
                color,
            } => grid.cylinder(*center, *z_min, *z_max, *radius, resolve(color)?),
            VoxOp::Sphere {
                center,
                radius,
                color,
            } => grid.sphere(*center, *radius, resolve(color)?),
            VoxOp::Subtract { min, max } => grid.fill_box(*min, *max, 0),
            VoxOp::Voxel { pos, color } => grid.set(pos[0], pos[1], pos[2], resolve(color)?),
            VoxOp::Mirror { axis } => grid.mirror(axis),
        }
    }

    Ok((grid, rgba, warnings))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn compile(ops: &str) -> Result<Compiled, String> {
        let json = format!(r##"{{"size":[4,4,4],"palette":{{"a":"#ff0000"}},"ops":{ops}}}"##);
        compile_spec(&serde_json::from_str(&json).unwrap())
    }

    #[test]
    fn rejects_typos_and_clips_huge_boxes() {
        assert!(compile(r#"[{"op":"mirror","axis":"x","oops":1}]"#).is_err());
        assert!(parse_hex("#aébcd").is_err());
        let huge = r#"[{"op":"box","min":[0,0,0],"max":[2000000000,0,0],"color":"a"}]"#;
        let (grid, _, warnings) = compile(huge).unwrap();
        assert_eq!(grid.data.iter().filter(|&&v| v != 0).count(), 4);
        assert_eq!(warnings.len(), 1);
        let ball = r#"[{"op":"sphere","center":[1,1,1],"radius":1,"color":"a"}]"#;
        let (grid, _, _) = compile(ball).unwrap();
        assert_eq!(grid.data.iter().filter(|&&v| v != 0).count(), 7);
    }
}
