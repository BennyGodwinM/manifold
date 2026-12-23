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
| `mf-diag` | Rotating log file, crash reports, translation-ready string table, error context. No other mf-* dependency. |
| `mf-feat` | Feature kinds: schemas and evaluators binding mf-doc nodes to mf-ops operations; shape cache (body to level-of-detail meshes, shared by content); display-cache section encoding. |
| `mf-session` | Headless application core: open documents, every document command (new, open, save, insert, edit, delete, undo, instances), rebuild, selection, autosave and recovery, and a scene snapshot for the renderer. No egui, no wgpu: scripts, batch mode and tests drive it directly. |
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

**Assembled and fused features.** A solid feature of a body carries a hidden Boolean node
parameter `assemble` (not in its schema). Every command that creates a feature stores `false`:
the feature fuses with, or cuts, the solid before it. A node without it (files written before
boolean operations, and nodes rewritten by the legacy upgrade) assembles: the material it adds
stays a separate lump of the body, even where lumps overlap, so volumes add as they did when the
file was written. Removing features always cut.

## Enterprise bar (binding on every crate, checked at every stage)

| Area | Requirement | How it is checked |
|---|---|---|
| Never lose work | Atomic saves; autosave journal; a crash writes a report and leaves the journal intact; every modelling operation is transactional (failure leaves the model unchanged) | Tests that kill a save midway, inject evaluator failures, and trigger the panic hook |
| Files outlive versions | Every schema version ever released keeps loading: a golden file per version lives in `tests/golden/` and is loaded in CI forever. A newer file is refused with a clear message, never half-read | Golden-file tests; migration chain tests |
| Hostile input | No parser (container now; STEP, IGES, scripts later) may panic, hang or allocate without bound on malformed input. Length fields are validated against the real file size before allocating | Property tests feeding mutated and truncated files |
| Valid geometry | Every body an operation returns passes `Body::check`; results are compared with closed-form answers | Checker call in every test; analytic comparisons |
| Determinism | Same inputs give bit-identical results whatever the thread count (ordered parallel reductions, no hash-order dependence in output) | Tests run with 1 and N threads and compare |
| Performance | Budgets in `docs/ROADMAP.md` are measured by benchmarks; a regression past budget fails the stage | `cargo bench` / stress examples, numbers recorded |
| Supply chain | Permissive licences only (MIT, Apache-2.0, BSD, Zlib, ISC, Unicode); no GPL/LGPL; no known advisories; `Cargo.lock` committed; few dependencies | `cargo deny check` in CI (`deny.toml`) |
| Diagnostics | Rotating log file with user-set level; errors carry context (which node, which operation, why); nothing fails silently | Review; tests assert error messages name the failing node |
| Automation parity | Anything the UI can do is a registered command callable with arguments | Test enumerates UI buttons and asserts each maps to a command |
| Reach | All user-visible text goes through one string table (translation-ready); every control has an accessible name and is keyboard reachable | Review; AccessKit names used by UI tests |
| Untrusted files | Opening a file never runs code or touches paths outside the document's folder without the user asking | Review; path-traversal tests on references |
| Honest status | README and guide state what works and what does not | Review each release |

## Quality gates (every stage)

- `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace` all clean.
- Geometry is checked against closed-form answers (areas, volumes, centroids, inertia,
  curve lengths) and by property tests (proptest), not just "it runs".
- Every body produced in a test passes `Body::check`.
- The real app is exercised: `manifold --shot <file.png>` renders the window headlessly to a
  picture for inspection; `--open <file>` and `--run <command,...>` drive it.
- Benchmarks guard performance budgets recorded in `docs/ROADMAP.md`.
