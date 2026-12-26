// --- Grille 3D ---

use crate::types::{Axis, Vec3};

// Borne les boucles à la grille : des coordonnées énormes ne doivent pas bloquer.
fn clip(lo: i32, hi: i32, size: usize) -> std::ops::RangeInclusive<i32> {
    lo.max(0)..=hi.min(size as i32 - 1)
}

#[derive(Clone)]
pub struct VoxelGrid {
    pub sx: usize,
    pub sy: usize,
    pub sz: usize,
    pub data: Vec<u8>,
}

impl VoxelGrid {
    pub fn new([sx, sy, sz]: [usize; 3]) -> Result<Self, String> {
        if !(1..=256).contains(&sx) || !(1..=256).contains(&sy) || !(1..=256).contains(&sz) {
            return Err(format!(
                "Taille invalide [{sx}, {sy}, {sz}] (1..=256 par axe)"
            ));
        }
        Ok(Self {
            sx,
            sy,
            sz,
            data: vec![0; sx * sy * sz],
        })
    }

    #[inline]
    pub fn idx(&self, x: usize, y: usize, z: usize) -> usize {
        x + self.sx * (y + self.sy * z)
    }

    #[inline]
    pub fn get(&self, x: usize, y: usize, z: usize) -> u8 {
        self.data[self.idx(x, y, z)]
    }

    #[inline]
    pub fn set(&mut self, x: i32, y: i32, z: i32, color: u8) {
        if x >= 0 && y >= 0 && z >= 0 {
            let (ux, uy, uz) = (x as usize, y as usize, z as usize);
            if ux < self.sx && uy < self.sy && uz < self.sz {
                let i = self.idx(ux, uy, uz);
                self.data[i] = color;
            }
        }
    }

    pub fn fill_box(&mut self, min: Vec3, max: Vec3, color: u8) {
        let (x0, x1) = (min[0].min(max[0]), min[0].max(max[0]));
        let (y0, y1) = (min[1].min(max[1]), min[1].max(max[1]));
        let (z0, z1) = (min[2].min(max[2]), min[2].max(max[2]));

        for z in clip(z0, z1, self.sz) {
            for y in clip(y0, y1, self.sy) {
                for x in clip(x0, x1, self.sx) {
                    self.set(x, y, z, color);
                }
            }
        }
    }

    pub fn hollow_box(&mut self, min: Vec3, max: Vec3, color: u8, thickness: i32) {
        let (x0, x1) = (min[0].min(max[0]), min[0].max(max[0]));
        let (y0, y1) = (min[1].min(max[1]), min[1].max(max[1]));
        let (z0, z1) = (min[2].min(max[2]), min[2].max(max[2]));

        for z in clip(z0, z1, self.sz) {
            for y in clip(y0, y1, self.sy) {
                for x in clip(x0, x1, self.sx) {
                    let is_shell = [(x, x0, x1), (y, y0, y1), (z, z0, z1)]
                        .iter()
                        .any(|&(v, lo, hi)| {
                            v.saturating_sub(lo) < thickness || hi.saturating_sub(v) < thickness
                        });
                    if is_shell {
                        self.set(x, y, z, color);
                    }
                }
            }
        }
    }

    pub fn cylinder(&mut self, center: [f32; 2], z_min: i32, z_max: i32, radius: f32, color: u8) {
        let [cx, cy] = center;
        let r2 = radius * radius;
        let x0 = (cx - radius).floor() as i32;
        let x1 = (cx + radius).ceil() as i32;
        let y0 = (cy - radius).floor() as i32;
        let y1 = (cy + radius).ceil() as i32;

        for z in clip(z_min.min(z_max), z_min.max(z_max), self.sz) {
            for y in clip(y0, y1, self.sy) {
                for x in clip(x0, x1, self.sx) {
                    let dx = x as f32 - cx;
                    let dy = y as f32 - cy;
                    if dx * dx + dy * dy <= r2 {
                        self.set(x, y, z, color);
                    }
                }
            }
        }
    }

    pub fn sphere(&mut self, center: [f32; 3], radius: f32, color: u8) {
        let range = |a: usize, size| {
            let (lo, hi) = ((center[a] - radius).ceil(), (center[a] + radius).floor());
            clip(lo as i32, hi as i32, size)
        };
        for z in range(2, self.sz) {
            for y in range(1, self.sy) {
                for x in range(0, self.sx) {
                    let d = [x, y, z].map(|v| v as f32);
                    let d2: f32 = (0..3).map(|a| (d[a] - center[a]).powi(2)).sum();
                    if d2 <= radius * radius {
                        self.set(x, y, z, color);
                    }
                }
            }
        }
    }

    /// Boîte englobante des voxels remplis, `None` si le modèle est vide.
    pub fn bbox(&self) -> Option<([usize; 3], [usize; 3])> {
        let mut bbox: Option<([usize; 3], [usize; 3])> = None;
        for (i, _) in self.data.iter().enumerate().filter(|&(_, &v)| v != 0) {
            let p = [i % self.sx, i / self.sx % self.sy, i / (self.sx * self.sy)];
            let (lo, hi) = bbox.get_or_insert((p, p));
            for a in 0..3 {
                lo[a] = lo[a].min(p[a]);
                hi[a] = hi[a].max(p[a]);
            }
        }
        bbox
    }

    pub fn mirror(&mut self, axis: &Axis) {
        let snapshot = self.data.clone();
        for z in 0..self.sz {
            for y in 0..self.sy {
                for x in 0..self.sx {
                    let v = snapshot[self.idx(x, y, z)];
                    if v == 0 {
                        continue;
                    }
                    let (mx, my, mz) = match axis {
                        Axis::X => (self.sx - 1 - x, y, z),
                        Axis::Y => (x, self.sy - 1 - y, z),
                        Axis::Z => (x, y, self.sz - 1 - z),
                    };
                    if self.get(mx, my, mz) == 0 {
                        let i = self.idx(mx, my, mz);
                        self.data[i] = v;
                    }
                }
            }
        }
    }
}
