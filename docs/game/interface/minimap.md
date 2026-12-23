# Minimap redraw

The minimap has its own full-image texture. The [main map's color table and weather layers](map-drawing-reads.md) do not supply its pixels. The following paths are from static analysis of the Windows executable and the installed vanilla bitmap.

## Widget and callers

The map manager's `+0x10e0` points to the [minimap panel](main-menu.md). The panel's `+0x778` points to its image widget. During panel setup (`0x1248970`), `0x1249274` calls the widget constructor `0x10b67e0`. The constructor redraws the minimap at `0x10b6b0d` **before** the panel stores the widget pointer at `0x124928f`. The first redraw can therefore reach the renderer while the panel slot is still empty.

`0x10b6c50(widget, rebuild_mask)` reads the low byte of the second argument. The flag controls a cached mask. Both values still produce a complete image when the dimensions are valid.

| Caller | Flag | Condition or purpose |
| --- | --- | --- |
| `0x8339f0` at `0x833b7d` | 0 | [Daily interface refresh](frame-lifecycle.md) when both panel and widget exist |
| `0x8137c0` at `0x8143eb` | 0 | At `0x8143b5`, idler `+0x33a` is zero and `+0x33b` is one. The caller clears `+0x33b` before testing the two pointers. |
| `0x4ea820` at `0x4eb0b0` | 0 | [Joining a war](../diplomacy/diplomacy.md#executing-a-declaration-of-war-and-joining-participants) can request multiple redraws. |
| `0x10b6b0d`, `0x82baf1`, `0x124892b`, `0x1248956` | 1 | Widget creation and panel setup. The transfer of control at `0x124892b` is a tail jump. |
| `0x8918da`, `0x8923ba`, `0xe53e45`, `0xe5437b` | 1 | Other direct requests through the map manager's current panel and widget |

For a diplomatic action involving the player or observed country, `0x4eb086` tests `world+0x7484`. At `0x4eb08f` the game loads `world+0x1e00`, then the panel at `0x4eb096` and the widget at `0x4eb0a2`. Missing either pointer skips to `0x4eb0b5`. By the time `0x10b6c50` runs, the caller has already read both GUI pointers.

[Harmony](../../../core/render/src/drawing/deferred/minimap.rs) hands off simulation requests at `0x4eb08f`, before either GUI lookup. The [war participant batch](../../../core/speed/src/war_declare_batch.rs) can hold the world identity and generation until the outermost batch exits. The thread producing the image checks that world and idler again and resolves the current widget. Requests with flag zero for that widget need only one redraw during replay.

## Camera input and outline

The constructor stores the graphical map (`0x2340078`) at widget `+0x1f8` and its camera (graphical map `+0x20`) at `+0x200`. It keeps the map dimensions at `+0x238/+0x23c` and the effective GUI's `minimap_size` at `+0x240/+0x242`. Two methods on table `0x1d58d58` work independently of the image redraw.

- Input slot `+0x48` (`0x10b8ad0`) requires a qualified hit (`+0x8f`) and a left press (source 0, kind 3, button 1). It divides the event coordinates at `+0x20/+0x24` by the GUI scale at `[widget+0x1e8]+0x32600`, truncates, then subtracts the truncated origin from slot `+0x348`. Both offsets must be strictly inside the widget. Given offsets `dx, dy` and widget size `w, h`, the target is `x = (dx − 1) × (map width / w)`, `z = (h − (dy − 1)) × (map height / h)`. The map dimensions here come from `[0x233fed8]+0x28/+0x2c`. At `0x802370` the camera retains its goal height (`+0x698`) and calls [the ordinary goal setter](camera.md#moving-it) directly, without searching for a nearer wrapped copy. The widget ORs its `+0xa8` mask into `event+0x54`.
- Update slot `+0x40` (`0x10b7fa0`) runs through the live element walk at `0x14e9e77`. It caches the origin at `+0x208/+0x20c` and camera x, z and height at `+0x210/+0x214/+0x218`. On a change, `0x10a3ba0` uses `0x1581ff0` to project the four viewport corners onto the map plane through the main view. The widget clips the outline across the seam and updates the two drawing nodes at `+0x248/+0x250` (vertex counts at node `+0x1178`).

[Harmony](../../../core/render/src/drawing/minimap/camera.rs) checks the current panel, widget class, visibility and both camera references on the main thread. It lends the first qualified widget its hit bit only during the native press and unlinks the press only on native acceptance. The live outline follows the [desktop camera](camera.md#desktop-input-between-world-publications) on display turns even when the world image is unchanged.

## Pixels

1. The widget retains a decoded `map/minimap_base.bmp` at `+0x258`. The first redraw opens it at `0x10b6dbd` and decodes it at `0x10b6e52`. The width and height come from the bitmap's `+8` and `+0xc` at `0x10b6eff`. The vanilla file is 268 × 98, 24 bits per pixel. The output uses four bytes per pixel, or 105,056 bytes for that file. A zero map or bitmap dimension exits before acquiring scratch space.
2. The destination is shared [application scratch memory](../program/allocation.md), loaded through `[0x242bf50] + 0x330` at `0x10b6fa6` and saved at `[rsp + 0x70]`. The vector at widget `+0x220` holds **one mask byte** per output pixel. A set flag or a different pixel count at `0x10b6fc5` rebuilds the mask. A sample region that contains heights both above and at or below 95 sets its byte (`0x10b7166`–`0x10b71b8`).
3. The color pass reads player context through `0x74c190` at `0x10b722a`, map province IDs, province visibility fields and discovery bits. It copies or tints the base bitmap, using a bilinear height sample (`0x8905b0` at `0x10b74ab`) for the tint choice. It sets alpha to 255. A separate copy of the output at `0x10b766d` supplies the masked 3 × 3 filter. The center weight is 8, the other eight weights are 1, and the divisor is 16. For a block starting at column x, row y, the destination is **column x, row y + 1** (`0x10b77db`–`0x10b7802`).
4. An optional marker pass requires settings `+0x149` and the game or thread checks at `0x10b785b`–`0x10b78a5`. It visits province unit lists (`+0x350`), obtains a country through virtual slot `+0x138` and consults the player tag, country bitset `+0x1b50` and relations `+0x1510`. It projects province positions from the graphical map's `0x1400`-byte records. The lookup `0x10b9860` compares coordinates divided by five on each axis. Within a cell, `0x10b9400` preserves the first position and the caller keeps the largest marker class at `0x10b7bdf`. The paint loop writes a solid cross and blended corners.

## Upload and lifetime

At `0x10b7e33` the full image is ready. The widget is in `rdi`, the renderer in `rcx`, the scratch pointer in `rdx`, the width in `r13d` and the height in `ebx` and `r9d` by `0x10b7e5b`.

- With a texture at widget `+0x260`, `0x10b7e60` saves the wrapper from `r8` as argument six. The call at `0x10b7e70` through `[0x1fd1378]` updates level zero from the full BGRA image with a pitch of four times the width. `0x10b7e76` is the jump **after** the copy.
- With an empty slot, `0x10b7e94` calls `0x16c10c0` with format 11 and the initial pixels. It creates a single-level texture through `[0x1fd1320]`. The widget receives the returned wrapper at `0x10b7e99`.
- Both paths continue at `0x10b7ea0`. The graphics object's sprite lookup `0x14df580` uses the name at widget `+0x268`. If found, `0x156be90` at `0x10b7ec8` sets the sprite's texture at `+0x1d8` and its dimensions at `+0xa8/+0xac`. This path no longer reads the scratch pixels. The framework's [scratch guard](../../../core/speed/src/memory/scratch_buffer.rs) releases its use of the shared allocation at `0x10b7ea7`.

In single-player sessions with ordered input, the [simulation thread](../../../core/render/src/drawing/minimap.rs) selects private scratch space at `0x10b6f9e`. It resumes with the pointer in `r15` at `0x10b6fb4`, bypassing the shared allocation. The optional marker pass frees its last list node immediately before `0x10b7e33`. Both paths can therefore copy the finished pixels there and return through `0x10b7ecd`, skipping the matching scratch release and all graphics calls. The GUI thread resolves the current widget again at submission, creates or updates its texture and binds the sprite. The redraw still reads the widget's decoded bitmap and writes its mask. The camera outline and input paths use separate fields.

The widget's deleting destructor (`0x10b6b30`, slot `+0x38` of `0x1d58d58`) retires its two GUI nodes through `0x10b6bd0` and releases the decoded bitmap, sprite name and mask. It has no direct texture release at `+0x260`. The final owner of that wrapper and whether the same wrapper survives every graphics reset remain unconfirmed.
