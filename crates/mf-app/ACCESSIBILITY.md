# Accessibility of the `manifold` app

The "Reach" row of the Enterprise bar in `docs/ARCHITECTURE.md`: every control
has an accessible name and can be reached by keyboard. Names and states go to
AccessKit (UI Automation on Windows). "String table" means `src/strings.rs`
through `mf_diag::i18n`; "command label" means the label in the command
registry.

## Keys that work everywhere

| Keys | Effect |
|---|---|
| Tab / Shift+Tab | Next or previous control; a dialog keeps them inside itself |
| F6 / Shift+F6 | Next or previous region: top bar, tree, viewport, action bar, open panel |
| Enter, Space | Activate the focused control (in a definition panel Enter is OK, see below) |
| Escape | End keyboard picking, else close the top-most menu, list, panel or dialog; focus returns to where it was |
| Menu key, Shift+F10 | Context menu of the focused tree row, document tab or numeric panel field (Edit formula, Clear formula) |

F6, Shift+F6 and every command shortcut below can be changed in
Preferences, Key bindings. Tab, Enter, Space, Escape, arrows, Home and End are
fixed.

## Inventory

| Element | Role | Name from | State reported | Reach and activate |
|---|---|---|---|---|
| Compass button | Button, opens menu | string table `ui.compass` | expanded | Top bar; Enter, then Tab through entries; the current workbench is marked selected |
| Search field | TextInput | string table `ui.search.hint` | value | Ctrl+F or Tab; Up/Down choose a result, Enter runs it, Escape closes |
| Search results | Button | command label and group | selected | Up/Down from the field |
| Preferences, Help buttons | Button | command label | disabled | Tab; Enter; Ctrl+, and F1 |
| Document tabs | Tab | document name | selected | One group: Tab or Left/Right/Home/End; Enter switches; Menu key to close |
| New document "+" | Button, opens menu | string table | expanded | In the tab group; Enter |
| Tree row | TreeItem | node name | level, position and size of set, selected, expanded, invalid; description has hidden, suppressed, error text | One Tab stop; Up/Down/Left/Right/Home/End move and select; Enter edits; F2 renames; Delete; Menu key |
| Tree expand arrow | pointer only | (the row reports expanded) | - | Left and Right on the row |
| Tree rename field | TextInput | string table, "rename {name}" | value | F2; Enter keeps, Escape restores; focus returns to the row |
| Action bar | Toolbar | string table `ui.a11y.action_bar` | - | - |
| Section tabs | Tab | string table `section.*` | selected | Tab or Left/Right/Home/End; Down goes to the buttons |
| Collapse toggle | Button | string table | - | In the section group |
| Action buttons | Button | command label | disabled | Tab or Left/Right/Up/Down/Home/End; Enter |
| Panel number and vector fields | TextInput | parameter label, axis and unit | value, invalid | First field is focused on opening; Tab; Enter is OK |
| Panel check box | CheckBox | parameter label | checked | Space |
| Panel choices | ComboBox | parameter label | value | Space, Tab, Enter |
| Panel OK, Cancel, Preview | Button | string table | disabled | Tab; Space presses; Enter is OK; Escape cancels |
| Window title bars | TitleBar | string table `ui.a11y.move_window` | - | Tab; arrows move the window |
| Window close cross | Button | egui ("Close window", English) | - | Tab; Enter; Escape |
| Properties, Help, Log, Crash Close | Button | string table | - | Initial focus; Enter or Escape |
| Log level filter | ComboBox | string table `ui.log.level` | value | Initial focus; PageUp/PageDown scroll the log |
| Preferences search | TextInput | string table | value | Initial focus |
| Preferences pages | Tab | string table `category.*` | selected | Tab or Up/Down/Home/End; Enter |
| Setting editors | CheckBox, TextInput, SpinButton, ComboBox | setting label | checked, value | Tab; arrows or typing |
| Colour setting | TextInput (hex) and picker button | setting label | value | Type `#rrggbb(aa)` in the hex field |
| Setting Reset, Reset all | Button | string table, with the setting label | disabled | Tab; Enter |
| Key binding editor | Button | string table, command label and current key | - | Enter, then press the new key; Escape cancels |
| File browser path, file name | TextInput | string table | value | File name is focused on opening; Enter accepts |
| File browser Up, Go, Recent | Button | string table | expanded (Recent) | Tab; Down enters the Recent list |
| File browser entries | ListBoxOption | file or folder name | selected | One group: Up/Down/Home/End; Enter opens |
| File browser Open/Save, Cancel | Button | string table | - | Tab; Escape cancels |
| Overwrite, delete, unsaved-changes questions | Button | string table | - | Initial focus on Cancel or Keep; Tab is trapped |
| Delete with dependents: Delete All, Keep Dependents, Cancel (the dependents listed above them) | Button | string table | - | Initial focus by the setting `edit.delete_default` (Cancel unless changed); Tab is trapped; Enter; Escape cancels |
| Recovery dialog | Button | string table | - | Initial focus on Recover |
| Notifications | live region; Close button | message; string table | - | Announced; Tab to close |
| Status bar selection count and prompt | live region | string table | - | Announced |
| Viewport | Image | string table `ui.viewport.name` | value "N selected", description of its keys | F6 or Tab; arrows rotate, +/- zoom, Home fits |
| Axis triad | Button x, y, z | string table `ui.triad.hint` | - | Tab after the viewport; Enter |
| Scroll bars | ScrollBar | string table | - | Pointer; lists follow the focused control |
| Selection filter (status bar): Faces, Edges, Vertices, Features | Button | string table | selected; in a product Faces, Edges and Vertices are disabled, with a tooltip saying why | Tab; Enter; Alt+1 to Alt+4 (the first three are refused in a product) |
| Panel reference field (profile, support, faces, edges, axis, direction, features, limiting face, neutral element) | Button | parameter label and what it holds | selected (takes the next pick) | Tab; then arrows to a tree row and Enter, or pick in the view (`]`, Enter) |
| Panel reference Remove, New sketch | Button | string table, with the item | - | Tab; Space |
| Panel axis sketch line | ComboBox | string table `panel.axis.name` | value | Space, Tab, Enter |
| Panel thickness of a listed face | TextInput | "Thickness of {face} (unit)" | value | Tab; type |
| Panel field menu (on a numeric field) | menu of Edit formula, Clear formula | entry text | first entry focused | Menu key or Shift+F10 opens; Tab moves; Enter |
| Panel f(x) | Button | string table `panel.formula.button` | selected while a formula drives the field | Tab; Enter; or type `=` in the field |
| Parameter and relation rows | TreeItem | row text | as other rows | Arrows; Enter edits; F2 edits a parameter; Delete removes a parameter or clears a formula; Menu key |
| Parameter window | Window of TextInput, ComboBox, OK, Cancel | string table `knowledge.*` | value; refusal announced | Name is focused; Tab; Enter accepts; Escape closes |

## Faces, edges and vertices

| Keys | Effect |
|---|---|
| `]` / `[` (`pick.next`, `pick.previous`) | Highlight the next or previous face, edge or vertex that the selection filter allows, hidden ones too; its name is put in the status line |
| Arrows | Step the highlight while picking lasts |
| Enter, Ctrl+Enter | Select the highlight (`pick.choose`); an open panel takes it as a reference |
| Shift+Enter, Ctrl+Shift+Enter | Add the highlight to the selection or take it out (`pick.choose_add`) |
| Escape | End picking |

`]` or `[` starts keyboard picking mode. Until it ends, the arrows, Enter,
Shift+Enter and Escape belong to it wherever the focus was: they do not turn
the view, walk the tree or press a button. Escape, Tab, F6, a click, typing in
a field or moving the pointer over the view ends it. The status line says so.

## Definition panels

Enter is OK from any control of the panel and from the view, except while a text
field holds a value that cannot be read (Enter then does nothing) and while a
list is open (Enter chooses the entry). Escape is Cancel. Space presses the
focused button, list or reference field. A focused reference field takes the
arrows: they choose a tree row, Enter puts it into the field, Escape drops the
choice. Errors are shown in the panel, with the field they name outlined;
messages in the corner keep to the side of the panel.

With a panel open, the arrows on a focused tree row move the focus from row to
row and select nothing (a selection would be taken by the panel); a focused
reference field's arrows choose a row for the field.

The shortcuts can be changed in Preferences. A highlighted face that is turned
away is drawn through the solid. A new parameter is `knowledge.new` in the
action bar, command search, or the menu of the Parameters row. A failed feature
has a disc badge and a warned one a triangle.

Standard views are Ctrl+1 to Ctrl+7, fit all is F, rotate is Alt+arrows and
zoom is Alt+Equals and Alt+Minus, all without the viewport having focus. The
step sizes are the settings `view.key_rotate_deg` and `view.key_zoom_step`.

## Sketcher

| Element | Role | Name from | State reported | Reach and activate |
|---|---|---|---|---|
| Sketcher tool buttons, Exit Workbench | Button | command label | selected (active tool, Construction on) | As other action buttons; also command search. Exit is also Ctrl+E |
| Tool field bar | TextInput | string table `sketch.field.*` with the unit | value | Typing a digit starts the first field; Tab moves on; Enter places the point; Escape cancels the tool |
| Tangent Arc switch in the field bar | Button | command label | selected | Tab; Enter |
| Status line: sketch name and degrees of freedom | live region | string table `sketch.status` | - | Announced |
| Prompt of the tool stage | live region | string table `sketch.prompt.*` | - | Announced |
| Constraint, operation and geometric constraint buttons | Button | command label | selected (active tool) | As other action buttons; also command search |
| Operation choices and options in the field bar | Button, CheckBox | string table `sketch.corner.trim.*`, `sketch.chamfer.mode.*`, `sketch.option.*` | selected, checked | Tab; Enter or Space |
| Constraint Definition window | Window of CheckBox, OK, Cancel | string table `sketch.geo.*` | checked, disabled | Tab; Space; Escape closes |
| Dimension field | TextInput | `sketch.editor.name` | value; refusal shown beneath | `sketch.edit_dimension` on a selected dimension; Enter stores, Escape closes |
| Over-constraint question | Modal dialog | command labels | - | Tab; Enter; Escape leaves the sketch unchanged |
| Sketch Analysis window | Window of Button rows | row text | - | Tab; Enter selects the row's elements |

Keyboard: enter a sketch (select a plane or sketch in the tree, then Sketch in
the action bar, or Enter on a sketch row), choose tools, type every point as H
and V (lines also as length and angle, rectangles as width and height, circles
and arcs as radius), finish a spline with Enter while the viewport or nothing has
focus, Escape out of a tool and then the selection, delete a selection, undo, and
exit. Selected geometry is nudged by `sketch.nudge_step` with Ctrl+arrows
(Fix and other constraints still hold), the last tool is started again with
Ctrl+R, geometric constraints and operations apply to the selection from their
buttons or command search, and Sketch Analysis selects elements and constraints
from its rows, after which `sketch.edit_dimension`, `sketch.reference` and
Delete work on them.

With no tool running, `]` and `[` (then the arrows too) step through the sketch
elements and the origin, and the status line names each; Enter selects,
Shift+Enter adds or removes, Escape ends picking. Constraints and operations
then apply to the selection.

Not reachable by keyboard:

- Rectangle selection, and picking constraints (Sketch Analysis rows select
  what they name). Dragging geometry and dimension values needs a pointer
  (geometry can be nudged).
- The picks and placements of the Constraint tool and of the operation tools;
  their typed values (radius, lengths, distance, angle, factor, copies) are
  fields. The right-click alternatives are also commands (`sketch.dim.*`).
- The drawn geometry, constraint glyphs and dimension values are not in the
  accessibility tree; the degrees of freedom are.
- Repeat mode, which is a double click on the tool button (Ctrl+R also starts
  the last tool in repeat mode).
- A profile cannot be ended without a pointer except by Escape, which keeps the
  segments already placed.
- Snapping follows the pointer; typed values are not snapped.

State is not by colour alone for construction geometry (dashed) or selection
(thicker lines, larger points). Fully, over- and inconsistently constrained
geometry differ by colour; the degrees of freedom are in the status line, and
constraint glyphs take the same colour; Sketch Analysis names them in words and
the status line counts them. A reference dimension is in brackets and a formula
driven one is marked "f(x)".

## Without colour

The focus is a ring; selected rows, tabs and buttons have an outline or a bar;
failed features carry "!" on the icon and the message as text; hidden features
have a slash through the icon; suppressed features are struck through.

## Settings

| Setting | Default | Purpose |
|---|---|---|
| `ui.high_contrast` | off | Stronger borders, brighter secondary text, wider ring (command `view.toggle_contrast`) |
| `ui.scale` | 1.0 | Interface scale, 0.5 to 3 |
| `theme.*.focus`, `theme.*.contrast_border` | per theme | Colour of the ring and of high-contrast borders |
| `size.focus_ring`, `size.contrast_focus_ring`, `size.contrast_line` | 2, 3.5, 2 | Widths |

## How it is checked

`src/app/tests/access.rs` walks the AccessKit tree and fails on an interactive
node without a role or name, or one that neither Tab nor the arrows of its group
reach (`access/reach.rs`). Walked:

- the main window, every action bar page, the Preferences pages, the file
  browser, the unsaved-changes and delete questions, help, the log, properties,
  messages;
- the panel of every feature kind in the feature registry, with its references
  picked, with a formula, with the field menu, and with each choice and check
  box (those variants for names only), so a new kind is walked without being
  listed;
- the Parameters and Relations rows, their menu and the parameter window, and
  the selection filter;
- the Sketcher's pages, every tool and operation in the command registry (names
  only), typed coordinates, the constraint window, Sketch Analysis, the
  dimension field and the over-constraint question (`access/stage2.rs`).

Disabled buttons, scroll bars and the tree's expand arrows are not required to
be reachable (see below). It also drives a whole part by keyboard alone, and
checks focus trap, focus return, Tab order, F6, arrow groups and the viewport.

## Known limits

- Parameters that do not apply to the current choice (for example the length of
  an up-to limit) are not shown and so are not in the tree; their values stay.
- Not tried with a real screen reader (Narrator, NVDA); only the AccessKit
  output was checked.
- Faces, edges and vertices can be picked by keyboard in parts only; in a
  product, selection is by node. In the 3-D view selection and highlight are
  colour; the non-colour cues are the thicker edges and dots, the element's name
  in the status line, the tree outline and the announced count.
- A few names come from egui itself and are in English, such as "Close window".
- The colour picker pop-up is not comfortable by keyboard; use the hex field.
- Disabled buttons are not Tab stops.
- The tree is a single Tab stop; rows other than that one offer no AccessKit
  Focus action, and rows scrolled out of view are not in the accessibility tree.
- Tab visits the panel buttons right to left: Preview, Cancel, OK.
- Scroll bars cannot be operated by keyboard; help and the log take
  PageUp/PageDown.
