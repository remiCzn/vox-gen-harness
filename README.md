# vox-gen-harness

A small CLI that turns a JSON description into a MagicaVoxel `.vox` file, with PNG previews.
It is built so that a person or an AI agent can model, check the preview and fix.

## Build

```bash
cargo build --release
```

## Usage

```bash
./target/release/vox-gen-harness <spec.json | -> <output.vox> [--preview <preview.png>]
```

`--help` documents the full format. Give that output to an agent: it needs nothing else.

## Three kinds of input

The JSON keys decide which one is used.

| Kind | Key | Result |
|------|-----|--------|
| Asset | `ops` | One model built from boxes, spheres, cylinders, voxels and mirrors. |
| Scene | `tile` | Existing `.vox` files placed on a grid of cells, optionally animated. |
| Character | `parts` | One `.vox` per part, a `rig.json` skeleton, pose and animation previews. |

A minimal asset:

```json
{
  "size": [9, 9, 8],
  "palette": { "wall": "#d8c8a0", "door": "#6b3a1e" },
  "ops": [
    { "op": "hollow_box", "min": [0, 0, 0], "max": [8, 8, 6], "color": "wall" },
    { "op": "box", "min": [3, 0, 1], "max": [5, 0, 4], "color": "door" }
  ]
}
```

Z is up and the front of a model is -Y.

## Examples

`models/` holds sample assets, an animated knight (`chevalier.json`) and a scene (`scene.json`).

```bash
./target/release/vox-gen-harness models/chevalier.json models/chevalier.vox --preview /tmp/knight.png
./target/release/vox-gen-harness models/scene.json models/scene.vox --preview /tmp/scene.png
```

The scene reads the `.vox` files of its assets, so generate those first.

## Using a character in a game engine

`rig.json` gives the parent, pivot and offset of each part. Animations are preview only:
write the real ones in your engine. To convert to Bevy (Y up): `(x, y, z) -> (x, z, -y)`.

## Tests

```bash
cargo test
```
