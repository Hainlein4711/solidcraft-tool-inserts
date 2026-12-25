# Tool Inserts for SolidCraft

![Tool Inserts overview](images/workshop-card.png)

Shadow-board tool holders for [SolidCraft](https://solidcraft.io/): make a block that drops into a 42 mm-grid bin (Gridfinity-compatible) or fits a drawer, cut a snug pocket from the outline of a tool — drawn as a closed sketch or brought in with SolidCraft's own **Insert DXF** — add finger notches to lift the tool out and a recess for a label. Every tool fits its place, and a missing one shows at a glance.

**Requires SolidCraft 0.68.0 or newer.** If the install fails, update SolidCraft first.

## Install

1. **SolidCraft Workshop:** Open [Tool Inserts on SolidCraft Workshop](https://workshop.solidcraft.io/plugin/hainlein/tool-inserts) and click **Open in SolidCraft**.
2. **Or Install from URL:** In SolidCraft choose **Preferences › Plugins › Install from URL…** and enter:
   ```text
   Hainlein4711/solidcraft-tool-inserts
   ```

The plugin requests no folder access, no command groups, and no network permissions.

## Tools

| Tool | In the Tool Inserts drop-down | Description |
|---|---|---|
| `insert-block` | **Insert Block** | A plain block to cut pockets into: sized in 42 mm grid units to drop **into** a bin (`units × 42 − 0.5 − 2 × wall − clearance`, wall `1.2 mm` and clearance `0.25 mm` by default), or any width × depth for a drawer or tray; height in mm, optional rounded corners. It makes no grid feet: it is the insert, not the bin. |
| `outline-pocket` | **Outline Pocket** | Pick the tool's outline (one or more closed sketch regions) and the block (or the face to cut down from). The pocket is the outline grown by `clearance` per side (default `0.5 mm`), `depth` deep (default `10 mm`, at least `0.4 mm` floor left), with an optional 45° rim chamfer. |
| `finger-notch` | **Finger Notch** | Click the pocket's rim where a finger should go: one round notch (or slot) per pick, centred on the clicked point, cut down from the top face. A slot runs across the rim edge, or along it with **Slot turn** `90°`. |
| `label-recess` | **Label Recess** | A shallow rounded rectangle (default `40 × 12 × 0.6 mm`) centred on a clicked point of a flat face, for a printed or written label strip. |

### How to make a shadow-board insert

1. Run **Insert Block** (or use any tray or drawer body you already have).
2. Draw the tool's outline as a closed sketch, or bring in a traced outline with **Sketch › Insert › Insert DXF**. The sketch may lie on the block's top or on any plane parallel to it (for example XY under the block); the pocket is cut from the block's top all the same.
3. Run **Outline Pocket**: in **Tool outline** click the outline's region, in **Block or face** click the block. The cuts are ordinary Extrude features of the outline sketch: the outline itself and a clearance band of `clearance` outside it (corners stay sharp, as the outline's offset meets), plus the chamfer cut when asked for.
4. Run **Finger Notch** and click the rim edges where the notches go, then **Label Recess** for a label next to the pocket.

The outline must be a closed region: SolidCraft only offers closed regions as profiles. A DXF from a scan or a tracing app often has small gaps; close them in the sketch first. Outline Pocket refuses a face that is not flat or not parallel to the outline's sketch, a depth that leaves no floor, and an outline that cuts nothing.

Outline Pocket, Finger Notch and Label Recess change an existing part. SolidCraft does not re-run plugin tools: if you later change the block (its height, its size), run the tool again on the changed part.

### Where it fits next to other plugins

Gridfinity plugins build bins and baseplates but no custom tool cut-outs; Tool Inserts makes the insert that goes into such a bin and cuts the tool's shape into it. FDM Toolkit's `fit-pocket` cuts a pocket from a 3D body of the part; Tool Inserts cuts from a 2D outline, so a photo tracing or a DXF is all you need — no 3D model of the tool.

## In SolidCraft

![Tool Inserts in SolidCraft](images/in-app.png)

## Previews

| Wrench pocket with two finger notches | Grid insert block |
|---|---|
| ![Wrench pocket with finger notches](images/wrench-pocket.png) | ![Insert block for a 2 × 1 bin](images/insert-block.png) |

| Slot notch along the rim | Label recess |
|---|---|
| ![Slot-shaped finger notch](images/slot-notch.png) | ![Label recess next to the pocket](images/label-recess.png) |

## Build & Test

```sh
./build.sh
```

`build.sh` runs the unit tests, builds the component and runs `solidcraft-cli plugin check` and `solidcraft-cli plugin test tool-inserts --require-cases` on the test designs in `tool-inserts/tests/`. On Windows set `WGPU_BACKEND=dx12` if `solidcraft-cli` crashes. `node scripts/check-docs.mjs` and `node scripts/check-dialogs.mjs tool-inserts` check this README and the dialogs against the plugin.

## Works well with

- **[Wall Mounts](https://workshop.solidcraft.io/plugin/hainlein/wall-mounts)** — Mount tool trays and racks onto SKÅDIS, openGrid, HSW, or French cleat walls.
- **[Board Game Inserts](https://workshop.solidcraft.io/plugin/hainlein/boardgame-inserts)** — Generate parametric card and token trays using the same clean drawer-insert workflow.
- **[FDM Toolkit](https://workshop.solidcraft.io/plugin/hainlein/fdm-toolkit)** — Run printability preflight checks and estimate filament usage for large drawer sets.
- **[Workshop Jigs](https://workshop.solidcraft.io/plugin/hainlein/workshop-jigs)** — Router templates, drill guides and bench dogs.

## More plugins by hainlein

All free and open source:

- **Electronics:** [Enclosures](https://workshop.solidcraft.io/plugin/hainlein/enclosures), [Reference Parts](https://workshop.solidcraft.io/plugin/hainlein/reference-parts), [KiCad PCB Importer](https://workshop.solidcraft.io/plugin/hainlein/kicad-import), [OLED Mockup](https://workshop.solidcraft.io/plugin/hainlein/oled-mockup), [Rack Maker](https://workshop.solidcraft.io/plugin/hainlein/rack-maker), [Smart Home Mounts](https://workshop.solidcraft.io/plugin/hainlein/smarthome-mounts), [Fan & Airflow](https://github.com/Hainlein4711/solidcraft-fan-airflow)
- **Workshop:** [Brackets](https://workshop.solidcraft.io/plugin/hainlein/brackets), [Extrusion Kit](https://workshop.solidcraft.io/plugin/hainlein/extrusion-kit), [Wall Mounts](https://workshop.solidcraft.io/plugin/hainlein/wall-mounts), [Workshop Jigs](https://workshop.solidcraft.io/plugin/hainlein/workshop-jigs), [Joinery](https://workshop.solidcraft.io/plugin/hainlein/joinery), [Vac Adapter](https://workshop.solidcraft.io/plugin/hainlein/vac-adapter), [Cable Chain](https://workshop.solidcraft.io/plugin/hainlein/cable-chain)
- **3D printing:** [FDM Toolkit](https://workshop.solidcraft.io/plugin/hainlein/fdm-toolkit), [FDM Mounts & Hardware](https://workshop.solidcraft.io/plugin/hainlein/fdm-mounts), [Project Bundle Exporter](https://workshop.solidcraft.io/plugin/hainlein/project-bundle-export), [OpenSCAD Subset Importer](https://workshop.solidcraft.io/plugin/hainlein/openscad-import), [ArcWeave](https://workshop.solidcraft.io/plugin/hainlein/arcweave), [ArcWeave Exporter](https://workshop.solidcraft.io/plugin/hainlein/arcweave-export)
- **Hobby:** [Board Game Inserts](https://workshop.solidcraft.io/plugin/hainlein/boardgame-inserts), [Keyboard Plates](https://workshop.solidcraft.io/plugin/hainlein/keyboard-plates), [KLE Keyboard Plate Importer](https://workshop.solidcraft.io/plugin/hainlein/kle-import), [Camera Rig](https://workshop.solidcraft.io/plugin/hainlein/camera-rig), [Astro Mounts](https://workshop.solidcraft.io/plugin/hainlein/astro-mounts), [FPV Parts](https://workshop.solidcraft.io/plugin/hainlein/fpv-parts), [Model Rocketry](https://workshop.solidcraft.io/plugin/hainlein/rocketry), [Sim Rig](https://workshop.solidcraft.io/plugin/hainlein/sim-rig), [Bike & Vanlife](https://workshop.solidcraft.io/plugin/hainlein/bike-vanlife), [Hydro & Aqua](https://workshop.solidcraft.io/plugin/hainlein/hydro-aqua)

## Feedback

Found a bug, or a tool outline that will not pocket? Leave a comment on the [SolidCraft Workshop page](https://workshop.solidcraft.io/plugin/hainlein/tool-inserts) or open an issue on [GitHub Issues](https://github.com/Hainlein4711/solidcraft-tool-inserts/issues). Every comment is read and answered.

## Support

[![Ko-fi](https://img.shields.io/badge/Ko--fi-support-FF5E5B.svg?logo=ko-fi&logoColor=white)](https://ko-fi.com/hainlein) [![Buy Me a Coffee](https://img.shields.io/badge/Buy%20Me%20a%20Coffee-support-FFDD00.svg?logo=buy-me-a-coffee&logoColor=black)](https://www.buymeacoffee.com/spookyger0)

Tool Inserts is free and open-source (`MIT OR Apache-2.0`). If it saves you time or helps with your projects, you can optionally support its development on [Ko-fi](https://ko-fi.com/hainlein) or [Buy Me a Coffee](https://www.buymeacoffee.com/spookyger0).

## Licence

MIT OR Apache-2.0 (`LICENSE-MIT`, `LICENSE-APACHE`).
