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
| 1 | Foundation | Workspace, mf-math, mf-geom, mf-topo, primitives + mass properties, tessellation, document model + undo + file format + autosave, command and settings registries, wgpu viewport, 3DEXPERIENCE shell, logo, CI, guide skeleton | built and verified 2026-12-23 (821 tests, fmt and clippy clean, CI green); see the state log for release status |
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

## Stage 2 plan (Sketcher + Part Design), for the next session

Order matters: each row builds on the ones above. Risk "high" means the lead verifies the substance
(re-runs tests, reads the critical code, compares with closed forms), not just the report.

| Pkg | Output | Depends on | Risk |
|---|---|---|---|
| 2A | `mf-geom` intersections: curve-curve (2-D and 3-D), curve-surface, surface-surface for all analytic pairs in closed form, NURBS by subdivision + Newton; tangency and overlap cases reported, never dropped | - | high |
| 2B | `mf-sketch` (new crate): 2-D entities (point, line, arc, circle, ellipse, spline), constraints (coincident, horizontal, vertical, parallel, perpendicular, tangent, concentric, equal, symmetric, fix, distance, angle, radius), own Newton/Levenberg-Marquardt solver with degree-of-freedom analysis and over/under-constraint diagnosis by rank; profile extraction (closed loops, nesting) | mf-math | high |
| 2C | Document redesign for ordered features: container children are first-class dependencies; `part.body` evaluates its features in order, each taking the previous solid (replaces the hidden `members` list; schema 3 with migration and golden files); placement separated from shape so identical solids share meshes | mf-doc, mf-feat | high |
| 2D | Persistent sub-shape naming in `mf-topo`/`mf-ops`: every face and edge carries a stable name derived from its generating feature and sketch element, kept across rebuilds; references in features resolve by name | 2C | high |
| 2E | `mf-ops` sweeps: extrude (Pad/Pocket profile solids with limits: dimension, up to next/last/plane, mirrored extent, draft), revolve (Shaft/Groove) from sketch profiles | 2A 2B | high |
| 2F | `mf-ops` booleans: union, subtract, intersect on B-rep (face-face intersection curves, face splitting, classification, shell reconstruction), with coincident, tangent and partial-overlap faces handled; result always passes `Body::check`; failures are errors, never a broken body | 2A 2D | high (hardest item of the stage) |
| 2G | Dress-up: Hole (simple, counterbore, countersink, threaded as annotation), Edge Fillet (constant radius, rolling-ball on planar/cylindrical/conical faces first), Chamfer, Draft, Shell, Thickness | 2F | high |
| 2H | Transformation features: mirror, rectangular and circular pattern, user pattern; translate/rotate/scale body | 2F | routine |
| 2I | Parameters and formulas: named parameters, expression parser and evaluator with units, formula-driven feature parameters (`Param.expr`), dependency tracking through formulas, design-table import later | 2C | high |
| 2J | Sketcher workbench UI: enter/exit sketch on a plane or planar face, drawing tools with snapping and auto-constraints, constraint and dimension display and editing, degree-of-freedom colouring, trim/extend/offset/mirror/fillet/chamfer corner | 2B | high |
| 2K | Part Design workbench UI: Pad, Pocket, Shaft, Groove, Hole, Fillet, Chamfer, Draft, Shell, patterns, booleans between bodies, define-in-work-object, reorder and edit with replay, update diagnosis | 2E 2F 2G 2H 2J | high |
| 2L | Guide: Sketcher and Part Design user pages and theory pages (constraint solving, boolean algorithm, naming, blends) | all | routine |

Acceptance for the stage: a standard set of benchmark parts (bracket with holes and fillets, flange
with circular pattern, shaft with grooves, shelled housing) built by script, each passing `Body::check`,
volume and area checked against hand calculation or an independent derivation, rebuilt after parameter
edits without losing references, saved, reopened and identical. Booleans additionally run a property
test: random pairs of primitives in random poses, volume of union + volume of intersection = sum of
volumes, to 1e-8 relative.

## Performance budgets (to be measured and filled in)

| Measure | Budget | Measured |
|---|---|---|
| Frame time, 10,000 instances of 100 distinct shapes, 5M triangles in view | under 16 ms | 1.63 ms mean full frame at 10.8M triangles (renderer CPU 0.78 ms, p95 frame interval 4.8 ms); 41M triangles: 1.67 ms mean, p95 interval 13.1 ms, worst 26.8 ms. 1920x1080, development PC, GPU adapter not confirmed (2026-12-23) |
| Full UI frame with a 10,002-row specification tree expanded | under 16 ms | 1.24 ms mean, 1.53 ms p95 |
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
- 2026-12-23 (session 1, end): stage 1 is built and verified by the lead: `cargo fmt --all -- --check`,
  `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` (821 passed) all clean;
  the lead ran its own script through `manifold --batch`, opened the saved file in the real window, and
  checked mass properties against hand calculation. Guide site is live at
  https://bennygodwinm.github.io/manifold/ (Pages from `main` `/docs`; viewed in a browser). Private
  vulnerability reporting is enabled on the repository. Nothing has been released or tagged.
- 2026-12-23, later: **v0.1.0 released** (tag `v0.1.0` on commit `1750abf`; zip + SHA-256 on the
  GitHub releases page; published by `.github/workflows/release.yml` after a green rehearsal and green CI).
  The accessibility audit ("Reach" row) was done first: `crates/mf-app/ACCESSIBILITY.md`. The hand-over
  to a fresh session was refused by the app (a session can only be started on a turn the user begins
  while they are on Remote Control), so session 1 carried on into stage 2. The "FIRST JOBS" list below
  is therefore done (items 1 to 3) or under way (item 4).
- Stage 2 progress (all verified by the lead: tests re-run, critical code read, independent review
  tests with hand-derived answers added as `tests/*review*.rs`):
  - 2A1 curve-curve and curve-surface intersection: `mf_geom::intersect` (done).
  - 2A2 surface-surface intersection: mf_geom::intersect::surface_surface (done). Limits: partial
    coincidence returns Undecided; NURBS-NURBS is slow (about 190 ms).
  - 2B sketch solver + 2B2 sketch operations and crossing checks: `mf-sketch` (done). Diagnosis has
    three classes: redundant, conflicting, degenerate (constraint ineffective only at this arrangement).
  - 2C ordered solid features (body = ordered list, in-work object, schema 3): done. combine in
    mf-feat merges disjoint lumps for Add and errors for Remove/Intersect until booleans are wired in.
    Clean-up owed: edit.rs, document.rs, container.rs exceed the 400-line guideline.
  - Sketch node kind, sketch.edit commands, sub-shape reference values with position hints, and
    Pad / Pocket / Shaft / Groove kinds (headless): done.
  - (superseded: see STATE below)
  - 2D persistent names: `mf_topo::name` (done). Piece 0 = sole member, groups number from 1;
    `resolve` gives Exact / Moved / Lost. Known limit: a new piece sorting ahead of others shifts later
    numbers undetected, so feature references must also store a position hint and use it when the
    answer is Moved (to do in the sub-shape reference package).
  - 2E extrude and revolve: `mf_ops::sweep` (done). Draft only for lines and arcs.
  - 2I formula language: `mf-expr` (done; not yet wired into `mf-doc`).
  - Sketch node, `sketch.create` / `sketch.edit` / `sketch.measure`, sub-shape references with hints,
    Pad / Pocket / Shaft / Groove: done and checked by the lead (pad on a pad's top face follows a
    dimension change; volumes match to 13 digits after a solver refinement pass was added in
    `mf-sketch/src/solver/lm.rs`). Open: the ambiguous-reference error has no test.
  - STATE 2026-12-23 (later): everything below is COMMITTED on `main` (commit faa4566, 400 files,
    whole-workspace gate green: fmt, clippy -D warnings, 1,277 tests) with workspace version
    `0.2.0-dev` and a `0.2.0 - Unreleased` changelog section. At release: set the version to `0.2.0`
    and date the changelog heading (the release workflow needs tag = workspace version).
    Done and checked by the lead against hand values or in the real app:
    - 2F booleans `mf_ops::boolean` (union, subtract, intersect; touching contacts; 1996/2000 random
      pairs, zero wrong). Declined: crossing tangencies, zero-thickness walls, Steinmetz subtract.
      Lead review tests: `crates/mf-ops/tests/boolean_review.rs`.
    - `mf-feat::combine` uses booleans. Hidden per-feature flag `assemble`: absent (old files,
      upgraded nodes) = keep as separate lump, so 0.1.0 files open unchanged; commands write `false`.
    - Formulas and user parameters (`param.*`, `feature.set_formula`, `sketch.set_formula`,
      `relations.list`), incremental (10,000-parameter chain: 133 ms build, 44 ms change).
    - Sketcher interface parts 1 and 2 (`crates/mf-app/src/sketcher/`).
    - Edge fillet and chamfer kernel `mf_ops::blend` (analytic blends only; review tests in
      `crates/mf-ops/tests/blend_review.rs`).
    - Nine guide theory pages ("Coming in 0.2.0" tag).
  - STATE 2026-12-24, later. 0.2.0 still NOT released. Last commit on main: 964a15e (gated, CI
    green). Everything below it is UNCOMMITTED in the working folder and not yet through the
    whole-workspace gate (fmt, clippy -D warnings, `cargo test --workspace --no-fail-fast`, no
    golden modified, the lead's scripts `target\tmp\lead-*.jsonl` re-run in the release app):
    a. Status pages (README, site, quality page with audit verdicts), guide corrections, scripting
       page (40 of 46 command ids documented, 6 internal), macro replay order, accessibility walk
       over every stage 2 surface from the feature registry. ACCEPTED.
    b. Session scale: result cache keyed by hash of settings, node and input stamps (LRU,
       `model.result_cache_mb`, default 512), so undo / redo / set-back / un-suppress evaluate
       nothing (2.4 ms on a 200-feature part, was 22 s); instance and parameter insert are
       amortised constant (10,000 instances one command each: 1.7 s, was 240 s); modelling range
       `model.range` (default 1e6 mm) raised as a node error before kernel work and on open;
       unknown tree fields refused with a message; size-relative tessellation
       (`tess.reference_size`, `tess.max_points_per_face`). ACCEPTED after the lead's check in the
       app (flange at 2e6 mm: range error in 66 ms; at 9e5 mm: volume = hand value).
    c. Kernel pass 1 and 2: cached face trees, geometry and volume terms; checks skip carried
       faces; size hang fixed (subdivision only for periodic pcurves). Pad on a 50-feature body
       147 -> 4 ms, on an 800-feature body 812 -> 65 ms; 30 x 30 holes as one pattern 3.4 -> 0.5 s;
       shell of 144 bosses 25 -> 0.36 s. NOT enough: every boolean stage still walks every face
       (about 17 microseconds per face per operation).
    RUNNING when this was written (workers; results not yet seen or checked):
    d. Kernel local operations by splice (lead's design): active faces = those whose box meets the
       other operand's box; the pipeline runs on a sub-model; edges to carried faces are frozen;
       result = base body with carried entities copied in bulk + new pieces; names must equal the
       full path's. Targets: pad on 800-feature body under 10 ms, fillet under 8 ms, 30 x 30
       holes one at a time under 3 s, at most 0.5 microseconds per carried face. Same splice for
       fillet, chamfer, thickness, draft. Equality test local versus full path in
       `crates/mf-ops/tests/incremental.rs`.
    e. Messages and constants (audit gaps 8 and 9) outside the kernel crates: every user-visible
       message a key plus arguments through the string table, stable `code` in batch output,
       kernel errors mapped to user wording, scan tests against new literals; kernel inventory
       written to `target\tmp\kernel-hardwired.md` (kernel crates to be converted after d).
  - STAGE 2 BUDGETS (release build; harness `cargo test --release -p mf-session --test
    audit_perf -- --ignored --nocapture --test-threads=1` and `crates/mf-ops/tests/perf_scale.rs`).
    Reached so far, worker-measured on a loaded machine, to be re-measured by the lead at the gate:
    undo / redo / set-back under 50 ms (2.4 ms); change the last of 200 features under 100 ms
    (172 ms: NOT met, most of it is display work, not kernel); change the first of 200 under 2 s
    (1.09 s); 30 x 30 hole pattern create under 1 s (2.7 s: NOT met, kernel part is 0.5 s);
    10,000 instances one command each under 10 s (1.7 s); one more instance under 5 ms (32
    microseconds); 10,000 parameters under 60 s (0.17 s).
  - NEXT, in order:
    1. Check d and e when they report (re-run the lead scripts: volumes must be exactly
       46190.44263153227 / 92380.885263064.. / 93285.663947298.., 47752.20833456487, 8472.0 /
       26906.66666666667 / 30430.226666666673 / 8960.168307972834, 23785.398163397447 /
       23282.743338823082 / 23141.37166941154 / 35141.37166941154, and the lead-refs four).
    2. Non-kernel time per command: find why "change last" costs 172 ms and the 30 x 30 pattern
       2.7 s when the kernel needs about 15 ms and 0.5 s (tessellation of carried faces should be
       reused per face; scene update incremental). One follow-up to the session-scale work.
    3. Convert kernel crates' free-text errors and literal tolerances from the inventory (after d).
    4. Whole-workspace gate, commit, push, CI, `gh workflow run stress.yml -f iterations=30`.
    5. Re-audit only the rows that were not met (Performance, Hostile input, Honest status,
       Nothing hard-wired) with a fresh worker and the same method as
       `docs/audits/stage2-audit.md`; put the result in `docs/quality.html`.
    6. A hand-driven session in the real window (never done yet for stage 2).
    7. Release: version `0.2.0`, dated changelog heading, `Cargo.lock`, tag `v0.2.0`, check the
       published zip, update README / site status from "in development" to released.
  - Known and accepted for 0.2.0: entity-level structural sharing between versions of a solid is
    not done (needs `Body::data()` to stop returning flat owned arenas); history memory is
    bounded by the result cache instead (a 200-feature part holds about 490 MB at the default
    512 MB cap). Schedule the sharing with the stage 3 kernel work.
  - Local safety copies of earlier uncommitted states: `refs/backup/stage2-snapshot-1` and `-2`
    (not pushed; can be deleted now that the work is on `main`).
- FIRST JOBS FOR SESSION 2, in order:
  1. Read the result of the release rehearsal (`gh run list --workflow release.yml`; the run started
     2026-12-23 by `workflow_dispatch`, which publishes nothing) and of CI on the last commit; fix what failed.
  2. Audit the one Enterprise-bar row not yet verified, "Reach": every control (action-bar buttons,
     tree rows, compass, panels, custom-painted widgets) has an AccessKit name and is reachable and
     operable by keyboard alone; fix gaps, add tests.
  3. Only if 1 and 2 are clean: set the CHANGELOG heading to `## [0.1.0] - <date>`, commit, push tag
     `v0.1.0` (the release workflow publishes the zip), check the published release, and record it here.
     The user has authorised publishing for this repository (see the Publishing row above).
  4. Then start stage 2 from the plan above (packages 2A, 2B and 2C are independent and can start together).
- Working method reminders: effective-use (lead plans, briefs, verifies; Sonnet medium-effort workers
  build; scaffold a new crate's `Cargo.toml` + `lib.rs` yourself before briefing a worker so the
  `crates/*` glob never sees a half-made crate; workers build with `-p <crate>` and never commit);
  hand over automatically at about 300K context; verify for real before calling anything done; do not
  let workers touch the system clipboard or write screenshots containing the user's local paths.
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
