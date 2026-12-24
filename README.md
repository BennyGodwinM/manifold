<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo/manifold-wordmark.svg">
    <img src="assets/logo/manifold-wordmark-light.svg" alt="Manifold" width="440">
  </picture>
</p>

Manifold is a CAD system written from scratch in Rust, with a CATIA / 3DEXPERIENCE style
workflow: workbenches, a specification tree and an action bar, on a true-black interface with a
light option. The geometry kernel, constraint solving, tessellation and exchange formats are
written in this repository; general-purpose crates (egui, wgpu, glam, serde and the like) provide
the rest. The goals are robust data handling, smooth work on products of 10,000 parts and more,
interoperability, and automation.

Manifold is an independent project and is not affiliated with Dassault Systèmes.

## Status

**Released: 0.1.0 (stage 1 of 8). In development: 0.2.0 (stage 2), not released.** The release is
a Windows zip on the [releases page](https://github.com/BennyGodwinM/manifold/releases). The code
on `main` is 0.2.0-dev. Windows comes first; the code is kept portable.

### In the released version (0.1.0)

- Parts built from primitive solids (block, cylinder, cone, sphere, torus, extruded prism) and
  reference planes, with a live-preview panel for new and existing features
- Specification tree with rename, hide, suppress, delete and undo/redo
- Mass properties (volume, area, centre of mass, inertia)
- Products that place parts by instance, including parts in separate files
- `.mfd` files with atomic save, autosave and crash recovery
- 3-D view with picking, standard views and two mouse presets; OLED and light themes;
  settings and key bindings editable in Preferences
- Command search, scripts, windowless batch mode and macro recording

It has no sketcher, pad or pocket, and no booleans.

### Added in the development version (0.2.0, build from source)

- Sketcher: points, lines, circles, arcs, ellipses and splines; geometric and dimensional
  constraints with a solver; snapping, typed coordinates and sketch operations
- Pad, Pocket, Shaft, Groove, Hole, Edge Fillet, Chamfer, Draft Angle, Shell, Thickness,
  Rectangular and Circular Pattern, Mirror and offset planes, with live-preview panels
- Boolean operations between solids; references to faces, edges and vertices that survive edits
- Parameters and formulas

0.2.0 is held back until three rows of the quality bar are met: large parts are slow (200
features: 35 s to change the first one, 22 s to undo), huge sizes make the program hang, and the
status pages had to be brought up to date. See the
[stage 2 audit](docs/audits/stage2-audit.md).

### Known limits of the development version

- Booleans decline surfaces that cross where they are tangent, and walls of zero thickness
- Fillets and chamfers cover straight and circular edges between planes, cylinders, cones and
  spheres; free-form blends and full-round fillets are refused
- Shell, Thickness and Draft move smoothly meeting faces together; cones cannot be drafted
- "Up to" limits of Pad and Pocket cannot be combined with draft, mirrored extent or a second
  length
- Patterns and Mirror take sketch-based features and holes, not dress-up features or patterns
- A formula cannot drive one component of a direction or position

The full list is in [CHANGELOG.md](CHANGELOG.md).

### Not started

Stages 3 to 8 below: there are no surfaces, assembly constraints, mechanisms or drawings, and no
import or export of STEP, IGES, STL or any other format. There is no installer.

The [guide](docs/index.html) covers use and theory.

## Roadmap

| # | Stage | Main contents | Status |
|---|---|---|---|
| 1 | Foundation | Maths, geometry, B-rep, primitives, tessellation, document model with undo and autosave, 3-D viewport, application shell | Released as 0.1.0 |
| 2 | Sketcher and Part Design | Constraint solver, pad, pocket, shaft, hole, booleans, fillet, chamfer, draft, shell, patterns, formulas | In development, not released |
| 3 | Generative Shape Design | Wireframe, swept, multi-section and blend surfaces, trim, split, join, intersections, surface analysis | Not started |
| 4 | Assembly and Mechanisms | Product structure, constraints, clash, bill of materials, joints and motion playback | Not started |
| 5 | Drafting | Projected, section and detail views, dimensions, GD&T, PDF and DXF output | Not started |
| 6 | Exchange and Automation | STEP, IGES, STL, 3MF, OBJ, scripting, macros, batch mode, plug-ins, design tables | Not started |
| 7 | Electrical and Systems | Schematic and system diagrams, catalogues, 3-D harness routing and flattening | Not started |
| 8 | Niche workbenches | Sheet metal, structures, piping, composites, moulds, freeform surfacing, tolerancing, rendering | Not started |

Details are in [docs/ROADMAP.md](docs/ROADMAP.md).

## Build and run

You need [Rust](https://rustup.rs) 1.95 or newer. With the `x86_64-pc-windows-gnullvm` toolchain,
first create three import libraries (the MSVC toolchain does not need this):

```powershell
rustup component add llvm-tools
powershell -ExecutionPolicy Bypass -File tools\make-import-libs.ps1
```

Then:

```powershell
cargo run -p mf-app          # build and start Manifold
.\dev.ps1 run                # the same
.\dev.ps1 test               # run all tests
.\dev.ps1 lint               # format check and clippy
.\dev.ps1 site               # check the guide site
.\dev.ps1 shot window.png    # render the window to a picture
.\dev.ps1 brand              # regenerate the logo PNG and ICO files
```

If PowerShell refuses to run scripts, use the `cargo` commands directly or see Microsoft's
[execution policy documentation](https://go.microsoft.com/fwlink/?LinkID=135170). The linker
settings for the `gnullvm` toolchain are in `.cargo/config.toml`, so Visual Studio is not needed
with it. On Linux, install the packages listed in [the CI workflow](.github/workflows/ci.yml).

`manifold --help` lists the command-line options. `manifold --batch --script part.jsonl` runs a
script without a window and prints a JSON report.

## Tests

Counts for the released 0.1.0, on Windows (`cargo test -p <crate>`). The development version has more: at the stage 2 audit, 503 tests passed in `mf-doc`, `mf-session`, `mf-sketch`, `mf-expr` and `mf-feat` together, and `mf-app` now has 179.

| Crate | Tests | Crate | Tests |
|---|---|---|---|
| `mf-math` | 106 | `mf-feat` | 34 |
| `mf-geom` | 125 | `mf-session` | 55 |
| `mf-topo` | 85 | `mf-cmd` | 42 |
| `mf-ops` | 69 | `mf-diag` | 38 |
| `mf-tess` | 75 | `mf-render` | 13 |
| `mf-doc` | 110 | `mf-app` | 69 |
| | | **Total** | **821** |

## Performance budgets

Measured in release builds on the development PC (frame figures at 1920x1080, graphics adapter not confirmed), as recorded in the
[roadmap](docs/ROADMAP.md).

| Measure | Budget | Measured |
|---|---|---|
| Frame time, 10,000 instances of 100 shapes, at least 5 million triangles in view | under 16 ms | 10.8 million triangles: mean full frame 1.63 ms, 95th-percentile interval 4.8 ms; 41 million: 1.67 ms, 13.1 ms (worst 26.8 ms) |
| Full frame with a 10,002-row specification tree | under 16 ms | mean 1.24 ms, 95th percentile 1.53 ms |
| Open a 10,000-instance product from its display cache | under 2 s | 73 ms |
| First scene snapshot of that product | under 200 ms | 0.9 ms |
| Scene update after editing one instance | under 5 ms | 0.02 ms |
| Tessellate a 500-face body at default quality | under 50 ms | 3.5 ms |
| `Body::check` on a 500-face prism | under 5 ms | 2.6 ms |

## Layout

| Path | Contents |
|---|---|
| `crates/mf-math` | Tolerances, intervals, bounding boxes, frames, root finding, predicates |
| `crates/mf-geom` | Curves and surfaces, analytic and NURBS |
| `crates/mf-topo` | Boundary representation and validity checking |
| `crates/mf-ops` | Modelling operations and mass properties |
| `crates/mf-tess` | Display meshes from solid bodies |
| `crates/mf-doc` | Document model, parameters, undo, file format, autosave |
| `crates/mf-sketch` | Sketch geometry, constraints and solver |
| `crates/mf-expr` | Formulas and units |
| `crates/mf-cmd` | Commands, settings, key bindings |
| `crates/mf-diag` | Log file, crash reports, string table |
| `crates/mf-feat` | Feature kinds linking the document to modelling operations; shape and display cache |
| `crates/mf-session` | Headless core: open documents, every document command, recovery, scene snapshot |
| `crates/mf-render` | wgpu renderer with picking and camera |
| `crates/mf-app` | The `manifold` program: shell, workbenches, viewport |
| `assets/logo` | Logo sources (SVG) and generated PNG and ICO files |
| `tools` | Logo generator, import-library script, site checker |
| `docs` | Architecture, roadmap, guide site |

The design rules are in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md). See also
[CONTRIBUTING.md](CONTRIBUTING.md), [SECURITY.md](SECURITY.md) and [CHANGELOG.md](CHANGELOG.md).

## Licence

[MIT](LICENSE)
