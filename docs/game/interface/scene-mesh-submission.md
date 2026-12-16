# Scene mesh submission

In 1.37.5 the map resolves a stack of units into representative entities. A selected representative can also contribute a separate ring. Both reach the same scene mesh lists as other objects. The lists preserve order and copy only part of the data needed for drawing.

## Slot ownership and visibility

The [marker update](frame-lifecycle.md#unit-models-selection-and-movement-arrows) calls `0x1321880` and, on the ordinary unit path, `0x1326fd0`. The latter uses `0x1326c60` to assign eligible units to 21 slots. The candidate at `0x13276d7` replaces an empty slot or a representative with less progress when the candidate's place has a route. Other branches compare priority, country and a tie condition. The aggregate for each slot and group is independent of which representative survived. The land path sums the values at regiment `+0x28`, the fleet path multiplies the ship count by 1,000. The selected representative supplies the pose, model type, state and icon point.

An existing entity of the same type keeps its creation-time material on this path. Other branches can write the same slots. For example, `0x1321880` can create `westerngfx_INFANTRY_1` at marker offsets `+0x1e0` and `+0x228` (`0x1322cd7` and `0x1322ecb`) and request idle and attack states. A slot address alone does not identify a particular unit or even prove that a unit created the model.

After the call, `0x10a7a90` walks 59 pointers from marker `+8` through `+0x1d8` (`0x10a7f87` through `0x10a7fa9`). Its call to `0x14fc550` changes entity `+0xe8` and propagates visibility to attached particle objects. The next visibility loop at `0x10a806f` handles five separate vectors. Neither loop covers the 21 slots starting at `+0x1e0`. No direct call to that setter was found in `0x1326fd0`. The final visibility test for the unit models is in [entity traversal](frame-lifecycle.md#entity-update-submission-and-lifetime), along with a submission stamp and per-view frustum tests. The complete set of writers of the visibility byte is unknown.

## Selection and other marker meshes

The vector at marker `+0x288` has 0x30-byte entries. A branch in `0x1321880` calls `0x13290d0` to clear each active byte at `+0x28`. For a selected representative, `0x1326fd0` maps the slot to a selection class and calls `0x13293a0` with the class and the unit pointer. A match sets the active byte and repositions the mesh at `+0x20` from `0x1449020` through `0x15a2040`. A miss creates `selection` or `selection_navy` and calls `0x13291e0`, which samples the height grid via `0x890540` and appends the record. Several units sharing a slot need not produce separate rings.

The meaning of entry `+8` depends on class. It holds the live unit pointer for these rings, a province pointer for class 9 (`port_blockade`), and is not the match key for class 10 (`capital_indicator`, lookup `0x1329400`). Cleanup at `0x13290f0` walks backward. For inactive records it clears the low bit at mesh `+0x50` and calls slot `+0x40` if the bit was set, then calls the deleting destructor and compacts the vector. The drawing inputs come from the surviving mesh. `0x10a7a90` tests it through slot `+8` and submits it through slot `+0x78` for the chosen view. Neither step needs the record's unit pointer.

## Submitting a mesh

The entity pass (`0x14f8180` → `0x14f5c40`) has its own route to the same virtual submission at `0x14f7f8a`. It can also submit children. Events, random choices and particle updates belong to the [entity and animation update](frame-lifecycle.md#animation-events) and do not run again when the mesh lists are drawn.

For vtable `0x1d92408`, slot `+0x78` is `0x15400a0`. It requires bit zero at mesh `+0x50` and at least one geometry level on the type at mesh `+8`. It uses squared distance from mesh translation `+0x40` to view position `+0x180` and thresholds at type `+0x120` to choose a detail level. Each 0x50-byte entry stores the level at `+0`, a live mesh pointer at `+8` and the 16 matrix words at `+0x10`. The view determines the 0x18-byte vector header in each family.

| Family | Base | Append condition after the initial tests |
| --- | --- | --- |
| Opaque | `0x2358840` | Type `+0x159` set and mesh `+0x60` clear |
| Transparent | `0x23588d0` | Type `+0x158` or mesh `+0x60` set |
| Shadow | `0x2358960` | Type `+0x159` set |

The conditions overlap. An opaque list and a shadow list of the same length can still have different contents from other submitters. `0x10a69e0` clears five headers per family. The map uses indices 0 through 2 for the main view and two horizontal wraps. Other scene indices have separate uses.

## Drawing the lists

The ordinary loop `0x1540610` chooses between opaque and transparent at `0x15407e6`. The [off-screen pass](map-drawing-reads.md) also calls this function at `0x12db051`. The shadow loop `0x1540c70` obtains its list at `0x1540d94` and reloads the base at `0x1541154`. Both take the matrix and detail level from the entry. Both read the animation at mesh `+0x58` if present and upload the **current** bone data from animation `+0x18`. The submitted matrix and the animation clock have different update points.

- The geometry and material vectors start at type `+0x48` and mesh `+0xa0` respectively. Each level is a 0x18-byte vector header. Geometry parts advance by `0x108` and their material blocks by `0x30`. Initialization at `0x153dd00` copies the geometry's 32-bit words 9–11 followed by 0–8. The shadow loop checks for a short material list at `0x1540f3b` and logs a missing material at `0x1540f76`. No corresponding check was found in the ordinary loop.
- The ordinary pass initializes a local 0xd0-byte constant area once, copies the submitted matrix into its first 0x40 bytes and, when mesh `+0x90` is nonzero, copies `+0x98` bytes from that pointer after the matrix (`0x15408c8`). Part `+0x7d` and mesh `+0x60` determine the pass. The renderer compares actual geometry part addresses at `0x1540992` before reusing shader and texture settings. Six additional handles at mesh `+0xb8` use the starting sampler at `+0xe8` (`0x1540ae1`). The write at `0x1540b37` updates a local texture cache. Preserving adjacent part identity and order matters even with identical transforms.
- The scene callback `0x6e7650` supplies [map textures and camera-dependent parameters](map-drawing-reads.md). Debug paths in `0x14dcde0` have additional consumers. The field list above covers the ordinary and shadow loops only.

## Resource lifetime

Mesh construction (`0x153e260`, registration at `0x153e371`) registers a type callback to `0x153dc00`. That callback can destroy the animation through `0x169e6d0` at `0x153dc7f`, clear mesh `+0x58` and optionally create another through `0x169e5e0` while the mesh itself survives. The deleting destructor `0x153e560` first removes the mesh's 0x30-byte callback entry from type `+0x140`, then releases the animation, constants and material levels and conditionally frees the 0xf0-byte object. A surviving entry in a submission vector owns none of these resources.
