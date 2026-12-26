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

pub fn render_preview_png(
    grid: &VoxelGrid,
    rgba: &[u8; 1024],
    path: &str,
    tile: Option<usize>,
) -> Result<(), String> {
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
        w = vw * 2;
        h += vh;
    }
    if let Some(tile) = tile {
        let (top, th) = draw_top(grid, rgba, tile, w as usize);
        buf.extend_from_slice(&top);
        h += th as i32;
    }

    let file = fs::File::create(path).map_err(|e| format!("Erreur création PNG {path} : {e}"))?;
    let mut encoder = png::Encoder::new(io::BufWriter::new(file), w as u32, h as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder
        .write_header()
        .map_err(|e| format!("Erreur header PNG : {e}"))?;
    writer
        .write_image_data(&buf)
        .map_err(|e| format!("Erreur écriture PNG : {e}"))?;
    Ok(())
}
