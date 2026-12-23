# Stage 2 audit against the Enterprise bar

Audited: HEAD 5a16aa4 plus the other workers' uncommitted edits as they stood during the audit
(2026-12-23). Windows 11, release build for timings unless stated.

| Bar row | Verdict |
|---|---|
| Never lose work | Met |
| Files outlive versions | Met with noted limits |
| Hostile input | **Not met** (hangs; no panics found) |
| Valid geometry | Met with noted limits |
| Determinism | Met |
| Performance | **Not met** |
| Supply chain | Met |
| Diagnostics | Met |
| Automation parity | Met with noted limits |
| Reach | Met with noted limits |
| Untrusted files | Met with noted limits |
| Honest status | **Not met** |
| Ground rule: nothing hard-wired (also asked) | **Not met** |
| Ground rules: code (unsafe, unwrap, docs) | Met |

Suites run: `cargo test -p mf-doc -p mf-session -p mf-sketch -p mf-expr -p mf-feat` 503 passed,
0 failed, 14 ignored; `cargo test -p mf-app` 175 passed, 7 ignored. `mf-geom`, `mf-topo`,
`mf-ops` were being edited and were not rerun here; CI run 51408910645 (commit 5a16aa4) passed on
Windows, Ubuntu and deny, and the Stress GPU run passed.

New tests (all in `crates/mf-session/tests/`): `audit_common/`, `audit_fuzz.rs` (12 pass),
`audit_edges.rs` (6 pass, 3 ignored as findings), `audit_files.rs` (6 pass, 2 ignored as slow,
both passed when run), `audit_perf.rs` (ignored timings). Clippy (`-p mf-session --all-targets
--no-deps -D warnings`) and rustfmt are clean for them. The 1-vs-8-thread test is in `audit_files.rs`.

## Gaps, ranked

| # | Severity | Gap |
|---|---|---|
| 1 | release blocker | README, docs/index.html, docs/quality.html still say stage 1 / "no sketcher"; guide pages carry "not released" notes |
| 2 | should fix before release (blocker if the Hostile input row must be met as written) | Large but legal sizes make rebuild and file open effectively hang |
| 3 | should fix before release | 200-feature part: 35 s to change the first feature, 22 s undo; 30x30 hole pattern 5 s; no stage 2 budgets recorded |
| 4 | should fix before release | Macro recorded after replacing a formula with a value does not replay |
| 5 | should fix before release | Guide says the sketch origin is not tied automatically; it is |
| 6 | should fix before release | Sketch scale operations bypass the coordinate limit (radius 4e27 accepted and saved) |
| 7 | can follow | Unknown fields in the tree of a current-schema file are dropped silently on save |
| 8 | can follow | Error messages are English literals outside the string table |
| 9 | can follow | Literal tolerances and limits in kernel, sketch and interface code |
| 10 | can follow | Accessibility walk and keyboard tests do not cover stage 2 surfaces |
| 11 | can follow | `feature.reorder`, `part.define_in_work` not in any scripting documentation |
| 12 | can follow | `product.insert_instance` cost grows with instance count (48 ms each near 9,000) |

## Never lose work: met
Every acceptance part plus an extra part (user parameters, formulas, thickness, offset plane,
patterns, mirror) recovered identically from the autosave journal after a simulated crash
(`every_stage_2_part_reopens_identically_and_recovers_from_a_crash`). The stage 1 recovery tests
use only a block, so this fills the gap. All acceptance scripts undo all / redo all to identical
documents (22 to 61 steps), 80 rounds of 40 random stage 2 commands do too, and
`every_stage_2_command_undoes_and_redoes` passes. The interface has no direct document
transaction: panels preview through Session methods, then record the command.

## Files outlive versions: met with noted limits
Golden tests pass (mf-doc, mf-session). Reopen gives the identical document, tree, volumes and
areas after a forced rebuild, and a byte-identical TREE section on re-save. Schema 4 is refused:
"schema version 4 is newer than the supported version 3".

**Gap 7 (can follow).** At schema 3, an unknown top-level or node field in the TREE section is
dropped on save with no message (`unknown_fields_and_newer_schema`, "kept on save: false").
Unknown parameters are kept; an unknown field in sketch data becomes a node error. Fix: state in
ARCHITECTURE that the schema number is the only forward-compatibility guard, or keep unknown
fields through a flattened map.

## Hostile input: not met
No panic in: 3,666 random and 4,000 malformed `sketch.edit` cases, about 10,000 `feature.insert`,
16,400 commands with arbitrary JSON, 20,254 formulas (nesting to 100,000, cycles, unit
mismatches, overflow), 1,600 feature chains, 9,000 points in one edit (1.6 s debug), every
truncation and every single-bit flip of a 2,534-byte file (refused, or identical document at 14
harmless offsets), 200 multi-byte damage cases, and 3,600 absurd values in saved trees.
(Counts are from the runs before some argument names in the fuzz tests were corrected; the
corrected tests also pass.)

**Gap 2: hangs.** Release build, `manifold --batch`:

| Case | Time |
|---|---|
| Flange acceptance part, `param.set Height` 1,000 / 10,000 / 100,000 / 1,000,000 mm | 0.5 s / 1.2 s / 54 s / over 400 s (killed) |
| Tube (R25/R15) with an up-to-last keyway pocket, 1 / 10 / 30 / 100 m long | 0.6 / 2.3 / 4.7 / 45 to 60 s (23 MB peak, succeeds) |
| `prim.cylinder` radius 1e9 | 5.7 s |
| Circle radius 1e9 padded | 6.2 s |
| Debug: a saved flange with one dimension edited to 1e9 | 33 s to open |

Memory did not grow without bound. Tests: `a_long_keyway_tube_rebuilds_within_ten_seconds`
(ignored, AUDIT 2). Flange repro: run `crates/mf-session/tests/acceptance/flange.jsonl` (without
its mass-property lines), then `{"id":"param.set","args":{"name":"Height","value":1000000}}`.
Smallest fix: the cost grows roughly with length over chord tolerance, so look for sampling or
tessellation at a fixed absolute step in the limited pocket and cylinder paths (not profiled); cap
samples per curve or surface, or refuse sizes beyond a settable modelling range with a node error.

**Gap 6.** `bounded()` in `mf-session/src/sketch.rs` limits arguments "so that no result can
overflow", but three `sketch.edit` scales by 1e9 are each accepted: area 5.0e55 mm2, then padded,
saved and reopened. Test `sketch_operations_keep_coordinates_in_range` (AUDIT 4). Fix: validate
resulting coordinates and radii after each op (and in `mf-sketch` validation on load).

## Valid geometry: met with noted limits
`Body::check` ran on every solid after each fuzz and acceptance step: no invalid body. Sizes under
tolerance are node errors (`sizes_under_tolerance_are_node_errors`). Volumes of the pattern parts
match hand calculation. Limits: declined cases listed in the CHANGELOG; huge sizes are slow (gap 2).

## Determinism: met
`stage_2_parts_are_the_same_on_any_thread_count`: TREE and DISP identical with 1 and 8 threads for
all acceptance parts and the extra part.

## Performance: not met
ROADMAP records budgets only for stage 1 measures; none for sketch solve, rebuild, patterns or
formulas, so "past budget fails the stage" cannot be applied to stage 2 (part of gap 3). There are
no automatic benches.

| Measure | Result | Reference |
|---|---|---|
| 10k formula chain: build / change first | 0.58 s / 49.5 ms | none recorded |
| 10k independent formulas, change one | 46 us | none |
| Solve, 506 / 1008 entities (solve_bench) | 24 ms / 5 ms; drag 28 / 8 ms | none |
| Session, 2,000 entities: build / drag commit | 105 to 153 ms / 40 to 141 ms | none |
| App, 500 entities: UI frame / drag step | 0.39 / 0.45 ms mean | 16 ms frame: met |
| Picking, 100-hole plate | 1.0 ms worst | met |
| 10 / 20 / 30 squared hole pattern: create | 0.32 / 2.6 / 5.1 s | none |
| Same, change the base pad | 0.29 / 2.2 / 3.5 s | acceptance rebuild 2 s: exceeded |
| 200 features: build one by one | 61 s; 0.78 s per feature at 161 | none |
| 200 features: change first / middle / last | 35 s / 38 s / 0.52 s | 2 s: exceeded |
| 200 features: undo / full rebuild | 22 s / 30 s; 274 MB | exceeded |
| 9,520 instances: frame / selecting | 2.0 ms / 10.6 ms mean, p95 12.1 | 16 ms: met |
| Open that product / scene snapshot | 73 ms / 1.1 ms | 2 s, 200 ms: met |

**Gap 3.** Rebuild is incremental (change first: 201 evaluations; middle: 101; last: 2), so the
cost is per evaluation, growing with the size of the solid (each pad or pocket booleans against
everything before it). Repro: `cargo test --release -p mf-session --test audit_perf --
--ignored --nocapture --test-threads=1`. Smallest fix for release: record stage 2 budgets and
state the limit in the CHANGELOG; then profile the boolean (face bounding-box tree, skip
untouched faces).

**Gap 12.** Inserting instances one command at a time took 2.5 s for the first 1,000 and 48 s for
the ninth; 9,520 in 240 s. Probably a whole-document pass per command (not profiled).

## Supply chain: met
The only new crates in `Cargo.lock` since v0.1.0 are `mf-expr` and `mf-sketch`. `cargo-deny` is
not installed here; the CI deny job passed. `deny.toml` has two documented licence exceptions.

## Diagnostics: met
Feature errors are per node and name it ("Pad.1: extrude: end (0) must exceed start...",
"depends on failed node 'Pad.1'"); refusals say why ("'A' is used by the formula of B").

## Automation parity: met with noted limits
`every_session_command_is_registered_and_every_button_is_callable` passes.

**Gap 4.** `mf-app/src/panel/mod.rs` (about lines 346 to 353) records `feature.set_params` before
`feature.clear_formula`, while the preview (lines 224 to 228) runs the clear first. Replay is
refused: "'PartBody\Pad.1\length' is driven by the formula '2mm * 4'". Found by reading the code;
`macro_of_replacing_a_formula_by_a_value_replays` (AUDIT 3) replays the recorded order at session
level, not through the window. Fix: record the `clear_formula` entries first.

**Gap 11 (can follow).** `feature.reorder` and `part.define_in_work` appear in no scripting
documentation (history.html describes the menu items only). `ref.plane` offset parameters are not
on scripting.html.

## Reach: met with noted limits
UI Automation probe of the release program on nine stage 2 surfaces (Sketcher, constraint dialog,
analysis, pad, fillet, hole, shell, rectangular pattern, New Parameter): no unnamed control. The
only controls not keyboard-focusable were the tree's collapse arrows (arrows in the tree do this).
`ACCESSIBILITY.md` honestly lists what has no keyboard route (rectangle selection, picking
constraints, dragging, operation picks and placements, canvas glyphs not in the AccessKit tree);
against the row's "every control", those are misses. No screen reader was tried.

**Gap 10.** `every_interactive_node_has_a_role_and_a_name` (access.rs) walks stage 1 surfaces
only. The constraint dialog and New Parameter are opened by click in tests; no test operates them,
Sketch Analysis, or the "Formula for ..." buttons by keyboard. Fix: add the surfaces above to the
walk and one keyboard test per dialog.

## Untrusted files: met with noted limits
No new path or code execution in stage 2 (formulas have no I/O). Damaged and absurd files do not
panic. Opening a crafted or merely large file can freeze the program (gap 2), since rebuild on
open has no time limit or cancel.

## Honest status: not met
**Gap 1.** README "Status" says stage 1 of 8, "There is no sketcher, pad or pocket, no booleans";
the roadmap table says stage 2 "Not started"; `docs/quality.html` and `docs/index.html` say the
same, and quality.html has no stage 2 rows. 15 guide/theory pages mention not being released. The
README test table is stale. The CHANGELOG is accurate but "Unreleased". Fix: update all at release.

**Gap 5.** `docs/guide/sketcher.html`, "The origin is not tied automatically" (clicking a circle
or centred rectangle centre on the origin does not tie it) contradicts the paragraph above it and
the test `centred_rectangle` in `app/tests/sketch/tools.rs`, which asserts a Fix constraint. Fix:
delete that section.

Other spot checks that matched the program: a used parameter cannot be deleted; a feature cannot
move before one it uses; pad length defaults to 10; an offset without up_to_plane is refused;
reference margin default 2.0; Ctrl+E and Ctrl+R defaults. Every stage 2 feature has a guide page.

## Code rules: met
No `unsafe` (forbidden by workspace lint). No `unwrap`, `expect`, `panic!`, `assert!` in non-test
code (scan; `.unwrap(` hits in ssi are a periodic-parameter method). `missing_docs` is warned in
mf-doc, mf-feat, mf-session; `-W missing_docs` on mf-sketch, mf-expr, mf-geom, mf-ops, mf-topo
reports nothing.

## Nothing hard-wired: not met
Colours and sizes are settings. Command labels are in the string table.

**Gap 8.** About 370 lines with English literal messages in mf-expr, mf-sketch, mf-ops, mf-feat,
mf-session, mf-app that users see in panels and notices (approximate scan, appendix B), and
`ui.label("f(x)")` at `mf-app/src/sketcher/windows.rs:198`. Fix: give errors codes and arguments
and format them through the string table, or record the exception for kernel messages.

**Gap 9.** Literal tolerances in non-test code (appendix A), e.g. `mf-ops` blend, boolean, offset;
`mf-geom/intersect`; `mf-sketch/ops`; `mf-app/sketcher`. Also named constants not in settings:
`mf-feat/src/dress_faces.rs:44` MAX_DRAFT_DEGREES, `pattern/apply.rs:19,21`, `sketch.rs:26-30`,
`sweeps.rs:32`, `tools.rs:16`, `schema/values.rs:236`; `mf-session` `knowledge.rs:27,29`,
`edit.rs:21`, `tree.rs:10`. Fix: derive from the tolerance object, or name and justify each.
Line numbers are from the tree during the audit; other workers were moving code.

## Appendix A: lines with literal tolerances
- crates/mf-app/src/panel/fields.rs: 13
- crates/mf-app/src/panel/reference.rs: 97
- crates/mf-app/src/pick/cast.rs: 16 86 94
- crates/mf-app/src/pick/model.rs: 37
- crates/mf-app/src/sketcher/annot/dimensions.rs: 48
- crates/mf-app/src/sketcher/edit.rs: 115
- crates/mf-app/src/sketcher/measure.rs: 75 318
- crates/mf-app/src/sketcher/model.rs: 121
- crates/mf-app/src/sketcher/operate/tools.rs: 33
- crates/mf-app/src/sketcher/plane.rs: 61
- crates/mf-app/src/sketcher/session.rs: 264
- crates/mf-app/src/sketcher/snap.rs: 255
- crates/mf-app/src/sketcher/snap/segments.rs: 22 121 123 126
- crates/mf-app/src/sketcher/tools.rs: 99 137
- crates/mf-expr/src/options.rs: 33 34 35
- crates/mf-feat/src/limits.rs: 236
- crates/mf-feat/src/refs.rs: 40
- crates/mf-geom/src/intersect/arc.rs: 121
- crates/mf-geom/src/intersect/patch.rs: 193
- crates/mf-geom/src/intersect/piece.rs: 228 239
- crates/mf-geom/src/intersect/solve.rs: 92 106 138 150
- crates/mf-geom/src/intersect/ssi/clip.rs: 64 204 206
- crates/mf-geom/src/intersect/ssi/driver.rs: 114 292
- crates/mf-geom/src/intersect/ssi/edges.rs: 29 56 130 207
- crates/mf-geom/src/intersect/ssi/newton.rs: 69 108 113
- crates/mf-geom/src/intersect/ssi/output.rs: 35 122 146 194 196
- crates/mf-geom/src/intersect/ssi/pair.rs: 15 159 204 239 249
- crates/mf-geom/src/intersect/ssi/pcurve.rs: 41 64 195
- crates/mf-geom/src/intersect/ssi/plane.rs: 149 185 247
- crates/mf-geom/src/intersect/ssi/side.rs: 12
- crates/mf-geom/src/intersect/ssi/touch.rs: 52 57 71 73 139 141 155 170 175 203 228 243 281 285 291
- crates/mf-geom/src/intersect/ssi/trace.rs: 45 61 176 192
- crates/mf-geom/src/intersect/ssi/tracer.rs: 160 167 267 299
- crates/mf-ops/src/blend/ends.rs: 301 304
- crates/mf-ops/src/blend/guard.rs: 75 138
- crates/mf-ops/src/blend/kept.rs: 111
- crates/mf-ops/src/blend/meet.rs: 210
- crates/mf-ops/src/blend/pcurve.rs: 19 70 130
- crates/mf-ops/src/blend/section.rs: 82
- crates/mf-ops/src/blend/strip.rs: 123 229
- crates/mf-ops/src/boolean/arrange.rs: 156
- crates/mf-ops/src/boolean/assemble.rs: 250 252
- crates/mf-ops/src/boolean/classify.rs: 190
- crates/mf-ops/src/boolean/cuts.rs: 274 293
- crates/mf-ops/src/boolean/heal.rs: 67
- crates/mf-ops/src/boolean/input.rs: 122
- crates/mf-ops/src/boolean/merge.rs: 111
- crates/mf-ops/src/boolean/pcurve.rs: 13 118 146 197
- crates/mf-ops/src/boolean/refit.rs: 14 21 49 54
- crates/mf-ops/src/boolean/split.rs: 180
- crates/mf-ops/src/boolean/trace.rs: 64 86
- crates/mf-ops/src/offset/interfere.rs: 59
- crates/mf-ops/src/offset/pcurve.rs: 61 109 158
- crates/mf-ops/src/offset/solve.rs: 12 109 149
- crates/mf-session/src/options.rs: 61 95
- crates/mf-sketch/src/crossing.rs: 150
- crates/mf-sketch/src/ops/modify.rs: 21 31 48
- crates/mf-sketch/src/ops/transform.rs: 176
- crates/mf-sketch/src/profile/nest.rs: 13
- crates/mf-sketch/src/solver/mod.rs: 78 79 81 83 85 86 87 90 93

## Appendix B: lines with literal messages (approximate)
- crates/mf-app/src/app/setup.rs: 158 204
- crates/mf-app/src/doc/journal.rs: 123
- crates/mf-app/src/doc/scene.rs: 115
- crates/mf-app/src/doc/tree.rs: 109
- crates/mf-app/src/panel/mod.rs: 66
- crates/mf-app/src/pick/model.rs: 64
- crates/mf-app/src/script.rs: 56
- crates/mf-app/src/shot.rs: 60
- crates/mf-app/src/sketcher/session.rs: 216
- crates/mf-app/src/viewport/gpu.rs: 102 111
- crates/mf-expr/src/dimension.rs: 74
- crates/mf-expr/src/eval.rs: 64 74 277
- crates/mf-expr/src/functions.rs: 63 70 77 107 169
- crates/mf-expr/src/infer.rs: 46
- crates/mf-expr/src/lexer.rs: 107 163 170 212
- crates/mf-expr/src/parser.rs: 12 26 28 30 78 126 142 204 205 206 216 218 220 231 239 244 268
- crates/mf-expr/src/value.rs: 242
- crates/mf-feat/src/combine.rs: 50 51 63
- crates/mf-feat/src/disp.rs: 60 88 147 166 170 183 194 200 202 214
- crates/mf-feat/src/dress.rs: 32 34 40 43
- crates/mf-feat/src/dress_faces.rs: 59 81 97 108 122 164 172
- crates/mf-feat/src/hole.rs: 47 62 90 115 122 144 157 166 222
- crates/mf-feat/src/kinds.rs: 56 99 102 136 229
- crates/mf-feat/src/knowledge.rs: 43
- crates/mf-feat/src/limits.rs: 60 83 87 124 158 169 199 237 258 287
- crates/mf-feat/src/pattern/apply.rs: 69 113 122
- crates/mf-feat/src/pattern/kinds.rs: 75 136 138 148 173 176 199 202 213
- crates/mf-feat/src/pattern/layout.rs: 29 47 52 55 105
- crates/mf-feat/src/pattern/reference.rs: 29 36 77 83 88 91
- crates/mf-feat/src/plane.rs: 22
- crates/mf-feat/src/reference_json.rs: 38 40 44 48 50 53 75 91 100
- crates/mf-feat/src/refs.rs: 66
- crates/mf-feat/src/refs/origin.rs: 61 62
- crates/mf-feat/src/schema/reference.rs: 25 38 65 101
- crates/mf-feat/src/schema/values.rs: 7 25 30 33 35 38 41 89 135 167 169 190 191 200
- crates/mf-feat/src/sketch.rs: 61 63 75 79 83 87 105
- crates/mf-feat/src/sweeps.rs: 36 40 48 85 168 194 200 203 211 215 223 229
- crates/mf-ops/src/blend/build.rs: 65 132 147
- crates/mf-ops/src/blend/corner.rs: 28
- crates/mf-ops/src/blend/ends.rs: 225
- crates/mf-ops/src/blend/faces.rs: 107
- crates/mf-ops/src/blend/junction.rs: 144 159
- crates/mf-ops/src/blend/kept.rs: 152
- crates/mf-ops/src/blend/mod.rs: 118 124 252 256 259 273
- crates/mf-ops/src/blend/plan.rs: 84
- crates/mf-ops/src/blend/section.rs: 217
- crates/mf-ops/src/blend/strip.rs: 190 287
- crates/mf-ops/src/blend/sweep.rs: 76 165 172
- crates/mf-ops/src/boolean/arrange.rs: 165
- crates/mf-ops/src/boolean/contact.rs: 106
- crates/mf-ops/src/boolean/cuts.rs: 51
- crates/mf-ops/src/boolean/input.rs: 114
- crates/mf-ops/src/boolean/mod.rs: 147 150 154
- crates/mf-ops/src/boolean/trace.rs: 183 200
- crates/mf-ops/src/mass.rs: 46 86
- crates/mf-ops/src/offset/mod.rs: 112 115 118 126 135 158 165 243 251
- crates/mf-ops/src/offset/shell.rs: 78 89 96 135
- crates/mf-ops/src/offset/surfaces.rs: 63
- crates/mf-ops/src/primitives.rs: 38 158 162 171 176 182 339
- crates/mf-ops/src/sweep/check.rs: 19 22 26 78 92 96
- crates/mf-ops/src/sweep/draft.rs: 55 74
- crates/mf-ops/src/sweep/extrude.rs: 72 76 85 134 195 346
- crates/mf-ops/src/sweep/faces.rs: 79
- crates/mf-ops/src/sweep/mod.rs: 103
- crates/mf-ops/src/sweep/revolve.rs: 220
- crates/mf-ops/src/sweep/seg.rs: 44 52 64 71 89
- crates/mf-session/src/args.rs: 23
- crates/mf-session/src/commands.rs: 173 247
- crates/mf-session/src/dependents.rs: 33
- crates/mf-session/src/edit.rs: 36 56 182 255 284 287 294
- crates/mf-session/src/files.rs: 105 182 315
- crates/mf-session/src/files/recovery.rs: 98 105 126 130 141
- crates/mf-session/src/hole.rs: 48 58 68 84 121
- crates/mf-session/src/insert.rs: 48 140 142 145 174 176
- crates/mf-session/src/knowledge.rs: 81 102 117 124 239 287 344
- crates/mf-session/src/knowledge/commands.rs: 29 232 238 261 268
- crates/mf-session/src/measure.rs: 71 80
- crates/mf-session/src/model.rs: 260 299
- crates/mf-session/src/model/external.rs: 34 36 54
- crates/mf-session/src/options.rs: 89 245
- crates/mf-session/src/preview.rs: 46 112
- crates/mf-session/src/preview_merge.rs: 19
- crates/mf-session/src/refs.rs: 80 100
- crates/mf-session/src/session.rs: 140
- crates/mf-session/src/sketch.rs: 145 208
- crates/mf-session/src/sketch_annotate.rs: 162 175 179 185 187
- crates/mf-session/src/sketch_ops.rs: 217 221 262 357
- crates/mf-session/src/sketch_support.rs: 62
- crates/mf-session/src/stress.rs: 140
- crates/mf-sketch/src/edit.rs: 90 130 141
- crates/mf-sketch/src/ops/copy.rs: 152 203 229 232 292
- crates/mf-sketch/src/ops/corner.rs: 177 202 258 301 318
- crates/mf-sketch/src/ops/curve.rs: 18 158 162 175
- crates/mf-sketch/src/ops/modify.rs: 78 111 135 205 222
- crates/mf-sketch/src/ops/offset.rs: 33 47 57 105
- crates/mf-sketch/src/ops/offset_chain.rs: 76 81 86 115 184 279 409
- crates/mf-sketch/src/ops/split.rs: 48 51 147 152
- crates/mf-sketch/src/ops/transform.rs: 59 86 118 124
- crates/mf-sketch/src/sketch.rs: 25 33 108 114 127 131 142 149 163 174 254 332
- crates/mf-sketch/src/solver/mod.rs: 152
- crates/mf-sketch/src/storage.rs: 49
- crates/mf-sketch/src/validate.rs: 46 53 87 123 125
