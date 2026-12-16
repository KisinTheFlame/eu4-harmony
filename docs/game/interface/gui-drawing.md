# The GUI's drawing

What the GUI's drawing does, from the in-game drawing's two calls (`0x14dd010`, `0x14dd540`, made by `0x8183b0`) down to the graphics back end's function table (`0x1fd10f8`–`0x1fd1378`, [architecture.md](../program/architecture.md), "The graphics back end"): how it walks its nodes, which node classes draw and through what, which back end slots it calls with what data, what it reads and writes as it draws, and how its calls could be recorded at the update and played by the drawing thread. Recording the windows' drawing rests on it. Read statically from the 1.37.5 `eu4.exe` on 2026-11-11; nothing here was run. RVAs are into that build; what is inferred is marked so.

## The walk

`0x14dd010(graphics)` and `0x14dd540(graphics)` take the graphics object (`[0x23494b8]`, [architecture.md](../program/architecture.md)) and do the same for two trees of scene nodes embedded in it: the first the one at `graphics+0x110`, its draw list at `+0x298`; the second the one at `+0x2b0`, its list at `+0x438` (inferred: the layer drawn over the first, as it is drawn after it).

1. `0x14dcf90`: the viewport from `graphics+0x325bc` (slot `0x1fd12d0`), then the blend state `graphics+0x90` (`0x1fd1348`) and the rasterizer state `graphics+0xb0` (`0x1fd1350`), through the context slot `0x1fd1200`.
2. The tree is walked depth first (the root's children by `+0xf8`, the next sibling; the children at `+0x100`; `0x14dd7a0` recursing): for each node, its slot `+0x70` (shown) and, with children, `+0x270` (any child shown). A shown node gets its world transform written at `+0xac`–`+0xeb` (its parent's, moved by the node's place at `+0x9c`, `+0xa0`), the rendered objects' counter `[0x23494d0]` counted up, its slot `+0x48` called, and the node appended to the tree's draw list.
3. In the first pass, unless the other camera is on (`0x233ff4f`), `0x14dda50(graphics, list, graphics+0x48, graphics+0x58)` tests the list against the cursor point and fills `graphics+0x58` with the nodes under it. A separate loop copies nodes with a GUI owner at `+0x118` from the entire draw list into `graphics+0x70`, not from the cursor hit list. The second pass does not build these input lists ([window-ordering.md](window-ordering.md), "Drawing and input", correction from the 2026-11-14 static reading).
4. `0x14dd350(graphics, list)` draws the list in order. For each node: when its `+0x130` is set, the rasterizer state with the scissor (`graphics+0xc0`, `0x1fd1350`) and the node's rectangle `+0x128`–`+0x12f` (four i16, cut to the viewport's size) as the scissor rectangle (`0x1fd12a8`); its slot `+0xb8` (a visual-state/frame selector, u16) and `+0x98` (animation time, a float); then its slot `+0x58` called as `draw(node, graphics, context, node+0xac, animation_time, visual_state, 0)`; and the rasterizer state `graphics+0xb0` back after a clipped node.
5. After the first tree only: `0x1587e10`, the particles' statistics text, drawn only while `[0x23495c8]` is set (inferred: a debug switch); then the wireframe switch off (`0x1fd12a0`, the renderer's `+0x131`, while `[0x233ff46]` is set) and the states `+0x98`, `+0xc8` set.

So the walk writes interface state as it draws: each shown node's world transform, both draw lists (`+0x298` is also what input's hit testing walks, [extension-windows.md](extension-windows.md)), the cursor hit list `+0x58` and GUI-owner list `+0x70`, and the counter. On the first pass (`0x14dd010`), `0x14dd049` begins the viewport/state setup (`0x14dcf90`) followed by the tree walk and input-list rebuild, and `0x14dd2b2` begins `0x14dd350(graphics, graphics+0x298)` with `rdi = graphics+0x298`; when no interface update, icon/tooltip move, or camera-flag (`0x233ff4f`) change has occurred since the last walk, `0x14dd049..0x14dd2b2` can be skipped after `0x14dcf90` to reuse the prepared lists and world transforms.

## The node classes

Every scene node derives from the class whose constructor is `0x1561fd0` (vtable `0x1d94728`; the local transform at `+0x6c`, the world transform `+0xac`, the previous sibling `+0xf0`, the next sibling `+0xf8`, the first child `+0x100`, the last child `+0x108`, the parent `+0x110`, the GUI interface pointer `+0x118`, the rectangle `+0x128`, the clip flag `+0x130`). Sixteen vtables carry its slot `+0x70` (`0x1148230`); the binary has no RTTI, so they are named here by what they do. Every one's `+0x48` is `0x8f480`, which does nothing: the walk does no per-class work but the transform.

| Vtable | Draw (`+0x58`) | What it draws (inferred from its callees) |
| --- | --- | --- |
| `0x1d94728`, `0x1d5ff68`, `0x1d930d8` | `0x1a35124` | nothing: abstract |
| `0x1d60238` | `0x955a0` | nothing: a window's own node (`window+0xa30`, made in `0x1543f80`), a container |
| `0x1d933b0` | `0x1550950` | a text in a texture of its own: buttons and instant text boxes ([font-textures.md](font-textures.md)) |
| `0x1d93c08`, `0x1d9b568`, `0x1d9b848`, `0x1da3630`, `0x1da3960` | `0x1558b90`, `0x15bd540`, `0x15bdce0`, `0x162ed30`, `0x162eee0` | [Sprite state](#sprite-state-and-hit-testing) and calls into the type. `0x162eee0` builds its buffers itself (`0x162f3a0`, below). |
| `0x1d979c0` | `0x158e1d0` | geometry of its own, its vertices and indices written as it draws (`0x1fd1190`, `0x1fd1278`) |
| `0x1d9d3c8` | `0x15d8e50` → `0x15d8780` | a [progress bar](window-elements.md#2-progress-bars), turned by its angle (`0x1a53df0`, `0x1a564e0` are sine and cosine) |
| `0x1d97630` | `0x158d740` → `0x15d9f80` | a sprite of another kind (inferred) |
| `0x1da1d40` | `0x15f3f20` | text with its own scissor (`0x1fd12a8`), rasterizer state and font call, including [inline country flags](#inline-country-flags) |
| `0x1d9a830` | `0x15b1ea0` | an item of the multiplayer server list (`matchmaking_server_item`) |
| `0x1d7e848` | `0x13a9090` | [masked shield](#masked-shields) |

The text is drawn by two font classes. At `0x1d99108`, slot `+0x58` is `0x1596660` (text into a texture), `+0x60` is `0x159c600` and `+0x68` is `0x15988e0` (direct glyph drawing). At `0x1d57170` the corresponding slots are `+0x40`, `+0x48` and `+0x50`. The graphics method `0x14db3c0(graphics, name)` finds a font by name.

## Inline country flags

Static follow-up on 1.37.5 (2026-12-15). **Drawing formatted text can reach the live country manager and world.** The path crosses virtual calls outside the [earlier direct-call inventory](frame-lifecycle.md#what-the-drawing-reaches-of-the-game-state-read-2026-11-09).

1. The graphics factory `0x10b2a00`, kind `0x127`, installs font vtable `0x1d57170`. It also creates the shared four-vertex buffer at `0x2340068` if absent. The text node draw `0x15f3f20` calls slot `+0x50` on its font at `node+0x258`. The [composed text path](message-button-drawing.md) reaches font slot `+0x40`.
2. In the drawing loops of both `0x15988e0` and `0x1596660`, the `@` branch packs the next three bytes into a zero-terminated tag, calls font slot `+0xc8` (calls at `0x159a38b` and `0x159807f` respectively), then advances horizontally by slot `+0xf8`. For this table, those slots are `0x109a330` and `0x109aff0` (18). The same dispatch target cannot be assumed for other font tables.
3. On first use, `0x1099f70` sets `font+0x3d80`, prepares seven icon records and resolves `GFX_client_font_flag_overlay` at `font+0x3d60`. For a tag of at least three bytes, `0x109a330` calls `0x286120(manager, out, tag, 1)` (case-sensitive three-byte match), then indexes the [country array](../countries/countries.md) at `[0x233d8d0]+0x118`. If the manager is null the path can even construct it via `0x2812a0` and store it at `0x109a3d5`. This branch's frequency is unknown.
4. The choice of flag reads country kind, `+0x2648` and predicates including `0x3c8bd0` (government at `+0x1420` or fallback) and `0x3e6c50`. The latter can read `[0x233fe78]`, dereference `world+0x2150` and test the dword at that object's `+0x40` (`0x3e6c62`–`0x3e6c70`). A valid related tag at `country+0xbc0` can replace the source for kind 1 when `+0x2648` is clear.
5. The ordinary branch indexes the graphics flag atlas. The other branch copies flag data from the chosen country's `+0x2560` or `+0x2598` record, gets three colors through `0x452020` and asks `0x4531f0` for texture and atlas coordinates. The latter can load a texture through `0x16c3f10`. **Further country reads occur during graphics setup**. After the backend context query and again after shader binding, conditional calls to `0x375d90` consult the original country and the country table. The second positive test reaches the capital at `country+0x14b0`, the colonial region at `province+0x8a0`, then its `+0x10` pointer and 16 bytes at `+0x38` (`0x109aa2c`–`0x109aa3e`).
6. The function updates shared constants and the vertex buffer, binds the texture and issues a four-vertex draw. The custom path also calls slot `+0x118` (`0x109b290`) for the additional image. It restores a previous shader and constants when present. These are possible branches, without measurements of which a particular frame takes.

The text tag, the country's own tag and the displayed country's tag have distinct roles.

- The three-byte lookup at `0x109a3b7` uses 64 buckets in the manager. The uppercase byte sum selects the bucket. The data pointer and signed count are at `+0x148` and `+0x154`, with a stride of `0x18`. Within that bucket `0x286120` compares the original bytes in order. The first exact match supplies the packed tag. A miss supplies `0x002d2d2d` (`---`, index zero). Its signed 16-bit index selects the original country.
- At `0x109a48a`, the country indexed by the original country's own tag must have a valid relation byte at `+0xbc7`. The original country's kind must be 1 and `+0x2648` zero. On success the actual substitute tag comes from the **original** country's `+0xbc0`. Its index determines the ordinary atlas cell at `0x109a6dc` and the country tested for custom mode. Kinds 2 and 6, a true government or special predicate, or a nonzero `+0x2648` select custom mode.
- The substitute tag's **own** valid byte at `0x109a4fa` controls whether the pattern comes from the substitute or original country. The government test at `0x109a576` and record selection at `0x109a5a6` and `0x109a5f7` follow that choice independently of the mode test. A true government predicate selects `+0x2598`. The record holds texture and emblem indices at `+0x14` and `+0x18` and the color-index vector at `+0x20`. Three RGBA vectors are consumed as 16 bytes each. Texture and emblem resolution occur at `0x109a6c3` and `0x109ac9c`.
- The custom shader selection at `0x109a9be` uses the original country. At `0x109aa09` the kind byte of the **text lookup result** controls the last color. With a nonzero byte and a positive original-country test at `0x109aa13`, the blend factor becomes 0.5 and the fourth vector comes from the original capital. When the byte is zero, the ordinary atlas path supplies its default first color and sets the factor to 2.0. The first and last color choices therefore cannot be inferred from the displayed atlas cell alone.

### A flag in a retained button can lag behind the same flag in text

In an isolated 1.37.5 game, an event window showed the same colonial tags in its title, body, option and tooltip. While it remained open, a second event transferred Havana to `C00` and Manhattan to `C01` and moved those countries' capitals there. After closing the second event, the title, body and newly displayed tooltip showed the new regional colors. The original option, a [composed texture](message-button-drawing.md#device-listeners-and-retained-labels), retained both old colors after moving the cursor away and back and resuming the game. An unchanged label can therefore legitimately differ from the same live text. This observation does not identify all events that eventually rebuild the option.

## Masked shields

The same factory's kind `0x10f` calls `0x12329d0`, which installs type vtable `0x1d6ac00`. Its `+0xa8` method `0x1233d70` allocates a 0x320-byte node and calls `0x13a8df0`. This installs `0x1d7e848`, stores the type at `node+0x218` and the graphics atlas at `+0x238`. Even construction can access the country manager. It scans `manager+0x700` (count `+0x70c`) comparing **three bytes** of the literal `k_sweden` and writes the signed index to `node+0x228` with zero on a miss. No particular country is implied by this literal.

The [button setter](window-elements.md#3-country-flags) `0x10b56b0` calls `0x10b4f50`. The setter also reaches the country and world predicates above, with additional conditions from the two button arguments. For a masked shield it can install three color records, a fourth color via node slot `+0x2b8` (`0x13a9500`), an image index at `+0x2c8` and texture information at `+0x300`–`+0x31f`.

`0x10b4f50` first saves the original tag and calls the third argument's slot `+0x130` with its index. The same relation test as in the font can call that slot a second time at `0x10b5008` with a different index. The original tag remains stored. The fourth color at `0x10b501f` still comes from the original capital, using the full color at the region definition's `+0x28`. The masked node also gets 0.5 at `+0x2f8`. The unrelated path uses the default color.

For the displayed index, the sixth argument suppresses the initial government test and the fifth enables the special predicate's result (`0x10b512a`). Neither argument disables the kind or forced-mode checks. Once custom mode wins, a fresh government test selects the record regardless of the sixth argument. The three colors are copied as a type at `+8`, RGBA at `+0x10` and a byte at `+0x20`. Texture resolution through `0x4531f0` can still run when the fourth argument is null or has a type other than `0x10f`. A later index setter can overwrite `+0x228` independently of this assignment.

The draw `0x13a9090` copies node state into the **type**, including four sets of color fields at type `+0x400`, `+0x428`, `+0x450` and `+0x478`. It takes a texture override (`node+0x240`), a prepared texture (`+0x300` when `+0x310` differs from −1), or an atlas entry selected by `+0x228`. It calls `0x1233630` or `0x12339d0`, optionally `0x1234090` for a nonnegative image index, then `0x1233de0`, and restores type `+0x260` to 1.0. These passes use shared constants at `0x2340090` and `0x2340098` and can fetch textures. No direct country lookup was found in these draw bodies. The node's deleting destructor `0x13a8db0` calls `0x15bd3f0`, which reaches the base node destructor, and can free the enclosing allocation.

## Sprite state and hit testing

- In `0x14dd7a0`, the inherited-clip test at `0x14dd8c2` checks `+0x134` of the **first sibling passed to that invocation** against 2. It then tests the current node's `+0x134` against 1 for intersection and can write the clip flag and rectangle back to that node (`0x14dd92d`, `0x14dd935`). The separate choice of clip for recursion at `0x14dd972` uses the current node.
- In `0x14dda50`, even a failed clip or zero geometric result can reach the append when `node+0x30` is nonzero and the byte at `[0x23494f0]+0x19` is zero (`0x14ddb9a`–`0x14ddbad`). Owner presence and slot-zero acceptance are still required. The purpose of the exception is unknown.
- For the common sprite hit test `0x15ba760` (node slot `+0x88`), the type comes from node slot `+0x2d0`. On type table `0x1d952d8`, `+0x70` (`0x156dc30`) checks frame bounds. The subsequent type `+0x88` (`0x156dab0`) can check a local bitset or the texture manager's [transparency mask](font-textures.md#transparency-masks) through `0x16c4f20`. By contrast, the masked shield's `0x1233560` can call the mask lookup twice but clears `al` at `0x1233611` on the in-bounds path regardless of those results. Its early reject path returns 1. The node hit test accepts a zero result from this type method.
- The draws `0x1558b90`, `0x15bd540` and `0x15bdce0` write color and other state into the type via node pointers at `+0x1b0`, `+0x1b8` and `+0x218` respectively. Each restores type `+0x260` to 1.0. In `0x15bd540` node byte `+0x1fc` selects sprite type slot `+0xb8` or `+0xc0`. The draw copies that byte to `+0x1fd` for the next draw. For `0x162ed30`, node slot `+0xc0` (`0x162ee00`) writes two nonnegative dimensions to the object at `node+0x1a8` before its `+0x50` call.

## The back end slots

Every call reaches DX9 through the table: no direct call of any of its DX9 functions was found in the code (`0x16d4e00`, `0x16d4e90`, `0x16d4f00`, `0x16d4fa0`, `0x16d5e00`, `0x16d65d0`, `0x16d6640`, `0x16d6890`, `0x16d71b0`, `0x16d73e0`, `0x16d7770`, `0x16d79c0`, `0x16d80f0`, `0x16d8560` have no direct callers). The context the slots take is the renderer's `+0x20` (`0x1fd1200`, `0xcf460`); the renderer keeps its device at `[[context]+8]` and caches state at `[context]` (the topology `+0x28`, the vertex count `+0x100`, the shader set `+0x108`, the viewport `+0x70`–`+0x87`, the blend values `+0x89`…). The slots the GUI's drawing reaches, with what each reads:

| Slot | DX9 function | What | Reads at the call |
| --- | --- | --- | --- |
| `0x1fd1200` | `0xcf460` | the context | the renderer |
| `0x1fd12d0` | `0x16d4c10` | the viewport (SetViewport) | a viewport struct (24 bytes), cached in the renderer |
| `0x1fd1348`, `0x1fd1350`, `0x1fd11d8` | `0x16d7770`, `0x16d79c0`, `0x16d73e0` | blend, rasterizer, and depth or blend state objects (SetRenderState, 10, 4 and 12 at most) | the state object, against the renderer's cache |
| `0x1fd12a8` | `0x16d8d30` | the scissor (SetScissorRect) | four i16 at the pointer |
| `0x1fd12a0` | `0x16d8ea0` | the wireframe switch | none: writes the renderer's `+0x131` |
| `0x1fd11a0` | `0x16d5e00` | a shader pair and its vertex declaration (SetVertexDeclaration, SetVertexShader, SetPixelShader) | the effect object |
| `0x1fd1198` | `0x16d6890` | vertex buffers (SetStreamSource) | an array of buffers and of strides at pointers; the first's count into the renderer's `+0x100` |
| `0x1fd11e0` | `0x16d70d0` | an index buffer (SetIndices) | the buffer |
| `0x1fd1170` | `0x16d4e70` | the topology | none: writes the renderer's `+0x28` |
| `0x1fd11d0` | `0x16d22e0` | a constant buffer's memory filled | copies from the pointer into the buffer's memory (`[buffer+8]`): no device call |
| `0x1fd11e8` | `0x16d71b0` | constants uploaded (SetPixelShaderConstantF, SetVertexShaderConstantF by the flags) | the buffer's memory, its size `[buffer]`, or the count given |
| `0x1fd11f0` | `0x16d8560` | a texture and its samplers (SetTexture, SetSamplerState) | the texture object |
| `0x1fd1190`, `0x1fd1278` | `0x16d6640`, `0x16d7030` | a vertex or index buffer written (Lock, a copy, Unlock; discard or no-overwrite by the flags) | the source at the pointer, `stride × count` bytes |
| `0x1fd1168`, `0x1fd1208` | `0x16d4f00`, `0x16d4e90` | draw indexed, draw (DrawIndexedPrimitive, DrawPrimitive) | the renderer's topology and count |
| `0x1fd1320`, `0x1fd1370`, `0x1fd1328`, `0x1fd1330`, `0x1fd1188` | `0x16d7de0`, `0x16d82b0`, `0x16d7f30`, `0x16d80f0`, `0x16d65d0` | a texture or a render target made, a texture's description, a texture or a buffer let go | — |
| `0x1fd1360`, `0x1fd1290`, `0x1fd1298`, `0x1fd1368` | `0x16d8ca0`, `0x16d4e00`, `0x16d4e50`, `0x16d4c80` | the render target, BeginScene, EndScene, Clear | — |
| `0x1fd1258`, `0x1fd12c0`, `0x1fd12c8` | `0x8f450`, `0x955a0`, `0x955a0` | conditional calls around a texture load, skipped on DX9 | — |
| `0x1fd1220`, `0x1fd1248` | `0x8f480`, `0x955a0` | nothing with DX9 | — |

The draws share the constant buffer at `[0x2349688]` (the sprite's draw fills it with `0x1fd11d0` and uploads it with `0x1fd11e8`, so its memory holds the last draw's constants only), `[0x2349690]`, `[0x2349698]` (the text node's), `[0x2340090]`, `[0x2340098]`, the default color at `0x242b828`, the drawing records at `graphics+0x580` (`0x38` bytes an entry), and the [shader time value](message-button-drawing.md#animation-time-is-not-alpha) at `graphics+0x325b8`.

## What the drawing reads and writes as it draws

Beyond the walk's own writes (above):

- **Visual state and missing textures take separate paths.** The text node's slot `+0xa0` (`0x1550b00`) sets `+0x2db` when the visual state at `+0x1bc` changes. In `0x1550950` that flag triggers slot `+0x90` (`0x1550ae0`), a single float store from `graphics+0x325b8` to `node+0x1b8`. It clears the flag and reads back the animation time via `0x1550af0`. Independently, if the texture at `+0x278` is missing, it finds the font through `0x14db3c0` and invokes slot `+0x1a8` (`0x1550d10` → `0x1550e90` → `0x1596660`). This can draw into a texture with its own BeginScene, render target, Clear and EndScene. See [texture generation and failure on a nested scene](message-button-drawing.md) and [tooltip textures](font-textures.md).
- **A texture can load during drawing.** For a valid index with no handle and a clear attempted byte, `0x16c3f10` acquires the lock at `0x242b818` through the EnterCriticalSection import at `0x1b66750`, checks again, calls `0x16c2980` and stores the result and dimensions. It sets the attempted byte at entry `+0x38` even on failure. Slot `0x1fd1258` gates calls to `0x1fd12c0` before the lock and `0x1fd12c8` after it. The DX9 test returns false. The lock still runs. `0x156bfb0` names this lazy loading (`legacy_lazy_load`).
- **Buffers are made and written as they are drawn.** `0x162f3a0` (the node class `0x1da3960`) makes and lets go buffers (`0x1fd11a8`, `0x1fd1188`) and writes them (`0x1fd1190`); `0x158e1d0` writes its vertices and indices every draw; the glyph quads of `0x15988e0` are written into the font's buffer each time a text is drawn so.
- **Read at draw time** includes each node's animation time (`+0x98`) and [visual-state/frame selector](window-ordering.md) (`+0xb8`), its world transform and rectangle, the text node's flags and texture, the sprite's angle and frame, the cursor point (`graphics+0x48`) for the hover test, and viewport size. The [inline flag path](#inline-country-flags) also reaches the world through the font.

## Risks, and what static reading cannot settle

- **The GUI moved between updates.** The map icons ([drawing-beside-the-day.md](frame-lifecycle.md), "Where the map icons are placed") and the tooltip are moved by the drawing thread through their windows' setters, which change nodes' places; a recording holds the world transforms already turned into constants and vertices, so it would not move. Following them needs the recording to know which calls are whose node, and to play them with that node's transform changed: the world transform reaches the device only through the constants uploaded before its draw, which a run must show for each node class.
- **Animations, fades and hover between updates** play frozen at the last recording's: at speed 5 the update comes once a day, paused once a frame.
- **What a recording holds is what the drawing reads at the update**, so a node's draw that reads something the drawing thread changes (the camera, the cursor) is drawn as it was then: nothing of the camera was found in the GUI's draw methods followed, but the element methods behind `+0x1f8` and the rest were not followed to their ends.
- **The renderer's cache**: recording skips the calls, so the cache the main thread's own drawing into textures meets is the drawing thread's last; the cache's filters compare against it (the shader set `+0x108`, the blend values `+0x89`) and could skip a call the device needed. Clearing the cache's compared fields before and after each text drawn into a texture, as BeginScene clears `+0x108`, would be the guard; whether more of it is filtered was not read.
- **Size**: a late game's GUI makes thousands of calls a frame (not counted); the copies are the constants (a few hundred bytes a draw) and the buffer writes (the glyphs of every text drawn as quads).
- Still open are the full mapping of GUI classes to nodes, any device access outside the table in untraced paths and frame selection across all animated sprite types.


The later [message draw-chain reading](message-button-drawing.md) identifies actual color alpha at node `+0x54`; slot `+0x98` supplies shader animation time, not transparency.
