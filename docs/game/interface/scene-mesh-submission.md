# Scene mesh submission

In 1.37.5 the map resolves a stack of units into representative entities. A selected representative can also contribute a separate ring. Both reach the same scene mesh lists as other objects. The lists preserve order and copy only part of the data needed for drawing.

## Slot ownership and visibility

At `0x10a7f61` the marker loop passes separate bytes for city detail and fog to `0x1321880`. The fog test at `0x132194b` combines the eighth argument with bit 5 at province `+0x959`. The ninth argument controls the request to rebuild city and building entities at `0x1324790`. The unit pass retains its own eligibility tests, including a scan of province `+0x350` at `0x1327095`. Requesting detail outside the current view does not itself authorize a unit to appear.

The [marker update](frame-lifecycle.md#unit-models-selection-and-movement-arrows) calls `0x1321880` and, on the ordinary unit path, `0x1326fd0`. The latter uses `0x1326c60` to assign eligible units to 21 slots. The candidate at `0x13276d7` replaces an empty slot or a representative with less progress when the candidate's place has a route. Other branches compare priority, country and a tie condition. The aggregate for each slot and group is independent of which representative survived. The land path sums the values at regiment `+0x28`, the fleet path multiplies the ship count by 1,000. The selected representative supplies the pose, model type, state and icon point.

An existing entity of the same type keeps its creation-time material on this path. Other branches can write the same slots. For example, `0x1321880` can create `westerngfx_INFANTRY_1` at marker offsets `+0x1e0` and `+0x228` (`0x1322cd7` and `0x1322ecb`) and request idle and attack states. A slot address alone does not identify a particular unit or even prove that a unit created the model.

After the call, `0x10a7a90` walks 59 pointers from marker `+8` through `+0x1d8` (`0x10a7f87` through `0x10a7fa9`). Its call to `0x14fc550` changes entity `+0xe8` and propagates visibility to attached particle objects. The next visibility loop at `0x10a806f` handles five separate vectors. Neither loop covers the 21 slots starting at `+0x1e0`. No direct call to that setter was found in `0x1326fd0`. The final visibility test for the unit models is in [entity traversal](frame-lifecycle.md#entity-update-submission-and-lifetime), along with a submission stamp and per-view frustum tests. The complete set of writers of the visibility byte is unknown.

## City layout and smoke

The search at `0x1324790` starts at the center of a 51 by 51 grid. It expands four neighbors even for rejected cells. Four rotated corners must belong to the province and score at least 100 in both map masks at `+0x2f8` and `+0x300`. A canal can therefore change the layout even at constant development. The house selector at `0x131f8b0` consumes a province-seeded random sequence and deducts the selected house size from the remaining budget. Once the budget runs out, `0x1324cca` takes a cell four places before the last selection, wrapping negative indices to the end and clamping to the unvisited range.

The white smoke test in `0x10a7a90` follows the Catholic religion's papacy at `+0x578`. The holder at papacy `+0x60` selects a record in the world's table at `+0x25a8` or the default record. The date is at `+0xf0` on the object reached through record `+0x40`. The game converts both dates to year times 365 plus day of year and compares the difference with 30 at `0x10a7d2b`. The controller tag at papacy `+0x58` supplies the capital.

## Moving map entities

`0x132c3c0` indexes four bucket pointers through country `+0x1480`. Each bucket holds its envoy vector at `+0x20`. For a traveling action (virtual slot `+0xc0`), the type at slot `+0x70` and the field at `+0xa0` can restrict visibility to the action's country. The caller reads slots `+0xb0` and `+0xa8` in that order, then passes the latter as the first endpoint to `0x1092660`. That routine uses `0x96ed30`, marker centers and shape connections to build two vectors at tracker `+0x18` and `+0x60`. The first step count is at `+0x78`. Slot `+0xb8` supplies progress for `0x1092cc0`.

For a route, `0x10a6ec0` skips the range restriction when the trade state at world `+0x2260` has a negative value at `+0xb0`. Otherwise the first land province at either endpoint can require both nodes to pass `0x3755e0`. The camera box test and the drawing bit at route `+0x50` are separate gates. Both `0x13f7ee0` and `0x1092cc0` sample the spline through `0x1094f10` using speed `0x233ea1c`. The caravan turn uses `0x233ea20`. The native movement routines also maintain membership in the world's selectable list at `+0x2180`, so replaying them for a camera change would write to the world.

## Selection and other marker meshes

The vector at marker `+0x288` has 0x30-byte entries. A branch in `0x1321880` calls `0x13290d0` to clear each active byte at `+0x28`. For a selected representative, `0x1326fd0` maps the slot to a selection class and calls `0x13293a0` with the class and the unit pointer. A match sets the active byte and repositions the mesh at `+0x20` from `0x1449020` through `0x15a2040`. A miss creates `selection` or `selection_navy` and calls `0x13291e0`, which samples the height grid via `0x890540` and appends the record. Several units sharing a slot need not produce separate rings.

The meaning of entry `+8` depends on class. It holds the live unit pointer for these rings, a province pointer for class 9 (`port_blockade`), and is not the match key for class 10 (`capital_indicator`, lookup `0x1329400`). Cleanup at `0x13290f0` walks backward. For inactive records it clears the low bit at mesh `+0x50` and calls slot `+0x40` if the bit was set, then calls the deleting destructor and compacts the vector. The drawing inputs come from the surviving mesh. `0x10a7a90` tests it through slot `+8` and submits it through slot `+0x78` for the chosen view. Neither step needs the record's unit pointer.

### Floating province text

Class 7 shares the marker vector with selection rings. It has its own lifetime and view lists. For example, the monthly refresh and province update can request `ProvinceTaxText` at `0x81e89b` and `0x9f4911`. With a known type and bit 5 set at marker `+0x13f8`, `0x6e9860` creates a text object, sets its lifetime at `+0xf4` to 6 and queues it at marker `+0x2d0` (tail `+0x2d8`, count `+0x2e0`). The constructor `0x15dad50` looks up the font `AnimatedMapText`.

The tenth argument to `0x1321880` (`0x10a7f5c`) requires the projected province distance squared to be strictly below the square of the float at `0x233ea7c`. The marker update combines this with province visibility. If the combination fails or the byte at `[marker+0x2c8]+0x228` has bit 2 set, `0x1323e50` destroys queued texts and marks active class 7 entries for removal. Otherwise it advances the first queued text once (`0x15ab810`), transfers it to the marker vector via `0x13291e0`, then advances **all** class 7 entries, including the new one. Each step adds `(speed + 1) × type[+0x40]` to progress at `+0xf0`, clamped to the lifetime. At the limit the entry becomes inactive. The destructor `0x15ab7a0` releases both strings.

Slot `+0x78` of vtable `0x1d99da8` calls `0x15abc40`, appending a borrowed pointer to the type's list in `0x2368060` for the chosen view. Between mesh and particle drawing, `0x14dcd30` calls `0x15ab860` to draw text at object height plus three times progress, fading over the final quarter. Drawing alone neither advances progress nor reassigns the view. Reprojecting unit models and strength labels cannot recover text discarded by the distance test.

To check this separately, catch a monthly tax text in a test game over a player-controlled province. Confirm the class 7 entry, progress and submitted view, then hold marker updates while crossing the map seam and zooming out and back. Compare the same fields after resuming updates outside the distance limit. A skipped marker update leaves the queue alone, while an update that fails the test discards it.

## Spatial order and clipping

The in-game frame reads the entity manager at `0x2349518` (`0x81585c`). The vector at manager `+0x18` has 0x28-byte trees. Camera index i selects tree i + 1. Map cameras occupy indices 0–2 even when one wrap camera is absent. The zero tree updates entities without a camera. The spatial membership update (`0x14f2c00`) can register one root in several trees according to its mask at `+0x18`.

- The traversal at `0x14f5c40` reads depth from the start of the tree. Its node vector at `+0x10` has 0x30-byte entries. The first six floats hold minimum and maximum corners. A positive minimum distance to any of four camera planes rejects the subtree. Depth zero remains eligible even on a miss (`0x14f5f93`). The traversal visits the entity pointers at node `+0x18` in reverse, then visits children 4i + 1 through 4i + 4 in order.
- Entity `+0xf0` records the first passing camera's submission stamp (`0x14f7f19`, `0x14f80a0`). Each subsequent camera skips the same entity. This stamp is separate from the update stamp. Entity `+0xe8` and the mesh at `+0x10` gate the root test. With `+0xe9` set the root also checks that its state is still playing through `0x14fccf0`. The equivalent child predicate is `0x14fcd70`. A finished state suppresses that mesh alone. Attachments and children in the two vectors at `+0xa8` and `+0xc0` inherit the parent's view even then. The recursion in `0x14f3710` sets child visibility and skips independent sphere tests.
- Mesh slot `+8` (`0x15a1eb0`) asks for a sphere through slot `+0x68`. A missing sphere passes. Otherwise squared distance to its center must be strictly below type `+0x34`, and the center's distance to each of four planes starting at view `+0x1b8` must be at most its radius. The test also updates bit 1 at mesh `+0x50` and calls slot `+0x48` on a change. For a mesh this updates animation `+0x20` through `0x153dbd0`.
- The mesh sphere getter (`0x1540030`) refreshes a static cache at `+0x64` when bit 2 is set. Animated meshes bypass that cache. The underlying calculation (`0x153feb0`) uses the type sphere at `+0x78` or the animation box at `+0x28..+0x3c`, transforms the center and scales the radius by the longest basis vector (`0x1504070`). An entity without geometry can still have children. Its proxy (vtable `0x1da1c68`) uses translation and a scaled radius at `+0x58` through `0x15f3220`.

## Submitting a mesh

The entity pass (`0x14f8180` → `0x14f5c40`) has its own route to the same virtual submission at `0x14f7f8a`. It can also submit children. Events, random choices and particle updates belong to the [entity and animation update](frame-lifecycle.md#animation-events) and do not run again when the mesh lists are drawn.

For vtable `0x1d92408`, slot `+0x78` is `0x15400a0`. It requires bit zero at mesh `+0x50` and at least one geometry level on the type at mesh `+8`. It uses squared distance from mesh translation `+0x40` to view position `+0x180` and thresholds at type `+0x120` to choose a detail level. Each 0x50-byte entry stores the level at `+0`, a live mesh pointer at `+8` and the 16 matrix words at `+0x10`. The view determines the 0x18-byte vector header in each family.

| Family | Base | Append condition after the initial tests |
| --- | --- | --- |
| Opaque | `0x2358840` | Type `+0x159` set and mesh `+0x60` clear |
| Transparent | `0x23588d0` | Type `+0x158` or mesh `+0x60` set |
| Shadow | `0x2358960` | Type `+0x159` set |

The conditions overlap. An opaque list and a shadow list of the same length can still have different contents from other submitters. Detail selection at `0x15401b0` scans thresholds backward, taking the first index whose threshold is at most the squared distance. An empty table or no match selects the last geometry level. `0x10a69e0` clears five headers per family. The map uses indices 0 through 2 for the main view and two horizontal wraps. Other scene indices have separate uses.

## Drawing the lists

The ordinary loop `0x1540610` chooses between opaque and transparent at `0x15407e6`. The [off-screen pass](map-drawing-reads.md) also calls this function at `0x12db051`. The shadow loop `0x1540c70` obtains its list at `0x1540d94` and reloads the base at `0x1541154`. Both take the matrix and detail level from the entry. Both read the animation at mesh `+0x58` if present and upload the **current** bone data from animation `+0x18`. The submitted matrix and the animation clock have different update points.

- The geometry and material vectors start at type `+0x48` and mesh `+0xa0` respectively. Each level is a 0x18-byte vector header. Geometry parts advance by `0x108` and their material blocks by `0x30`. Initialization at `0x153dd00` copies the geometry's 32-bit words 9–11 followed by 0–8. The shadow loop checks for a short material list at `0x1540f3b` and logs a missing material at `0x1540f76`. No corresponding check was found in the ordinary loop.
- The ordinary pass initializes a local 0xd0-byte constant area once, copies the submitted matrix into its first 0x40 bytes and, when mesh `+0x90` is nonzero, copies `+0x98` bytes from that pointer after the matrix (`0x15408c8`). Part `+0x7d` and mesh `+0x60` determine the pass. The renderer compares actual geometry part addresses at `0x1540992` before reusing shader and texture settings. Six additional handles at mesh `+0xb8` use the starting sampler at `+0xe8` (`0x1540ae1`). The write at `0x1540b37` updates a local texture cache. Preserving adjacent part identity and order matters even with identical transforms.
- The scene callback `0x6e7650` supplies [map textures and camera-dependent parameters](map-drawing-reads.md). Debug paths in `0x14dcde0` have additional consumers. The field list above covers the ordinary and shadow loops only.

## Resource lifetime

Mesh construction (`0x153e260`, registration at `0x153e371`) registers a type callback to `0x153dc00`. That callback can destroy the animation through `0x169e6d0` at `0x153dc7f`, clear mesh `+0x58` and optionally create another through `0x169e5e0` while the mesh itself survives. The deleting destructor `0x153e560` first removes the mesh's 0x30-byte callback entry from type `+0x140`, then releases the animation, constants and material levels and conditionally frees the 0xf0-byte object. A surviving entry in a submission vector owns none of these resources.

### Moving the camera between publications

With the simulation held at a safe point and the published resources still valid, the [presentation](../../../core/render/src/drawing/staged.rs) can pan, jump across the seam and zoom on one world version. Even the first draw checks the camera again after frame callbacks. [Projection](../../../core/render/src/drawing/meshes/projection.rs) uses the captured root spheres while visible skeletons continue to animate. Near a clipping plane or distance threshold an animated root can therefore enter or leave the view at a different moment from a fresh native sphere test. The size of this difference has not been measured.

Child transforms can also depend on the current pose. For child `+0xa4` equal to 1, `0x14f3b80` calls `0x1540580` with the parent mesh and the bone index at child `+0xa0`. For 2 it calls `0x15404c0` with an attachment index. Both start with the parent's transform and can compose a bone matrix from animation `+0x10`. The second also applies the attachment's local transform. [Scene capture](../../../core/render/src/drawing/meshes/scene.rs) retains the resulting child transform. While publication is suspended, a child could stay at the old attachment position as the parent moves. The visible effect of this case remains unverified.

On an ordinary turn with a completed command batch, the [scheduler](../../../core/render/src/drawing/schedule.rs) replays deferred destruction before building the next frame. A replay without that completion or a main-thread callback can also release a resource after capture. The [animation](../../../core/render/src/drawing/animations.rs) and [particle](../../../core/render/src/drawing/particles.rs) destruction hooks then retire the mesh binding. This includes [particle instances](../../../core/render/src/drawing/particles/projection.rs) recorded before the hidden-object test and those retained for other scenes. A draw rejects the whole publication until a replacement is available, since the old addresses may already have been reused. This follows from the lifetime checks. How often it interrupts ordinary play is unknown.
