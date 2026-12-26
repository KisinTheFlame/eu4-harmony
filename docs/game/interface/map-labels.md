# Map labels

The Windows game keeps two label layers inside the graphical map. Each has its own pair of record vectors and vertex page vectors. A label is already a textured mesh by the time the camera draws it. Its text, the province data used for placement and the temporary vertices are inputs to layout.

## Rebuilding a layer

| Layer | Layout | Draw in `0x10a59a0` |
| --- | --- | --- |
| Province and sea names at `map + 0x4e8` | `0x10af270` for the set, `0x10af670` with a province ID | `0x10a5cd6`, opacity from `map + 0x640`, squared distance limit from `[0x233eac0]²` |
| Map mode names at `map + 0x590` | `0x10a9be0` through `0x10ac968` → `0xfd7140` | `0x10a5d51`, opacity from `map + 0x63c`, distance limit `FLT_MAX` |

The [frame lifecycle](frame-lifecycle.md) and [font texture paths](font-textures.md) cover requests for new names and the font source. The second layer includes country names and other groupings such as [dynasties](../countries/names.md). The draw reads the current level at `0x10a5ac2` for the camera transition. When the byte at `map + 0x25a0` is set, it stores 15 at `+0x638`, calls `0x10a9be0(map, previous_level, 0)` and clears the byte before shadows. The builder tests for a changed level or a nonzero third argument and stores the requested level.

The local builders split their inputs by the absolute value of the float at `+0x704` of the province's `0x1400`-byte graphical record. A value below 0.02 takes the fitted path, shared with the map mode layer. The remaining provinces take the straight, rotated path. The [map name scaling and bending notes](unicode-text.md) cover both placements.

1. All three callers construct a layout task with the layer at `+8`, the page and record vector addresses at `+0x10/+0x18`, the input array and count at `+0x20/+0x28`, the font at `+0x30` and scale tiers and count at `+0x38/+0x40`. They call `0xfd58b0` directly at `0x10af602`, `0x10af85a` and `0xfd71be`. The function is also at slot `+0x10` of `0x1d4a240`.
2. `0xfd58b0` builds a temporary province-to-group array from `0x40`-byte inputs, initializes absent entries to −1 and resizes the record vector with `0xfd8460`. For each eligible nonempty group, it calls `0xfd5b70` at `0xfd59eb` with the next output index. Only a successful fit advances the index. It clears matching group entries, returns the unused tail's slots to the pages and shrinks the vector to the number produced. A zero count can also free the vector's storage.
3. Both local builders can then call `0xfd7200` (`0x10af641` or `0x10af96c`). On the single-province path, `0x10af670` first searches the resulting records by province ID. For a match it returns the slot through `0xfd5790`, moves the last record into its place and shortens the vector. Each straight name is appended **after** its vertex upload, by `0xfd8ba0` or the growing insert `0xfd8bf0`. Thus the return from `0xfd58b0` alone does not mark the end of local layout.

The mode label builder has one selection read. When the idler's virtual method at `+0x388` returns true, `0x10a9d4e` loads its selection at `+0x1b80`, checks the count at `+0x38`, and follows the first list node at `+0x28`. Only a selectable returning type 2 from slot `+8` can set the optional grouping pointer at `[rbp+0x50]`. The path rejoins at `0x10a9db0`. It does not read the drag coordinates. The simulation thread resolves the [GUI selection](../military/units.md#selection-and-unit-windows) from identities during map layer capture. It links temporary nodes into this list for province colors and mode labels, then restores the selected bytes and empties the list before returning. A province change forces layout at the current name level, even when paused.

Selecting a province at `0x9f3050` schedules colors through `0x9f2e80`. This checks the current mode through `0x6ea0b0` and the secondary option through idler method `+0xb8` (`0x6ebbc0`). These routines set the respective pending bytes at `+0x34` and `+0x44` and store deadlines at `+0x38` and `+0x48`. The drawing checks `+0x38` for either pending byte.

## Records and pages

`0xfd5460` constructs each layer at `0x10a2fb0` and `0x10a2fbd`. The selector at `+8` starts at zero. For selector `i`, the active record pointer at `+0x78` addresses the vector header at `+0x10 + i × 0x18`, and the page pointer at `+0x70` addresses `+0x40 + i × 0x18`. The underlying arrays can move during growth. Existing fitted records can keep a valid page and slot while their contents change.

| Offset in a `0x28`-byte record | Contents |
| --- | --- |
| `+0` | Font object pointer |
| `+8` and `+0x14` | Minimum and maximum XYZ triples, computed by `0xfd3010` from positions in the expanded vertices |
| `+0x20` and `+0x22` | Signed 16-bit page and slot indices, −1 when unassigned |
| `+0x24` | Low 16 bits of the source province ID, used by the single-province update |
| `+0x26` | Glyph count, sign-extended by the draw |

A page occupies `0x20` bytes. It holds a vertex buffer wrapper and, at `+8`, a vector of free 16-bit slots. The fitted allocator `0xfd6f50` reads the task's page vector. The straight allocator `0xfd5590` reads the layer's. Both choose the last page with a free slot or append a page through a buffer allocation at `0xfd700a` or `0xfd564a` respectively. A new page gets slots 99 through 0, popped from the end. The request to `[0x1fd11a8]` (`0x16d5f20`) is for 18,000 vertices at 20 bytes each. A slot spans 180 vertices or `0xe10` bytes.

The straight and fitted page allocators first ask for the renderer at `0xfd561d` and `0xfd6fdd`. Their results enter the temporary page at `0xfd564d` and `0xfd700d`. The free-slot vector is initialized independently of the returned handle. The release loop tests that handle for null at `0xfd81fa` before calling the renderer. This allows a page with no device storage to survive layout and vector growth until submission. Each upload also has an earlier renderer lookup, at `0xfd6e48` or `0xfd778e`, used only to derive its upload context.

## From glyphs to the device

Both paths count drawable glyphs and use `0x159da60` for six temporary position/UV vertices per glyph. The fitted path bends them through `0xfd3850`. The straight path samples terrain for the glyph corners. Both reduce each group of six to vertices 0, 1, 2 and 4 in a second stack allocation. They upload only that prefix of the slot. A shorter replacement can leave bytes from the previous label beyond the new count.

| Call through `[0x1fd1190]` | Page source | Continuation |
| --- | --- | --- |
| `0xfd6e8f` in `0xfd5b70` | Task at `r12`, vector at `[r12 + 0x10]` | `0xfd6e95`, temporary string cleanup |
| `0xfd77dd` in `0xfd7200` | Layer at `rdi`, vector at `[rdi + 0x70]` | `0xfd77e3`, append the record |

At both calls `rdx` is the buffer wrapper, `r8` the final vertex data and `r9d` four times the glyph count. The fifth argument at `[rsp + 0x20]` is a **byte offset** of `slot × 0xe10`. The sixth at `[rsp + 0x28]` is 1. The DX9 update `0x16d6640` locks with `NOOVERWRITE` when the wrapper's usage includes `0x200`, otherwise with flags zero. It copies through the returned destination when present, unlocks and returns no status.

The index count is a separate limit. `0xfd7f00` requests a temporary array of 270 words and fills 44 groups of six at `0xfd7f60` using `0, 1, 2, 1, 3, 2` plus four per group. At `0xfd7fa7` it passes **180** to `[0x1fd1178]` (`0x16d6990`), which allocates and copies 360 bytes. The vertex slot has space for 45 quads. The index buffer has indices for 30. How often longer names reach this draw and what a driver displays for an oversized request remain unverified.

## Camera draw and lifetime

`0x10a59a0` calls `0xfd7880` for both layers when the fifth argument is zero and either settings byte `+0x138` or `+0x139` is set. A zero target opacity returns at `0xfd78b9` **before** polling the layer's task. Otherwise the draw checks the handle at `+0x90`, the task at its `+0x10` and the status pointed to by the task's `+0x38`. Status 2 flips the selector, changes both vector pointers together at `0xfd790a` and `0xfd7913`, then calls `0xd7a520` to finish the task and possibly start a queued one. Other states keep the current vectors. The direct layout calls above do not establish how often the game schedules a task asynchronously.

An empty active record vector ends the draw. Otherwise the draw binds the layer's states at `+0x88/+0x80` and visits the main view at camera `+0x30`. Wrap views at `+0x248` and `+0x460` require `+0x778` and their own bytes `+0x678` and `+0x679`. Each view binds the index buffer at layer `+0` and walks records in order.

- `0xfd7be2` tests the box against four planes. `0xfd7cb0` then computes the squared distance from the view's XZ position to the nearest point of the box in XZ. A distance squared at or above the limit skips the record. For a smaller value `d²` and limit `L`, fade is `clamp((L − d²) / (L − L × 0.7 × 0.7), 0, 1)`.
- `0xfd7d72` compares the font pointer to the last drawn font, starting with null and retaining it across views in this call. A change reads the texture index at `font + 0x970` and resolves it through `0x16c3f10`. Two distinct font objects can therefore trigger separate binds even if the indices agree. The [map name shader](map-name-shader.md) covers the texture order, fog and constants.
- `0xfd7ddb` selects the page by its index and binds one vertex buffer. `0xfd7e38` passes `glyphs × 6` indices, `glyphs × 4` vertices and a base vertex of `slot × 180` to `0x16d4f00`. No text or province lookup occurs in this loop.

The layer initializer `0xfd7f00` creates the index buffer and two render states only when their fields are empty. Both layer construction and later builds call it. Map resource cleanup `0x10a44b0` calls `0xfd80f0` on both layers at `0x10a4659` and `0x10a466f`. The layer destructor `0xfd5530` and map destructor `0x10a38d0` also run this release before destroying the vectors. It waits for an outstanding task at `0xfd811b`, clears records and releases vertex buffers in **both** page vectors through `0x1fd1188` at `0xfd81ff`. Finally it releases and clears the index buffer and the two render states. Font objects and the texture manager's atlas entries have a separate lifetime.

The constructor calls `0xfd7f00` at `0xfd5508`, so the first ordered publication can inherit resources from loading. The simulation thread transfers those handles and clears their native fields. New layout writes identify the page by vector header and index. The OS main thread owns the handles and binds them through separate layer and page records. The initializer uses only the index and state fields at `+0`, `+0x80` and `+0x88`. The release function accepts those same fields with empty vectors and no pending task, and skips null page and layer handles.
