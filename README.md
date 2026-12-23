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

**Early development: stage 1 of 8 is in progress and nothing has been released.** You cannot
design parts with it yet. The features below are the plan, not what works today. Windows comes
first; the code is kept portable.

## Roadmap

| # | Stage | Main contents | Status |
|---|---|---|---|
| 1 | Foundation | Maths, geometry, B-rep, primitives, tessellation, document model with undo and autosave, 3-D viewport, application shell | In progress |
| 2 | Sketcher and Part Design | Constraint solver, pad, pocket, shaft, hole, booleans, fillet, chamfer, draft, shell, patterns, formulas | Not started |
| 3 | Generative Shape Design | Wireframe, swept, multi-section and blend surfaces, trim, split, join, intersections, surface analysis | Not started |
| 4 | Assembly and Mechanisms | Product structure, constraints, clash, bill of materials, joints and motion playback | Not started |
| 5 | Drafting | Projected, section and detail views, dimensions, GD&T, PDF and DXF output | Not started |
| 6 | Exchange and Automation | STEP, IGES, STL, 3MF, OBJ, scripting, macros, batch mode, plug-ins, design tables | Not started |
| 7 | Electrical and Systems | Schematic and system diagrams, catalogues, 3-D harness routing and flattening | Not started |
| 8 | Niche workbenches | Sheet metal, structures, piping, composites, moulds, freeform surfacing, tolerancing, rendering | Not started |

Details are in [docs/ROADMAP.md](docs/ROADMAP.md).

## Build and run

You need a current stable [Rust toolchain](https://rustup.rs) (1.90 or newer).

```powershell
cargo run -p mf-app          # build and start Manifold
.\dev.ps1 run                # the same
.\dev.ps1 test               # run all tests
.\dev.ps1 lint               # format check and clippy
.\dev.ps1 shot window.png    # render the window to a picture
.\dev.ps1 brand              # regenerate the logo PNG and ICO files
```

If PowerShell refuses to run scripts, use the `cargo` commands directly or see Microsoft's
[execution policy documentation](https://go.microsoft.com/fwlink/?LinkID=135170).

On Windows with the `gnullvm` toolchain, `dev.ps1` links with the LLD that ships inside Rust, so
Visual Studio is not needed; plain `cargo` commands need the same linker settings (see `dev.ps1`)
unless your setup already provides a linker. On Linux, install the packages listed in
[the CI workflow](.github/workflows/ci.yml).

## Layout

| Path | Contents |
|---|---|
| `crates/mf-math` | Tolerances, intervals, bounding boxes, frames, root finding, predicates |
| `crates/mf-geom` | Curves and surfaces, analytic and NURBS |
| `crates/mf-topo` | Boundary representation and validity checking |
| `crates/mf-ops` | Modelling operations and mass properties |
| `crates/mf-tess` | Display meshes from solid bodies |
| `crates/mf-doc` | Document model, parameters, undo, file format, autosave |
| `crates/mf-cmd` | Commands, settings, key bindings |
| `crates/mf-feat` | Feature kinds linking the document to modelling operations |
| `crates/mf-render` | wgpu renderer with picking and camera |
| `crates/mf-app` | The `manifold` program: shell, workbenches, viewport |
| `assets/logo` | Logo sources (SVG) and generated PNG and ICO files |
| `tools/brandgen` | Tool that generates the logo rasters |
| `docs` | Architecture, roadmap, guide site files |

The design rules are in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Licence

[MIT](LICENSE)
