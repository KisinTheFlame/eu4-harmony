# Trees and strait crossings

The [map passes](map-drawing-reads.md#the-off-screen-passes-0x10a51e0--0x12dab90) separate three operations. A request can change tree instances or strait vertices. The camera then determines which tree cells to show. Finally each enabled view draws from graphics resources shared by the views. The two layers differ in what survives the first operation. The strait layer retains a complete CPU vertex vector. The tree layer discards its instance data and keeps a directory of device buffers.

## Requests

The [map manager frame](frame-lifecycle.md) reads the mask at idler `+0x388` at `0x814ebe`. It translates bits into individual requests, then clears the mask and empties the list at `+0x390` at `0x814f61`–`0x814f6f`. The request bytes survive this clear until `0x10a51e0` processes them.

| Mask | Store | Result in `0x12dab90` |
| --- | --- | --- |
| 4 | `0x814f09` writes the **word** 0x101 at `+0x33a` | Rebuild province textures, request trees and mark names due in the outer pass. |
| 8 | `0x814f17` sets `+0x33c` | Request trees independently of the texture request. |
| 0x80 | `0x814f2f` sets `+0x33d` | Recalculate crossing vertices after either path through the tree test. |

The tree test at `0x12dabf7` also requires the layer's active byte at `+0x20`. The virtual call at `0x12dac00` returns to the independent strait test at `0x12dac03`. The camera work starts at `0x12dac1d` whether or not a request ran.

- The interface setup `0x81af10` calls `0x6e92b0` with mask 0x17 and province −1 at `0x81d744`. That helper ORs its second argument into the mask and records the affected province or −1 for a general update.
- The graphics option identified by `SM_DRAW_TERRAIN_IN_UNCOLONIZED` at `0x10e8aa6` is item 12. Changing it (`0x10e8d50`, `0x10e8fa4`–`0x10e8fdc`) toggles settings `[0x242bde8]+0x14a` and requests mask 8 when a map manager exists. A change of province owner (`0xa00270`, `0xa00ca1`–`0xa00ce4`) also requests 8 in political mode with that option enabled when either the old or new owner tag is empty. A transfer between two valid owners bypasses that request.
- The history date command `0x793ae0` also writes `+0x339` and `+0x33c` directly on its interface-specific branch after calling slot `+0xc8`. The console command `reload_straits` (entry `0x1fcc528`, function `0xe53150`) sets mask 0x80 at `0xe5319d`.

## Tree generation and lifetime

The constructor sets up the layer at pdxmap `+0xe8` with vtable `0x1d75050` at `0x12d9c44`–`0x12d9c6a`. Slot `+0x20` (`0x12e8550`) allocates a 0x50-byte constant buffer at `0x12e859d` for layer `+0x28`, calls `0x12ed6e0` at `0x12e85cf`, then resolves tree models by species. Slot `+0x30` (`0x12e8b90`) clears the filter vector and tail-calls the same generator at `0x12e8bbf`. Both supply the renderer from `[[layer+8]+0x88]`, the batch vector at `+0x848`, settings `+0x14a` and the filter vector at `+0x860`.

1. The generator releases each previous batch buffer via `[0x1fd1188]` and clears both vectors (`0x12ed780`–`0x12ed7ae`). It reads the tree raster at `CMap+0x308` and map dimensions at `+0x28` and `+0x2c`. Nonzero samples, in descending raster row and ascending column order, advance a private random sequence seeded with 4321. The instance stores position, rotation and two terrain slopes in 24 bytes. Height sampling calls `0x8905b0` on `CMap+0x1d8`.
2. With world `+0x7484` or the uncolonized terrain option set, the generator also resolves province IDs via `CMap+0x10` and province records via `+0x6f0`. The visibility test involves province `+0x959` bit 0x10 and discovery bits at `+0x5e0` for the effective player. The effective tag comes from world `+0x1e60`, or `+0x1e68` when `+0x1e66` is 7 and `+0x1e6f` is set. With the option enabled, owner validity at province `+0x46f` across the sample footprint and the [neighbor ownership test](../provinces/map-modes.md) `0x10a52f0` can place an instance in the second group.
3. Each group has 65,536 temporary vectors. The generator traverses group 0 then 1, by ascending key, skipping empty vectors (`0x12ee1b6`–`0x12ee2d5`). For every nonempty vector it creates one static buffer via `[0x1fd11a8]` at `0x12ee24b` with the full count and stride 24. The 16-byte record appended at `0x12ee24d` carries the buffer at offset 0, the low 16 bits of the count at 8, the species index at 10 and the cell index at 11. These indices are the high and low bytes of the key. Only when the option is enabled does `0x12ee278` append a corresponding filter byte, 1 for the second group and 0 otherwise.
4. The temporary vectors are destroyed at `0x12ee2ef`. Layer slot `+0x28` (`0x12e8bd0`) releases only the constant buffer. The layer destructor `0x12e8080`, called at `0x12da9fe`, also frees both vector allocations via `0x418950` and `0xc0010`. The per-record buffer release loop is visible in the generator. The destructor itself has no such loop.

## Tree visibility and drawing

With settings `+0x13b` enabled, `0x12dac37` calls the [camera cell calculation](drawing-boundaries.md) `0x12e8c00`. The constructor initializes 256 eight-byte records starting at layer `+0x878` (`0x12d9caa`). The grid dimensions use integer map width and height divided by 256. Each visible cell stores the nearest passing view's bit and squared distance. Handling of maps exceeding the native 256-cell storage has not been established.

The two calls at `0x12db2c7` and `0x12db65d` use `0x12e9130`. Shadows at `0x10a5850` use `0x12e9b00`. Both read the current mode through world `+0x1e00` → `+0x2c` and require trees enabled. Terrain mode 0 accepts both groups. Political mode 1 requires the uncolonized terrain option and excludes records whose corresponding filter byte exists and is nonzero. Other modes skip trees. The ordinary draw also skips when `[0x233ff2e]` is set. The shadow gate omits that check.

Both paths test the view bit and distance, sort surviving records via `0x12ea300`, select a model from layer `+0x50` by species, and use the model's distance thresholds at `+0x120` and mesh lists at `+0x48` for level of detail. They can resolve textures on demand via `0x16c3f10`, bind instance buffers through `[0x1fd1198]` and draw with the stored 16-bit count through `[0x1fd1338]`. The ordinary draw selects two textures using `CMap+0x1b44` and `+0x1b48` at `0x12e9646`, and passes the blend at `+0x1b40` and the integer day at `+0x1b50` converted to float plus the fraction at `+0x1b4c` at `0x12e9813`.

## Strait geometry and refresh

The strait layer at pdxmap `+0x1398` has vtable `0x1d74d00`. Slot `+0x30` (`0x12e4e50`) releases the previous mesh at pdxmap `+0x13c8`, clears the CPU vector at `+0x13d0` and calls `0x13bd710`. An empty vector leaves the mesh null. Otherwise the builder creates and uploads the vertex buffer at `0x13be043` and `0x13be094`, then the index buffer at `0x13be0fa` and `0x13be134`. Mesh offsets `+0x10` and `+0x18` hold the wrappers. Slot `+0x28` (`0x12e4dc0`) and replacement both use `0x12e4df0`, which releases the two wrappers via `[0x1fd1188]` and `[0x1fd1180]` and deletes the mesh.

The refresh at `0x12dac18` calls `0x13bd3a0` with the mesh slot and vertex vector. It walks the shape records at `CMap+0x6c0` (stride 0x230) and their connections at `+0x168` (stride 0x24). Type 1 at connection `+0x1c` and destination ID no greater than source ID at shape `+0x150` select one direction per crossing. Each advances the vector cursor by four 28-byte vertices.

- The [blockade query](../military/routes.md) `0x96f650` chooses 0 or 0.5 for the first vertex's texture coordinate at `+0x14`. If changed, the four values alternate between this base and base plus 0.5.
- Color helper `0x13bd2f0` examines the destination province's list at `+0x1a0` for the source ID and tests `0x96f580` with a valid player tag. A match selects packed color `0xff0000aa` for back-end kinds 2–4 and `0xffaa0000` otherwise. The corresponding defaults are `0xff3c2828` and `0xff28283c`. If the first color differs, all four colors at vertex `+0x10` change.

At `0x13bd6bb`, R12 still addresses the CPU vector and RSI addresses the mesh slot. The refresh then loads the renderer, calls `[0x1fd1200]` at `0x13bd6c9` to get its context, and calls `[0x1fd12c8]`. Even with no changed values the function submits the entire buffer through `[0x1fd1190]` at `0x13bd6f5`, offset and mode zero, count −1. It expects a valid mesh here. The epilogue at `0x13bd6fb` restores the stack and five registers before a tail jump through `[0x1fd12c0]` at `0x13bd706`. Staging before the context lookup must also bypass that tail call to avoid entering the graphics table on return. Both surrounding slots return immediately in the [initial DX9 table](rendering-architecture.md).

The draw gate at `0x12db3bd` separately tests settings `+0x13a` and the mesh pointer, then submits the existing mesh through `0x15bd180` at `0x12db499` for that view.

## DX9 vertex buffers

Creation `0x16d5f20` stores the device pointer, stride, count and usage at wrapper offsets 0, 8, 12 and 16. A failed allocation can return a non-null wrapper with a null device pointer. A null source skips initialization at `0x16d6530`. Given initial data the routine locks, copies, unlocks and, if renderer `+0x30d` is set, calls the buffer's `PreLoad` slot `+0x48` at `0x16d658d`. Release `0x16d65d0` can recycle the wrapper.

The update `0x16d6640` uses a byte offset and an element count capped at the buffer count. A negative count selects all elements. For dynamic usage (bit 0x200), mode 1 selects `NOOVERWRITE` and every other mode selects `DISCARD`. Static usage selects zero flags. The call to `Lock` at slot `+0x58` is followed by a copy only for a non-null destination, then `Unlock` at slot `+0x60`. The function returns no transfer status.
