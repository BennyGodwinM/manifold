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
- **Dress-up features**: Hole (simple, counterbored, countersunk, tapered; blind, through all,
  up to next; flat or V bottom), Edge Fillet, Chamfer, Draft Angle, Shell and Thickness. Pad and
  Pocket can run up to the next face, the last face or a plane.
- **Transformation features**: Rectangular Pattern, Circular Pattern and Mirror, of one or more
  features or of the whole solid, with skipped instances.
- **Part Design interface**: definition panels for every feature with live preview, fields that
  appear only when they apply, picking of faces, edges and vertices in the view with a
  selection filter, and the same picking by keyboard. Formulas can be typed into any numeric
  field. Parameters and Relations appear in the tree.
- **Reference planes** offset from a plane or planar face, with the offset drivable by a
  formula.
- **Boolean operations** between solids (union, subtract, intersect), used by every feature.
- **References that survive edits**: faces, edges and vertices have persistent names, so a
  sketch placed on a face stays attached when earlier dimensions change.
- **Parameters and formulas**: user parameters with units, and formulas driving any feature
  parameter or sketch dimension.
- **Kernel**: curve and surface intersections; extrude and revolve; edge fillet and chamfer;
  face offset, shell and draft.
- **Guide**: how-to pages for the Sketcher and Part Design with a step-by-step first part,
  and theory pages for the solver, intersections, booleans, persistent names, formulas and
  scripting.
- **Large parts**: an operation costs time in proportion to the faces it touches, not to the
  size of the solid; results of every feature are kept in a memory-bounded cache
  (`model.result_cache_mb`), so undo, redo, setting a value back and un-suppressing recompute
  nothing; inserting an instance or a parameter costs the same in a small and a large document.
- **Modelling range**: a size or position beyond `model.range` (1,000,000 mm unless changed) is
  reported as an error on the feature at once, when it is set and when a file is opened.
  Display quality follows the size of the body (`tess.reference_size`,
  `tess.max_points_per_face`).

### Changed

- File format version 3. Files from 0.1.0 open unchanged: their solids stay separate, as they
  were when written. Features created now fuse with the solid before them.
- A file that holds a field this version does not know is refused with a message naming the
  field, instead of being opened with the field dropped.
- Deleting a feature that others depend on asks whether to delete them too, keep them or cancel
  (`edit.delete_default`).

### Known limitations so far

- Booleans decline some contacts: surfaces that cross where they are tangent, and results that
  would have a wall of zero thickness.
- Fillets and chamfers cover straight and circular edges between planes, cylinders, cones and
  spheres; free-form blends are refused.
- Shell, Thickness and Draft: faces that meet smoothly (a wall and its fillet) must be moved
  together; a cylinder can be drafted only along its axis; cones cannot be drafted.
- Pad and Pocket "up to" limits cannot be combined with draft, mirrored extent or a second
  length.
- A fillet whose corner lands exactly on the seam of a cylinder (four edges at one point), a
  full-round fillet and chamfers that overlap are refused.
- Subtracting one of two equal crossing cylinders from the other, and uniting or intersecting
  two equal crossed holes in a block, are declined.
- A formula cannot drive one component of a direction or position; use an offset plane.
- Patterns and Mirror take sketch-based features and holes as their object, not dress-up
  features or other patterns.
- Draft on extrusions only for lines and arcs.
- Pad, Pocket, Hole, booleans, fillets and chamfers cost in proportion to what they change.
  Thickness, Draft and Shell still work on the whole solid, so their time grows with its size.
- Each feature keeps its own copy of the solid. The memory of a long history is held to
  `model.result_cache_mb` (512 MB by default); results beyond it are rebuilt when needed.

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
