# Army and fleet movement arrows

A movement arrow is a separate object from the [unit model and selection mesh](frame-lifecycle.md#unit-models-selection-and-movement-arrows). The map marker update finishes its geometry before submission. The draw still calls back into the unit's place to obtain progress. There is no corresponding height or path callback in the draw.

## Ordered input

The simulation advances visible places once per publication. At `0x144804e` the selection test precedes the viewer and path checks. Keeping those last two checks lets an unselected unit publish progress before the player selects it. The native sweep reads the arrow pointer at `0x14480cc`, and the graphics branch loads it again at `0x14486d7`. A full place reset can also release it at `0x14488cc`. The simulation skips all three accesses and leaves through `0x144880b` after restoring XMM9.

Path sampling uses its own vector. For the anchor, `0x14487a3` takes the first path province's marker from the graphical map at `0x2340078`. The index returned by `0x1329730` for the stack slot selects the triple at byte offset `12 * (index + 0x3e)`. The GUI can then construct a ribbon without resolving a province. It keeps the native mesh across draws until the style, centerline or anchor changes.

The GUI skips the second place update at `0x132733e` and the player list walk starting at `0x10a6d77`. It owns the sweep and smooths the displayed progress. At the origin, `0x144829b` scales each distance by dividing by the positive sweep, multiplying by the difference between sweep and place offset, then adding the offset. The final approach at `0x144848c` adds elapsed seconds times the rate at `0x2463928` and stops at the target. Deselecting a unit retires its mesh on the GUI thread.

## Construction and replacement

The unit update calls `0x1447cf0` at `0x132733e` with the place at `[unit + 0x1a8]`. Arrow eligibility includes the selection byte at `unit + 8`, an owner check against the effective player and a nonempty vector of 32-bit province IDs at `place + 0x58`. The place also has a vector of 0x14-byte movement samples at `+8`. The two are distinct from the arrow's own path.

- If eligible and `place + 0x70` is null, `0x1447ac0` selects the style. The tests at `unit + 0x203` and `+0x204` precede the route and country checks. The four styles are `moveArrow`, `retreatArrow`, `retreatShatteredArrow` and `attackArrow`. Type lookup is `0x14db870`, creation is the type's slot `+0x50` at `0x1448732`, and the place owns the resulting pointer. An existing eligible arrow can skip the rebuild and keep its mesh.
- A rebuild writes the place to `arrow + 0x60` at `0x1448764`. The indirect call at `0x1448768` through `[0x2349650]` runs `0x1449210`. This resolves province IDs through the map, uses the width at `[0x233fed8] + 0x28` and fills `arrow + 0x68` with ordered XYZ points at a 12-byte stride. The call at `0x1448787` to `0x15a93f0` can change the point list using the style's `+0x40` value.
- The call at `0x1448793` to `0x15aae30` first releases any old mesh through `0x12e4df0` at `0x15aae5c` and clears `arrow + 0x58` at `0x15aae61`. For *n* final points the count is `40 * n - 118`. A negative count leaves no replacement. Otherwise the game creates a 0x28-byte mesh, builds the ribbon at `0x15aaf25`, creates its vertex buffer at `0x15aaf59` via `0x15bd0d0` and fills it at `0x15aaf83` via `0x15bd120`. The mesh stores the count at offset zero and the vertex stride of 20 at `+8`.
- `0x15aafa0` samples both ribbon edges through `[0x2349660]` and applies the higher result to both vertices. That callback, `0x1449cf0`, adds 0.5 to each coordinate, converts through signed 16-bit integers and calls `0x890540` on `[0x233fed8] + 0x1d8`. There is a separate call to the same builder from the place update `0x1448880` at `0x1448c50`, with the fourth argument set. It omits the lateral offsets and writes a single centerline sample per step to the place.
- The call at `0x144879e` to `0x15aa2f0` bounds the final arrow points in the six floats at `+0x88`. For positive map width, a negative minimum X enables another box at `+0xa0`, shifted by one width. Otherwise a maximum X beyond the width enables that box shifted by minus one width. The byte at `+0x84` enables the second box and the float at `+0xb8` gives the signed shift.

## Submission and drawing

The initialization at `0x885b4` constructs six 0x18-byte vector headers starting at `0x2367fd0`. The map clears the first three through `0x10a69e0`. During `0x10a6d00`, the loop at `0x10a6dbf` walks the effective player's list at `+0xd18` and takes each unit's place and arrow. It sets bit 1 of `arrow + 0x50` if necessary. The corresponding slot `+0x48` called at `0x10a6df6` is a no-op (`0x955a0` in vtable `0x1d99d10`).

Calls at `0x10a6e04`, `0x10a6e14` and `0x10a6e24` submit the same object to views 0, 1 and 2 through slot `+0x78`, regardless of the current wrap cameras. The method `0x15ab5e0` uses the signed 16-bit style index at `[arrow + 8] + 0x38` to select a 0x20-byte record in that view. The record starts with the style pointer followed by a vector of arrow pointers in submission order. Control returns from the marker update at `0x81582e`, before the remaining interface work of that frame. Other scene views exist. A path submitting a movement arrow with a built mesh to slots 3 through 5 has not been established.

The draw path is `0x14dcde0` → `0x15aa4d0`. It loads the list base into `r14` at `0x15aa501` and again at `0x15aadc2` between styles. It skips empty groups. Each used style supplies an effect index at `+0x158` and four texture IDs at `+0x128` through `+0x134`. The draw still resolves these through the graphics context and texture manager (`0x16c3f10`).

For each arrow the pass tests bit 0 of `+0x50`, culls the primary and enabled shifted boxes, then checks the mesh at `+0x58`. At `0x15aaccf` it loads the place from `+0x60`. The call at `0x15aacd3` through `[0x2349658]` invokes `0x1449d50` once before the offset loop. It copies four raw words from `place + 0x20`, `+0x24`, `+0x30` and `+0x34`. Its last two words are zero and the first word again when `place + 0x78` is nonzero, or two copies of the bit pattern for `-1.0f` otherwise. The game draws the mesh through `0x15bd180` at offset zero, at the signed shift, or at both, depending on culling.

## Lifetime

Loss of eligibility at `0x14486fe`, a full place reset at `0x14488db` or unit destruction at `0xd3b166` can release the arrow. Its deleting destructor `0x15aa290` releases the mesh through `0x12e4df0` at `0x15aa2b2`, destroys the independent path vector through `0x418a00` at `0x15aa2bb` and can free the 0xc0-byte object at `0x15aa2d8`. The unit destructor `0xd3b130` clears the arrow pointer before disposing of the two place vectors and the 0x80-byte place. A pointer in a view list therefore confers no ownership of the arrow, its mesh or its place.
