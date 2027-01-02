# Panel-entry text and shared tooltip presentation

## Independent floating numbers

The complete `0x830700` body obtains three independent objects by name: `f_button_<slot>`, `menubar_floating_bg_<slot>` and `floating_number_<slot>`. Showing the number calls its own show method and writes a formatted number through the text setter `0x152ae10`; hiding the entry calls the number's own hide. The declarations in `menubar.gui` place the first number at (-364, -18), the button at (-360, -58); the number has `vic_18`, width 50, height 32 and centered text, with LOWER_RIGHT orientation. There is no shared button/number rectangle or number subscription in this setup. The absence of a subscription alone does not establish click passthrough.

### Positioning

The text-box vtable is `0x1d8fd10`. Its slot `+0x288` is **not** the button's position method: `0x152b7d0`, read to its return, handles a scrollbar callback and eventually adjusts the text's scroll offset through `0x152b390`. Reusing the button slot would pass an integer coordinate as an object pointer.

The position method is slot `+0x260`, `0x152af90(text_box, i32[2]* position)`, read completely. It calls the renderer at `text_box+0x118`, slot `+0x168`, with the two coordinates. A scrollbar, if present at `+0x1a0`, is placed beside the text afterward. Entry numbers have no scrollbar.

The text-box constructor `0x1529d20` was read to its end. It constructs the renderer with `0x15f3b40` and keeps it at `+0x118`; that complete constructor sets the renderer vtable to `0x1da1d40`. Its slot `+0x168` is `0x15f45d0`, which writes only the supplied x and y to renderer `+0x220` and `+0x224`. Its position getter, slot `+0x178`, `0x15f4240`, calls the already-known orientation resolver `0x152dce0` with renderer `+0x240`, `+0x24c` and the stored pair, then applies its animated offsets. Thus the setter takes the declaration's oriented coordinates, not already resolved screen coordinates. The text-box getter `0x152b060` calls that renderer getter and converts its float result back to integers.

### Visibility and input

The complete text-box show `0x152ac90` and hide `0x152ad10` bodies write the existing element-visible byte at `+0xc5` and call renderer slots `+0x60` and `+0x68`. For this renderer those are `0x15625a0` and `0x1558b80`, each a single store of 1 or 0 to renderer `+0x120`. Their scrollbar/animation branches are skipped for a number with no scrollbar. The framework checks the text class and these methods before calling them.

The complete text-box input method, slot `+0x48`, `0x152ab70`, handles a mouse-wheel event only when a usable scrollbar is attached. Only that branch adds the element's mask to the input's handled flags. Other input falls through without marking it. The base dispatcher `0x1552800`, also read completely, dispatches to that input method, with the animation step only for its own event kind. These facts distinguish the number's input from a subscribed button's. A native run must still check the resulting number hover and click independently of the icon.

## Definition and named tooltips

The in-game dispatcher `0xb81870` compares the tooltip tag at element `+0x38` separately from the element name. The definition reader `0x155b830` takes the definition at element `+0xb0`. It looks up the nonzero hashes at definition `+0x70` and `+0x78` independently through `0x16fb030`. The GUI can copy both raw strings before the simulation thread supplies the viewer's country name and expands scope expressions. A control name alone does not establish a localisation key.

When both definition strings are empty (`0xb7f292` via `0x6ed890`), `0xb7caf0` builds the 15-entry country-view tab table at `0xb7f2bb..0xb7f45b` and matches the hit element's name in `0xb7f460..0xb7f800`:
- `tab_court` (`HEADER_COURT`), `tab_gov` (`HEADER_GOVERNMENT`), `tab_diplomacy` (`HEADER_DIPLOMACY`), `tab_economy` (`HEADER_ECONOMY`), `tab_trade` (`HEADER_TRADE`), `tab_technology` (`HEADER_TECHNOLOGY`), `tab_ideas` (`HEADER_IDEAS`), `tab_missions` (`HEADER_MISSION`), `tab_decisions` (`HEADER_DECISIONS`), `tab_stability` (`HEADER_STABILITY_EXPANSION`), `tab_religion` (`HEADER_RELIGION`), `tab_military` (`HEADER_MILITARY`), `tab_natives` (`HEADER_NATIVES`), `tab_subjects` (`HEADER_SUBJECTS`), and `tab_estates` (`HEADER_ESTATES`).
- At `0xb7f5a5..0xb7f6bb`, `tab_technology` resolves the active viewer via `0x763810`, reads `country + 0x2448` (`0x32bd20`), calls technology-group slot `+0x40` (`0x84f010`, localizing the group key at `+0x10`), and appends `" (<group>)"` to the main tooltip.
- At `0xb7f6c7..0xb7f75b`, `tab_subjects` resolves the active viewer via `0x811b20`, inspects the subject vector at `country + 0x1a18` (`0x363860` + `0x8eb40`), and sets the delayed tooltip to `NO_CURR_SUBJECTS_TT` when empty.
- At `0xb7f765..0xb7f7ec`, `tab_estates` resolves the active viewer via `0x811b20`, tests whether `country + 0x21b0..+0x21b8` has at least one `0xa8`-byte estate entry (`0x37be90`), and sets the delayed tooltip to `NO_CURR_ESTATES_TT` when empty.

The ledger provider `0x118b950` indexes bookmarks in the ledger's vector at `+0x68`, with a key at `+8` in each 48-byte record. The same offset on a page holds pie data. Header text and ordinary sort buttons share a title and sorting instructions. An icon button can have its own definition text.

For a null hit, `0x81f020` checks camera motion and the open ledger before selecting a province. It passes the province's selectable object at `+0x10` to `0x9dfa70`. That function reads the rebel controller at selectable `+0x128` and uses the name at controller `+0x80` for `WHO`. It also reads the live map mode through the idler. The GUI supplies the mode by value so the simulation thread can select the terrain line without calling the provider.

### Native tooltip inputs

A visible unit hit takes a separate branch in `0x81f020`. The stack formatter
`0xd47780(unit, out)` supplies both strings. The province description belongs
to the terrain hit. A unit's province, persistent ID and army or navy class
identify the hit when the simulation thread looks it up again.

Some row formatters take only a few fields from their enclosing entries.
The output argument varies by function.

| Formatter | Inputs and ownership |
| --- | --- |
| Imperial reform `0x1165230(entry, hit, out)` | The second argument is compared with `entry+0x20`. The formatter resets cursors in the live scope at `+0x28`, reads the reform at `+0xf8` and appends to the third argument. The caller owns the scope. |
| Papal action `0x12c7aa0(entry, out)` and golden bull `0x12c5b20(entry, out)` | The action pointer is at `+0x18` and the bull pointer at `+0x60`. Each formatter supplies both strings. |
| Culture conversion `0x9dd920(province, tag, culture, out)` | The fourth argument receives the two strings for the conversion button. The price and origin belong to separate controls. |

The Celestial Empire history lookup at `0xe27f0b` builds a key with kind
`0x30` in the low word and the monarch number in the high word, each 32 bits.
`0x14cf730` returns the person passed to `0xa4b2c0`. The year helper
`0xcfd70` reads the date through a pointer. The [core and claim provider](map-drawing-reads.md)
also changes the map highlight. Its separate control history lookup
`0x9fa230` writes through its sixth argument as it visits records.

## Final tooltip content

The complete update `0x1414ef0` calls `0x1415390` with the current cursor. Its direct caller is the main-menu frame at `0x10d3c4d`; the in-game update reaches it through `0x6eb6e0` ([in-game frame](frame-lifecycle.md)). Both the presentation body and its final-content helper `0x1415bf0` were read through their returns.

On the normal camera path `0x141514d` reads the cursor through `[owner+0x20]+0x60`, slot `+0xb8`, before `0x141516c` calls presentation. At `0x1415171` the game computes alpha by clamping four times the **previous** elapsed time (`owner+0xcc`) to 0–1. It sets that alpha through node slot `+0x1f0` at `0x1415212`. Only then does it test holder visibility (`+0xc5`, `0x1415229`) and add the frame interval (`0x1415232`) or zero the timer (`0x1415253`). The first visible frame of the holder can therefore be fully transparent.

The hide helper `0x1415340` hides the holder, clears `+0x28` and the previous target (`+0xa8`) and resets `+0xa0` to (−10, −10). A caller that uses it outside the update must clear elapsed time separately.

The in-game provider `0x81f020` treats a null hit as a map query. It can return province text even when the saved target is zero. The answer depends on both the cursor and the map camera. When either moves between world updates, the presentation can dismiss this text without invoking the provider. A non-null target belongs to the GUI and is independent of this test.

For the normal camera, `0x1415390` calls `0x14debe0(scene, out_pair, cursor)` at `0x141548a`, returning at `0x141548f`. That complete hit-selection function takes the drawn nodes under the scaled cursor and scans them from topmost to bottommost. A node contributes its element at node `+0x118` when the element is visible (`+0xc5`) and not marked dead (`+0xc4`). The returned pair keeps the chosen element at `+8`. This test does not read the button's enabled state. The alternative-camera branch uses another scene query; the existing view callbacks can supply its actual element to the same presentation cycle.

When the hit differs from the previous target (`0x1415494`), the game reads the clock and truncates the double to integer seconds at `0x14154b0`, saving the result at `owner+0xb0`. At `0x14154ba` the game builds an aggregate with a main game string at `+0`, a delayed game string at `+0x20`, the four presentation bytes `01 00 00 01` at `+0x40` and a zero position at `+0x44`. At `0x14154ec` the aggregate is ready. The provider path starts at `0x14154f3`.

- `0x1415510` queries the element's `+0x228` slot. The ordinary button method `0x8650f0` reads `button+0x58`. If eligible, the provider at `0x1415552` can supply the content and cause a cursor read through the world. Otherwise `0x14155c6` calls the manager's `+0x90` slot for content such as [alert banners](alerts.md#banner-tooltips).
- For a non-null hit in `r14`, `0x14155f4` sets up the shortcut query with the hit in `rcx` and a temporary string at `[rsp+0x30]` in `rdx`. The call at `0x14155ff` uses slot `+0x198` even after a provider supplied text.

At `0xb8141a`, the dispatcher `0xb7caf0` trims both strings with `0x17043c0` before returning them for shortcut formatting. This covers the [siege view](../military/siege-view.md) and [colony controls](../provinces/colonisation-panel.md). Providers outside this dispatcher keep their own whitespace at this stage.

**Scripted hits.** The [window search](../scripts/scripted-gui.md#text-and-hover) at `0x149af80` gets the window, output, hit and `FROM` in `rcx`, `rdx`, `r8` and `r9`, with target tag and province on the stack. The framework matches the actual element in the window tree before using its kind and name. The two calls from `0x134b230` (`0x134b328`, `0x134b3d7`) pass the enclosing window. Their return addresses identify the [state window](../scripts/scripted-gui.md#where-the-scope-comes-from) even when the binding belongs to its child. The simulation thread tries the province, if present, then the player on a miss, as one ordered input. The [missions page](../scripts/scripted-gui.md#text-and-hover) has already tried its mission entries. An empty country page result ends that route.

In `0xb7caf0`, the general fallback requires a scripted hit. After `0x763810` supplies the viewer and the caller sets province −1, `0xb7f53c` loads the invalid target into `r9`, the viewer into `r8`, the hit from `rsi` into `rdx` and the output address into `rcx`. The call to `0x149b6d0` at `0xb7f54d` uses the [name alone](../scripts/scripted-gui.md#where-the-scope-comes-from). The framework uses the current viewer and skips this fallback if it already routed the hit through a window in this pass. For an unbound hit it recognizes the icon table `0x1d585c8` by address. Its first method `0xfaabd0` tests whether byte `+0x1e2` is zero. Other tables share that method, so the method alone cannot identify an icon.

**Shortcut text.** Five tables share the button getter `0x15aeea0` at `+0x198` (`0x1d58218`, `0x1d99fc8`, `0x1d9a340`, `0x1da1690`, `0x1da2d38`). The framework recognizes the button table or the same method at that offset. At `0x15aeebd` the getter passes `button+0x104` to `0x1560190(out, key)`. A zero key or modifier −1 yields empty text. If formatting returns an empty string the getter uses `[button+0xb0]+0x220`.

For nonempty key text, `0x1415390` looks up `SHORTCUT` with `KEY` set to that text. At `0x14156ac`–`0x14156dc` it prefixes a line feed and appends the result to the main string at `[rsp+0x50]`, even if empty. It releases the temporaries before continuing at `0x14156fb`. Returning scripted strings to the native provider leaves this append to the game. When local presentation skips the provider and resumes at `0x14156fb` with a scripted result, the framework supplies the line once itself. It limits key text to 1,024 bytes and leaves the delayed string alone. An empty scripted result can therefore still show a shortcut.

At `0x14156fb` the game sets up the call to `0x1415bf0(tooltips, aggregate)` made at `0x1415703`. The aggregate move `0x81f4a0` independently moves the two strings and copies the following flags. At `0x1415c2f` the helper trims the main text, including any leading line feed, with `0x17043c0` (LF, tab, CR and space at `0x1dbf598`). At `0x1415c4b` it reads the clock again. It includes nonempty delayed text when the double minus the saved integer exceeds one second or the other camera is on (`0x233ff4f`). Crossing a whole second between the two reads can therefore expand even the first presentation. The fade timer is independent. At `0x1415c8f` the game inserts a separator (`0x1d28118`, 14 hyphens between two line feeds) before the trimmed delayed text. Only a change to the resulting text rebuilds the [texture](font-textures.md). Empty content hides the native tooltip.

`0x1415708` saves the text-change result in `edi`. The ordinary camera check at `0x141580f` branches at `0x1415816` to `0x1415997`. The [placement hook](../../../core/render/src/drawing/tooltip.rs) at `0x14159d2` sees both that result and the final position. The game copies the original main and delayed strings to the owner at `+0x50` and `+0x70` (`0x1415a5b`, `0x1415a7e`), even while showing only the main text. It saves the hit at `0x1415abd`. `0x1415acf` releases the temporary strings.

Rebuilding text uses a standalone editor (`0x1d91a88`) without subscribers. It still updates the shared editor count (`0x2459118`) at `0x1415e1a` and `0x141631e`–`0x1416326` with non-atomic operations. A count of one after the decrement also checks the object at `0x2459110` for cleanup. Tooltip layout therefore writes shared state even when all text has already been copied.

During native input the framework observes the final content. A managed native hit replaces both strings with its current content, including an explicit empty value, while retaining native placement flags. An unmanaged hit leaves both strings and all flags untouched. The observer borrows a hit only for the presentation call. A published address serves only as an equality key. Window elements, entries and supported hosted elements use the same bound-element content and visibility gate.

### Displaying copied content during a day

For scripted hits, local presentation requires a visible bound control or a confirmed scripted top bar element. A disabled button can still supply a tooltip. While evaluation is pending, the framework does not substitute retained native text.

For ordinary buttons the [local pass](../../../core/interface/src/tooltips/hover.rs) requires a visible button, no drag and at most motion left in the input queue. For a first hover, it can use a managed button's own text or the current scene's [banner text](alerts.md#banner-tooltips). Both require a button without a provider. A banner must also lack a shortcut.

The native `DefaultShieldTooltip` branch of `0xb81870` calls `0xe1acc0` to [highlight the country and its cores](map-drawing-reads.md) before looking up its name. For published text the GUI supplies the signed shield index. The simulation thread resolves the country or rebel name and leaves the idler's highlights alone.

During the staged update, [Harmony](../../../core/render/src/drawing/tooltip/retained.rs) copies the two strings at the entry to `0x1415bf0`, after shortcut formatting. It requires a nonempty main string, default flags and no modifier, framework override or truncated overlay. Both strings and the fallback shortcut together must fit in 64 KiB. The placement at `0x14159d2` precedes the store at `0x1415abd`. Only a successful return from `0x1415390` with the same owner and hit at `owner+0xa8` confirms the value. The [scene](../../../core/render/src/drawing/staged.rs) publishes that one result alongside its flags and banners. A banner with its own published value keeps its original rules.

The copied result lasts only for the same ongoing hover. A new scene, a map repaint before sealing, button destruction, loss of the owner, a modifier, a wheel step or a drag prevents reuse. A wheel can bind new data to an unchanged row address. After a leave the native hide helper clears the previous hit, so returning requires a new native result. A revoked result cannot keep its old text through a deferred expansion.

A command-only turn normally revokes the result even if the flags and banners match. A [background autosave](../program/saves.md) can delay the very [batch](../scripts/commands.md#local-command-order-across-days) this scene would otherwise dispatch immediately. Before selecting the tooltip, Harmony records the session, local handler, queue and both queue tickets on that save frame. The same hover can continue only when replay completed just the save dialog and camera cleanup for the same idler, no world change or discrete input intervened, all those identities still match, and the staging list and invalid count were empty at both checks. A new order, even a replacement that leaves the queue length unchanged, or a save error popup blocks this exception. No replay can restore a revoked result.

An unchanged button address alone cannot identify a [shield's country](message-pop-up-actions.md). The setter `0xfaab90` writes the bound index at `+0x138`. Slot `+0x1c0` (`0xfaab80`) of the button vtable `0x1d58218` reads it. Harmony checks that index again along with the provider, definition and shortcut. At `0x15601c0` the key formatter `0x1560190` tests the key at the start of its record and the modifier eight bytes into it. The fallback can change in place, so the check also compares its bytes. A changed binding retires the copied result for the rest of this scene.

The [panel button strip](extension-windows.md#when-a-slot-changes-panels)
can change after the staged tooltip update in the drawing call at
`0x81591c`. Later in the frame, `0x815d72` can call `0x80c9f0` and
`0x830700` can reuse the papacy's button for the Holy Roman Empire.
The shortcut then changes from F2 to F4 at the same address.

The prepared hit list suggests a target. The [presentation call](../../../core/render/src/drawing/tooltip/published.rs) asks the game for the precise hit again. The manager tests both cursor coordinates against inclusive pixel bounds at `0x81f089`. At `0x14154ec` only an exact, in-bounds match can fill the two strings, flags and position and continue at `0x14156fb`. The game still handles delayed text, fade and placement.

The prologue at `0x1415c08` establishes the stack frame and keeps the owner in `r13`. At `0x1415d2c` the game clears the change flag in `sil`. At `0x1415d40` the selected string at `[rsp+0x70]` is complete. In an ordered-input session every presentation checks its resources here, before comparison with the cached text at `owner+0x30`. This lets the main text appear while glyphs or flags needed only for the expansion are unavailable.

When the selected text cannot be laid out locally, `0x1416425` releases it without changing the cache or showing the holder. At the return to `0x1415708` the local pass skips directly to `0x1415acf` to release the aggregate without changing the placement, saved strings or hit. An unchanged but accepted string still goes through placement. A deferred expansion keeps the same hit's existing tooltip until the next eligible update. A different hit dismisses the old tooltip, even if the game requested the expansion immediately.

The GUI merges the full text of a clipped edit box or [truncated overlay](#truncated-read-only-text-boxes) into the supplied main string before selection, preserving delayed content and flags. Even without new content, the local pass can ask the game to recheck a previous button or banner. This covers a held modifier, missing resources and a missing or different candidate in the prepared list. Only when the precise, in-bounds hit matches the previous target at `owner+0xa8` can the pass keep the tooltip. For a copied result it then rechecks the owner and button binding, even if the prepared list suggested a neighbor. On success the pass releases the temporary strings at `0x1415acf` without replacing or hiding the tooltip. The existing text and placement survive while the outer update advances the fade. A nested presentation cannot use the outer request, and invalidation cancels it without touching the retired owner.

The [in-game frame](frame-lifecycle.md) passes the idler at `0x815946` and updates tooltips at `0x815949`, after drawing. A staged frame has already run this update and skips the call. Both paths use the game's frame interval unless a local update or dismissal has intervened for this owner. In that case the next update takes only the wall time since the last such pass, capped at 0.25 seconds. Clearing the saved position for inline drawing preserves this timing. Replacing or invalidating the owner discards it.

For the [local GUI counter](../../dev-tools.md#performance-windows), a newly shown holder or a native text change can stay pending through a transparent update. A local update must see the holder visible with alpha of at least 1/255 and a texture at `node+0x278` with a non-null device resource. If a full update takes over first, the local pass receives no credit.

The [resource checks](../../../core/render/src/drawing/tooltip/readiness.rs) verify the owner (`0x1d83788` at `0x14147a6`), holder (`0x1d99230` at `0x15a0d50`) and text node reached through `holder+0xd0`. Construction sets `node+0x118` at `0x15a10b6`, but `0x1414de9` clears this hit target. The holder looks up its font at `0x15a1166` and keeps it at `+0x1e8`. Showing and hiding the holder (`0x15a1580` and `0x15a15a0`) also activate or release its text node (`0x1d933b0`). The show path at `0x1550b43` can recompose the saved `+0x230` text when `+0x2d8` is set, even if the new tooltip required no layout. Both the saved and supplied text matter for resource checks.

The [resource pass](window-input-refresh.md#resources-for-local-input) can anticipate visible banner titles. At selection the GUI checks visible multibyte characters in the holder's font and, when showing a hidden node can recompose its label, that label in its saved font. It skips sprite names. The GUI submits missing glyphs after releasing the font table read lock, then checks residency again. If uploads are pending or the drawing queue is full, the next GUI turn retries with the hover and fade time intact. This does not request a normal frame.

### Showing unchanged text

At `0x1415d2f` the game takes the cached source string at `owner+0x30`.
The holder's copy at `+0x178` already includes line breaks. The game
compares the selected source length at `0x1415d54` and then the bytes
with `memcmp`. Equality at `0x1415d61` jumps over layout to `0x1416406`,
which hides an empty tooltip or shows the holder through slot `+0x88`.

Showing the holder (`0x15a1580`) calls node slot `+0x60` (`0x1550b30`).
Slot `+0x70` (`0x1148230`) reads the previous active byte at `node+0x120`
before the write at `0x1550b43`. An already active node skips composition
even with `+0x2d8` set. Hiding it (`0x1550c90`) clears the active byte and
releases the background and any composed texture at `+0x278`.

For the same ongoing hover, the [local resource check](../../../core/render/src/drawing/tooltip/readiness.rs)
can therefore accept an already composed tooltip with icons. The retained
request must still match the owner and hit. The selected text must be
nonempty, contain no NUL and match the cached source byte for byte.
The holder must be visible and its formatted node active, with positive
dimensions, a ready texture and matching graphics and font. At `0x14160ae`
the game passes the holder's width (`+0x140`) and padding (`+0x144`) to
composition. They must match the values saved at `0x1551316` in the node
(`+0x218` and `+0x21c`). Otherwise the ordinary layout checks still apply.

### Tooltip line breaks and inline formatting

At `0x1415eb4` the game sets the [editor's](text-input.md) byte limit to one million. At `0x1415ee4` it takes the holder's width (`+0x140`) minus three times its inset (`+0x144`). It inserts formatted text at `0x1415f33` through `0x1536b80` and the empty editor's append path `0x153a080`. The line builder `0x15373a0` dispatches through slot `+0x198` to `0x1537480`.

At `0x15374b4` the splitter asks font slot `+0xa8` (`0x15a0370`) how much room to reserve at the end of each line. This is the width of `O` (string at `0x1d98d80`). It finds the first LF at `0x15374ec`, reads the formatting flag at `0x1537516` and measures the line at `0x1537521`. On first overflow (`0x1537534`), the splitter divides by the editor width (`0x153753a`). To wrap a line it looks for the first ASCII space at `0x1537572` and tests the preceding word with the same width method (slot `+0x60` at `0x1537592`, comparison at `0x15375a3`–`0x15375bc`).

When that word fits, `0x1539820` searches for ASCII spaces (`0x153985a`, `0x15398f1`) and `0x1539620` replaces the selected space with LF (`0x1539659`). With no space or an overlong first word, the branch to `0x1537860` takes the byte count from `0x1537210` at `0x1537866`. Even a cut between whole characters can split an inline flag or cause composition to read the inserted LF as a color code at `0x1597e04`.

`0x1537210` receives the entire remaining string, including later lines. It reads the editor's font at `+0x98` (`0x1537234`), width at `+0x68` (`0x1537260`) and formatting flag at `+0xe4` (`0x1537280`). It probes byte counts against that buffer. The [Unicode module](text-input.md) rounds the count and any earlier permitted break down to whole game characters, color pairs, flags, named icons and three-byte key icons. If the count is positive but the first token does not fit, the line takes any leading color pairs and the next complete token.

`0x159b7c0` measures whole color codes and flags (`0x159b860`). Its named icon branch starts at `0x159b895`. Currency and key icons follow at `0x159b8fb`. The GUI can compose these codes with an active [flag snapshot](gui-drawing.md#inline-country-flags) and space in the drawing queue. The bitmap font (`0x1d57170`) can change resources in both measurement and composition.

- For `¤`, slot `+0xd0` (`0x109b220`) selects one of seven records that
  `0x1099f70` initializes on first use. It passes the record to slot
  `+0x118` (`0x109b290`), where `0x16c3f10` can load the texture.
- For a named icon such as `£dip` followed by a space, slots `+0xe8`,
  `+0xf0` and `+0xd8` (`0x109b000`, `0x109b060` and `0x109b0d0`) all call
  `0x109ad40`. It looks up the name with `0x14df580`, first with the
  prefix `GFX_text_`, then `GFX_`. For a matching sprite it calls
  `0x156e0a0` if `sprite+0x28c` is 1 and writes zero to the byte in
  either case.

Before local layout, Harmony checks that the editor width after padding is positive. It limits each input to 32 KiB without embedded NULs, including the separator in the selected string. The game's own editor performs wrapping.

The background texture has a separate lifetime. Hiding (`0x1550c90`) releases the reference at `node+0x208` via `0x16c3990`. On activation, `0x1550b30` → `0x1550e90` can resolve the background from `holder+0x120` or `style+0x68` through `0x16c35b0` and `0x16c3f10`. Even a ready font leaves this [on-demand load](gui-drawing.md) possible. The texture manager uses the critical section at `[0x242b818]`.

## Truncated read-only text boxes

Every `instantTextBoxType` (`CTextBox`, vtable `0x1d8fd10`) keeps its full un-truncated `std::string` at `+0x170`, its scrollbar pointer at `+0x1a0`, and its graphical text renderer (`0x1da1d40`, constructed by `0x15f3b40`) at `+0x118`. When `0x15f42c0` updates a `fixedsize = yes` renderer (`+0x254 != 0`), it clears `renderer + 0x281` and calls `font` vtable `+0x80` (`0x159f510`) with `&renderer[0x281]` as the final output byte (`param_11`). `0x159f510` sets that byte to `1` only along its two `"..."` ellipsis truncation paths, and no native code reads `+0x281` afterwards.

During hit selection, `0x14debe0` converts client cursor pixels into GUI units via `scene + 0x4d8` / `+0x4dc` and passes `scene + 0x298` (the current frame's draw-order node vector) to `0x14dda50`. For each node whose scissor clip byte (`+0x130`) is set, `0x14dda50` scales the GUI cursor by `scene + 0x4e0` / `+0x4e4` against the `i16[4]` clip rectangle `[left, top, right, bottom]` at `+0x128`. It then invokes the text renderer's hit test `0x15f44e0` (vtable `+0x88`), which resolves orientation (`+0x240`), parent size (`+0x24c`), and local position (`+0x220`) through `0x152dce0`, applies the accumulated world translation (`left = trunc(f32[+0xdc]) + resolved.x`, `top = resolved.y - trunc(f32[+0xe0])`), checks strict containment against `width` (`+0x238`) and `height` (`+0x23c`), and finally suppresses the hit when `alwaystransparent` (`+0x270`) is nonzero.

Because `alwaystransparent = yes` overlays (such as `mercenary_company_entry`'s `company_leader` / `company_leader_skill` and `outliner.gui`'s `entry_text`) remain in `scene + 0x298` above their underlying button or panel, the tooltip hit observer scans `scene + 0x298` from topmost to bottommost until reaching `hit_element` (preventing peeks through occluding dialogs) to find any clipped-in-bounds, transparent, truncated, non-scrolling `CTextBox` under the cursor, falling back to `hit_element` itself when directly hovered. In `0x1415bf0`, if the native main tooltip does not already contain the plain full text at `text_box + 0x170`, both transparent overlays and directly hovered text boxes merge their trimmed full text at the top of the native main string (matching single-line edit boxes via `game_text::merge_tooltip`) while keeping native main text, delayed text, timers, and placement flags intact.

In the mercenary company entry update `0x1235060`, the leader's four-pip skill string formatted by `0x865df0` (`" ( <fire>£...£ / <shock>£...£ / <maneuver>£...£ / <siege>£...£)"`, 165 px of a 170 px box in vanilla `vic_18`) is copied into `company_leader_skill` (`0x1235885`) at `+0x170` and laid out through `0x15f42c0` at `0x12358d7` (returning to `0x12358dc`), followed by scrollbar update `0x152b3f0` (which exits immediately when `+0x1a0` is null). An observer on `0x15f42c0` checks `call.caller() == 0x12358dc` and `renderer + 0x281`; only when the active font overflows the live box width does it re-run `0x15f42c0` with decorative padding spaces around `(`, `/`, and `)` removed while leaving `+0x170` intact. Vanilla fonts and UI mods with wider boxes stay unchanged, and if an enlarged font still overflows (or an external re-layout rebuilds from `+0x170` before the next entry update), `renderer + 0x281` stays set so the generic truncated-text tooltip still surfaces the full skill line.

## Drawing the native tooltip over framework-drawn controls

Framework-drawn windows follow the native scene. Their tooltip uses the same native content preparation, but its prepared text-texture node must be drawn after those windows. The ToolTip declaration is a text box, with the dialog background included in the same texture. The complete creation chain is `0x1414c00` → `0x14e8cf0` → `0x15e6d60` → `0x15a0d20` → `0x14dbdc0`. The holder at owner `+8` keeps the node at `+0xd0`. Immediately after construction, `0x1414c00` calls holder slot `+0x110` (`0x15a16d0`), which detaches that node (`0x1562390`) and re-attaches it (`0x1562420`) to the second GUI scene root at `graphics+0x2b0` (`0x15a16f7`), so tooltip drawing runs in the second GUI pass (`0x14dd540`) rather than the first (`0x14dd010`). The text-holder constructor initially sets the node's hit target at `+0x118`, but the tooltip-specific rebuild deliberately clears it at `0x1414de9`, after removing it from the manager's ordinary lists. A tooltip must not become its own hover target. Consequently, readiness checks follow owner → holder → node and the current draw vector, not a non-null hit-target pointer. Its fallback constructor `0x15506e0`, reached through sprite construction `0x15da800`, installs class `0x1d933b0` at `0x155072c`. The constructor operand checks the class address itself; checking only draw slot `+0x58` does not cover reading the class address at runtime. Draw slot `+0x58` is `0x1550950`. Holder `+0x1e8` is a font, not another drawing node.

The complete draw-list helper `0x14dd350(graphics, list)` reads a `std::vector` of node pointers, applies clipping, alpha and layer, and calls each node's draw method with its already prepared transform. Its header has begin and end pointers; it is not the game's linked-list representation. The adapter uses the shared vector-pointer reader, and a regression checks filtering against that exact storage shape without mutating it. The normal GUI traversal supplies that transform; repeating traversal `0x14dd7a0` would mutate lists and walk siblings. The two ordinary draw calls return at `0x14dd2bd` and `0x14dd742`. The implementation replaces the helper's argument with a private list that omits only the exact prepared managed tooltip node, preserving the game's own list. After framework drawing, a private one-node list goes through the same helper once. This avoids blending the tooltip twice during its fade.

The ready path of `0x1550950` continues through `0x1551840` and `0x15bd180`, all read through their returns. It uses the existing texture and mesh; the mesh-frame selector write at node `+0x2c0` is deterministic. A dirty node (`+0x2db`) or missing texture (`+0x278`) can instead build an offscreen texture scene, so such a node is never filtered for late drawing. The adapter also checks holder visibility, its dead byte, the exact class, owner/holder/node relations, current content and actual membership in this frame's list.

Native BeginScene `0x16d4e00` and EndScene `0x16d4e50` take the renderer in RCX, returning a Boolean in AL. The graphics object's renderer is at `+0x88`. BeginScene also resets the renderer's vertex-declaration cache. After a successful begin, GUI setup `0x14dcf90` establishes the viewport, blend and rasterizer state, the single node is drawn, and EndScene runs even if setup or drawing returns an error. This occurs after the framework backend has restored its D3D state block and before screenshot capture. The drawing thread executes the recorded [device commands](rendering-architecture.md#device-commands-in-harmony) in that order. Restoring only device state after the native pass would leave the native cache inconsistent.

Tooltip owner constructor `0x1414780` sets class `0x1d83788`. Rebuild/invalidation `0x1414e50` releases its graphical holder; owner deleting destructor `0x1414b60` does not call that invalidation function. Holder deleting destructor `0x15a1240`, class `0x1d99230` slot `+0x38`, returns its node to the manager. Observers on all three clear a shared generation before destruction, invalidating saved drawing-thread state as well as main-thread state. Holder kill `0x15a1540` only deactivates and marks it dead; holder slot zero is not its destructor. Session end and device reset also clear the presentation. Refreshing identical owner/holder/node/content preserves its generation: a presentation call between ordinary drawing and Present must not invalidate the same already-filtered node. A changed target, changed content, missing self-drawn target or failed presentation invalidates it. These static paths establish the implementation's checks, not runtime success.

## List visibility

The list's visual interface is root `+8`, class `0x1d90fd8`, rather than its root class `0x1d90ea0`. Show thunk `0x1533224` subtracts eight before `0x15315e0`; hide thunk `0x153320c` does the same before `0x1531710`. Both root bodies were read through their returns: show sets root `+0xcd`, activates its graphics, rows and scrollbar and requests layout; hide clears that byte, calls `0x1532c60`, then hides the scrollbar. This extends the existing list-object evidence in [window-elements.md](window-elements.md); the hide helper was not independently expanded in this investigation.


## Other recorded addresses

Recorded sites and partially understood addresses; a listing is not a complete function account.

| RVA | Kind | Known role or scope |
| --- | --- | --- |
| `0x152b120` | function | Referenced while examining runtime evidence and limits; complete role not established |
| `0x152b220` | function | Referenced while examining runtime evidence and limits; complete role not established |
| `0x152b2c0` | function | Referenced while examining runtime evidence and limits; complete role not established |
| `0x152b2f0` | leaf | Referenced while examining runtime evidence and limits; complete role not established |
| `0x152b300` | leaf | Referenced while examining runtime evidence and limits; complete role not established |
| `0x152b6f0` | leaf | Referenced while examining runtime evidence and limits; complete role not established |
| `0x152b8c8` | leaf | Referenced while examining runtime evidence and limits; complete role not established |
| `0x15f3ea0` | function | read the text renderer size |
