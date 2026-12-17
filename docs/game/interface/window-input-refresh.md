# Refreshing native window input order

## The prepared lists

The complete first scene draw function, `0x14dd010`, clears three vector ends without freeing their storage: cursor hits at scene `+0x58`, GUI-owner nodes at `+0x70`, and drawing nodes at `+0x298`. Each vector is three pointers: begin, end, capacity end. It walks the first scene root at `+0x110`, then builds the two input lists. The GUI-owner vector contains scene-node pointers, not GUI pointers: the input reader dereferences each node's `+0x118`.

At `0x14dd23f`, unless the other camera flag at `0x233ff4f` is set, it copies the current cursor point from scene `+0x48` to `+0x50`, calls `0x14dda50(scene, draw_vector, cursor_point, hits_vector)`, and appends every draw-list node with a nonzero `+0x118` to the GUI-owner vector. The full function subsequently draws through `0x14dd350`, touches graphics state, and draws statistics; it is not an appropriate input-refresh entry.

`0x14dda50` is the hit collector. It reads each owner's slot zero to test eligibility, then clipping and the node's geometric hit method at slot `+0x88`. It appends matching node pointers in drawing order. Its output is not the keyboard list; keyboard dispatch reads the entire GUI-owner list.

## A traversal separate from drawing

`0x14dd7a0(scene, parent_transform, first_node, inherited_clip, output_vector)` visits that node and its subsequent siblings, recursively visiting children. Its complete body ends at `0x14dda40`. It does not call the draw method, allocate a texture, set graphics state or submit graphics commands. It does:

- Query node slot `+0x70` for the node's shown state and slot `+0x270` when children exist.
- Copy the parent transform, add the node's `+0x9c` and `+0xa0` translation, set z to zero and w to one, and write the resulting world transform at `+0xac`.
- Increment the rendered-node counter at `0x23494d0` for every shown node, invoke node slot `+0x48`, and append the node to the supplied vector.
- Apply inherited clipping to shown nodes and carry clipping into children according to `+0x134` (1 supplies a rectangle, 2 cancels inheritance).
- Visit the child at `+0x100`, then the sibling at `+0xf8`.

The root loop in `0x14dd010` is an inlined instance of the same traversal, supplied with the identity matrix. The four rows loaded at `0x1dc1b40`, `0x1dc1be0`, `0x1dc1fd0` and `0x1dc23f0` were read as bytes and are exactly the four rows of a 4-by-4 identity matrix. Starting the recursive traversal at scene `+0x110` with that matrix and no inherited clip therefore includes the root and applies the same root behavior. This static equivalence was subsequently checked against native drawing by the isolated traversal runs below.

All sixteen node vtables referring to visibility method `0x1148230` were enumerated from the executable. Their slot `+0x48` is `0x8f480` (returns zero without side effects). Their slot `+0x270` is `0x11483a0` (reads byte `node+0x178`), except the abstract base `0x1d94728`, whose slot is `0x8f440` (returns true). `0x1148230` reads byte `node+0x120`. The tables are `0x1d5ff68`, `0x1d60238`, `0x1d7e848`, `0x1d930d8`, `0x1d933b0`, `0x1d93c08`, `0x1d94728`, `0x1d97630`, `0x1d979c0`, `0x1d9a830`, `0x1d9b568`, `0x1d9b848`, `0x1d9d3c8`, `0x1da1d40`, `0x1da3630`, and `0x1da3960`. This enumeration covers the known node classes, not arbitrary objects a different binary or another injector could provide.

Repeated preparation must not inflate the rendered-node statistic. A refresh adapter must preserve and restore that counter while holding the presentation lock, including its failure exit. Updating only the old vectors' order is insufficient: newly shown nodes may be absent from them, and hiding a parent may retire descendants from the traversal.

## Interaction during a day

The [local interface pass](../../../core/interface/src/window_ordering/interaction.rs) runs on the OS main thread with the presentation lock and a prepared scene for the current idler. It respects the game's [input enable byte](../program/headless.md) at `idler+0x1607` and skips interaction during an active input dispatch or change of window order. A simulation crossing can invalidate the scene. The pass keeps no event, hit or owner pointers across turns. [Panel reads before a crossing](frame-lifecycle.md#panel-reads-before-a-crossing) limit which fields it may change.

[Scene publication](../../../core/render/src/drawing/staged.rs) captures the [inline flags](gui-drawing.md#inline-country-flags) and [alert text](alerts.md#banner-tooltips) after callbacks and map updates. The pass borrows both from the same committed frame. It checks the publication again on return, since even a new frame with the same idler can have different data. After replaying a command batch, the main thread retires the whole scene if the flags or the published alert set have changed.

The pass uses the current cursor scaled by `scene+0x4d8/+0x4dc` and truncated to GUI coordinates. When the cursor moves, `0x14dda50` refreshes the hits. Harmony follows the [native candidate order and rank rules](window-activation.md#hit-state-freshness-is-more-than-list-order) in temporary storage. The next native input pass still needs the manager's last hit (`+0x130`) and each control's previous hover state (`+0xaa`). Geometry changes require a new traversal (`0x14dd7a0`) and fresh drawing, hit and owner vectors even if the cursor stayed still. Local changes invalidate drawing list reuse even when no frame can be submitted that turn.

### When motion needs another native update

The [scheduler](../../../core/render/src/drawing/schedule.rs) checks for a hover refresh after four client pixels of movement and 33 ms since the last native update or request. It keeps ordinary motion in the [native queue](input.md#the-in-game-event-list). Changing a button picture or placing text cannot by itself satisfy that refresh.

The [hit check](../../../core/interface/src/window_ordering/interaction/pointer.rs) compares the entire current stack with the game's most recent mouse candidates. At `0x14defd0` the game fills the vector at `scene+0x30` and visits the entries back to front. The collector stores the owner at entry `+8` at `0x14deb7d` and advances the vector end by 16 bytes. The mouse dispatcher can refill it before a later event. Compare the owner keys in order, duplicates included. Only dereference owners from current hits. The actual rank result must also agree for every owner. After the element update, `0x14e9e7a` copies `+0x8f` to `+0xaa` before clearing `+0x8f`.

The foremost button must still own `manager+0x130` with native hover state 2 and signal state 3. Focus, manager listeners, an active button transition, country refresh or an unknown motion handler require native work. Even a motion event can call the filter at `button+0x140` before `0x1592bd0` tests its kind. A background at `0x1571570` can signal an enter or leave when its hit changes. After GUI dispatch, `0x830fd0` passes whether `manager+0x130` is empty to `0x10a87c0`. With a GUI owner, map input clears the hovered province instead of looking it up from the motion nodes.

The [map input pass](../military/army-orders.md) has a separate motion path. At `0x116e511` it checks mouse slot `+0x88` and, with the left button down and a GUI owner, can call the owner's `+0x180` and reach `0x1170230`. A hover refresh therefore requires the game's own left button state to be known and released.

Only a successful [tooltip placement](panel-entry-text.md#displaying-copied-content-during-a-day) with a ready texture and unchanged target can complete this check. A local success leaves the next motion eligible for an immediate native refresh if it crosses a control. A rejected hit, missing resource, pending native suffix or unavailable presentation ticket still requests native work. The normal frame and command order are unchanged.

During an established drag, the checked move can consume a delta at the screen or scrollbar limit. This holds the camera and satisfies the 8 ms drag request without claiming a geometry change. A pending press or unrecognized movement delegate cannot claim that delta.

In developer builds, `drawing: pointer refresh` reports the local and requested hover and drag counts with the drawing statistics. These count scheduler decisions. Several requests can share one actual world loan, or a normal frame can serve them.

### Resources for local input

The scene supplies the country values and banner strings that require world access. Managed buttons and list rows supply their own saved text. The OS main thread checks the current native controls, fonts, flag atlas and sprites under the presentation lock. The [resource checks](../../../core/render/src/drawing/resources.rs) can report missing system font glyphs. They cannot call a tooltip provider, look up a country or load a missing texture. An unsupported operation stays with the ordinary game update.

Requests retain only a font generation and Unicode scalar. The main thread keeps each pair once, in order of first use. It can [prepare glyphs](font-textures.md#preparing-glyphs-for-local-input) at two points.

- During local input, wheel steps, a captured scrollbar and the [selected tooltip](panel-entry-text.md#displaying-copied-content-during-a-day) contribute to the same list. A wheel candidate that missed the hit test can still affect propagation, so Harmony checks it without requesting glyphs. Preparation starts after the input call returns and releases its candidates, provided the same scene is still current.
- At [scene publication](../../../core/render/src/drawing/staged.rs), Harmony first tries any requests left from the immediately preceding scene. They expire after this pass.

Each input turn replaces outstanding requests with current demand. If the same scene still needs the first unserved glyph, preparation resumes there and wraps around the new list. This lets later characters get a turn even when the system has no font for the first one. A reset clears both the requests and the starting position.

After serving actual demand, publication can use spare time to predict glyphs for visible [banner titles](alerts.md#banner-tooltips). The starting title rotates. To bound temporary storage, the [prediction scan](../../../core/render/src/drawing/resources/text.rs) takes at most 1 KiB of main text in total, skipping titles that do not fit whole. Predictions expire at the end of this pass. Actual tooltip selection can request glyphs for a longer title and its delayed text.

The [scheduler](../../../core/render/src/drawing/schedule.rs) sets the deadline for glyph preparation once per turn, before input or native updates. The [pacing policy](../../../core/render/src/drawing/pacing.rs) uses the next display deadline within one frame interval. With unlimited drawing it uses one display refresh interval from the start of the turn. In either case the deadline falls within 8 ms of the start to preserve drag responsiveness. An active drag can impose an earlier deadline.

Harmony checks the time between glyphs and between predicted titles. It lets a glyph in progress finish. Even if the deadline has already passed, the first request from actual input gets one attempt. Predictions get no such exception. A full device queue, a busy resource or a change of scene stops preparation even on the first request. Harmony skips unsupported characters and retired fonts. A later layout still requires a fresh resource check.

### Scrolling

Harmony checks the [whole queue](input.md#the-in-game-event-list) before taking a wheel event. Local scrolling of a list or text box requires an intact list of wheel events alone, no active modal input and an idle dispatcher. A [camera wheel](camera.md#desktop-input-between-world-publications) can also accompany navigation when all candidates pass it through. A wheel press can release the object at `manager+0x140`. Listeners at `manager+0x188` can run before and after dispatch. Either requires the normal input path.

The native manager computes hit ranks at the start of a batch. A wheel event in `0x14ea3d0` can encounter a row hidden by a previous step, but does not run another geometric hit test. The local pass keeps the initial hits through the wheel batch, rechecks visibility and supplies the target's rank result at `+0x8f` only during the wheel handler. It restores the old byte afterwards. Each accepted step removes one head node, even at a scroll limit. On the first unhandled step the remaining events stay in order. A change of scroll position requires a fresh scene at the end of the batch.

The hit walk starts in front. A window, button, background or text box covering the list can take the wheel itself. The button checks `0x1593610` (listener slot `+0x80`) and `0x1593690` (`+0x78`). The member delegates `0x8360b0` and `0x836080` can call targets at `+0xb0` and `+0xc0`. The ordinary callbacks `0x8364f0` and `0x8364d0` load their targets from `+0x60` and `+0x68` into RAX. An empty slot returns false in AL. Both wheel slots must be inert, even on a button with a click listener. A background can send a hover notification on a wheel event. The [foreground checks](../../../core/interface/src/window_ordering/interaction/scroll/prefix.rs) must establish that each earlier candidate leaves the event and game state alone. An unknown target ends local dispatch.

The [list and text handlers](window-activation.md#what-the-concrete-handlers-do) reach their scrollbars through offsets `+0x1e0` and `+0x1a0` from their respective GUI objects. The scrollbar interface (`+0xc8`, table `0x1d939b0`) reads the value at `scrollbar+0x4ec` via `0x15554a0`. The setter `0x15554b0` calls `0x1555590`, which can notify subscribers twice, through `+0x10` (`0x1552b20`) and then `+8` (at `0x1555648`). For the delegate at `0x1d5a7c8` the first method (`0x10ddb50`) checks a target at `+0x40`. The second (`0x474180`) calls the change handler at `+0x10` with the adjusted receiver. Local scrolling requires the control's own change handler as the only subscriber, with the first target empty.

- A text box receives `0x152b310` and applies the negative scroll position to its renderer at `+0x274`.
- A list receives `0x1531ce0` and recalculates capacity (`0x1532680`) and layout (`0x1531850`). Each row can query size (`0x152e120`), set position (`0x152e0d0`), change parent (`0x152e090`) or [show and hide a subtree](window-visibility.md) through `0x10cbd90` and `0x152e1a0`.

The [layout checks](../../../core/interface/src/window_ordering/interaction/scroll/layout.rs) follow these operations through every row and its children, including rows outside the visible area. The image size method `0x15bd8b0` may reach `0x156da40`, which needs a populated cache to avoid loading a resource. Shield size `0x1233dc0` reads the dimensions directly. Unfamiliar row methods, extra notifications or a show operation that could initialize or change the global hints object leave scrolling to the native interface pass. Two lists on one panel can therefore take different paths.

Hiding one row can release the last reference to a texture that a later row needs. The [native hide path](main-menu.md#a-return-after-time-ran) can leave a stale wrapper at sprite type `+0x1d8` when it resets the ID at `+0x258` to −1. On show, the game loads a lazy texture only when the visible count at `+0x288` is zero, the ID is −1 and the path length at `+0x80` is nonzero (`0x15bd49b`).

The [sprite checks](../../../core/render/src/drawing/resources/sprite.rs) exclude lazy images with animations on rows and scrollbars because reloading can invoke animation handlers. With an explicit path, a lazy row image needs an ID other than −1, a wrapper and a non-null device texture. A static scrollbar image or caret can also use the native load on show when the ID is −1 and the count is zero. Native show and hide still balance references during layout.

A row button with a [composed label](message-button-drawing.md#deferred-texture-generation) can reach the world even without an input listener. Hiding the node (`0x1550c90`) can discard its texture. Showing it again (`0x1550b30`) then calls `0x1550e90` with the saved label at `+0x230`, font name at `+0x250` and graphics context at `+0x270` (`0x1550c26`). During composition `0x1596660` tests for `@` at `0x1597fa6` and can [look up a country's flag](gui-drawing.md#inline-country-flags) at `0x159807f`.

The [caption check](../../../core/interface/src/window_ordering/interaction/scroll/layout/caption.rs) requires a style (`0x1d9d850`) with at least one frame and an [exact font name match](../../../core/text/src/unicode/caption.rs) in the game's lookup table (`0x14db3c0` at `0x155138d`, hashing at `0x14db410` and following links at `0x14db47f`). The font page must already be available in that graphics context. The font must use the expected [fitting and composition methods](unicode-text.md#the-fonts-text-methods), including `0x159ec30` for fitting at `0x15514c1` and `0x1596660` for composition at `0x15514f3`. Both passes advance by whole characters. A UTF-8 continuation byte cannot introduce a formatting code.

The [label check](../../../core/render/src/drawing/resources/text.rs) accepts 1–255 bytes. Plain runs allow ASCII letters, digits, spaces, `.,-+()` and [supported Chinese text](font-textures.md#preparing-glyphs-for-local-input). Embedded NULs, unsupported formatting or an unavailable glyph leave the wheel event and the rest of the queue in place for ordinary input. Preparing a missing glyph cannot replay that event. A later wheel step checks the row again.

Between plain runs, `@` can introduce a three-byte flag. The fitter always interprets formatting (`0x15514cd`). At `0x159ee2b` it recognizes `@`, skips all three bytes at `0x159ee31` and jumps from `0x159ee6f` to `0x159f1db` without recording a cut inside the flag. Composition instead uses `node+0x2dc` at `0x15514f7`. The constructor `0x15506e0` sets that byte to 1 at `0x1550895`. Local handling requires it still set. The font measures a whole flag at `0x1596b80`, binds the font page (`+0x970`) at `0x1597bff` and restores it at `0x1597e6a`.

The [flag check](../../../core/render/src/drawing/flags/font.rs) requires an exact tag from the same scene, the initialized game font, its current page and the actual ordinary flag texture. Custom flags, unknown tags and unfinished loads require native input. A retained caption keeps its existing pixels until the game recomposes it.

### Moving a window

An ordinary background press reaches `0x1572640` through `0x1571570`. It saves the cursor at `background+0x1d8` and requests state 4, possibly delayed by a timer. The subsequent drag runs from the per-element update `0x1571870`, even without another motion event. It checks the held button (`0x162e340`) and compares the current cursor with the saved one. The background can still be dragging after the cursor leaves its rectangle. Harmony remembers its index in the manager's element vector (`+0x110`) and rechecks the live element and its drag state there.

For a checked window delegate, `0x8361d0` calls the [native move and clamp](extension-windows.md) at `0x1547170`. Even this path asks the window for its size (`0x154a490`) and sets its position (`0x15472e0`) through virtual methods. The background size reader `0x1571540` can reach a sprite query (`0x1558d80` or `0x15bd8b0`) that calls `0x156da40` to load an uncached resource. Local movement requires a known chain with the size ready. Updating the saved cursor after the move keeps the next native pass from applying the same delta again. The initial press, release and changes to focus stay in the ordinary dispatcher.

### Dragging a scrollbar thumb

The scrollbar constructor `0x1552b80` sets up the movement delegate at `scrollbar+0x210`. Its target `0x15553c0` sets the dragging flag at `+0x104` and sends the current GUI cursor to `0x15551d0`. On a vertical bar this measures the thumb and upper arrow. The game maps travel to a scroll value in `0x15542f0` and calls `0x1555590` only when the value changes. The reverse calculation (`0x15541e0` through `0x1554220`) and placement (`0x1555af0` through `0x1571cf0`) update the thumb's own position at `thumb+0x178`.

The [drag handler](../../../core/interface/src/window_ordering/interaction/drag.rs) finds the captured background by its registration index, even when the cursor leaves the thumb. Local movement requires an ordinary vertical list scrollbar (`+0x508` zero) with local placement (`+0x6b0` zero). The delegate must belong to the bar, which must point back to this thumb through `+0x158`. The [list's change listener and row layout](#scrolling) must pass the same checks as for the wheel. A change in either the value or the thumb position invalidates the scene lists. Pressing the track (`0x15561f0`) and releasing the thumb (`0x1555450`) remain in ordinary input. Release clears the flag and calls slot `+0x28` on the subscribers.

### Button appearance

Calling the entire GUI update with an empty queue still runs every eligible control's `+0x40` method. The game button method `0x10b5720` can look up a country through `0x10b4f50`. Its base update `0x1593020` selects a state, and `0x15ae7e0` routes hover or rest to `0x15ae3d0` or `0x15ae1f0`. Those transitions can notify listeners, start timers and play sounds. Even the visual helper `0x15ae880` writes `button+0x26c`, which affects the next transition.

For an ordinary button at rest or hovered, with no active timer, extra picture or popup, the local pass can change the primary node at `button+0x290` through its `+0xa0` method. The text (`0x1550b00`), icon (`0x1558ce0`) and sprite (`0x15bd800`) methods set the visual state and any required redraw flags. Rest and hover use states 1 and 3, or 5 and 7 when selected. The game retains control of button state, hover transitions and sound. The [cursor icon](input.md#cursor-handles-and-sdl) also needs the world.

Continuing a native hover on a labeled button does not require changing its picture. Signal state 3 skips the sound and both notifications in `0x15ae3d0`. Its tail at `0x15ae5ca` still checks for a label at `button+0x188` and reads the primary node's definition through slot `+0x278`. The getter `0x98780` returns `[node+0x28]`. Only type `0x36` at `definition+8` copies `definition+0x1c0` into the label's [effect index](gui-drawing.md) at `+0x27c`. Harmony requires a known getter and text renderer and, for that type, an already equal index. An outstanding change stays with the game.

### Edit box caret

The [blink timer](text-input.md#2-the-edit-box) can run even when the pointer is still. A change of caret visibility requires fresh scene lists. The ordinary caret image (`0x1d9b568`, sprite type `0x1d952d8`) can [load or release its texture](main-menu.md#a-return-after-time-ran) as it blinks. The local pass uses the native show and hide methods under the existing presentation and texture locks. It requires cached dimensions and an empty animation vector (`+0x150/+0x158` on the sprite type) because texture loading checks for animations at `0x156e15c`. Text and keyboard input stay in the original queue.

## Native vector ownership

The traversal and hit collector append directly when capacity remains. On growth they call `0xcc220(vector, insertion_position, pointer_to_value)`, whose entire body was read. This grows capacity by roughly one half, allocates through `0x950b0`, copies the pointer value and existing pointer ranges, then calls `0xc9d60` to release old storage and set the new begin, end and capacity end. `0x950b0` uses operator new, with 32-byte alignment and an original-allocation pointer before buffers of at least 4096 bytes. `0xc9d60` applies the matching deallocation convention through operator delete.

An adapter must let the native traversal grow its native vector, and use the matching native insertion operation when rebuilding the GUI-owner vector. Putting Rust-owned storage in one of these vectors would violate native allocation ownership. Clearing the end pointer retains native capacity, as the ordinary draw function does.

## Retired versus embedded scene nodes (read 2026-11-19)

The GUI manager sweep `0x14e9fa0` (called at the end of `0x14c5810`, after the update loop) deletes every registered GUI object whose dead flag `+0xc4` is set via virtual slot `+0x38` with deletion enabled (`edx = 1`), then tail-calls `0x14dee60(scene)`. How a deleted GUI object's scene node leaves the prepared vectors depends on whether the node is owned standalone or embedded:

- **Standalone nodes** (such as `window+0xa30`, passed to `0x14db6a0` inside window destructor `0x1546730`): `0x14db6a0(scene, node)` detaches the node via slot `+0xe0`, removes it from `scene+0xf8..+0x100`, `scene+0x70` (`OWNER_LIST`), and `scene+0x58` (`HIT_LIST`), clears `node+0x118`, and pushes it onto the deferred deletion list at `scene+0x18` (`+0x28` count). `0x14dee60(scene)` removes every node on `scene+0x18` from `scene+0x438` and `scene+0x298` (`DRAW_LIST`), calls node virtual slot `+0x50` with deletion enabled, and frees the list links.
- **Embedded scene nodes** bypass `0x14db6a0` and `scene+0x18`: `CScrollbar` (`0x6d0` bytes) embeds a container node (`vtable 0x1d60238`, initial `+0x118 = 0`, constructed via `0x1148180` at `0x15531f1`) directly at `scrollbar+0x528`. Its deleting destructor `0x1553f10` calls the base scene-node destructor `0x1562120` directly (which unlinks parent/sibling pointers only) and immediately frees the enclosing `0x6d0`-byte block with `operator delete`. Because neither `0x14db6a0` nor `0x14dee60` visits embedded nodes, any destroyed embedded node that was in the prior `DRAW_LIST`, `HIT_LIST`, or `OWNER_LIST` remains a dangling pointer there after `0x14e9fa0` until `0x14dd010` (or an equivalent live-tree rebuild) clears and regenerates those vectors. In vanilla `0x8137c0`, `0x8183b0` (`0x14dd010`) runs immediately at `0x81591c` before tooltips update at `0x815949`.
