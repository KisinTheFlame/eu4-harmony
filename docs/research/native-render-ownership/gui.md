# Can the native GUI draw from a snapshot?

**Keep both native scene trees, their GUI owners, hit testing, and graphics resources on the OS main thread.** An independent interface thread can own panel decisions and publish values. Giving that thread native controls would leave one mutable object graph spanning both threads. Even handing the renderer finished strings leaves a route back into the world through inline country flags.

## Evidence and scope

Initial static audit of 1.37.5 (`eu4.exe` SHA-256 prefix `9ad3efe1af169f40`) against checkout `7080d19d`. This audit checked the following using `xtask what`, `decompile` and `disasm`. The subsequent isolated flag comparison below tests the cache boundary.

- Rechecked the two GUI passes, recursive traversal, hit collection, list drawing, ordinary mouse dispatch and candidate building. Inspected the 16 previously identified node vtables and all 52 tables referencing the common input dispatcher at slot `+0x10`. Those 52 tables have five distinct eligibility methods, all constant or local byte tests. This says nothing about the effects of their actual click handlers.
- Followed the [two formatted-text paths](../../game/interface/gui-drawing.md#inline-country-flags) through font dispatch and the [masked shield](../../game/interface/gui-drawing.md#masked-shields) through creation, assignment, drawing and deletion. Checked [sprite clipping and mask access](../../game/interface/gui-drawing.md#sprite-state-and-hit-testing), the text animation-time setter, texture lookup and the manager sweep. The earlier direct-call survey missed the virtual call from the font into country state.
- The conclusions below also use prior work on [window factories](../../game/interface/gui-loading.md), [window lifetime](../../game/interface/window-construction.md), [tooltip handling](../../game/interface/panel-entry-text.md), [composed texture failures](../../game/interface/message-button-drawing.md) and [daily interface updates](../../game/interface/frame-lifecycle.md). Those studies include earlier runtime observations. This pass did not repeat them.

## Ownership decisions

| Operation | Retain on the main thread | Boundary to enforce |
| --- | --- | --- |
| Construct and lay out controls | Native definitions as loaded through PhysFS, layout, anchors, fonts and sibling order. A [scrollable text box](../../game/interface/window-placement.md) can contribute two sibling subtrees. | Use logical window and control identities. Audit each constructor and setter that can ask a view or look up a country. A generic setter taking a tag is already too late for the masked shield constructor's default lookup. |
| Prepare and draw | Both native passes, traversal, clipping, shader selection, text composition and type-specific draws where isolated. | The lists borrow nodes. Drawing writes transforms, clipping, shared sprite types, font buffers and render state. Apply a complete set of changes before traversal. Keep the graphics device, type tables, textures, masks, fonts and scratch storage under the same owner. |
| Resolve input | Native geometry tests, transparency masks, candidate order, focus, drag capture and [keyboard dispatch order](../../game/interface/window-activation.md). | Keep the accepted control's identity and generation with the input. Report a logical action to the interface thread. Calling an unaudited native listener can synchronously mutate the world. A [diplomatic confirmation](../../game/diplomacy/diplomacy.md#sending-one-as-the-player) can write today's offer record before it posts its command. Preserve that ordering on the simulation side. |
| Change or close a window | Native hide, kill, manager sweep, resource retirement and a fresh walk of the live tree. | Invalidate stale handles before freeing. An [embedded scrollbar node](../../game/interface/window-input-refresh.md#retired-versus-embedded-scene-nodes-read-2026-11-19) can disappear while an old list still points into its allocation. Never hand another thread these lists. |

The current [preparation path](../../../core/render/src/drawing/prepare.rs) already refreshes live lists before tooltips, and deferred work (`core/render/src/drawing/deferred.rs` at the audited revision) intercepts daily and monthly refreshes. This preserves useful ordering. Neither mechanism proves that a direct glyph draw with a flag has stopped reading countries.

## First implementation boundary

Use one country flag in a masked button, direct text and a composed tooltip as a joint test. These exercise three distinct times at which the native code needs country data.

1. With exclusive world access, resolve the source tag, related country, applicable flag mode, color values, image indices and colonial tint. Account for the button's two selection arguments. Publish values with the session and revision that produced the panel text. Keep atlas resources and native pointers out of that data.
2. In the renderer, separate the shield constructor's default selection from object creation. Apply the resolved state to the node and resolve the texture against the current graphics resources. For inline text, replace the country-dependent part of the font call including its late tint query. Resolving only the initial tag still leaves live reads after shader binding. Preserve native geometry, glyph advance, sampling, draw order and state restoration.
3. Preserve the native decision to compose or reuse a texture. An attempted nested BeginScene can leave an undrawn texture cached as valid. A flag change alone does not require a new composition. Supply current values when the font actually draws the flag. Keep lazy texture creation, mask lifetime, monthly eviction and device reset ordered against rendering.
4. Refresh the [hit lists and derived hit state](../../game/interface/window-activation.md#hit-state-freshness-is-more-than-list-order) before dispatching another input after a layout change, outside the active candidate walk. On session replacement discard old panel values, input identities and graphics references before accepting the new session's data.

Compare the same text, icon edges, clipping, tint, hover and accepted target at fixed scale and animation time. Include a capital or flag change, an unchanged tooltip string, a reordered list under a stationary cursor, a device reset and a GUI mod with altered layout. Trace country lookups during these cases. A pixel match alone cannot establish isolation.

### Cache boundary measured in a running game

An isolated comparison used the same event text and 1700 save at 3840 × 2160 with one pixel per GUI unit. The control used the native drawing path. In the [two capital moves](../../game/interface/gui-drawing.md#a-flag-in-a-retained-button-can-lag-behind-the-same-flag-in-text), forcing an extra composition changed exactly the two 9 × 12 right halves in the retained option, a 216-pixel difference. The title and body already matched. The difference persisted across cursor movement and resumed play. This rules out refreshing every cached label on a flag change as a way to preserve the game's pixels. The snapshot can supply values when the native font is called without owning any control or texture.

**Open questions.** The full set of window-specific listeners, tooltip providers, special views and alternate font and sprite types remains unclassified. Isolated events reached direct flags in both prepared and repeated draws. The observations do not establish how often other windows rebuild their labels, resource teardown under every device transition, or whole-GUI equivalence.
