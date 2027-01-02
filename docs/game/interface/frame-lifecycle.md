# In-game frames and their state access

The in-game frame polls input, executes allowed commands, updates interface state, prepares map markers and draws. A check inside a day may admit such a frame, so the day’s callers, shared renderer state and UI reads must be considered together. During ordered play Harmony supplies the GUI with [immutable publications](gui-world-reads.md). A bounded [GUI queue](../../../core/render/src/drawing/gui_queue.rs) carries work such as opening questions and showing messages. The OS main thread records [device commands](rendering-architecture.md#device-commands-in-harmony) for the drawing thread.

## The in-game frame's steps, in order (read 2026-11-09)

The direct calls of the in-game frame (`0x8137c0`), by where they lie in it, for which of its steps read or change the interface:

1. Before the commands: the dialog machinery `0x10a03f0` (at `0x813ac5`, given the world's map manager), GUI calls `0x15f42c0` and `0x152b3f0` (twice), the map's `0x6ecae0`, the timers `0x1711d40`, `0x1711eb0`, `0x1711f80`, the date's text (`0x6e4c20`, `EU3_DATE_STRING`), the chat's check (`0x812e20`). Which of these run in every frame and which only when something waits was not read.
2. The [session commands](../scripts/commands.md#local-command-order-across-days) (`0x20f810`, at `0x813fb5`) run with the random-forbidden flag cleared. A daily tick in this batch runs the day.
3. The outliner (`0x128cd30`), input (`0x830fd0`), the time step (`0x757ad0`), the alerts (`0xdf5860`), the map's markers (`0x10a6d00`), the GUI's update (`0x14c5810`).
4. **The drawing (`0x8183b0`), last**, right after the GUI's update (`0x81591c`).

So the frame between days has the interface's steps on both sides of its commands: a drawing handed away at the frame's end would meet the next frame's first steps before that frame's day begins, unless those steps wait for it or touch nothing it draws.

The drawing's own steps, by its calls: the map mode's colors (`0x10a8c30`, at `0x818652`, when they changed), the device check (`0x14df050`), the map's off-screen passes (`0x10a51e0`), BeginScene (`[0x1fd1290]`), the 3D map (`0x10a59a0`), the sky and the rest (`0x10a5f30`, `0xde7480` four times), the GUI (`0x14dd010`, `0x14dd540`), `0x6ebd10` (the GUI manager's, `vic_18`), and from `0x818aff` the debug text, its strings `AI Budget`, `Current Money`, `GUI Objects`, `Rendered Objects`, `2D Render Time` and the rest, drawn when `[0x2340040]` is set (also written by the console's `0xe85d70`).

## Where the game lets a frame in, inside the day (read 2026-11-09)

The direct calls of `0x769ea0`, the check for a frame inside a day, by the function they lie in: 6 in the daily update (`0x758430`), 11 in the day's body (`0x75bbe0`), 14 in the monthly update (`0x75d690`), one in the provinces' phase (`0x75b2d0`) and one in the AI's (`0x75b4b0`), before the AI stage (`0x77d8a0`) and not inside it. In the countries' phase (`0x75b0d0`) it is **inside the loop over the countries**: after each country's daily update (`0x2ee280`, at `0x75b20b`), when the country's index is a multiple of 32 (`and eax, 8000001Fh`, at `0x75b212`), it checks for a frame (`0x75b22f`). So the game itself holds that its whole frame, the interface's update included, may run between two countries' daily updates. The loop walks the list at `world+0x1d08`, its count at `+0x1d14` (_inferred_: the active countries, `+0x1d00` in [architecture.md](../program/architecture.md), "The game state"); how many points that gives a late day was not counted.

## The drawing's first steps (read 2026-11-09)

`0x8183b0(idler)`, called by the in-game frame at `0x81591c` with the in-game idler, does two things that read the world before it draws:

1. **The ambient sound** (`0x818614`) calls `0x6e7a50(idler+0x5a0, [idler+0x11c0], [idler+0x1200])` with the idler's sound object, the graphics object and the camera when master volume exceeds the floor. See [terrain sampling and winter](rendering-architecture.md#world-inputs-inside-drawing).
2. **The map mode's colors** (`0x818619`–`0x81865c`): when either of the idler's flags `+0x34` and `+0x44` is set and the clock (`0x5bf840`) has reached `[idler+0x38]`, `0x10a8c30([app]+0x360, [idler+0x2c], [idler+0x40])`, the graphical map, the map mode and a second value, after which both flags are cleared.

Then it keeps the frame's times (`[idler+0x11f8]`, a timer made from `[0x23494a0]`, into `0x2458efc` and `0x2458f00`), deals with the camera's lock and a sound while the graphics object's `+0x530` is set (`0x8186c2`–`0x818728`), and goes on to the device check and the drawing proper. After it returns, the in-game frame calls `0xe1ac80(idler+0xb8)` and, while `[graphics]+0x530` is set, `0x6eb6e0(idler, [idler+0x310])`.

The map pass depends on two bytes local to the draw. The first starts clear at `0x8187a3` and becomes set at `0x818af8` when the pass completes. The second saves the initial `[graphics + 0x530]` at `0x8187b6`, before the [device check](rendering-architecture.md) at `0x8187da`. The branch at `0x8187e7` tests that saved value even if the check restored the graphics byte. A failed check or a clear saved byte skips the map and GUI and resumes at `0x818aff`.

The tail loads the completion byte at `0x81a939`. At `0x81aa78` it calls the Present wrapper if the pass completed **or** the saved byte was clear. An enabled pass that failed to complete skips the wrapper. This distinction lets [an occluded game](../program/headless.md) try Present again after the device check.

After the drawing calls Direct3D Present via `0x14ddc40` (`0x81aa86`–`0x81ab0a`), `0x14ddc40` only stores Present's return byte into `[graphics+0x530]` and returns, and `0x8183b0` only clears the two-byte screenshot/map-saved toast flag at `[idler+0x1608]`, reads the read-only timer `[idler+0x11f8]` (`vtable+0x28`), writes the frame time float to `0x2458f00` (read only inside `0x8183b0` at `0x81869e`), and returns.

The interface's monthly refresh (`0x81e280`, vtable slot `+0x2b0` of `world+0x1e00`) is called only at `0x758c29` inside `0x758430` with its return value ignored; it flushes unreferenced textures/sounds (`0x14e6170`), marks map colors dirty (`0x6ea0b0`), sets the autosave flag at `idler+0x588` read on the next frame, posts floating tax text (`0x6e9860`), and updates the UI (`0x7ed360`).

## The camera in a frame (read 2026-11-09)

The camera is updated in the in-game frame's input (`0x830fd0`): it is offered the frame's events (`0x109c9e0`, at `0x83117b`), then updated (`0x109bee0`, at `0x8311b3`, only while the application's `+0xb8` is set; its arguments the camera `[idler+0x1200]`, `[idler+0x68]`, `[idler+0x60]`, the input's state and, on the stack, the float at `idler+0x1658`): it takes the frame's movement from the input (`0x109e750`), it glides towards its goal (`0x109f240` → `0x109f3e0`, `0x109cd80`), and is kept on the map (`0x109ec30` → `0x109d0e0`) ([camera.md](camera.md)). The main menu's frame (`0x10dc4f0`) and the nudge editor's (`0x1253d80`) call the same two. Later in the in-game frame, between the time step and the map's markers, `0x109c020` is called (at `0x815711`); what it does was not read. So the camera moves once a frame, from the events of that frame, on the main thread; nothing found moves it from the drawing.

## Where the day reaches the interface and the graphics (read 2026-11-09)

How it was read: every function of `.pdata`, its direct calls (`E8`) and its jumps into other functions, followed breadth-first from the daily update `0x758430`; each function reached is kept with the call it was reached by, so each finding below has a path from the day. Calls through pointers are not followed, so what it finds is what the day reaches at least, and a path says the code can go there, not that a day does. The day reaches 6,005 functions so. Of them:

- **48 lie among `eu4\source\graphics\`** (`0xde6000`–`0x1415000`) and are entered from code outside it: the places where the day's code goes into the interface's.
- **17 use the graphics back end's table** (`0x1fd10f8`–`0x1fd1378`): textures made (`0x1fd1320`) and destroyed (`0x1fd1330`), a render target set (`0x1fd1360`), and others.
- **16 use the GUI manager** (`[0x23494f0]`), **9 the graphics object** (`[0x23494b8]`).
- None calls `d3d9.dll` or `d3dx9_43.dll` itself: the day's Direct3D goes through the back end's table, whose functions call D3DX (as the 2026-11-08 watch found the day waiting in `d3dx9_43.dll`).

What they are, by the strings they load and the source files their asserts name:

| What the day does | Its path from the day | What it changes of the interface or the graphics |
| --- | --- | --- |
| A message and its window | a country's month (`0x2f36c0`) → the message handler (`0x8c07b0`, `messagehandler.cpp`, [queues the window, icon and log entry](message-pop-up-actions.md#message-ownership-and-timing) in ordered single-player play) → `0x8c1430` → `0x8c1f80`, or → `0x80e670` → `0x1241af0` → `0x1240490` | The game builds the named windows (`DefaultPopup`, `EndOfLandCombatPopup`, `EndOfNavalCombatPopup`, `NewColonialCountryPopup`, `NewClientVassalPopup`, `NameHeirDialog`, …) through `0x10a03f0` and `0x10a06c0` with `AgreeButton` and `DeclineButton`. The combat result (`0x8c7790` → `0xde6300`, `3dcombatresult.cpp`) sets a render target and makes and destroys textures. The idler adds message list items (`0x123f800`, `MessageInterfaceListItem`) through slot `+0x2e8`. The message log builds `"logtext"` rows through `0x1240490` → `0x1240060` → `0x152df80` → `0x1543f80` and evicts old rows in `0x1241ed0` above 100 entries. |
| An event shown to the player | `TriggerEvent` (`0x6f4f40`, including `"Short Task"` workers via `0x2f2f20` → `0x7b9a60`) → `CInGameIdler::ShowEvent` (`0x828c00`, vtable `+0x108`, [queues evaluated content](../diplomacy/questions-and-offers.md#open-questions-and-window-construction) and a deep-copied `CEventScope` via `0xcf6a0` / `0x947f0`) → `CEventWindow` (`0x10b9a50`) → `CInGameIdler::AddPopup` (`0x6ecae0`) | Guarded by `world + 0x74e0 != 0` (`0x828c20`). Allocates a `0x3e8`-byte `CEventWindow`, copies the `0xd0`-byte `CEventScope` (`0xcf6a0`, with `ROOT`/`FROM`/`PREV` self-pointers), and when `world + 0x7484 != 0` (`0x10b9eeb`) sets `window + 0x124 = 1`, builds event GUI widgets and text (`0x10ba1a0`), plays `"events_general"`, and auto-pauses via `0x7e0a20` if `settings + 0x256 != 0`. Returns `void`. |
| A dialog to the player from a country's day | each country's daily update (`0x2ee280`) → `0xe428b0` (`Title`, `Description`) → `0x10a03f0` → … → the window class's constructor (`0x1543f80`) | A window made, and the textures it makes; the loans' dialog (`0x33d6c0` → `0x11bc630`, `EXTENDLOAN`, `REPAYLOAN`); a new client state or colonial nation (`0x481f90`, `dynamiccountries.cpp` → `0xe2baa0`, `CS_NEW_STATE_DESC`, `CustomizeColony`) |
| A dialog from the battles' step | `0x75bbe0` → `0x2485b0` (`combatmanager.cpp`) → … → `0xd429e0` | `MOVE_AUTO_TRANSPORT_DIALOG`, and exploring (`0x10c22c0`, `CONFIRM_EXPLORE_COAST`) |
| The map mode set again | a province's construction (`0xa1a010`) → the capital moved (`0x3041b0`, `CAPITALMOVED`) → the in-game idler's map mode (`0x821ff0`, its slot `+0xc8`) | The map mode's colors (`0x10a8c30`: a texture made), the map's names (`0x10a9be0`: their meshes), and others (`0x10af270`, `0x12dd0c0`) |
| A province's owner changed | the provinces' month (`0x9f35c0`) → `0xa00270` (`SetOwner`) → `0x139bff0` → `0x1347a50` | The map's markers (`strait_indicator`, `river_indicator`, `province_terrain`), through the GUI manager |
| A center of trade updated | `0xa00270` → … → `0x474d80` (`UpdateCenterOfTrade`) → `0x13238b0` | A port's model (`westerngfx`, `_trade_node_port_0`) |
| The [minimap](minimap.md) | a country's year (`0x2f7e90`) → a diplomatic action executed (`0x4e7c50` → `0x4ea820`) → `0x10b6c50` (`eu3minimap.cpp`, `map/minimap_base.bmp`) | The widget rebuilds its full texture and updates its sprite. The surrounding path also reaches sprite types (`0x156e0a0`, `spritetype.cpp`). |
| A unit made | a native uprising (`0x75f630`) and others → the unit's constructor (`0xd3acd0`, `unit.cpp`) → `0x1448880` | Rebuilds the unit's place. `0x1326c60` classifies the unit and `0x1094e30` and `0x1095870` grow vectors in the [movement path](#unit-models-selection-and-movement-arrows). |
| A government reform | `0x2ee280` → `0x7b0670` (`government_reform_stack.cpp`) → `0x7b1e10` → `0x1323560` (skipped during simulation work) | Rebuilds each owned province's animated 3D `"flag"` entity (`0x158bf50`, `0x169e5e0`, `0x16a08f0`, `"idle"` animation) and flags `map+0x25a0 = 1` |
| A new age | the month (`0x75d690`) → `0x771000` (`new_age`) | Its window (`0xded0f0`, `new_age_objectives_entry`) |
| [A canal added or removed](canal-rendering.md) | `add_canal` (`0x681690`) / `remove_canal` (`0x681f90`) → `0x78fb30` → `0x78f040` | Loading-font text (`0x10b3600`, `CANAL_CONSTRUCTION`), `CGraphicalMap` ambient-object hidden flags (`0x78ee30`), the canal bitmap (`[0x233fed8] + 0x300`, via `0x8869e0`), and, on a changed bitmap membership with a built layer, `pdxmap + 0x11e8` canal river-layer geometry (`0x12e0dd0` → `0x12e18b0` → `0x12e1cd0` + `0x12e15e0`) |
| The frames inside a day | `0x758430` → `0x769ea0` → `0x14c25a0` | A whole frame, its drawing included |

Through pointers, and so not in the graph, the day also calls the in-game idler's daily refresh (slot `+0x2a8`, `0x8339f0`, which calls the minimap `0x10b6c50` and the date's text among 17 functions) and its monthly refresh (`+0x2b0`, `0x81e280`) ([architecture.md](../program/architecture.md), "Time"); and the commands, executed in the same frame as the day, reach the interface as the player's own actions do.

So the day does not leave the interface and the graphics alone while it runs: it makes and destroys windows, textures and models, sets the map mode and draws a combat result into a texture of its own, in the middle of its phases, from a country's, a province's or a battle's own code. A drawing on another thread meanwhile would read the GUI manager's windows, the textures and the map's scene as they are changed. Which of these places a day of a late game reaches, how often and how far into the day, was not measured.

### Refresh boundaries and window ownership

The daily call initializes two counters at `0x833a49`. The panel calls start at `0x833a50` and include the diplomacy minimap update at `0x833b7d`. The tail at `0x833bd5` still owns save flags, benchmark checks and the day counter. The monthly call checks cache usage at `0x81e29c` and resumes at `0x81e2af` with map colors, autosave scheduling and tax text.

- **Country messages.** `0xe428b0` borrows the fourth argument even when the map manager is absent. The base constructor copies both actions into its own storage at `0x10a0543` and `0x10a0568`. Small actions can point inside their own storage. A queued copy must stay at a stable address until destruction.
- **New ages.** `0x771a00` starts the definition lookup before registration at `0x14e1f60`. The builder at `0xded0f0` stores the GUI root at `+0x38` at `0xded12f`. The destructor dereferences it unconditionally at `0xded069`, then removes the registration and destroys the name at `0xded09e`. Both objective icons (`0xded4cb`) and the age picture (`0xdedb10`) fetch the map manager through the world.
- **Loan repayment.** `0x33dda2` selects bank (`0x11bc630`) or country (`0x11bcdc0`) terms. Both windows store the object ID, borrower and deadline at `+0x240`, `+0x248` and `+0x250`. Validity checks at `0x11bcca0` and `0x11bd1c0` compare whole ducats and decline after the deadline. The writers at `0x5d7290` and `0x5ddc30` use the same country and object fields for repayment, bank extension and country refusal.
- **Save notices.** `0x11bde30` takes the title before the body. At `0x11bdfb3` it checks the world's player flag before requesting pause. The post-save path at `0x5cc055` hides the save window and releases the camera.
- **Right-side message icon list.** `CInGameIdler::AddMessageIcon` (`0x824110`, vtable `+0x2e8`) prepends each `0x1d8`-byte `CMessageIcon` (`0x123f800`, storing creation `world->date` at `+0x1c8` and `date + 0x870` — 90 days — at `+0x1cc`) to the doubly linked list at `idler + 0x4b8` and sets the dirty byte `idler + 0x4d0 = 1`. In `CInGameIdler::Update` (`0x8147f5`–`0x814934`), icons with `closing != 0` (`+0x1d0`) or `expire_date < world->date` (`+0x1cc`, calling vtable `+0x58` on stored popup `+0x130` first) are unlinked and destroyed, clearing `message_list` and marking `idler + 0x4d0 = 1`. When dirty (`0x8148c5`), the loop clears `message_list` (`vslot +0x48`) and walks `idler + 0x4b8` from newest to oldest: visible icons (`0x823fb0`) call `CListBox::Add(list, icon, 1)` (`0x152e910` → `CListBox::Layout` `0x1531850`) followed by `(icon + 0x38)->Show()` (`0x814915`, `vslot +0x50`). Because `CListBox::Layout` positions and shows only the 6 visible slots (`0..=5`, `[list + 0x28c] == 6`, 22 px step) and calls `entry->Hide()` (`0x15319c5`, `vslot +0x60`) on overflow rows (`index >= 6`) without updating their `y`, each subsequent `Add` re-hides prior overflow rows while the final iteration leaves the oldest entry `message_list[count - 1]` (`count > 6`) shown at whatever residual slot `y` (`0..=110`) it last received before crossing index 6. Under unpaused multi-command batches (`0x14ca870` → `0x74c170` → `0x769ea0`), wall-clock intervening frames (`is_normal = 0`) run `0x8148c5` mid-batch, so that residual `y` on `index >= 6` entries varies even across two identical single-thread runs.

### Ledger refresh from commands

After a [decision's effect](../scripts/triggers.md), the game checks the player table at `world+0x1d48..+0x1d50`. If the table is empty or the country's entry is nonzero, it loads `world+0x1e00` at `0x48a23c` and calls slot `+0x2d8` at `0x48a246`. Building execution (`0x1c4e490` slot `+0x48` → `0x2688f0`) calls this slot at `0x268fdb`. The great project construction check (`0x1c4af88` slot `+0x40` → `0x25eca0`) calls it at `0x25f419`. Even a command check can therefore change the interface.

For the in-game idler (`0x1cb8460`) that slot is `0x8297e0`, also called directly at `0x815d8e` in the interface frame. It requires a ledger at `idler+0x1678` and a visible window (`[ledger+0x38]+0xf5`) before jumping to `0x118c190`. The latter checks the current page and dirty byte (`ledger+0x48/+0x4c`), can rebuild filters, title and page content through GUI calls including `0x152ae10`, and clears the dirty byte.

[Simulation map guards](../../../core/render/src/drawing/map_dirty.rs) intercept `0x8297e0` before the ledger read during simulation work, while the GUI projects the open ledger from the publication. Main-thread calls outside simulation work go directly to the original.

## What the drawing reaches of the game state (read 2026-11-09)

The same graph followed from the drawing (`0x8183b0`) reaches 1,936 functions, 126 of them referring to the world (`[0x233fe78]`) and 187 to the country manager (`[0x233d8d0]`): nearly all through its first step, the map mode's colors (`0x10a8c30` → `0x12fd9b0` → `0x12f0b40`), which works each province's color out from the live game state ([map-modes.md](../provinces/map-modes.md)). Followed without that step, it reaches 950 functions:

- **The random generator** (`0x2325220`), its count and the random-forbidden flag (`0x1fd10c4`): no function refers to them.
- **The world**, 16 functions, **the country manager**, 11, **the map** (`[0x233fed8]`), 9, in these places:
  - the [map mode names](map-labels.md) (`0x10a9be0`: `ADJECTIVE`, `AREANAME`, `ENCLAVE_NAME_FORMAT`), made again from the 3D map's drawing (`0x10a59a0`) when they are asked for, and from the map mode's set (`0x821ff0`) in the day: they read the countries and the provinces, and make their meshes through the back end (`0xfd7140` → `0xfd58b0`);
  - the [off-screen passes](map-drawing-reads.md#the-off-screen-passes-0x10a51e0--0x12dab90) (`0x10a51e0` → `0x12dab90`), including province textures (`0x12efe40`) and [straits](map-vegetation.md) (`0x13bd3a0`), reading the world and the map,
  - the map's views (`0x13f9520`, `0x12db0c0`, `0x13c36b0`), reading the world;
  - `0x6e7a50`, called by drawing to sample [terrain, discovery and winter](rendering-architecture.md#world-inputs-inside-drawing) under the camera,
  - the debug text, from `0x818aff`: the country `[0x2340040]` names, its money, its advisors' costs (`0x1ac5e0` → `0x1ac650`), its modifiers (`0x8e8ca0`) worked out through the country's cached data (`0x93d750`, `country_cached_data.cpp`, `CCountryModifiers::EState::CALCULATING`), which works cached values out and keeps them: the one place found where the drawing writes game state, and only with the debug text on.
- **The GUI's drawing** (`0x14dd010` through `0x14dd350`) uses virtual calls to slots `+0xb8`, `+0x98` and `+0x58` of each 2D object. The direct calls from the traversal showed no access to the world or country manager. Of the vtables found in `.rdata` as runs of pointers to function starts, four had a `+0x58` method that reached either global by direct calls. They belonged to the world's key reader (`0x751cd0`, vtable `0x1caffe8`) and three other non-GUI methods (`0x970f60`, `0xb459d0`, `0x92e420`). This direct-call search and the write watch up to the first driver wait (mostly GUI objects of 0x218, 0x288 and 0x2e0 bytes) cover only part of the draw. [The inline country flag path](gui-drawing.md#inline-country-flags) reaches live country and world state through the font's `+0xc8` slot when drawing `@TAG`.

Outside map mode colors and debug text, the direct calls above mostly reached map names, passes and views. The 2026-11-08 watch also found three fields of every province. Indirect calls extend these results, including the font path above and the [movement arrow's read of the unit's place](#unit-models-selection-and-movement-arrows) below. The earlier watch ended at the driver's first wait. The [map layer reads](map-drawing-reads.md) also include the virtual tree rebuild, world-dependent strait geometry and persistent pointers to the countries' border colors.


## Unit models, selection and movement arrows

The marker update (`0x10a7a90`) processes pending province IDs at `map + 0x80` through `0x1329ba0` and walks markers at `[map + 0x70] + 0x1400 * province_index`. Visibility and marker flags govern the call to `0x1321880` and the unit pass `0x1326fd0`. Three different objects can appear for the same unit.

**The province marker owns the unit models.** The unit pass walks the list at `province + 0x350`. It updates eligible units' places (`0x1447cf0` on `[unit + 0x1a8]`), groups units into 21 slots (`0x1326c60`, including combat, port and route tests), picks a representative per occupied slot and aggregates strength. The choice considers movement progress (`place + 0x30`). These paths use the player, owner, selection, routes, province array (`[0x233fe78] + 0x1ca8`) and country table (`[0x233d8d0] + 0x118`).

- The 21 entity pointers start at `marker + 0x1e0`. For an occupied slot `0x131ecd0` resolves a type from live unit, country and province data. At `0x13278c3` the type pointer of the existing entity determines whether it can stay. A type change releases the old entity (`0x14f21a0`). Creation calls `0x14fa340(type, 7, 0)` at `0x13278e5` and stores the result at `0x13278ea`. An empty slot goes through `0x14fb1d0`. Disabling the unit pass, including mode `0x25`, clears the array (`0x13271a8`). Marker cleanup (`0x1329ba0`) can clear it too.
- On creation `0x131e750` reads country data and resolves `flagmap` (`0x16c40b0`, `0x14fc1a0`). The caller applies colors with `0x14fc0b0`. The same-type branch skips these calls and resumes at the pose update. Facing (`0x14490d0`) and position (`0x1449020`) feed `0x14fb200`. `0x14fbc80` selects states including `idle`, `walk`, `retreat` and `attack` with fallback. The visibility loop in `0x10a7a90` calls `0x14fc550` for an earlier group of entities and stops before the 21 slots. See [slot ownership and visibility](scene-mesh-submission.md#slot-ownership-and-visibility).
- Province flags (`0x1323560`, `marker + 8`) and ports (`0x13238b0`, `+0x10` and `+0xb8`) have separate replacement paths through `0x14f0c90`, delete and `0x14fa340`. They also run on [changes during a day](#where-the-day-reaches-the-interface-and-the-graphics-read-2026-11-09). The flag takes the country material path above. The port consults the world service at `+0x1e00` through slot `+0x58`.

**Selection has its own meshes.** `selection` and `selection_navy` use a type lookup (`0x14db7d0`) and virtual creation (`+0x50`). `0x13291e0` samples height from `[0x233fed8] + 0x1d8`, applies a floor of `19.0` to the sample scaled by `0.2`, positions the object and appends a 0x30-byte record to the vector at `marker + 0x288`. For a ring the record contains a class, a live unit pointer at `+8`, a graphics object at `+0x20` and an active byte at `+0x28`. The vector also holds [other marker meshes](scene-mesh-submission.md#selection-and-other-marker-meshes). `0x13293a0` matches class and unit. `0x13290f0` removes inactive entries. `0x10a7a90` tests and submits these objects separately through slots `+8` and `+0x78`.

**The unit's place owns the [movement arrow](movement-arrows.md).** `0x1447cf0` can create one for a selected unit with a route. `0x1447ac0` chooses `moveArrow`, `retreatArrow`, `retreatShatteredArrow` or `attackArrow`. `0x14db870` looks up its type. Virtual creation at `0x1448732` stores the result at `place + 0x70`. At `0x1448764` the arrow receives the place pointer at `arrow + 0x60`. `0x10b2830` installs three functions used beyond that assignment.

| Function pointer | Target | What crosses the boundary |
| --- | --- | --- |
| `0x2349650` | `0x1449210` | Builds the path at `arrow + 0x68` using the place, world and map (`0x1448768`). |
| `0x2349660` | `0x1449cf0` | Samples map height during path work in `0x15aafa0`. |
| `0x2349658` | `0x1449d50` | Reads the place again **during drawing**. `0x14dcde0` → `0x15aa4d0` walks the view lists at `0x2367fd0`. After culling, `0x15aaccf` loads `[arrow + 0x60]` and `0x15aacd3` calls this function before `0x15bd180`. |

The last function returns six progress words. All three map views receive the arrow even when only one camera is active. A change in selection or route can destroy the object or replace the mesh, independently of the lifetime of its place. See [submission and drawing](movement-arrows.md#submission-and-drawing) and [lifetime](movement-arrows.md#lifetime).

With ordered input the simulation publishes the three colors from `0x375880` and the colonial capital tint. The GUI resolves the six vectors at `0x131e750` from those values and the atlas. An ordinary colonial design takes the parent's first two colors and keeps the colony's third color.

The GUI draws rings and [movement arrows](movement-arrows.md#ordered-input) from the same selection. The native ring test at `0x1327dbd` precedes the class lookup at `0x1327dc7`. The table at `0x1327fbc` maps slots 1 through 8 to class 0, 9 to 1, 10 to 2, 11 through 18 to 4 and 20 to 3. Other slots use class 5. The GUI places one ring per province and class at the published unit position. It keeps one mesh per type, created through the graphical map's graphics object at `0x1327e6f`, and starts animation key `0x6fb760ff` with `0x1540330`.

## Where the map icons are placed (read 2026-11-10)

The flags and numbers above land and naval units belong to the `unit_mapicon` and `navy_mapicon` windows in `interface/mapicons.gui`. The marker update builds those windows and the [unit models](#unit-models-selection-and-movement-arrows) together. A camera change alone does not recompute the windows.

### Province view selection

At `0x815816`, the in-game frame passes its idler in `r9` to the map marker update `0x10a6d00`. The camera at `[idler + 0x1200]` supplies a main view at `+0x30` and, when wrapping is enabled at `+0x778`, views at `+0x248` and `+0x460` enabled by `+0x678` and `+0x679`. In `0x10a7a90` the province projection job `0x10a74c0` calls `0x10a77a0` through `0x10b06b0`.

- For each active view, the job checks the province shape (stride `0x230`, x, z, width and height at `+0x154..+0x160`, vertical interval 0 to 70) against four planes starting at `view + 0x1b8`. A positive minimum plane distance excludes the box.
- The job measures from the view eye (`+0x180`) to the signed 16-bit province center (`+0xa0`, `+0xa2`) at height 19. The squared distance weights the vertical difference by half before squaring. The nearest intersecting view wins, with the earlier view winning a tie. The first distance is kept even when clipped until a view intersects. A running distance of at most 302100 clears the far flag for the rest of the job.
- The eight-byte result holds distance, view index at `+4` (default zero), far at `+5` and intersection at `+6`. At `0x10a7e40` a near intersection or bit 6 of `marker + 0x13f8` enables the update. The caller reads the shape at `0x10a7edb`, takes the chosen view at `0x10a7eef` and passes it to `0x1321880` at `0x10a7f82`. Its activity check at `0x1323470` gates `0x1326fd0`. The view belongs to the province even when the unit itself is nearer the center of another visible copy.

### Placement and label lifetime

The only call to `0x13320a0` is at `0x1327ccb` in `0x1326fd0`. It passes the representative, aggregate values, holder slot and view. Ordinary points come from `0x1449020` at `0x1327c6a`. The call at `0x1332205` places a kind-6 icon through `0x132e300`. The common placement routine has 27 call sites under `0x10a6d00`, including the `0x10a6ec0` path.

Slots 9 and 10 at `0x1327c57` instead take the midpoint of the two marker positions at `+0x378` and `+0x384`. The call at `0x1327db4` gives `0x1335130` the holder at `marker + 0x8b0`, the combat, that midpoint and the same province view. Combat slot `+0x60` selects `combat_mapicon` or `navy_combat_mapicon`. At `0x133524c` both use `0x132e300` with first argument zero, pool index 2 or 3, and depth limits 0 and 0.995. Failure at `0x1335251` skips both labels. On success the holder binds the combat at `0x133526a`. The game fills `attacker_unit_strength` and `defender_unit_strength` separately through `0x152ae10`, using land strength from `0xd72f40` or the sum of ship counts in classes 3 through 6 from `0xd72a30`. Both labels move and retire with this one window.

1. `0x132e210` projects the three floats of argument 8 with the matrix at `+0x80..+0xbf` of argument 9. It divides x and y individually by w. For depth it substitutes height 19 at `0x132e29b` and recomputes both z and w. The caller compares z/w with its inclusive near and far limits at `0x132e3ac` and `0x132e3c3`. Rejection releases an existing holder.
2. A holder keeps the window at `+8`. Acquisition can reuse `0x2358400[pool]` or create a GUI window at `0x132e4d5`. Projection uses the graphics dimensions at `[[0x23494b8] + 0x490]`. From `0x132e553` through `0x132e5cc`, the game subtracts half the measured window size (slot `+0x158`, `0x154a490`) and truncates the resulting coordinates toward zero. The packed position loaded at `0x132e5c4` goes to slot `+0x30` (`0x15472e0`), which sets the position at `window + 0x598`. The GUI subobject's slot `+0x98` (`0x154a7b0`) reads it back before `0x132e5e2`. A rectangle touching the screen edge passes. A missed rectangle hides through `+0x48` and returns failure.
3. After acceptance, holder slot `+0x20` takes the value from `[[world + 0x1e00] + 0x2c]` at `0x132e631`. Its nonzero result divided by 1000 adjusts the sort depth within the placement limits. The routine adds the window and depth to the list at `map_manager + 0x650` and opens the window through `+0x40` if needed.
4. Only a successful placement passes `0x133220a`. At `0x1332223` holder slot `+0x28` binds the unit before morale, flag and strength updates. The `unit_strength` path at `0x13339cb` reaches `0x152ad90`, which stores text at `textbox + 0x170`. A hidden window can still contain the previous number. Moving it into view cannot substitute for a new fill.
5. At the end of `0x10a6d00`, `0x10b06e0` sorts by depth and `0x10a6e95` prepends live open windows to `scene + 0x110` via GUI slot `+0x108` (`0x15466d0`). See [window ordering](window-ordering.md#top-level-map-icons-are-a-native-backdrop-layer-read-2026-11-28). Retirement at `0x132e0c0`, also reached from `0x132e770`, reads the window before `0x132e118` and checks its dead flag at `+0xf4`. A live window can be reset, hidden and pooled for another holder, up to 200 per kind. A full pool takes slot `+0x130`. Base destruction at `0x1546730` is a separate lifetime boundary.

### Marker contents and depth ordering

The holder kind and the window pool index are different arguments. The pool walk at `0x132e190` steps from `0x2358400` to `0x2358718` in increments of 24 bytes, covering 33 vectors of window pointers. At `0x132e300` the GUI manager creates a missing window through slot `+0x48`. The GUI subobject at `window + 0x30` receives the map tag and province number. The holder owns the subject binding separately. At `0x132e0c0` retirement removes and hides the window before returning it to the vector, with a limit of 200 retained windows per pool. A valid window address can therefore represent a different province on a subsequent frame.

The call at `0x815829` returns to `0x81582e`. Before updating markers, `0x10a6d00` copies the setting byte at `settings + 0x147` into the graphics object at `[[app + 0x348] + 0x28]`, offset `+0xa0`. Marker projection alone does not perform this copy.

The combat filler calls `0x1335060` for each modifier strip. It walks the side's chain at `+0x50` and applies the nonzero frames at node `+0x44` in order. With no frame, a positive side value at `+0x12c` and terrain kind 1 or 2 select frame 5. The trade modifier filler `0x1336f90` separates the center of trade from the province's named modifiers, excludes hidden entries and omits the center's own modifier set from the remaining icons. The center sprite comes from `0x1223160`.

At `0x132e300` a null subject or a different window name releases the previous holder before projection. The holder factory `0x1223ee0` constructs kind 6 with vtable `0x1d6a470`. Its slot `+0x28` (`0x24fe10`) writes the representative at `+0x40`. Its slot `+0x20` (`0xb70140`) reads the previous priority at `+0x38`. After the province's icon updates, slot `+0x10` (`0x1229ad0`) sets that priority to 1000 if GUI slot `+0x158` (`0x154adc0`) finds the manager's current hit (`+0x130`) in this window, otherwise zero. Kind 0 (`0x1225350`, vtable `0x1d6a030`) instead binds the combat at `+0x38` and copies its `+0x10` value to `+0x40` through `0x1225f10`. Its priority getter `0xe66b0` always writes zero.

After the getter returns at `0x132e658`, a nonzero priority replaces the projected sort depth with `far - (far - near) * (priority / 1000.0)`, clamped to the placement interval. The marker update reads the count at `0x10a6e35` and calls `0x10b06e0` at `0x10a6e57` with the start pointer from `map_manager + 0x650`, the end pointer 16 bytes per entry later, the count and zero. It compares record `+8` in ascending depth order and partitions ranges of more than 32 records. Equal depths have no stable ordering guarantee. The loop at `0x10a6e70` checks the dead and open bytes before each prepend.

The other two callers of `0x132e210`, `0x132e860` for `tradegoods_mapicon` and `0x132f1c0` for reformation centers, place through `0x132e300` first. Trade goods that differ from the selected good hide their window at `0x132e9cc`. The remaining goods project again at `0x132e9f4`, conversion centers at `0x132f2b6`. Both use scale 1 through depth 0.976, decreasing linearly to 0.5 at 0.995. Each child shifts by the truncated `(1 - scale) * 32` on both axes. A matching selected trade good retains full alpha. Otherwise its alpha decreases from 1 to 0.05 over the same interval. A center without a conversion can skip the sprite update at `0x132f590`. The [earlier camera-following measurements](../../research/interface-evidence.md) used rounded screen deltas, which can disagree with absolute truncation even on a stationary map point.

The branch label follows its trade route. Before the province pass, `0x10a6ec0` tests bit 5 of the source marker at `0x10a71da`, checks the viewer and province discovery, then passes the route's `+0xc0` holder and `+0xc8` point to `0x13378c0` at `0x10a72da`. Its kind-2 call at `0x1337989` receives the closest eligible route view. The branch point can therefore use a different copy from the source province.


## A function's parts in the exception directory

The compiler splits some functions into parts, each an entry of its own in the exception directory, the later ones chained to the one before (`UNW_FLAG_CHAININFO`) and beginning where it ends: `0x10a6d00`, the map's markers' update, has its prologue to `0x10a6d11` and its body from there. 20,028 of the 79,914 entries of the 1.37.5 `eu4.exe` are such parts. The framework's count of the arguments a function reads looked at the first part alone, and found none for `0x10a6d00`, which reads four (the write watch's observer of it then forwarded none, and the game crashed at `0x10a6d16`); it now takes in the parts that follow (`analysis::bounds`).


## 3D skeletal animations and particles in `CApplication::Update` (read 2026-12-13)

Right before drawing (`0x81591c`), `CInGameIdler::Update` passes the frame delta `[idler + 0x310]` (widened to `f64`) to `CApplication::Update` (`0x14c5810`, at `0x815914`). From the engine-services table at `[app + 0x348]`, `0x14c5810` runs:

1. Audio update (`[services + 0x00]` → `0x16a3190`).
2. **Skeletal animations** (`[services + 0x08]` → `0x169bd80`, gated by `byte [0x1fc23db] != 0`): `CAnimationManager` stores a `std::vector<AnimInstance*>` at `+0x00..+0x10` and a monotonic `f64` clock at `+0x18`. `0x169bd80(mgr, dt)` adds `dt` to `[mgr + 0x18]` and dispatches `0..count` on the `"Short Task"` parallel pool (`0x1798a0`) through `0x16a2f10`, which tail-jumps to the single-item worker `0x169bf90(rcx: &&mgr, edx: index, r8: unused)`. For an instance with a clip the worker advances time (`+0x68`) by `mgr->time - inst->last_mgr_time` (`+0x40`) scaled by speed (`+0x58`). It computes [visible poses](#skeletal-visibility) using pure math (no heap allocation, locks, D3D9, world, or RNG calls).
3. **Entity system** (`[services + 0x28]` → `0x14f8180` → `0x14f5c40`) advances entity time (`entity + 0x68`) from animation time (`anim_inst + 0x68`) or a local clock, [dispatches animation events](#animation-events), submits visible meshes and marks visible particle objects via `0x15a75d0` (`*(u8*)(particle_inst + 0x55) = 1`).
4. **Particle systems** (`[services + 0x18]` == `[0x23496e8]` → `0x16b57b0`, gated by `byte [0x1fc23da] != 0`): `CPdxParticleSystemManager` holds an accumulated `f64` clock at `+0x00`, a `std::vector<ParticleInstance*>` at `+0x08..+0x18`, the maximum particle scratch count (`u32`) at `+0x38`, and a visibility-cull update flag (`u8`) at `+0x3c`. `0x16b57b0(mgr, dt, cam_pos, cam_dir)` splits `|dt|` into substeps capped at `max(0.1f, |dt| * 0.25f)`, runs particle simulation (`0x16b1570` → `0x16b05e0`, pure curve/physics/emission using the per-thread scratch table `0xdf320` at `0x2326408` and never touching game RNG `0x2325220`), sorts transparent particles against the camera (`0x16b16a0` → `0x16b1770`, reading `cam_pos` and normalized `cam_lookat - cam_pos` copied from `camera::POSITION`/`LOOK_AT` into `MAIN_VIEW + 0x180..+0x194` by `0x109f6d0`), and adds `dt` to `[mgr + 0x00]`. When `[mgr + 0x3c] != 0`, `0x16b1570` updates only active instances (`+0x54 != 0`) with `+0x55 != 0` and clears `+0x55 = 0` afterward. The [particle submission lists](particle-submission.md) determine which instances are marked for the current views.
5. Positional 3D audio emitters (`[services + 0x20]` → `0x16aacf0`).

GUI frames advance skeletal animations and particles using the reconciled scene. The [map hooks](../../../core/render/src/drawing/map_dirty.rs) skip the native model update `0x7b1e10` → `0x1323560` during simulation work. [Mesh stamps](../../../core/render/src/drawing/meshes.rs) govern release after scene reconciliation. The following native operations can change the objects these frames use.

- Skeletal: `0x169e5e0` (create/push instance, called by `0x153e260` and `0x153dc00`), `0x169e6d0` (erase/delete instance, called by `0x153e560` and `0x153dc00`), `0x16a08f0` (change animation clip/speed/blend, called by `0x1540370`), and `0x169e780` (immediate bone recompute, called by `0x14f13b0`).
- Particles: `0x1588560` (`CPdxParticleType::CreateInstance`, vtable `0x1d97200 + 0x50`), `0x16b79a0` (erase/delete instance, called by `0x15a74e0` and `0x1565270`), and `0x16b8060` (stop emitters on a `ParticleInstance`, called by `0x14f0c90`, `0x14f1830`, and `0x14f18f0`).

### Skeletal visibility

When the view test at `0x15a1eb0` changes bit 1 of mesh `+0x50`, it calls virtual slot `+0x48`. For a mesh with an animation at `+0x58`, `0x153dbd0` sets animation `+0x20` only when both the enabled bit (0) and the view bit (1) are set. The animation manager runs before the entity pass, so a view change during entity submission affects the next manager update.

Both the regular worker and the immediate update advance clip and blend times before testing `+0x20`, which gates the bone matrices and bounding box. Without an active blend the regular worker also skips the pose if clip time did not change (`0x169c0c5`), including a non-looping clip already at its end. The immediate update (`0x169e780`) tests visibility directly after recording manager time (`0x169e92f`). It can compute the final pose of a clip that ended out of view.

## Entity update, submission and lifetime

### Creation and release

`0x1564830` constructs the 0xa8-byte entity manager at `services + 0x28` and installs it at `0x2349518` if that global is empty. It seeds `manager + 0x30` with the low 32 bits of `QueryPerformanceCounter` (`0x1564d2e`, `0x1564d37`). Weighted choices among matching states in `0x14fbdc0` advance this generator twice (`0x14fbeef` through `0x14fbf15`). Animation offsets in `0x14f13b0` can consume the same stream. Particle creation (`0x1588560`) separately samples the counter for `particle + 0x20` before calling `0x16b77a0` and appending the instance to the particle manager.

`0x14fa340` allocates a 0x118-byte entity, sets the type at `+0` and masks at `+0x18` and `+0x1c`, and creates its object at `+0x10` through slot `+0x50` on `[type + 0x108]` or a fallback type. It sets parent links (`0x14f1b60`), creates children (`0x14f38b0`) and updates spatial membership (`0x14f2c00`). Changing the transform (`0x14fb200`) can update membership again.

- Mesh creation (`0x158bf50` → `0x153e260`) registers skeletal instances with `0x169e5e0`. Mesh destruction (`0x153e560`) removes them through `0x169e6d0` and releases buffers.
- A particle instance points from `+0x40` into its object's transform at `+0x10`. `0x15a75d0` appends a pointer to the lists at `0x2367f40` and sets the visibility byte consumed by `0x16b1570`. Object release goes through `0x15a74e0` → `0x16b79a0`.
- Entity destruction (`0x14f0c90`) detaches links, can transfer attached effects to a parent, removes children and spatial entries, releases audio (`0x16a47e0`) and calls the object's virtual destructor. The update itself can destroy and free an entity (`0x14f7e9f`, `0x14f7eac`). Context teardown (`0x1565270`) clears a matching manager global and frees its vectors, including queued events, before sweeping the remaining particle instances.

### Views and submission

The in-game caller (`0x81585c` through `0x815914`) supplies seven view arguments including the main and two nullable wrap views. It sets the final update mask to `0x40ffffff`. `0x14c5810` calls `0x14f8180` at `0x14c5a4d`. It also runs other work including `POPS_RunCallbacks` and GUI code (`0x14e9fa0`).

`0x14f8180` increments `manager + 0x38` once, resets the event end at `+0x48` to the start at `+0x40`, and visits non-null cameras up to the smaller of the caller's count and the tree count minus one. Camera `i` visits tree `i + 1`. Tree zero follows without a camera when present.

The recursive traversal (`0x14f5c40`) tests the update stamp at `entity + 0xec` and the update mask at `+0x1c` against `manager + 0x58`. Submission has a separate stamp (`+0xf0`, test `0x14f7f19` and store `0x14f80a0`), visibility byte (`+0xe8`), frustum test (slot `+8`) and virtual submission (slot `+0x78` at `0x14f7f8a`). The same sequence spans the views. `0x14f3710` also submits children. Mesh submission (`0x15400a0`) uses 0x18-byte view headers and 0x50-byte entries with a live mesh pointer at `+8` and a copied matrix at `+0x10`. `0x10a69e0` clears five headers per family. The first three headers serve the map's [opaque, transparent and shadow passes](scene-mesh-submission.md#submitting-a-mesh).

### Animation events

For eligible 0x448-byte events in the state vector at `+0x240`, `0x14f5c40` tests `previous <= time < current` for forward motion (`0x14f63e8` through `0x14f640d`). On wrap it tests `time >= previous || time < current` (`0x14f6a9a`). `0x14f3b80` handles child updates recursively. The event paths have several effects.

| Event field | Effect |
| --- | --- |
| `+0x208` | Can spawn a child entity. |
| `+0x428` | Creates a positional emitter via `0x16aaba0` and `[0x23496e0]`. |
| `+0x430` | Creates a particle object through the type's `+0x50` slot. |
| `+0x438` | Queues sound at `entity + 0xf8`. The update calls `0x16a46e0`, `0x16a4910` and `0x16a47e0`. |
| `+0x418` | A nonzero value (`0x14f708b`) causes an append to `manager + 0x40` via `0x14fea10` (`0x14f7130` or `0x14f4e5f`). The 0x118-byte record includes 0x100 bytes from `event + 0x318`, the `+0x418` value, the entity pointer and an optional spawned child pointer. |

The reader of that last vector is unidentified. The writes establish effects on presentation and audio. Whether a consumer also changes simulation state remains open.

## Page values during a native refresh

The [publication pass](../../../core/panels/src/pass.rs)
now projects [page values](../../../core/panels/src/projection.rs)
from the active publication. The simulation resolves page demands while
[capturing that publication](../../../core/render/src/drawing/sim_loop/capture.rs).

### Earlier sampling at `4fcd922a`

The following describes the former `core/render/src/drawing/ui.rs` path.

The OS main thread samples [government cultures](government-cultures.md),
[diplomatic opinions](diplomatic-opinions.md) and the [ledger country
filter](search.md) during the game's own refresh. The scheduler at that revision required exclusive access on a normal
turn to start sampling. A display turn could not start a sample even if
simulation finished during that turn. The sole exception before the first pass is the
[initial assimilation list](government-cultures.md#assimilation-view) for
the page under construction, while simulation is idle.

Replaying navigation and running the native frame can each refresh the
current page. Both scopes end before sealing. No closed page is prepared
with a scope of its own: the GUI [projects a country page](../../../core/panels/src/lib.rs)
from the publication as soon as it opens, and the idler reconciles the
page's state with the game's own refresh in the next normal turn without
repeating the player's input.

Each refresh in `ui/refresh.rs` borrows the current world's indexes through `ui/data.rs`.
Active country order determines row assignment. A tag indexes the country
manager's separate table. Province IDs index the current contiguous
province array. Starting another walk retires its predecessor, even if
the first has temporarily handed control to a native setter. Reentering
the frame hook revokes the interrupted sampling scope. Returning cannot
restore it. The next scope still requires the same world, idler and reset
generation.

Only copied values enter the row calculations. The culture and opinion
pages each keep one input and answer for reuse after an equal sample.
The ledger discards its filter and repeated owner results when its
enumerator returns. Native handles stay with the current walk, including
the mapping from culture ordinals to game objects. Draining world work
revokes every refresh and clears both page caches. The game binds rows
before frame publication, with no separate publication of page results.

## Panel reads before a crossing

Native simulation code can inspect a window before requesting a refresh. In ordered play [the ownership change hook](../../../core/render/src/drawing/map_dirty.rs) skips this inspection on the simulation thread. On an ownership change, `0x139bff0` calls the province view's slot `+0x40` and reads its province at `+0x958` before calling `0x1347a50`. That slot (`0x1348370`) checks the open byte at `+0xf5` of the root at `view+0xa0` and, if necessary, of the alternate root at `[view+0x2f0]+0x558`. Another panel check, `0x1054a20`, calls the root's `+0x2f0` method before reading `+0xf5`. For `0x10a10f0` the method tests whether the slide state at `+0x564` is 2.

The [monthly AI budget](../day/monthly-update.md) at `0x122790` calls the expense calculation `0x36a540` at `0x1228ae`. After the three advisor salaries, it tests the idler's slot `+0x58`. The in-game table `0x1cb8460` has `0x8f450` there, which returns false. The following reads occur without entering a GUI refresh.

1. At `0x36a63c`, `0x8208a0(idler)` walks the country pages at `idler+0x1110..0x1118` until a non-null page answers true at slot `+0x40`. Economy, court and diplomacy (vtables `0x1d38d68`, `0x1d3a168`, `0x1d3ac40`) all use `0x1054a20` above. A visible window sliding closed can therefore count as closed.
2. If any page answers true and the selected index at `idler+0x1108` is zero, `0x36a658` through `0x36a679` copy four signed integers from **page zero** at `+0x58c`, `+0x598`, `+0x590` and `+0x594` to expense slots 1, 2, 4 and 5 respectively. Otherwise the game calculates those values from the country argument. There is no comparison with the player tag in this branch. These offsets belong to the page object, distinct from its window's position at `window+0x598`.

The monthly AI budget uses only expense slots 6, 9 and 11, so none of the four amounts copied from the page affects that subtraction. [Other callers of the expense calculation](../day/simulation-interface.md#which-callers-use-the-economy-page) use different sets of slots.

Even a temporary change to the selected index, page vector, root pointer, open byte, slide state or stored expenses could affect a concurrent calculation. The [local interface pass](window-input-refresh.md#interaction-during-a-day) can use its own page choice and the scene walk's transform, clipping, draw and hit outputs. These outputs do not enter either calculation above. The [native input lists](window-input-refresh.md) must reflect the native pages again before the next native dispatch. This analysis covers these readers only.

### Commands that change the country view

Commands can also write the GUI without first opening a window. The [government reform command](../countries/government.md) at `0x2c0800` and [country controller command](../countries/achievements.md) at `0x277570` can call `0x8208a0` and, when a page is open, refresh the tabs through `0x8217d0` (calls at `0x2c0a08` and `0x278b24`). That function finds `countryview_tabs` under the root at `idler+0x16f0`, sets each tab's frame to 2 for the selected index or 1 otherwise, and updates whether the subjects and estates buttons accept input. On the ordinary game button, slot `+0xa8` (`0x15aeda0`) writes the frame to `button+0x270` and forwards it to the node at `button+0x290`.

The [religion reform command](../provinces/religion.md) at `0x2ae680` can [open a page by index](message-pop-up-actions.md) directly at `0x2af1ec` (`0x820990`, index 1). Opening updates the selected index, can hide other pages, refreshes the tabs, and may add the root to the [windows holding the game paused](../day/time.md). The toggle `0x8205e0` tests the current open state and can either close the selected page or reopen it. Closing the big panels (`0x80c6e0`) also calls the toggle when a page is open.

The [panel notifications](../../../core/render/src/drawing.rs) report toggle and open requests to the GUI thread. The [window observers](../../../core/interface/src/windows/live.rs) track opening by index and closing the big panels. During ordered play, simulation invalidates affected pages and [suppresses native tab and owner refreshes](../../../core/render/src/drawing/map_dirty.rs).

## Outliner category re-sorting and `CListBox::RemoveItem` layout (read 2026-12-16)

`COutliner::Update` (`0x128cd30`) snapshots the outliner scrollbar position before updating categories, calls 15 category update helpers in a short-circuiting `||` chain (`0x1290e20`, `0x12915b0`, `0x1291d70`, `0x1292570`, `0x1292c50`, `0x1293330`, `0x1293d90`, `0x12947f0`, `0x1294fb0`, `0x1295780` for building constructions, `0x1296110`, `0x12967f0`, `0x1296fd0`, `0x12977b0`, `0x1297f90` — each called exclusively by `0x128cd30`, stopping at the first helper that returns `true`), and then updates the remaining categories in its inline loop (`0..0x1a`).

Whenever a category's membership changes, it sorts its linked list, removes every row in that category from the outliner `CListBox` (`[outliner + 0x4b0]`) via `vslot(+0x40)` (`0x1532830`) passing `update = 1` (`mov r8b, 1`), and immediately re-inserts all sorted rows via `0x1298b80` with `update = 0` (`0x1298b80` reads only the list header, item category IDs, and item heights). At the end of `0x128cd30`, any dirty category update resizes the list box via `0x6ed370`, checks the dirty flag (`0x129009f`), restores the saved scrollbar position (`0x12900cf`), and flushes `vslot(+0xd8)` (`0x1531850`, `CListBox::UpdateLayout`) at `0x12900d2` (`0x12900dc`). Because `0x1532830` calls `0x1531850` whenever `update != 0` (`0x15328f0`), each removal inside the loop triggers a full outliner layout (`O(K^2)` layouts, visibility toggles, and reattachments per frame for `K` active entries such as ongoing building constructions) whose intermediate layout is immediately overwritten. Harmony's `outliner-layout` speed-up rewrites `update = 1` to `0` across all 16 removal loops (`0x128feb4`, `0x12914b4`, `0x1291c74`, `0x1292464`, `0x1292b44`, `0x1293224`, `0x1293c84`, `0x12946e4`, `0x1294ea4`, `0x1295674`, `0x1296004`, `0x12966e4`, `0x1296ec4`, `0x12976a4`, `0x1297e84`, `0x1298824`), deferring layout to `0x128cd30`'s end-of-update flush.

### Outliner row ownership and sizing

`COutliner::Relink` (`0x1290aa0`, called solely by `0x12905f0` at `0x1290a30`) detaches the list through slot `+0x48` (`0x1532310`). Detach frees the nodes at list `+0xe0` and runs layout on the empty list. Because `0x12905f0` deletes all 26 bucket entry lists (`+0x30 = 0`) and recreates the 25 headers in slot 0 (`+0x18 = 0`) immediately before calling `0x1290aa0` and tail-jumping to `0x128cd30` (`0x1290a4e`), `0x1290aa0` never re-attaches bucket entries and `0x128cd30` always repopulates headers from an empty list. A node holds the entry interface at offset zero (entry `+0x38`) and its successor at `+0x10`. Layout (`0x1531850`) hides an offscreen window through interface slot `+0x60` while its node is linked. Detach alone leaves visible windows in the scene.

Relink measures each added header and row through interface slot `+0x28`. It uses the content width from `0x10c0320` (zero for an empty list) and caps the height at outliner `+8`. Resizing (`0x6ed370`) updates the scroll range and runs layout. Relink reads the list element's position (list `+8`, slot `+0x98`), places the footer (outliner `+0x4a8`) at x = 0 and the list's bottom y through `0x1585d10`, then calls footer slot `+0x108` and list layout. At or above the height limit the footer overlaps the list by six GUI units.

## Simulation thread and GUI frame invariants

Because vanilla EU4 relies on a synchronous, VSync-paced main loop, decoupling simulation onto a dedicated thread (ADR simulation-runs-off-the-main-thread) exposes three recurring hazards that must hold across every change:

1. **OS/SDL thread-affinity audit for every offloaded entry**: not only `CWorld::DailyUpdate` (`0x758430`), but every offloaded game entry (such as `DO_AUTOSAVE` `0x5cbb00`) must be scanned in `dev/crossings` (`drawing-crossings`) against GUI, D3D9, `CMouse`, and SDL video/window/mouse/IME ranges (`0x174f000..0x1755000`, `0x1764000..0x1769000`) so off-main-thread UI side effects (like `0x5cbde0` -> `0x4708d0` setting `busy.ani`) are caught and guarded.
2. **Visual state across publications and redraws** must use one authoritative coordinate space and handle state for cursors, tooltips, map icons, camera movement and wheel hits. With stationary input, adopting a publication or redrawing the same scene must give the same result in windowed, borderless and fullscreen modes.
3. **Bounded non-presenting main-loop turns**: every path in `ingame_frame_hook` that returns without calling `Present` (`SkipDraw`, `holding_back`, `FrameRateLimit::Unlimited`) must remain interruptibly paced so it cannot busy-spin `CApplication::Run`; the ten-second `drawing:` line reports GUI, native and inline frame rates plus inline and skipped counts. The `concurrency` scenario checks GUI progress and bounds skipped turns in windowed `Unlimited` mode.

## Other recorded addresses

Recorded sites and partially understood addresses; a listing is not a complete function account.

| RVA | Kind | Known role or scope |
| --- | --- | --- |
| `0x94398` | code | Referenced while examining the drawing on a thread of its own while the next day runs; complete role not established |
| `0x9569f` | code | Referenced while examining the drawing on a thread of its own while the next day runs; complete role not established |
| `0x9b210` | function | destroy an MSVC `std::function` (`0x40` bytes, impl pointer at `+0x38`, vtable `+0x20`) |
| `0xa392b` | code | Referenced while examining the crossings a late day reaches (found 2026-11-09); complete role not established |
| `0x1af350` | leaf | `CMessage` move constructor (`0x90` bytes, vtable `0x1c426e0`; moves `+0x10` parameter list and `+0x60` string) |
| `0x1af710` | function | destroy a `CMessage` key-value parameter linked list at `message + 0x10` |
| `0x20f877` | code | Check for a world before clearing the session callback after the command batch |
| `0x21f5f0` | function | Referenced while examining the crossings a late day reaches (found 2026-11-09); complete role not established |
| `0x23ce40` | function | Referenced while examining the day's crossings read again (2026-11-09); complete role not established |
| `0x23e620` | code | Referenced while examining the crossings a late day reaches (found 2026-11-09); complete role not established |
| `0x277570` | function | Referenced while examining the graphics back end, the one way in (read 2026-11-11); complete role not established |
| `0x2c052b` | code | Referenced while examining frames late at speed 5 (measured 2026-11-10); complete role not established |
| `0x2c29ae` | code | Referenced while examining frames late at speed 5 (measured 2026-11-10); complete role not established |
| `0x2d0ae3` | code | Referenced while examining the drawing on a thread of its own while the next day runs; complete role not established |
| `0x2f15a4` | code | Referenced while examining the war overview after the drawing (found 2026-11-11); complete role not established |
| `0x338bd0` | function | Referenced while examining the crossings a late day reaches (found 2026-11-09); complete role not established |
| `0x36a540` | function | Calculate country expenses, reading the economy page when selected and open |
| `0x5c3384` | code | Referenced while examining the crossings a late day reaches (found 2026-11-09); complete role not established |
| `0x6bed3e` | code | Referenced while examining frames late at speed 5 (measured 2026-11-10); complete role not established |
| `0x6e9f68` | code | a floating text's strings destroyed |
| `0x757ad6` | code | Referenced while examining frames late at speed 5 (measured 2026-11-10); complete role not established |
| `0x758c2f` | code | Referenced while examining the crossings a late day reaches (found 2026-11-09); complete role not established |
| `0x75b210` | code | Referenced while examining the drawing on a thread of its own while the next day runs; complete role not established |
| `0x75c0ca` | code | Referenced while examining the drawing on a thread of its own while the next day runs; complete role not established |
| `0x75c5d2` | code | Referenced while examining frames late at speed 5 (measured 2026-11-10); complete role not established |
| `0x75c5f6` | code | Referenced while examining the day's crossings read again (2026-11-09); complete role not established |
| `0x75c5fc` | code | Referenced while examining the crossings a late day reaches (found 2026-11-09); complete role not established |
| `0x769bd0` | code | Referenced while examining the crossings a late day reaches (found 2026-11-09); complete role not established |
| `0x769f24` | code | Referenced while examining frames late at speed 5 (measured 2026-11-10); complete role not established |
| `0x76a1b0` | code | Referenced while examining frames late at speed 5 (measured 2026-11-10); complete role not established |
| `0x77f44d` | code | Referenced while examining the drawing on a thread of its own while the next day runs; complete role not established |
| `0x77f8fd` | code | Referenced while examining the drawing on a thread of its own while the next day runs; complete role not established |
| `0x780836` | code | Referenced while examining the drawing on a thread of its own while the next day runs; complete role not established |
| `0x7b0f25` | code | Referenced while examining frames late at speed 5 (measured 2026-11-10); complete role not established |
| `0x7b2388` | code | Referenced while examining frames late at speed 5 (measured 2026-11-10); complete role not established |
| `0x80e670` | leaf | `CInGameIdler` vtable `+0x228`; checks `[idler + 0x1178]` and `[idler + 0x12d0]` (`CMessageLog*`) and tail-jumps to `0x1241af0` |
| `0x813fba` | code | Return from the normal frame's [session update](../scripts/commands.md#local-command-order-across-days), also referenced at speed 5 (2026-11-10) |
| `0x8143b5` | code | Referenced while examining frames late at speed 5 (measured 2026-11-10); complete role not established |
| `0x8143eb` | code | Referenced while examining frames late at speed 5 (measured 2026-11-10); complete role not established |
| `0x815921` | code | the in-game frame after its drawing |
| `0x815949` | code | the tooltips updated after the drawing |
| `0x816357` | code | war enthusiasm icon set, high |
| `0x81635d` | code | Referenced while examining the war overview after the drawing (found 2026-11-11); complete role not established |
| `0x816383` | code | war enthusiasm icon set, low |
| `0x81639c` | code | war enthusiasm icon set, medium |
| `0x816641` | code | Referenced while examining the war overview after the drawing (found 2026-11-11); complete role not established |
| `0x816ab0` | leaf | Referenced while examining the war overview after the drawing (found 2026-11-11); complete role not established |
| `0x8188f4` | code | the frame's length the 3D map is given |
| `0x81a66d` | code | Referenced while examining frames late at speed 5 (measured 2026-11-10); complete role not established |
| `0x81aa92` | code | Referenced while examining what the map's drawing writes for the next update (watched 2026-11-09); complete role not established |
| `0x81aaa3` | code | Referenced while examining what the whole scenario set found (2026-11-09); complete role not established |
| `0x81aab0` | code | Referenced while examining what the map's drawing writes for the next update (watched 2026-11-09); complete role not established |
| `0x8208a0` | function | Check whether any country page is open |
| `0x821850` | code | Referenced while examining the crossings a late day reaches (found 2026-11-09); complete role not established |
| `0x8218c0` | code | Referenced while examining the crossings a late day reaches (found 2026-11-09); complete role not established |
| `0x8218dc` | code | Referenced while examining the crossings a late day reaches (found 2026-11-09); complete role not established |
| `0x821c64` | code | Referenced while examining the crossings a late day reaches (found 2026-11-09); complete role not established |
| `0x833b82` | code | Referenced while examining frames late at speed 5 (measured 2026-11-10); complete role not established |
| `0x8c1d60` | function | read-only `CMessageHandler` message-settings lookup returning the active `CMessageSettingEntry*` (display flags at `+0x10..+0x14`) |
| `0x8d2e20` | function | copy-construct an MSVC `std::function` (`0x40` bytes, impl pointer at `+0x38`) |
| `0x9406e6` | code | Referenced while examining the drawing on a thread of its own while the next day runs; complete role not established |
| `0x943e4d` | code | Referenced while examining frames late at speed 5 (measured 2026-11-10); complete role not established |
| `0x9f4916` | code | Referenced while examining the crossings a late day reaches (found 2026-11-09); complete role not established |
| `0xa00598` | code | Referenced while examining the crossings a late day reaches (found 2026-11-09); complete role not established |
| `0xa0b1f3` | code | Referenced while examining the drawing on a thread of its own while the next day runs; complete role not established |
| `0xa0e734` | code | Referenced while examining the crossings a late day reaches (found 2026-11-09); complete role not established |
| `0xa0e748` | code | Referenced while examining frames late at speed 5 (measured 2026-11-10); complete role not established |
| `0xa0e755` | code | Referenced while examining frames late at speed 5 (measured 2026-11-10); complete role not established |
| `0xa1994a` | code | Referenced while examining the war overview after the drawing (found 2026-11-11); complete role not established |
| `0xa636f5` | code | Referenced while examining the crossings a late day reaches (found 2026-11-09); complete role not established |
| `0xacfef2` | code | Referenced while examining the drawing on a thread of its own while the next day runs; complete role not established |
| `0xb584f0` | function | Referenced while examining the day's crossings read again (2026-11-09); complete role not established |
| `0xc52e52` | code | Referenced while examining the crossings a late day reaches (found 2026-11-09); complete role not established |
| `0xd3aff6` | code | Referenced while examining the crossings a late day reaches (found 2026-11-09); complete role not established |
| `0xd3b130` | function | a unit's destructor |
| `0xd3b166` | code | Referenced while examining what the whole scenario set found (2026-11-09); complete role not established |
| `0xd3b168` | code | Clears the movement arrow pointer during unit destruction |
| `0xd3b17e` | code | Referenced while examining the crossings a late day reaches (found 2026-11-09); complete role not established |
| `0xdc3453` | code | Referenced while examining the crossings a late day reaches (found 2026-11-09); complete role not established |
| `0xe075b0` | function | Referenced while examining a frame drawn while the ai stage is waited for; complete role not established |
| `0xe0fe50` | function | Referenced while examining a frame drawn while the ai stage is waited for; complete role not established |
| `0xfd7be2` | code | Referenced while examining the drawing on a thread of its own while the next day runs; complete role not established |
| `0xfd7c00` | code | Referenced while examining the drawing on a thread of its own while the next day runs; complete role not established |
| `0x1054a20` | function | Check the panel's root and its slide state before reading its open byte |
| `0x109e9f6` | code | Referenced while examining the drawing thread tried (2026-11-09); complete role not established |
| `0x109eabb` | code | Referenced while examining the drawing thread tried (2026-11-09); complete role not established |
| `0x10a1180` | function | Referenced while examining what the map's drawing writes for the next update (watched 2026-11-09); complete role not established |
| `0x10a521a` | code | Referenced while examining frames late at speed 5 (measured 2026-11-10); complete role not established |
| `0x10a5b55` | code | the map's names due |
| `0x10a5b7f` | code | Referenced while examining frames late at speed 5 (measured 2026-11-10); complete role not established |
| `0x10a5e72` | code | Referenced while examining the game's locks, in one order (found 2026-11-11); complete role not established |
| `0x10a74c0` | function | Referenced while examining a frame drawn while the ai stage is waited for; complete role not established |
| `0x10a7f87` | code | Referenced while examining frames late at speed 5 (measured 2026-11-10); complete role not established |
| `0x10af990` | leaf | the map told of a province's new owner |
| `0x10ba1a0` | function | build `CEventWindow` GUI widgets, event text, and option buttons (called from `0x10b9a50` when `world + 0x7484 != 0`) |
| `0x1240060` | function | construct a `"logtext"` message log row widget (`0x152df80`) |
| `0x1240490` | function | format and insert a `"logtext"` row into the live message log listbox |
| `0x1240e50` | function | read-only country filter predicate for the message log |
| `0x1241af0` | function | add a message to the message log (`0x1240e50` filter, `0x1240490` GUI row insertion, `0x1241ed0` row-cap eviction) |
| `0x1241ed0` | function | evict and delete oldest message log GUI rows when count exceeds 100 |
| `0x1242480` | function | release a `shared_ptr<CMessage>` node evicted from `CMessageLog`'s non-GUI 200-entry history ring (`+0x10..+0x20`, called only by `0x1241af0`) |
| `0x1248900` | function | Referenced while examining frames late at speed 5 (measured 2026-11-10); complete role not established |
| `0x125b470` | function | Referenced while examining the crossings a late day reaches (found 2026-11-09); complete role not established |
| `0x12db1e4` | code | Referenced while examining what the map's drawing writes for the next update (watched 2026-11-09); complete role not established |
| `0x12dd9c2` | code | Referenced while examining the drawing on a thread of its own while the next day runs; complete role not established |
| `0x12ddb75` | code | Loads the live province array for [border owner comparisons](map-drawing-reads.md#province-selection-and-border-colors) |
| `0x12ddba6` | code | Skips the two country bit tests when the owner indices match |
| `0x12de4f6` | code | Referenced while examining the drawing on a thread of its own while the next day runs; complete role not established |
| `0x12e99b9` | code | Referenced while examining what the whole scenario set found (2026-11-09); complete role not established |
| `0x1316660` | function | Referenced while examining the crossings a late day reaches (found 2026-11-09); complete role not established |
| `0x1348370` | leaf | Check whether either province view root is open |
| `0x13f968f` | code | Referenced while examining the game's locks, in one order (found 2026-11-11); complete role not established |
| `0x13f9694` | code | Referenced while examining the game's locks, in one order (found 2026-11-11); complete role not established |
| `0x14159d2` | code | the tooltip's place worked out |
| `0x14164a0` | function | offset the tooltip and keep it wholly on screen |
| `0x14486ea` | code | Tests for a movement arrow to release in the place update |
| `0x14488dd` | code | Clears the movement arrow pointer when rebuilding the unit's place |
| `0x1449da0` | function | Releases the place's vector of 0x14-byte path samples |
| `0x14c267c` | code | Referenced while examining two faults a shown game found (2026-11-10); complete role not established |
| `0x14c2818` | code | Referenced while examining frames late at speed 5 (measured 2026-11-10); complete role not established |
| `0x14c2839` | code | the application switches its idler |
| `0x14c2dd0` | code | the run's loop, the pump's quit |
| `0x14c2e18` | code | the run's loop, the quit |
| `0x14c2e27` | code | Referenced while examining two faults a shown game found (2026-11-10); complete role not established |
| `0x14c723c` | code | Referenced while examining the drawing on a thread of its own while the next day runs; complete role not established |
| `0x14d9000` | code | Referenced while examining the crossings a late day reaches (found 2026-11-09); complete role not established |
| `0x14dbb0b` | code | Referenced while examining the war overview after the drawing (found 2026-11-11); complete role not established |
| `0x14dd4ee` | code | Referenced while examining the drawing on a thread of its own while the next day runs; complete role not established |
| `0x14e4570` | function | Referenced while examining the crossings a late day reaches (found 2026-11-09); complete role not established |
| `0x14e5f93` | code | Referenced while examining the drawing thread tried (2026-11-09); complete role not established |
| `0x14e5fbe` | code | Referenced while examining the drawing thread tried (2026-11-09); complete role not established |
| `0x14e6170` | function | Referenced while examining the crossings a late day reaches (found 2026-11-09); complete role not established |
| `0x14f135b` | code | Referenced while examining frames late at speed 5 (measured 2026-11-10); complete role not established |
| `0x14fd930` | function | Referenced while examining frames late at speed 5 (measured 2026-11-10); complete role not established |
| `0x1500000` | code | Referenced while examining the crossings a late day reaches (found 2026-11-09); complete role not established |
| `0x153dbd0` | function | Set skeletal visibility from the enabled and in-view bits of a mesh |
| `0x153dd00` | function | Referenced while examining the day's crossings read again (2026-11-09); complete role not established |
| `0x153e260` | function | Initializes a mesh instance and registers its skeletal animation when present |
| `0x153e560` | function | a mesh object's destructor |
| `0x1540000` | code | Referenced while examining the crossings a late day reaches (found 2026-11-09); complete role not established |
| `0x1540f20` | code | Referenced while examining the drawing thread tried (2026-11-09); complete role not established |
| `0x154f697` | code | Referenced while examining the war overview after the drawing (found 2026-11-11); complete role not established |
| `0x15509fb` | code | Referenced while examining an event's window, met half made (found 2026-11-12); complete role not established |
| `0x1550c33` | code | Referenced while examining an event's window, met half made (found 2026-11-12); complete role not established |
| `0x156b5c0` | function | Referenced while examining the war overview after the drawing (found 2026-11-11); complete role not established |
| `0x156b873` | code | Referenced while examining the war overview after the drawing (found 2026-11-11); complete role not established |
| `0x158675a` | code | Referenced while examining the war overview after the drawing (found 2026-11-11); complete role not established |
| `0x15978d4` | code | Referenced while examining the war overview after the drawing (found 2026-11-11); complete role not established |
| `0x1597909` | code | Referenced while examining the war overview after the drawing (found 2026-11-11); complete role not established |
| `0x1597977` | code | Referenced while examining a text drawn into its texture in a day (found 2026-11-11); complete role not established |
| `0x1597991` | code | Referenced while examining a text drawn into its texture in a day (found 2026-11-11); complete role not established |
| `0x1597998` | code | Referenced while examining a text drawn into its texture in a day (found 2026-11-11); complete role not established |
| `0x15979c5` | code | Referenced while examining a text drawn into its texture in a day (found 2026-11-11); complete role not established |
| `0x1597ca6` | code | Referenced while examining an event's window, met half made (found 2026-11-12); complete role not established |
| `0x1597cf7` | code | Referenced while examining an event's window, met half made (found 2026-11-12); complete role not established |
| `0x159840f` | code | Referenced while examining an event's window, met half made (found 2026-11-12); complete role not established |
| `0x1598453` | code | Referenced while examining an event's window, met half made (found 2026-11-12); complete role not established |
| `0x159b113` | code | Referenced while examining the drawing on a thread of its own while the next day runs; complete role not established |
| `0x15ae089` | code | Referenced while examining an event's window, met half made (found 2026-11-12); complete role not established |
| `0x15ba25d` | code | Referenced while examining the war overview after the drawing (found 2026-11-11); complete role not established |
| `0x15ba630` | leaf | Referenced while examining the war overview after the drawing (found 2026-11-11); complete role not established |
| `0x15bd4ac` | code | Referenced while examining the war overview after the drawing (found 2026-11-11); complete role not established |
| `0x15bd91b` | code | Referenced while examining the war overview after the drawing (found 2026-11-11); complete role not established |
| `0x15e4f00` | function | Read elapsed seconds on a performance counter timer, also used by the [edit box caret](text-input.md#2-the-edit-box) |
| `0x15f41b9` | code | Referenced while examining the drawing on a thread of its own while the next day runs; complete role not established |
| `0x1640000` | code | Referenced while examining the crossings a late day reaches (found 2026-11-09); complete role not established |
| `0x169bd80` | function | `CAnimationManager::Update(mgr, dt_f64)`; advances `[mgr + 0x18]` and dispatches `0x169bf90` across all skeletal animation instances |
| `0x169c0c5` | code | Record manager time and skip an unchanged or hidden pose |
| `0x169e000` | code | Referenced while examining the crossings a late day reaches (found 2026-11-09); complete role not established |
| `0x169e034` | code | Referenced while examining frames late at speed 5 (measured 2026-11-10); complete role not established |
| `0x169e05f` | code | Referenced while examining frames late at speed 5 (measured 2026-11-10); complete role not established |
| `0x169e6d0` | function | `CAnimationManager::DestroyInstance(inst)`; erases and deletes a skeletal `AnimInstance` from its manager |
| `0x169e92f` | code | Record manager time and compute the current pose when visible |
| `0x16a32d0` | function | look up a sound effect by FNV hash in `pdx_audio.cpp` (pure audio subsystem; touches no graphics or GUI state) |
| `0x16a381d` | code | Referenced while examining the crossings a late day reaches (found 2026-11-09); complete role not established |
| `0x16a64e0` | function | `CPdxAudioVoice` base constructor called by `0x16a7d00` (pure audio subsystem; touches no graphics or GUI state) |
| `0x16a7d00` | function | `CPdxAudioSDL::PlaySound`; allocates a voice slot, loads WAV via `0x16a9e10`, applies stereo pan via `0x16a7f00`, and publishes under audio mutex + `SDL_LockAudioDevice` (pure audio subsystem; touches no graphics or GUI state) |
| `0x16a7f00` | function | `CPdxAudioSDL` stereo pan PCM scaling called by `0x16a7d00` (pure audio subsystem; touches no graphics or GUI state) |
| `0x16a9e10` | function | load and convert a WAV sound buffer in `pdx_audiosound_sdl.cpp` (`SDL_LoadWAV_RW` / `SDL_ConvertAudio`, called by `0x16a7d00`; pure audio subsystem) |
| `0x16bbe5f` | code | Referenced while examining frames late at speed 5 (measured 2026-11-10); complete role not established |
| `0x16c2810` | function | Referenced while examining the game's locks, in one order (found 2026-11-11); complete role not established |
| `0x16c48b0` | function | Referenced while examining the game's locks, in one order (found 2026-11-11); complete role not established |
| `0x16d4e2f` | code | a scene forgets the renderer's vertex declaration |
| `0x16d4fcf` | code | Referenced while examining what the whole scenario set found (2026-11-09); complete role not established |
| `0x16d50e0` | function | a function of the graphics back end's table |
| `0x16d5430` | function | Referenced while examining the drawing on a thread of its own while the next day runs; complete role not established |
| `0x16d66be` | code | Referenced while examining the drawing on a thread of its own while the next day runs; complete role not established |
| `0x16d7aa0` | function | texture creation |
| `0x16d7e70` | function | a function of the graphics back end's table |
| `0x16d8120` | function | Referenced while examining the drawing on a thread of its own while the next day runs; complete role not established |
| `0x16d8d20` | leaf | a function of the graphics back end's table |
| `0x16d9750` | function | a function of the graphics back end's table |
| `0x16da460` | function | a function of the graphics back end's table |
| `0x16f7a20` | function | Referenced while examining the crossings a late day reaches (found 2026-11-09); complete role not established |
| `0x16fb000` | code | Referenced while examining the crossings a late day reaches (found 2026-11-09); complete role not established |
| `0x17114e2` | code | Referenced while examining the crossings a late day reaches (found 2026-11-09); complete role not established |
| `0x1712e9c` | code | Referenced while examining frames late at speed 5 (measured 2026-11-10); complete role not established |
| `0x1746aa9` | code | Referenced while examining the war overview after the drawing (found 2026-11-11); complete role not established |
| `0x17a2e60` | function | Referenced while examining the graphics back end, the one way in (read 2026-11-11); complete role not established |
| `0x17a58a0` | function | Referenced while examining the graphics back end, the one way in (read 2026-11-11); complete role not established |
| `0x1b66538` | data | the game takes a slim lock |
| `0x1fd1310` | data | Referenced while examining a text drawn into its texture in a day (found 2026-11-11); complete role not established |
| `0x1fd1338` | data | Referenced while examining what the whole scenario set found (2026-11-09); complete role not established |
| `0x233fc30` | data | dword flag enabling message-handler logging to `game.log` inside `0x8c07b0` |

## GUI frame services in ordered single-player sessions

At `0x814df5` the idler checks the graphics reset flag at `+0x531`. The controller refreshes through slots `+0x48` and `+0x20`. At `0x814e2b` the idler copies its lock byte at `+0x1606` to the camera at `+0x758`. The [GUI frame](../../../core/render/src/drawing/schedule/native.rs) also supplies elapsed seconds at idler offsets `+0x310` and `+0x1658`.

The application steps voices (`0x16a3190`), auxiliary audio (`0x16a5e30`), emitters (`0x16aacf0`) and music (`0x14c5ae1`) before updating GUI widgets (`0x14c5b2e` to `0x14e9fa0`). Active widgets at manager offset `+0x170` can release embedded nodes. The [GUI update](../../../core/render/src/drawing/staged.rs) also checks the registry at `+0x110` for a size change before reusing scene lists.

[Audio](../../../core/render/src/drawing/audio.rs) resolves names through `0x16a32d0`. The asset has a 64-byte name at `+0x10`. Simulation forwards names and playback parameters for `0x16a7d00`, `0x16a3790` and `0x5c3270`. The GUI resolves the active voice condition (`0x5c3070`) at playback. Weighted selection (`0x149eb40`) normally evaluates country triggers through slot `+0x30`. Simulation publishes those factors by viewer and date bucket. The GUI owns the seed at player offset `+0x60`, the enabled flags at database offset `+0x80` and the play counts at chance offset `+0x68`.

### Outliner row ordering and cross-viewer retention

In `0x128cd30`, land and naval units on `[country + 0xd18]` are first inserted by `0x1290ce0` into two pointer sets ordered by descending `CUnit*` address (`0x128d18a`..`0x128d1da`), then appended to the category list via `0x128c690` and merge-sorted by `0x1298fc0` / `0x1299820`. Army entries (`vtable 0x1d72168`, update `0x12b30c0`, sort getter `0x12b3ba0`) compare `[entry + 0x90]` (`strength / 1000.0f`) in descending order; navy entries (`vtable 0x1d72020`, update `0x12b5870`, sort getter `0x12b5f20`) compare `(float)[entry + 0x178]` (ship count) in descending order. Because `0x1299820` takes the right run first on equal values, equal-strength units finish in ascending `CUnit*` address order within a process.

Estate rows (`case 0x17` at `0x128fac4`, `vtable 0x1d70db8`, update `0x12ba610`, sort getter `0x9a520` returning `entry + 0x140`) match existing bucket entries by `[estate_def + 0x30]` (`0x128faf1`, `0x128dfae`) and update localized names in place without re-sorting when no estate is added or removed, including across direct country switches; switching to an observer with no country in view empties the bucket and deletes the entries, so the next country populates and sorts fresh estate rows.
