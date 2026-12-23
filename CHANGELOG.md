# Changelog

## [0.2.0] - Unreleased

Second stage: Sketcher and Part Design. In development; not every item below is finished, and
this version has not been released.

### Added so far

- **Sketcher**: points, lines, circles, arcs, ellipses and splines on a plane or a planar face;
  geometric and dimensional constraints with a solver that reports free, fully constrained,
  over-constrained and inconsistent geometry; drawing tools with snapping and detected
  constraints; typed coordinates; dragging; trim, corner, chamfer, offset, mirror and copies;
  a Sketch Analysis panel.
- **Sketch-based features**: Pad, Pocket, Shaft and Groove. A body is now an ordered list of
  features, each adding to or cutting the solid before it, with an in-work object and
  reordering.
- **Boolean operations** between solids (union, subtract, intersect), used by every feature.
- **References that survive edits**: faces, edges and vertices have persistent names, so a
  sketch placed on a face stays attached when earlier dimensions change.
- **Parameters and formulas**: user parameters with units, and formulas driving any feature
  parameter or sketch dimension.
- **Kernel**: curve and surface intersections; extrude and revolve; edge fillet and chamfer
  (not yet available as features).
- **Guide**: theory pages for the solver, intersections, booleans, persistent names, formulas
  and scripting.

### Changed

- File format version 3. Files from 0.1.0 open unchanged: their solids stay separate, as they
  were when written. Features created now fuse with the solid before them.

### Known limitations so far

- No Hole, Fillet, Chamfer, Draft, Shell, pattern or mirror features yet, and no panels for
  Pad, Pocket, Shaft and Groove: they are created from scripts.
- Booleans decline some contacts: surfaces that cross where they are tangent, and results that
  would have a wall of zero thickness.
- Fillets and chamfers cover straight and circular edges between planes, cylinders, cones and
  spheres; free-form blends are refused.
- Draft on extrusions only for lines and arcs.

## [0.1.0] - 2026-12-23

First stage: the foundation. This version builds simple parts from primitive solids and places
them in products. It is not yet a tool for designing real engineering parts.

### Added

- **Parts**: block, cylinder, cone, sphere, torus and extruded prism solids, and reference
  planes, with a panel that previews values as you type. Edit, rename, hide, suppress, delete,
  undo and redo.
- **Mass properties**: volume, surface area, centre of mass and inertia.
- **Products**: place parts by instance, from a definition in the product or from another file.
- **Files**: one `.mfd` file per part or product, atomic save, autosave, crash reports and
  recovery of unsaved work.
- **Window**: compass, document tabs, specification tree, action bar, command search, 3-D view
  with picking and standard views, two mouse presets, OLED and light themes, Preferences for
  every setting and key binding, log viewer.
- **Automation**: every action is a command; scripts, windowless batch mode and macro
  recording.
- **Keyboard and accessibility**: every control has an accessible name, role and state and can
  be reached and operated from the keyboard (F6 moves between regions, arrow keys in the tree,
  tabs and action bar, key equivalents for views, zoom and rotation); visible focus ring, a
  high-contrast option and interface scaling up to 200%.
- **Guide site** covering use and the theory behind stage 1.

### Known limitations

- No sketcher, pad, pocket, fillet, chamfer or booleans. Solids in one body are not merged.
- No assembly constraints, mechanisms, drawings or bills of materials.
- No import or export of STEP, IGES, STL, 3MF or other formats.
- Components are placed at the origin from the window; a placement needs a command.
- A script cannot use the result of an earlier line.
- Identical primitives at different positions do not share a mesh; use instances to repeat.
- Holes nested inside holes are not detected by the body check.
- Frame times have been measured on one development PC only.
- Accessibility has been checked through the accessibility tree and keyboard-only tests, not
  with a real screen reader. Faces and edges cannot be picked in the 3-D view from the keyboard.
- The action bar cannot be rearranged in an editor.
- The Windows download is a plain zip: no installer, and the program is not code-signed, so
  Windows may warn before running it.
