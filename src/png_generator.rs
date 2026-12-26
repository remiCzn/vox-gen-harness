// --- Aperçu PNG isométrique ---

use std::{fs, io};

use crate::grid::VoxelGrid;

pub fn shade(rgba: [u8; 4], factor: f32) -> [u8; 4] {
    [
        (rgba[0] as f32 * factor).min(255.0) as u8,
        (rgba[1] as f32 * factor).min(255.0) as u8,
        (rgba[2] as f32 * factor).min(255.0) as u8,
        255,
    ]
}

pub fn fill_triangle(
    buf: &mut [u8],
    w: i32,
    h: i32,
    a: (i32, i32),
    b: (i32, i32),
    c: (i32, i32),
    col: [u8; 4],
) {
    let min_x = a.0.min(b.0).min(c.0).max(0);
    let max_x = a.0.max(b.0).max(c.0).min(w - 1);
    let min_y = a.1.min(b.1).min(c.1).max(0);
    let max_y = a.1.max(b.1).max(c.1).min(h - 1);

    let edge = |p0: (i32, i32), p1: (i32, i32), p: (i32, i32)| -> i32 {
        (p.0 - p0.0) * (p1.1 - p0.1) - (p.1 - p0.1) * (p1.0 - p0.0)
    };

    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let e0 = edge(a, b, (x, y));
            let e1 = edge(b, c, (x, y));
            let e2 = edge(c, a, (x, y));
            let inside = (e0 >= 0 && e1 >= 0 && e2 >= 0) || (e0 <= 0 && e1 <= 0 && e2 <= 0);
            if inside {
                let idx = ((y * w + x) * 4) as usize;
                buf[idx..idx + 4].copy_from_slice(&col);
            }
        }
    }
}

pub fn fill_quad(
    buf: &mut [u8],
    w: i32,
    h: i32,
    p0: (i32, i32),
    p1: (i32, i32),
    p2: (i32, i32),
    p3: (i32, i32),
    col: [u8; 4],
) {
    fill_triangle(buf, w, h, p0, p1, p2, col);
    fill_triangle(buf, w, h, p0, p2, p3, col);
}

/// La grille telle que vue par la caméra `view` (0..4). Le dessin montre les faces
/// locales +y à gauche et +x à droite, d'où un changement d'axes à déterminant -1.
fn view_grid(grid: &VoxelGrid, view: usize) -> Result<VoxelGrid, String> {
    let (sx, sy) = (grid.sx, grid.sy);
    let (w, d) = if view % 2 == 0 { (sx, sy) } else { (sy, sx) };
    let mut out = VoxelGrid::new([w, d, grid.sz])?;
    for z in 0..grid.sz {
        for y in 0..sy {
            for x in 0..sx {
                let (lx, ly) = match view {
                    0 => (x, sy - 1 - y),
                    1 => (y, x),
                    2 => (sx - 1 - x, y),
                    _ => (sy - 1 - y, sx - 1 - x),
                };
                let i = out.idx(lx, ly, z);
                out.data[i] = grid.get(x, y, z);
            }
        }
    }
    Ok(out)
}

fn draw_view(grid: &VoxelGrid, rgba: &[u8; 1024]) -> (Vec<u8>, i32, i32) {
    // Auto-scale pour viser ~512px sur le plus grand côté
    let max_span = (grid.sx + grid.sy).max(grid.sz * 2).max(1) as i32;
    let hw = (480 / max_span).clamp(4, 24); // demi-largeur d'un voxel
    let hh = (hw / 2).max(2); // demi-hauteur isométrique
    let vh = hw; // hauteur verticale (Z)
    let pad = 16;

    let w = (grid.sx + grid.sy) as i32 * hw + pad * 2;
    let h = (grid.sx + grid.sy) as i32 * hh + grid.sz as i32 * vh + pad * 2;
    let origin_x = grid.sy as i32 * hw + pad;
    let origin_y = grid.sz as i32 * vh + pad;

    let proj = |vx: i32, vy: i32, vz: i32| -> (i32, i32) {
        (
            origin_x + (vx - vy) * hw,
            origin_y + (vx + vy) * hh - vz * vh,
        )
    };

    // Fond neutre sombre (#1e1e24)
    let mut buf = vec![0u8; (w * h * 4) as usize];
    for px in buf.chunks_exact_mut(4) {
        px.copy_from_slice(&BACKGROUND);
    }

    // Parcours arrière -> avant (algorithme du peintre exact en isométrique)
    for z in 0..grid.sz {
        for y in 0..grid.sy {
            for x in 0..grid.sx {
                let c = grid.get(x, y, z);
                if c == 0 {
                    continue;
                }
                // Culling simple : ignore les voxels totalement masqués devant
                if x + 1 < grid.sx
                    && y + 1 < grid.sy
                    && z + 1 < grid.sz
                    && grid.get(x + 1, y, z) != 0
                    && grid.get(x, y + 1, z) != 0
                    && grid.get(x, y, z + 1) != 0
                {
                    continue;
                }

                let ci = (c as usize - 1) * 4;
                let base = [rgba[ci], rgba[ci + 1], rgba[ci + 2], 255];

                let (xi, yi, zi) = (x as i32, y as i32, z as i32);
                let top_back = proj(xi, yi, zi + 1);
                let top_right = proj(xi + 1, yi, zi + 1);
                let top_front = proj(xi + 1, yi + 1, zi + 1);
                let top_left = proj(xi, yi + 1, zi + 1);
                let bot_right = proj(xi + 1, yi, zi);
                let bot_front = proj(xi + 1, yi + 1, zi);
                let bot_left = proj(xi, yi + 1, zi);

                fill_quad(
                    &mut buf,
                    w,
                    h,
                    top_back,
                    top_right,
                    top_front,
                    top_left,
                    shade(base, 1.0),
                );
                fill_quad(
                    &mut buf,
                    w,
                    h,
                    top_left,
                    top_front,
                    bot_front,
                    bot_left,
                    shade(base, 0.78),
                );
                fill_quad(
                    &mut buf,
                    w,
                    h,
                    top_right,
                    top_front,
                    bot_front,
                    bot_right,
                    shade(base, 0.58),
                );
            }
        }
    }

    (buf, w, h)
}

const BACKGROUND: [u8; 4] = [30, 30, 36, 255];

/// Vue de dessus (+X à droite, +Y en haut) quadrillée tous les `tile` voxels, plus sombre en bas.
fn draw_top(grid: &VoxelGrid, rgba: &[u8; 1024], tile: usize, width: usize) -> (Vec<u8>, usize) {
    let s = ((width - 32) / grid.sx).min(768 / grid.sy).clamp(1, 16);
    let (left, pad) = ((width - grid.sx * s) / 2, 16);
    let height = grid.sy * s + pad * 2;
    let mut buf = BACKGROUND.repeat(width * height);
    let mut put = |x: usize, y: usize, col: [u8; 4]| {
        let i = ((pad + y) * width + left + x) * 4;
        buf[i..i + 4].copy_from_slice(&col);
    };
    for y in 0..grid.sy {
        for x in 0..grid.sx {
            let Some(z) = (0..grid.sz).rev().find(|&z| grid.get(x, y, z) != 0) else {
                continue;
            };
            let ci = (grid.get(x, y, z) as usize - 1) * 4;
            let base = [rgba[ci], rgba[ci + 1], rgba[ci + 2], 255];
            let col = shade(base, 0.55 + 0.45 * (z + 1) as f32 / grid.sz as f32);
            for py in 0..s {
                for px in 0..s {
                    put(x * s + px, (grid.sy - 1 - y) * s + py, col);
                }
            }
        }
    }
    let line = [240, 240, 240, 255];
    for x in (0..=grid.sx).step_by(tile) {
        for y in 0..grid.sy * s {
            put((x * s).min(grid.sx * s - 1), y, line);
        }
    }
    for y in (0..=grid.sy).step_by(tile) {
        for x in 0..grid.sx * s {
            put(x, (y * s).min(grid.sy * s - 1), line);
        }
    }
    (buf, height)
}

/// Les quatre vues en mosaïque, plus la vue de dessus quadrillée pour une scène.
fn compose(
    grid: &VoxelGrid,
    rgba: &[u8; 1024],
    tile: Option<usize>,
) -> Result<(Vec<u8>, usize, usize), String> {
    // Mosaïque 2x2 ; les quatre vues ont la même taille.
    let mut buf = Vec::new();
    let (mut w, mut h) = (0, 0);
    for row in [[0, 1], [2, 3]] {
        let (left, vw, vh) = draw_view(&view_grid(grid, row[0])?, rgba);
        let (right, _, _) = draw_view(&view_grid(grid, row[1])?, rgba);
        let line = vw as usize * 4;
        for (l, r) in left.chunks_exact(line).zip(right.chunks_exact(line)) {
            buf.extend_from_slice(l);
            buf.extend_from_slice(r);
        }
        w = vw as usize * 2;
        h += vh as usize;
    }
    if let Some(tile) = tile {
        let (top, th) = draw_top(grid, rgba, tile, w);
        buf.extend_from_slice(&top);
        h += th;
    }
    Ok((buf, w, h))
}

/// Une image, ou un APNG en boucle s'il y en a plusieurs.
fn write_png(
    path: &str,
    w: usize,
    h: usize,
    frames: &[Vec<u8>],
    delay_ms: u16,
) -> Result<(), String> {
    let fail = |e: png::EncodingError| format!("Erreur écriture PNG {path} : {e}");
    let file = fs::File::create(path).map_err(|e| format!("Erreur création PNG {path} : {e}"))?;
    let mut encoder = png::Encoder::new(io::BufWriter::new(file), w as u32, h as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    if frames.len() > 1 {
        encoder.set_animated(frames.len() as u32, 0).map_err(fail)?;
        encoder.set_frame_delay(delay_ms, 1000).map_err(fail)?;
    }
    let mut writer = encoder.write_header().map_err(fail)?;
    for frame in frames {
        writer.write_image_data(frame).map_err(fail)?;
    }
    writer.finish().map_err(fail)
}

pub fn write_image(path: &str, buf: Vec<u8>, w: usize, h: usize) -> Result<(), String> {
    write_png(path, w, h, &[buf], 0)
}

pub fn render_preview_png(
    grid: &VoxelGrid,
    rgba: &[u8; 1024],
    path: &str,
    tile: Option<usize>,
) -> Result<(), String> {
    let (buf, w, h) = compose(grid, rgba, tile)?;
    write_png(path, w, h, &[buf], 0)
}

/// Une face de voxel dans le repère du personnage, à une orientation quelconque.
#[derive(Clone)]
pub struct Face {
    pub corners: [[f32; 3]; 4],
    pub normal: [f32; 3],
    pub color: u8,
}

/// Faces de la grille qui ne touchent pas un autre voxel.
pub fn grid_faces(grid: &VoxelGrid) -> Vec<Face> {
    let mut out = Vec::new();
    let size = [grid.sx, grid.sy, grid.sz];
    for z in 0..grid.sz {
        for y in 0..grid.sy {
            for x in 0..grid.sx {
                let color = grid.get(x, y, z);
                if color == 0 {
                    continue;
                }
                let at = [x, y, z];
                for (axis, side) in (0..3).flat_map(|a| [(a, 0), (a, 1)]) {
                    let mut next = at;
                    next[axis] = (at[axis] + 2 * side).wrapping_sub(1);
                    if next[axis] < size[axis] && grid.get(next[0], next[1], next[2]) != 0 {
                        continue;
                    }
                    let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
                    let corners = [(0, 0), (1, 0), (1, 1), (0, 1)].map(|(du, dv)| {
                        let mut c = at;
                        c[axis] += side;
                        c[u] += du;
                        c[v] += dv;
                        c.map(|n| n as f32)
                    });
                    let mut normal = [0.0; 3];
                    normal[axis] = side as f32 * 2.0 - 1.0;
                    out.push(Face {
                        corners,
                        normal,
                        color,
                    });
                }
            }
        }
    }
    out
}

/// Rastérise un triangle (x, y écran, profondeur) ; le plus proche l'emporte.
fn raster(buf: &mut [u8], depth: &mut [f32], w: usize, p: [[f32; 3]; 3], col: [u8; 4]) {
    let edge = |a: [f32; 3], b: [f32; 3], x: f32, y: f32| {
        (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0])
    };
    let area = edge(p[0], p[1], p[2][0], p[2][1]);
    if area.abs() < 1e-6 {
        return;
    }
    let low = |k: usize| p[0][k].min(p[1][k]).min(p[2][k]).floor().max(0.0) as usize;
    let high = |k: usize| p[0][k].max(p[1][k]).max(p[2][k]).ceil() as usize;
    for y in low(1)..high(1).min(depth.len() / w) {
        for x in low(0)..high(0).min(w) {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let weights = [
                edge(p[1], p[2], px, py) / area,
                edge(p[2], p[0], px, py) / area,
                edge(p[0], p[1], px, py) / area,
            ];
            if weights.iter().any(|&v| v < -1e-4) {
                continue;
            }
            let d: f32 = (0..3).map(|i| weights[i] * p[i][2]).sum();
            let i = y * w + x;
            if d > depth[i] {
                depth[i] = d;
                buf[i * 4..i * 4 + 4].copy_from_slice(&col);
            }
        }
    }
}

/// Les quatre vues de géométries orientées librement, à cadrage commun, lissées en 2x2.
pub fn render_posed(frames: &[Vec<Face>], rgba: &[u8; 1024]) -> (Vec<Vec<u8>>, usize, usize) {
    let mut min = [f32::MAX; 3];
    let mut max = [f32::MIN; 3];
    for c in frames.iter().flatten().flat_map(|f| f.corners) {
        for a in 0..3 {
            min[a] = min[a].min(c[a]);
            max[a] = max[a].max(c[a]);
        }
    }
    let [dx, dy, dz] = std::array::from_fn::<f32, 3, _>(|a| max[a] - min[a]);
    let hw = (480.0 / (dx + dy).max(dz * 2.0)).floor().clamp(4.0, 24.0);
    let pad = 16.0;
    let vw = ((dx + dy) * hw + pad * 2.0).ceil() as usize;
    let vh = ((dx + dy) * hw / 2.0 + dz * hw + pad * 2.0).ceil() as usize;

    let images = frames
        .iter()
        .map(|faces| {
            let mut out = vec![0; vw * 2 * vh * 2 * 4];
            for view in 0..4 {
                // Mêmes changements d'axes que `view_grid`, en continu.
                let turn = |[x, y, z]: [f32; 3]| match view {
                    0 => [x, -y, z],
                    1 => [y, x, z],
                    2 => [-x, y, z],
                    _ => [-y, -x, z],
                };
                let (lo, hi) = (turn(min), turn(max));
                let origin = [lo[0].min(hi[0]), lo[1].min(hi[1])];
                let width = if view % 2 == 0 { dy } else { dx };

                let mut buf = BACKGROUND.repeat(vw * 2 * vh * 2);
                let mut depth = vec![f32::MIN; vw * 2 * vh * 2];
                for face in faces {
                    let n = turn(face.normal);
                    if n.iter().sum::<f32>() <= 1e-4 {
                        continue;
                    }
                    let lit = n.map(|v| v.max(0.0).powi(2));
                    let light =
                        (lit[0] * 0.58 + lit[1] * 0.78 + lit[2]) / lit.iter().sum::<f32>();
                    let ci = (face.color as usize - 1) * 4;
                    let col = shade([rgba[ci], rgba[ci + 1], rgba[ci + 2], 255], light);
                    let p = face.corners.map(|c| {
                        let l = turn(c);
                        let (x, y, z) = (l[0] - origin[0], l[1] - origin[1], c[2] - min[2]);
                        [
                            ((x - y + width) * hw + pad) * 2.0,
                            ((x + y) * hw / 2.0 + (dz - z) * hw + pad) * 2.0,
                            x + y + z,
                        ]
                    });
                    raster(&mut buf, &mut depth, vw * 2, [p[0], p[1], p[2]], col);
                    raster(&mut buf, &mut depth, vw * 2, [p[0], p[2], p[3]], col);
                }

                let (left, top) = (view % 2 * vw, view / 2 * vh);
                for y in 0..vh {
                    for x in 0..vw {
                        for k in 0..4 {
                            let at = |sx: usize, sy: usize| {
                                buf[((y * 2 + sy) * vw * 2 + x * 2 + sx) * 4 + k] as u16
                            };
                            out[((top + y) * vw * 2 + left + x) * 4 + k] =
                                ((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1)) / 4) as u8;
                        }
                    }
                }
            }
            out
        })
        .collect();
    (images, vw * 2, vh * 2)
}

/// APNG animé, et planche d'au plus 8 images réparties sur le cycle, 4 par ligne.
pub fn render_animation(
    frames: &[Vec<u8>],
    (w, h): (usize, usize),
    delay_ms: u16,
    apng: &str,
    sheet: &str,
) -> Result<(), String> {
    write_png(apng, w, h, frames, delay_ms)?;

    let shown = frames.len().min(8);
    let cols = shown.min(4);
    let (sw, sh) = (w * cols, h * shown.div_ceil(cols));
    // Les séparations claires distinguent les images voisines.
    let mut buf = BACKGROUND.repeat(sw * sh);
    for n in 0..shown {
        let frame = &frames[n * frames.len() / shown];
        let (left, top) = (n % cols * w, n / cols * h);
        for (y, line) in frame.chunks_exact(w * 4).enumerate() {
            let at = ((top + y) * sw + left) * 4;
            buf[at..at + w * 4].copy_from_slice(line);
            buf[at..at + 4].copy_from_slice(&[240, 240, 240, 255]);
        }
        for x in 0..w {
            let at = (top * sw + left + x) * 4;
            buf[at..at + 4].copy_from_slice(&[240, 240, 240, 255]);
        }
    }
    write_png(sheet, sw, sh, &[buf], 0)
}
