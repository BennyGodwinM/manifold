# Manifold architecture

Manifold is a from-scratch CAD system in Rust with a CATIA / 3DEXPERIENCE style workflow.
This file is the contract every crate is built against. Read it before changing code.

## Ground rules

1. **All CAD code is ours.** Geometry, B-rep, booleans, constraint solving, tessellation and
   exchange formats are written in this repository. General-purpose crates (egui, wgpu, glam,
   rayon, serde and the like) are allowed. No ready-made CAD kernel, solver, triangulator or
   STEP parser crate. No code copied from other projects.
2. **Nothing hard-wired.** Every tolerance, unit, colour, navigation binding and default is a
   setting with a documented default. Library functions take tolerances as arguments (`&Tol`);
   they never use literal epsilons.
3. **No panics on user data.** Library crates return `Result<_, CrateError>` (thiserror).
   `unwrap`/`expect`/`panic!` only in tests. `unsafe` is forbidden workspace-wide.
4. **Precision.** Kernel maths is `f64` (`glam::DVec3`, `DVec2`, `DMat4`). `f32` appears only
   in GPU buffers. Internal length unit is the millimetre, angles are radians. Display units
   are a setting; conversion happens at the UI edge only.
5. **Immutable results.** A built body is immutable and shared as `Arc<Body>`. Editing makes a
   new body. This makes undo cheap, and lets tessellation and rebuild run on other threads.
6. **One path for every change.** Every user action is a command (mf-cmd) applied to the
   document inside a transaction (mf-doc). UI buttons, scripts and macro recording all go
   through that path, so everything is undoable and scriptable.
7. **Built for 10,000+ part products.** Shapes are shared by reference and drawn by GPU
   instancing; files carry a display cache so a product opens without rebuilding geometry;
   design data loads lazily; the renderer culls and picks level of detail per instance.
8. **Windows first, portable code.** No OS-specific calls outside `mf-app` platform modules.

## Layers (a crate may depend only on crates above it)

| Crate | Role |
|---|---|
| `mf-math` | Tolerances (`Tol`), intervals, bounding boxes, frames/transforms, 1-D and N-D root finding, polynomial helpers, robust orientation predicates. |
| `mf-geom` | Curves and surfaces, 2-D and 3-D: line, circle, ellipse, NURBS curve; plane, cylinder, cone, sphere, torus, NURBS surface. Evaluate, derivatives, closest point, bounding box, reparametrise, transform. Later: intersections. |
| `mf-topo` | B-rep: body, lump, shell, face, loop, coedge, edge, vertex in typed arenas. Builder API (Euler-consistent), validity checker, traversal. Later: persistent sub-shape naming. |
| `mf-ops` | Modelling operations. Stage 1: primitive solids and mass properties. Later: sweeps, booleans, blends, shell, draft, patterns. |
| `mf-tess` | Body to display mesh: trimmed-face triangulation and edge polylines to a chord/angle tolerance, several levels of detail, parallel per face. |
| `mf-doc` | Document model, independent of the kernel: node graph (specification tree), typed parameters with units, dependency tracking and incremental rebuild, transactions with undo/redo, product structure (instances), file container, autosave and crash recovery. |
| `mf-cmd` | Command registry, settings registry, key bindings. Independent of UI toolkit. |
| `mf-feat` | Feature kinds: binds mf-doc nodes to mf-ops operations (evaluators). |
| `mf-render` | wgpu renderer drawing into an offscreen texture: instanced shaded meshes, edges, grid, ID-buffer picking, camera, culling, level-of-detail choice. Knows nothing about B-rep. |
| `mf-app` | The `manifold` executable: egui shell, workbenches, viewport, tree, action bar. |

Planned later: `mf-sketch` (2-D constraint solver), `mf-asm` (assembly constraints),
`mf-kin` (mechanisms), `mf-draft` (drawings), `mf-xchg` (STEP/IGES/STL/3MF),
`mf-script` (automation), `mf-elec` (schematics and harness), niche workbench crates.

## Key types (names are binding; details are the owning crate's)

- `mf_math::Tol { linear: f64, angular: f64 }` with `Tol::default()` = 1e-5 mm, 1e-11 rad
  (the same 1e-8 m resolution class industrial kernels use). Stored per document.
- `mf_math::Frame` (origin + orthonormal axes), `Aabb3`, `Interval`.
- `mf_geom::Curve3`, `Curve2`, `Surface` enums over the analytic and NURBS types, all with
  `eval`, `derivs`, `domain`, `transformed`.
- `mf_topo::Body` with id newtypes `FaceId`, `EdgeId`, `VertexId`, `LoopId`, `CoedgeId`,
  `ShellId`. Each face has a surface, a sense flag and loops of coedges carrying 2-D
  parameter-space curves; each edge has a 3-D curve and a parameter range.
  `Body::check(&Tol) -> Vec<Defect>` is the validity oracle used by every test.
- `mf_tess::Mesh { positions: Vec<[f32;3]>, normals: Vec<[f32;3]>, indices: Vec<u32>,
  face_ranges: Vec<(FaceId, Range<u32>)>, edge_lines: Vec<[f32;3]>, bounds: Aabb3 }`.
- `mf_doc::Document`, `NodeId` (stable u64), `Node { kind: String, name, params, inputs,
  state }`, `Value` (Length, Angle, Real, Int, Bool, Text, Point, Vector, Ref), `Transaction`.
  Feature kinds are registered by string key so plug-ins can add their own.
- `mf_cmd::Command` trait + `CommandRegistry`; `Settings` (typed keys, defaults, JSON file).

## File format (`.mfd` container, one per part / product / drawing)

Little-endian. Header: magic `MFLD`, container version `u32`, section count `u32`, then a
table of `{ tag: [u8;4], offset: u64, stored_len: u64, raw_len: u64, crc32: u32, codec: u8 }`.
Sections: `MANI` manifest (JSON: app version, document kind, schema version, units, tolerance),
`TREE` document graph (JSON), `DISP` display cache (binary meshes per shape and level of
detail, LZ4), `THMB` thumbnail (PNG). Unknown sections are preserved on save. Saves are atomic
(write to temp file, flush, rename). Every schema version has a migration to the next.
Autosave writes a journal beside the file; on start a newer journal offers recovery.

## Quality gates (every stage)

- `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace` all clean.
- Geometry is checked against closed-form answers (areas, volumes, centroids, inertia,
  curve lengths) and by property tests (proptest), not just "it runs".
- Every body produced in a test passes `Body::check`.
- The real app is exercised: `manifold --shot <file.png>` renders the window headlessly to a
  picture for inspection; `--open <file>` and `--run <command,...>` drive it.
- Benchmarks guard performance budgets recorded in `docs/ROADMAP.md`.
