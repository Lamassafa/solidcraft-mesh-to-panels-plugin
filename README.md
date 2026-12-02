<img src="docs/logo.svg" width="96" alt="">

# Mesh to Panels for SolidCraft

A [SolidCraft](https://github.com/tangency-labs/solidcraft) plugin that turns a triangulated mesh
into flat panels of a chosen thickness, ready to laser cut and assemble: low-poly sculptures,
geodesic domes, faceted enclosures… Each panel is cut back so neighbours meet edge on edge, and is
engraved (inside or outside) with its part number and small assembly lines that show which way round it goes.

![A 1.6 m bear split into 8 groups of panels](docs/bear-groups.png)

## Install

1. Download `mesh-to-panels.zip` from the [latest release](https://github.com/Lamassafa/solidcraft-mesh-to-panels-plugin/releases/latest) (don't unzip it).
2. In SolidCraft: **Preferences › Plugins › Install plugin…**, pick the zip and approve it.
   The plugin asks for SolidCraft's `file` command group: it draws each sketch with
   `sketch.insert_dxf`, passing the drawing as text. It never reads or writes a file.
3. Run it from the **Model** tab: **Mesh to Panels**.

SolidCraft offers new releases as updates on the plugin's card in **Preferences › Plugins**.
Needs SolidCraft 0.52.0 or later.

## Permissions

Mesh to Panels asks for SolidCraft's **file** command group. It never opens, reads or
writes a file on your computer.

Each panel's outline and engraved lines are drawn with SolidCraft's `sketch.insert_dxf`
command, which creates a sketch and draws every outline in it in one step. The plugin
hands the drawing to that command as text, generated in memory. SolidCraft puts
`sketch.insert_dxf` in its file group because the same command can also import a DXF
file from disk, and permissions are granted per command group, so the plugin has to
declare it.

Drawing each sketch in one command instead of line by line halves the number of
commands per panel (7 instead of 14). SolidCraft re-evaluates the design after every
command, so this roughly halves the run time on large meshes. The code that builds the
drawing is in `src/cmds.rs` (`dxf` and `sketch_with`).
## What it makes

For every triangle of the mesh, or every flat group of neighbouring triangles (joined into one
piece), one solid panel with:

- **a thickness** of your choice, grown outward, inward or both ways from the mesh surface;
- **square edges cut back for the joints**: neighbouring panels meet edge on edge (inner corners
  at a convex joint, outer corners at a concave one) with the gap you set, so they can be laser
  cut without bevels;
- **an engraved part number** (`001`, `002`… or `A001`, `B001`… in groups), its baseline along
  the longest edge, as large as fits without touching the lines or the edges;
- **assembly lines**: 1 line on one edge, 2 on the next, 3 on the third, square to the edge from
  its middle. By default neighbouring panels carry the same count on the edge they share (a 2-line
  edge meets a 2-line edge). A joined panel with more than three edges carries them on its three
  longest edges, which still shows which way it goes;
- **groups** (optional): the panels split into compact groups of neighbouring panels, each with
  its own prefix, body colour, Bodies folder and timeline folder, to assemble the shape in sections.

  
![Part numbers and assembly lines](docs/bear_engravings.png)
![Flat soles joined into one panel each, with their lines and number](docs/joined-soles.png)

## Use

1. Insert your mesh (**Insert › Mesh**: STL, OBJ, 3MF, PLY, glTF). Any body works: other bodies
   are tessellated first.
2. **Model › Mesh to Panels**, pick the mesh body, set the options, **Run**.
3. Each panel is a body named after its part number. The run is one undo step, shows its progress
   and can be cancelled.

| Option | Default | |
|---|---|---|
| Thickness | 5 mm | |
| Mesh surface is | inside | inside: panels grow outward · outside: inward · middle: both |
| Gap between panels | 0.5 mm | at the closest point of each joint |
| Corner clashes | Clip the corner | or Pull back an edge (see below) |
| Join flat neighbours | on | neighbouring triangles on one plane (within 0.5° and 0.05 mm) become one panel |
| Group parts in | 1 group | more: groups of neighbouring panels, sizes equal or one apart |
| Group prefixes | A, B, C, … | shown with 2+ groups; comma-separated, one per group |
| Part number prefix / First number / Digits | (none) / 1 / 3 | → 001; with prefix O → O001; in groups → A001, B001… (O → OA001) |
| Font | Arial | any installed font (a font that isn't installed stops the run) |
| Engraving size | Scale with each panel | or Same size on every panel |
| *Scale with each panel:* Number height | 20 % | of the panel's inscribed circle |
| *Scale with each panel:* Line length | 12 % | of 3 × the inscribed radius, never under 4 mm |
| *Scale with each panel:* Smallest / largest number height | 5 / 15 mm | |
| *Same size:* Max text height / Line length / Line gap | 6 / 5 / 1.5 mm | |
| Line width | 0.6 mm | about one laser line, the same on every panel |
| Same count on both sides | on | off: 1 line on the longest edge, then 2 and 3 in winding order |
| Engraving depth | 0.5 mm | less than the thickness, or half of it when both faces are engraved |
| Part number on / Assembly lines on | outer face | inner or outer, each independently |

The number is made smaller where it can't fit; when it would be too small to read, that panel's
lines are shortened (down to 40 %) to make room, and below 1 mm a panel gets lines only. Lines
always stay inside their panel. The result lists every part with its mesh triangles and its lines
per edge, plus anything worth checking.

## How the joints are cut

Laser-cut panels have square edges. At each shared edge, both panels are cut back to the plane
that bisects the joint until their nearer edge corners are half the gap from it: they touch edge
on edge (gap 0) or face each other across exactly the gap. A joint folded by θ needs about
thickness × tan(θ/2) of pull-back: 1.3 mm at 30° for a 5 mm panel, 5 mm at 90°, 19 mm at 150°.
Joints needing more than twice the thickness are listed in the result: they are usually creases
worth fixing in the mesh.

Where several panels meet at a pointed corner, two panels that share only that corner can still
collide. **Clip the corner** cuts the least straight piece off one of them, square to the corner's
bisector (those panels get 4 to 6 sides, every edge keeps its exact gap). **Pull back an edge**
moves one of the edges at that corner instead (panels keep their sides, that joint opens wider).
Either way every pair of panels ends at least the gap apart; a panel with nothing left (a sliver
at a very sharp fold) is left out and named in the result.

## Groups

With **Group parts in** above 1, the panels are split into that many connected groups whose sizes
differ by at most one. Groups are made as compact as possible: the sum over groups of
boundary² / area, with boundaries measured along the mesh edges. Two kinds of start are tried and
the most compact result is kept:

- by surface distance, like k-means: centres spread across the surface, each panel to its nearest
  centre measured across the surface (so a leg and the belly beside it are far apart), sizes
  evened out, centres moved to the middle of their groups, a few rounds;
- by growth: seeds grow together, each taking the neighbouring panel that adds the least boundary.

Each is then polished by moving or swapping panels between neighbouring groups, keeping every
group in one piece. Panels are numbered group by group, walking from panel to neighbouring panel,
so consecutive numbers are usually neighbours.

Each group gets a folder under Bodies and one in the timeline, named after its prefix. A plugin
can't fold timeline folders: to see only the group folders, turn on **Fold the History bar into
groups** in SolidCraft's preferences.

## Limits worth knowing

- Part numbers must be free: if a body in the design already has one of the names the run would
  use, the plugin stops before doing anything and names them.
- Short prefixes give bigger numbers: on a 30 mm triangle, `T001` fits about twice as tall as
  `Ours001`.
- Up to 16,384 triangles. Time grows faster than the panel count: each panel costs about 0.6 s in
  SolidCraft (mostly the engraving cut), plus a re-evaluation of the timeline that grows with every
  panel already made. A 784-panel model takes about 18 minutes headless, more in the app.
- Triangle normals come from the mesh's winding: inconsistent winding gives flipped panels.
- `tools/cleanup.py` re-pairs badly shaped mesh triangles by edge flips, without moving any vertex.

## Build and test

Needs Rust (the toolchain in `rust-toolchain.toml` installs the WebAssembly target) and
[wasm-tools](https://github.com/bytecodealliance/wasm-tools).

```sh
cargo test --release            # the planning code: joints, corners, joined panels, groups, numbering
sh scripts/build.sh             # dist/mesh-to-panels/ and dist/mesh-to-panels.zip (Windows: scripts/build.ps1)
solidcraft-cli plugin check dist/mesh-to-panels
solidcraft-cli plugin test dist/mesh-to-panels --require-cases   # runs tests/*.json in SolidCraft
```

Every push runs the same in GitHub Actions; a push to `main` with a new `version` in `plugin.json`
publishes the release that SolidCraft offers as an update.

To debug a mesh outside the app, write the exact command sequence the plugin would send as a
script, and replay it:

```sh
TP_PARAMS='{"mesh":["m"],"groups":8}' cargo run --release --example script -- mesh.stl > script.json   # ASCII STL
solidcraft-cli run script.json --results                                                         # names a failing step
```

Layout: `src/plan.rs` (the geometry: joined panels, joints, corners, outlines, engravings),
`src/groups.rs` (groups), `src/numbering.rs` (lines per edge), `src/cmds.rs` (command arguments),
`src/lib.rs` (parameters and the SolidCraft commands), `tests/*.rs` (native tests), `tests/*.json`
(SolidCraft test cases and their designs: cube, L-block, icosahedra, open terrain, a lumpy
288-triangle sphere), `assets/` (ribbon icon), `tools/` (mesh cleanup, icon drawing).

## Changes

**1.0.0** (first public release)
- Join flat neighbours: adjacent coplanar triangles become one panel, cut as one piece.
- Groups by surface distance, kept when more compact: no more groups snaking along the model.
- About 20 % faster: each sketch is created and drawn in one command.
- Panels cut back to meet edge on edge with a gap; corner clashes clipped or pulled back; panels
  follow the mesh's placement, including moved and nested components.
- Engravings that scale with each panel; number and lines on the inner or outer face; groups with
  their own prefixes, colours, Bodies folders and timeline folders.

## Licence

[MIT](LICENSE)
