// --- DSL ---

use std::collections::BTreeMap;

use serde::Deserialize;

pub type Vec3 = [i32; 3];

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Axis {
    X,
    Y,
    Z,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum VoxOp {
    Box {
        min: Vec3,
        max: Vec3,
        color: String,
    },
    HollowBox {
        min: Vec3,
        max: Vec3,
        color: String,
        #[serde(default = "default_thickness")]
        thickness: i32,
    },
    Cylinder {
        center: [f32; 2],
        z_min: i32,
        z_max: i32,
        radius: f32,
        color: String,
    },
    Sphere {
        center: [f32; 3],
        radius: f32,
        color: String,
    },
    Subtract {
        min: Vec3,
        max: Vec3,
    },
    Voxel {
        pos: Vec3,
        color: String,
    },
    Mirror {
        axis: Axis,
    },
}

pub fn default_thickness() -> i32 {
    1
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VoxSpec {
    pub size: [usize; 3],
    pub palette: BTreeMap<String, String>, // BTreeMap = indexation déterministe
    // Value pour désérialiser op par op et situer l'erreur
    pub ops: Vec<serde_json::Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SceneSpec {
    pub tile: usize,
    pub objets: Vec<serde_json::Value>,
}

/// Soit `case`, soit la zone `de`..`a` (bornes incluses).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Placement {
    pub asset: String,
    pub case: Option<Vec3>,
    pub de: Option<Vec3>,
    pub a: Option<Vec3>,
    #[serde(default)]
    pub rot: i32,
}
