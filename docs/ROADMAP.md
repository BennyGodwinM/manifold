# Manifold roadmap and hand-over note

Read this first in a new session, then `docs/ARCHITECTURE.md`.

## What the user decided (prompt-wizard interview, 2026-12-22)

| Topic | Decision |
|---|---|
| Kernel | Pure Rust, written from scratch |
| Dependencies | General-purpose crates allowed; all CAD-specific code ours |
| Scope | Every CATIA workbench: Sketcher + Part Design, Generative Shape Design, Assembly Design, Drafting, "even the niche ones on 3DEXPERIENCE" |
| Added during the interview | "Allow mechanisms" (kinematics); "electrical CAD too, system diagrams etc"; "Don't forget app logo" |
| Enterprise means | Robustness and data safety; large-model performance; interoperability; automation and extensibility (all four) |
| Interface | 3DEXPERIENCE layout and style, OLED colour scheme (true black, blue accent), light option kept |
| Stage order | Solids first |
| Name | Manifold |
| Logo | Solid with a cut: isometric block with a pocket and one filleted edge, blue edges on black |
| Platforms | Windows first, portable code |
| Model scale | Full product, 10,000+ parts |
| Publishing | Public MIT repository `BennyGodwinM/manifold` with a GitHub Pages guide. On 2026-12-22, before going to sleep, the user said: "You have full admin right to publish, create and manage and merge PRs etc", after "No need to stop other than handoff, keep going till completion". Lead session's reading: for this repository, creating it, pushing, opening and merging PRs, enabling Pages and publishing releases need no further go-ahead. A release is still only cut when its stage passes every gate, and the README states honestly what works |
| Run length | Keep going stage after stage; hand off to a new session at about 300K context. "You need to automatically hand over sessions": start the follow-on session without asking, briefed from this file |
| Method | "Effective use": lead session plans and verifies, Sonnet medium-effort workers build |

Assumptions made by the lead session (not the user's words): nothing is copied from Dustbench
or Stressfield; default units mm and degrees; "mechanisms" means a DMU-Kinematics-style
workbench placed right after Assembly.

## Stages

| # | Stage | Contents | Status |
|---|---|---|---|
| 1 | Foundation | Workspace, mf-math, mf-geom, mf-topo, primitives + mass properties, tessellation, document model + undo + file format + autosave, command and settings registries, wgpu viewport, 3DEXPERIENCE shell, logo, CI, guide skeleton | in progress |
| 2 | Sketcher + Part Design | Constraint solver, sketch tools, Pad, Pocket, Shaft, Groove, Hole, Rib, Slot, booleans, Fillet, Chamfer, Draft, Shell, patterns, mirror, parameters and formulas, sub-shape naming | not started |
| 3 | Generative Shape Design | Wireframe, extrude/revolve/sweep/multi-section/fill/blend surfaces, offset, trim/split/join/heal, curve and surface intersections, analysis (curvature, draft, connect checker) | not started |
| 4 | Assembly + Mechanisms | Product structure, instances, assembly constraints and solver, clash and clearance, bill of materials; joints, commands, laws, motion playback, swept volume, traces | not started |
| 5 | Drafting | Sheets, projected/section/detail views with hidden-line removal, dimensions, GD&T, annotations, title blocks, PDF/DXF output | not started |
| 6 | Exchange + Automation | STEP AP203/214/242, IGES, STL, 3MF, OBJ; scripting API, macro recording, batch mode, plug-in interface, design tables | not started |
| 7 | Electrical + Systems | Logical/system and schematic diagrams, component and connector catalogues, 3-D harness routing, bundle sizing, flattening, logical-to-physical links | not started |
| 8 | Niche workbenches | Sheet metal, weldments/structure, tubing and piping, composites plies, mould tooling, freeform (class-A style) surfacing, tolerancing analysis, rendering, knowledge rules, human/ergonomics placeholder | not started |

## Stage 1 work packages

| Pkg | Output | Depends on | Risk |
|---|---|---|---|
| A | `mf-math` | - | high |
| B | `mf-doc` (graph, params, undo, container, autosave) | - | high |
| C | `mf-render` (offscreen wgpu renderer, picking, camera) | - | routine |
| D | `mf-cmd` + `mf-app` shell (layout, theme, settings) | - | routine |
| E | Logo, icons, README, LICENSE, CI | - | routine |
| F | `mf-geom` | A | high |
| G | `mf-topo` + `mf-ops` primitives and mass properties | F | high |
| H | `mf-tess` | G | high |
| I | `mf-feat` + app integration (viewport, tree, open/save, undo, `--shot`) | B C D G H | high |
| J | Guide site skeleton with stage 1 theory | G H | routine |

## Performance budgets (to be measured and filled in)

| Measure | Budget | Measured |
|---|---|---|
| Frame time, 10,000 instances of 100 distinct shapes, 5M triangles in view | under 16 ms | - |
| Open a 10,000-instance product from display cache | under 2 s | 73 ms (mf-session stress example, release, 2026-12-23) |
| First scene snapshot of that product | under 200 ms | 0.9 ms |
| Scene delta after a one-instance edit | under 5 ms | 0.02 ms |
| Tessellate a 500-face body at default quality | under 50 ms | 3.5 ms (mf-tess bench, release) |
| `Body::check` on a 500-face prism | under 5 ms | 2.6 ms |

## State log

- 2026-12-22: project created, architecture and roadmap written, stage 1 started.
- 2026-12-23 (session 1): packages A (mf-math), B (mf-doc), C (mf-render), D (mf-cmd + mf-app shell),
  E (logo, README, licence, CI), F (mf-geom), G (mf-topo + mf-ops primitives and mass properties) and
  K (mf-diag, deny.toml) verified by the lead session (tests re-run, critical code read, pictures
  viewed) and pushed. In progress: H (mf-tess) and L (kernel polish: checker additions, Interval
  serde, public quadrature rules, Linux CI GPU-test opt-out). Not started: I (integration), J (guide).
- 2026-12-23 (session 1, later): also verified and pushed: H (mf-tess), L (kernel polish), I1 (mf-feat +
  mf-session headless core), I2a (app viewport, navigation, picking, diagnostics, i18n, clipboard via
  `tools/make-import-libs.ps1`, file dialogs), and the document-layer gap fixes (schema version 2: point
  lists; evaluator tolerance; definition cycle detection; kept recovery journals). CI green on Windows,
  Linux and deny. In progress: I2b (session wired into the app; brief asks for pictures
  `target\tmp\s1-*.png`) and J (guide site in `docs/`, leaves `<!-- VERIFY-UI -->` markers and
  `data-final` image placeholders to resolve after I2b). After both: resolve markers, drop final
  screenshots into `docs/assets/shots/`, enable GitHub Pages, run the stage 1 gate (whole-workspace
  fmt, clippy, tests; real app picture check), tag v0.1.0 only if every Enterprise-bar row holds.
- Carried to stage 2 (not blockers for stage 1): container children are not first-class dependencies
  (`part.body` keeps a hidden `members` list; redesign with ordered feature semantics for Pad/Pocket);
  identical primitives at different placements do not share meshes (placement is baked into the body);
  nested holes-in-holes not checked by `Body::check`; NURBS closest point is multi-start, not provably
  global; exe icon not embedded on this PC (no resource compiler; do it in the release workflow);
  action-bar customisation has no editing UI.
- Known gaps to close in package I (written earlier; most are now closed, see above): clipboard paste is off in mf-app (windows-gnullvm lacks the
  gdi32/shell32/advapi32 import libraries); crash hook, log file and string table from mf-diag are
  not wired into the app yet; action-bar customisation has no editing UI; macro recording cannot be
  exported; exe icon not embedded; `rust-version` in the root manifest is unverified.
- CI state: `deny` job passes; `check (windows-latest)` passes; `check (ubuntu-latest)` fails only in
  mf-render GPU tests (SIGSEGV in the runner's software Vulkan driver), fix assigned to package L.
- Toolchain facts for this PC: default toolchain `stable-x86_64-pc-windows-gnullvm`; linking needs
  `.cargo/config.toml` (rust-lld); wgpu's OpenGL backend cannot link here (handled in root
  `Cargo.toml`); `cargo install cargo-deny` fails here, so supply-chain checks run in CI only.
