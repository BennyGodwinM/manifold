# Golden files

Each file here was written by a released schema version and must keep loading
forever. **Never regenerate, edit or delete them.** When the format changes,
add a new file for the new version and a test for it.

| File | Contents |
|---|---|
| `v1_part_with_display.mfd` | Part with one of each primitive and its `DISP` cache. |
| `v2_prism_points_with_display.mfd` | Schema 2: a prism with a `Points2` profile and its `DISP` cache. |
| `v3_part_with_display.mfd` | Schema 3: block, cylinder (in work) and sphere in one body, with its `DISP` cache. |
| `v3_sketches.mfd` | Schema 3: three sketches (on a plane and on a face), two pads, a shaft, a sub-shape reference, with its `DISP` cache. |
| `v3_knowledge.mfd` | Schema 3: user parameters, two driven sketch dimensions (one named), a pad driven by a parameter, with its `DISP` cache. |
| `v3_part_dressup.mfd` | Schema 3: a pad, Draft Angle, Shell and Thickness (with a face of another thickness), with its `DISP` cache. |
| `v3_patterns.mfd` | Schema 3: a pad, a rectangular pattern of a boss, a circular pattern and a mirror of a hole, with its `DISP` cache. |
| `v3_offset_plane.mfd` | Schema 3: a pad driven by a parameter, a plane offset from xy by a formula, a sketch on it and a pocket, with its `DISP` cache. |
| `v3_node_errors.mfd` | Schema 3: a pad, a fillet too large for it and a chamfer behind the fillet, with the stored messages of their errors and the `DISP` cache; saved after a reopen, so nodes that build are stored as not yet built. |

None of these files stores the hidden `assemble` parameter of solid features,
so each opens with its features assembled (separate lumps, volumes summed), as
it was written; see "File format" in `docs/ARCHITECTURE.md`. Features created
by commands store `assemble: false` and fuse.
