use crate::grid::VoxelGrid;

pub fn make_chunk(id: &[u8; 4], content: &[u8], children_size: u32) -> Vec<u8> {
    let mut chunk = Vec::with_capacity(12 + content.len());
    chunk.extend_from_slice(id);
    chunk.extend_from_slice(&(content.len() as u32).to_le_bytes());
    chunk.extend_from_slice(&children_size.to_le_bytes());
    chunk.extend_from_slice(content);
    chunk
}

pub fn encode_vox(grid: &VoxelGrid, rgba: &[u8; 1024]) -> (Vec<u8>, usize) {
    // 1. SIZE
    let mut size_content = Vec::with_capacity(12);
    size_content.extend_from_slice(&(grid.sx as u32).to_le_bytes());
    size_content.extend_from_slice(&(grid.sy as u32).to_le_bytes());
    size_content.extend_from_slice(&(grid.sz as u32).to_le_bytes());
    let size_chunk = make_chunk(b"SIZE", &size_content, 0);

    // 2. XYZI
    let mut voxels = Vec::new();
    for z in 0..grid.sz {
        for y in 0..grid.sy {
            for x in 0..grid.sx {
                let c = grid.get(x, y, z);
                if c != 0 {
                    voxels.extend_from_slice(&[x as u8, y as u8, z as u8, c]);
                }
            }
        }
    }
    let num_voxels = voxels.len() / 4;
    let mut xyzi_content = Vec::with_capacity(4 + voxels.len());
    xyzi_content.extend_from_slice(&(num_voxels as u32).to_le_bytes());
    xyzi_content.extend_from_slice(&voxels);
    let xyzi_chunk = make_chunk(b"XYZI", &xyzi_content, 0);

    // 3. RGBA
    let rgba_chunk = make_chunk(b"RGBA", rgba, 0);

    // 4. Header + MAIN
    let children_size = (size_chunk.len() + xyzi_chunk.len() + rgba_chunk.len()) as u32;
    let main_header = make_chunk(b"MAIN", &[], children_size);

    let mut out = Vec::with_capacity(8 + main_header.len() + children_size as usize);
    out.extend_from_slice(b"VOX ");
    out.extend_from_slice(&150u32.to_le_bytes());
    out.extend_from_slice(&main_header);
    out.extend_from_slice(&size_chunk);
    out.extend_from_slice(&xyzi_chunk);
    out.extend_from_slice(&rgba_chunk);

    (out, num_voxels)
}
