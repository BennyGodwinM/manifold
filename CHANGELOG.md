# Changelog

## [0.1.0] - Unreleased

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
