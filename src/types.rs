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
    pub palette: BTreeMap<String, String>, // BTreeMap = deterministic indexing
    // Value, to deserialize op by op and locate the error
    pub ops: Vec<serde_json::Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SceneSpec {
    pub tile: usize,
    pub objects: Vec<serde_json::Value>,
}

/// Either `cell`, or the area `from`..`to` (bounds included).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Placement {
    pub asset: String,
    pub cell: Option<Vec3>,
    pub from: Option<Vec3>,
    pub to: Option<Vec3>,
    #[serde(default)]
    pub rot: i32,
    /// Animation played in the preview, read from the .json next to the asset.
    pub anim: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RigSpec {
    pub size: [usize; 3],
    pub palette: BTreeMap<String, String>,
    pub parts: Vec<Part>,
    /// Movement of each part, for the preview only.
    #[serde(default)]
    pub poses: BTreeMap<String, BTreeMap<String, Move>>,
    #[serde(default)]
    pub animations: BTreeMap<String, Animation>,
}

/// Poses played in a loop, for the preview only.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Animation {
    pub poses: Vec<String>,
    /// Duration of one cycle in seconds.
    pub duration: f32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    pub name: String,
    pub parent: Option<String>,
    pub pivot: Option<[f32; 3]>,
    pub ops: Vec<serde_json::Value>,
}

/// Rotation in degrees around the pivot, then translation in voxels.
#[derive(Deserialize, Clone, Copy, Default, PartialEq, Debug)]
#[serde(from = "RawMove")]
pub struct Move {
    pub rot: [f32; 3],
    pub pos: [f32; 3],
}

#[derive(Deserialize)]
#[serde(
    untagged,
    expecting = "expected [rx,ry,rz] or {\"rot\":[rx,ry,rz], \"pos\":[x,y,z]}"
)]
enum RawMove {
    Rot([f32; 3]),
    Full(FullMove),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FullMove {
    #[serde(default)]
    rot: [f32; 3],
    #[serde(default)]
    pos: [f32; 3],
}

impl From<RawMove> for Move {
    fn from(raw: RawMove) -> Self {
        match raw {
            RawMove::Rot(rot) => Move { rot, pos: [0.0; 3] },
            RawMove::Full(FullMove { rot, pos }) => Move { rot, pos },
        }
    }
}
