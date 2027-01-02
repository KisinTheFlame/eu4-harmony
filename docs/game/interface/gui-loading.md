# GUI definitions and window factories

## The GUI loading path (verified)

1. **Startup entry**: entry point `0x1a337c8` → `0x1a33654` → `0x1a78630` → `0x8757e0`. After that it splits two ways on a setting (`puVar17[0xb]`):
   - call `0x2003d0` directly on the main thread;
   - or start a **LoadingThread** thread through `0x17320a0(0x874010, "LoadingThread", app)`, which calls `0x200810`.

   Both paths end up in `0x202850` (application initialization in `eu4application.cpp`).
2. **`0x202850` loads the GUI definitions**:
   - It loads the `.gfx` files first, then shows `LOADING_GUI_DEF`.
   - It creates the GUI manager at `app+0x358` (0x550 bytes, EU4 subclass constructor `0x10b3bd0`, base class constructor `0x14e8640`). **The base class constructor writes the singleton to the global `0x23494f0`**.
   - It lists every `.gui` in the interface directory with the VFS enumeration `0x170ffe0(dir, &vec, ".gui", 0)` (the directory string is built at run time; inferred to be `interface`).
   - Each file in turn:
     - `0x170dd70(&lexFile, path)` opens the file;
     - `0x1709570(&lexer, &lexFile, "UNNAMED_SESSION", 0)` builds the lexer;
     - `mgr->vtbl[+0x18](mgr, &lexer)` reads it in (the generic persistence read `0x17068b0`);
     - after reading, it logs `Loaded GUI Definition File: `.
3. **The CLexer file constructor `0x170cd10`** (`clausewitz/pdx_core/lexer.cpp`, 109 direct call sites in all; all of the game's script text is read through it):
   - `0x1718300(path, 0, 0x20000)` opens the file. It is the only direct caller of `PHYSFS_openRead`; after that call it calls `PHYSFS_setBuffer(f, 0x20000)`, and it returns a newly allocated `{PHYSFS_File*, bool}` (0x10 bytes). The open happens inside the global spin lock `*0x242b9c0`.
   - `vec = new std::vector<char>` (0x18 bytes).
   - `len = PHYSFS_fileLength(f)` (call site `0x170d079`), then `0x416ef0(vec, len)` resizes the vector.
   - `PHYSFS_read(f, vec.data, 1, (u32)len)` (call site `0x170d0b3`), **without checking the return value**.
   - `0x171ebc0(stream, 0, 0, vec, 1, 0, 0, 1)` (call site `0x170d0ee`) wraps the vector in a 0x58-byte memory stream (vtable `0x1dc0358`, vector pointer at `+0x38`), and the path string is moved into `stream+0x18`.
   - `PHYSFS_close` (`0x170d15e`).
   - If the open fails, it logs `CLexer failed to load file `.

   **From then on, lexing reads only memory and never touches the file again.**
4. **The guitypes block**:
   - The manager's token handler is `vtbl[+0x20] = 0x14ea9f0`. On token `0x7e` (`guitypes`) it calls `0x14ece90(lexer, mgr+0xC8, mgr+0x10)`.
   - The token numbers come from the static keyword table: `guitypes`=0x7e, `guiButtonType`=0x7f, `windowType`=0x9b, `positionType`=0xb2.
   - For each element, `0x14ece90`:
     - calls the factory `(mgr+0x10)->vtbl[+0x10]` to create a **prototype object**. EU4 installs table `0x1d580f0` here. Its `0x10b3fe0` handles `guiButtonType` (0x3f0 bytes, constructor `0x15b17e0`, then vtable `0x1d589b0`), `iconType` and `eu3dialogtype`. It delegates other tokens to `0x14eac80`, including `windowType` (0x508 bytes, constructor `0x155b8e0`).
     - the prototype reads itself in with `vtbl[+0x18]`, and its name comes from `vtbl[+0x40]`;
     - on a duplicate name: if the override flag `mgr+0x228` is 0, it reports `Already Defined. Key: …` and discards the new one, so the one loaded first wins; otherwise it deletes the old prototype.
     - finally, the prototypes are inserted into the type library in a batch, and `+0x20` is called to tidy it.
5. **The type library `mgr+0xC8`** (vtable `0x1d8dc00`): a case-insensitive ternary search tree.
   - `+0x08` looks up by `std::string*`: `0x14ec630`, which passes on to `+0x10`, lookup by `const char*`, `0x6e4880`; it returns the prototype pointer or 0;
   - `+0x30` inserts: `0x14ec950`;
   - `+0x20` tidies: `0x14ec750`.
6. **Instantiation**: the manager's `vtbl[+0x48] = 0x14e9030` is CreateWindow(name) (`clausewitzlib/graphics/gui.cpp`).
   - It first looks the prototype up in the type library; if it is not there, it reports `Failed to create window "%s"` and returns 0.
   - If it is there, it calls `0x155c260(proto, *(mgr+0xC0), mgr, …)`: this allocates 0xa80 bytes, constructs with `0x1543f80`, and clones the child elements one by one from the prototype's child element table.
   - Finally it calls `mgr->vtbl[+0x98]` (`0x14eb360`) to register the window.

   The army panel's root window is created this way: in `0x144fb00`, `panel+0x38 = mgr->vtbl[+0x48](mgr, "single_unitpanel")`, where `mgr = *(*(panel+0x48)+0x58)`.
7. **Hot reload**:
   - The console command `reload <file>`: `0x14e16e0` → `0x14e1140` → `0x14eb7d0(*0x23494f0, path)`, which builds a new CLexer and calls the manager's `vtbl[+0x18]` to read it in.
   - The panel constructor `0x144def0` calls `0x14e1f60(panel+0x10, proto+0x30)` → `0x14e0d90`, which registers the panel in the global table `*0x242bf58`. Inferred: this table is keyed by the prototype's source file and is used to tell panels to rebuild after a reload (matching the known `0x1450580`).


## Which names create windows

Reading a new top-level `windowType` makes its name available for lookup.
The `guitypes` reader above stops at registration of the definitions.
The caller of the [window factory](window-construction.md) determines when
to create an instance and what it does. In 1.37.5 [hints](#hints),
[tutorial pages](#tutorial-pages-and-extra-windows) and the [DLC browser](#dlc-browser)
can supply that caller with a root name from data. Each has its own
rules for opening it.

An ordinary nested `windowType` already has a caller. The enclosing
window's constructor looks up the child definition, calls `0x155c260`
at `0x1545ffd`, registers the child's GUI part at `0x1546025` and stores
the name and pointer in the enclosing window's subwindow table. The
child participates in [recursive show and hide](window-visibility.md).
Game code can then change individual children by name.

For example, `interface/ages_view.gui` defines one child per age under
`ages_view`. After showing the root, `0xdeb070` walks the pointer vector
at `+0x10..+0x18` of the [ages database](../provinces/institutions-ages-monuments.md)
returned by `0x8db70`. At `0xdeb776` it passes each age's key at `+0x10`
to root slot `+0x180` with warnings enabled. It immediately uses the
result, so each key needs a matching child. It compares the age pointer
with `world+0x2420`, shows the matching child and hides the rest. Only
then does it bind [scripted buttons](../scripts/scripted-gui.md). Refresh
repeats the setup at `0xdeba04` when the current age differs from the
pointer saved at panel `+0x48`.

### Button actions

The ordinary `guiButtonType` reader `0x15b0930` stores `shortcut` and
`extra_shortcut` at definition `+0x220` and `+0x240`. Construction
(`0x15ac670`) parses them into key records at button `+0x104` and
`+0x114`. A match uses the [button's click listeners](window-activation.md).
The button and ordinary window readers delegate unknown keys to
`0x15a4310`. Neither these readers nor that fallback accepts an inline
`action`, `trigger`, `effect` or `open_window`. Unhandled keys reach
`0x1709dd0` (Unexpected token). The separate `scripted` flag leads to
[host-specific binding](../scripts/scripted-gui.md).

Some engine keywords survive in the parser. `luaClick` stores a string
at definition `+0x200`. `callback_type` and `callback_argument` fill
`+0x260` and `+0x280`. `web_link`, used in `interface/ingame_accountbadge.gui`,
sets the type to `web_link` and stores the argument. The base button
factory `0x15af5f0` has a callback variant whose method `0x15af2a0`
passes those two strings to a non-null function at `[0x2349670]`.
The ordinary EU4 button uses [a different factory](message-button-drawing.md)
(`0x10b59c0`) and its corresponding slot `+0x330` is `0x15ae6c0`.
No direct writer of that function pointer or execution of the
`luaClick` string was found on the examined paths. Parsing these
fields alone does not establish a callable script interface.

### DLC browser

In `dlc_metadata/dlc_info/00_dlc_info.txt` the expansion category uses
`gui = expansion_landing_page`, while content packs, unit packs and music
use `minor_landing_page`. Both are defined in `interface/dlc_browser.gui`.
`0x5b9d70` reads the item's `category` at `+0xd0` and `0x5b9ca0` reads
the category's `gui` at `+0x50`. The browser `0x10864d0` resolves the
category through `0x5baa60` and passes that name to slot `+0x48` of
the object at browser `+0x50`. The page constructor `0x1084fd0` binds
`back_button`, `view_in_store_button` and `close_button`. The browser
replaces its one page at `+0x58` and retires the previous window.

### Hints

The hint manager can open a data-selected root during ordinary play.
For example, `hint_personalunion` in `hints/hints.txt` gives a trigger,
a window name (`hints_test`) and links to three other hints. All 164
uncommented `window` assignments in the shipped file use that template.
The manager builds separate instances even when names repeat.

- **Read.** `0x208620` opens `hints/hints.txt` and calls `0x1155f90` at
  `0x20f598` on the [hint manager](window-visibility.md) at `[0x2340088]`.
  For each key the reader constructs an entry with `0x1153ca0`.
  Its `0x1154250` reads `window` into entry `+0x18` and accepts `title`,
  `text`, `button`, `trigger` and `anchor`. It reads `close_on` into a
  temporary string and discards it. The commented `effect` examples
  have no case in this reader. A read error or empty
  window name breaks the loop. The manager keeps entries in a vector
  at `+0x30`, indexes them by hint key at `+0x48` and adds those with
  triggers to a list starting at `+0x88`.
- **Build.** During interface construction `0x81d7ed` calls manager slot
  `+0x10` (`0x1156500`). It builds the shared `hints_minimized` and
  calls `0x1157760`. For each entry `0x1154790` retires any previous
  window and passes the entry's `window` string to GUI manager slot
  `+0x48` at `0x11547f4`. It stores the root at entry `+0x10` and uses
  its GUI part immediately. A valid definition is required. The
  builder looks up `Title`, `Text_0` and following text boxes,
  `button_0` and following buttons, and controls such as `button_close`,
  `hint_minimise`, `disable_hints`, `disable_this` and `hint_questionmark`.
  A rebuild asks `0x1154500` to show a replacement whose predecessor was open.
- **Automatic display.** The map manager calls `0x1155620` at `0x814b45`.
  It needs a valid country tag and suppresses hints in tutorial mode.
  When no hint was open it scans the trigger list. It tests each
  entry's conditions (array `+0x370`, count `+0x37c`, call at
  `0x11559fb`) with the player's country, or the country in view in
  observe mode when one is set. The first entry passing all conditions
  with `+0x81` clear reaches the selection path. Display requires manager
  `+0x29` clear (hints enabled), `world+0x7484` set and a matching entry.
  It calls `0x1154500` at `0x1155ced` and hides other hints. The path
  at `0x1155d63` removes or marks the candidate even when the display
  gates failed. A true condition alone therefore does not guarantee
  display or repeated activation.
- **Navigation.** A `button` value names another hint. `0x1155370`
  maps the clicked button to that key and `0x1155410` resolves it to
  an entry for `0x1155480`. A GUI element can also specify `hint_tag`,
  as `trade_efficiency_icon` does for `hint_tradeeff` in
  `interface/countrytradeview.gui`. In hint selection mode `0x1157490`
  installs the manager's receiver at `+0xe8` of eligible elements
  collected by `0x1157760`. The receiver `0x1157070` reads the definition's
  tag at `+0x80`, prefers a nonempty instance string at `+0x68`, looks
  up the hint and calls `0x1155480` on a match. Both routes select a
  prepared entry without the automatic trigger loop. They retain the
  settings and world checks. `0x1154500` requires a live root, hints
  enabled and tutorial mode off.

### Tutorial pages and extra windows

The main menu's tutorial selector (`0x1410110`) constructs a tutorial
manager with `0x140c0b0` and an initial chapter index of `-1`. It prepares
the windows before the player starts a tutorial. The play button sets
`world+0x7483` and the chapter at `+0x7478` in `0x1410e20`. In the map
manager frame the direct call at `0x813f63` requires that flag and an
empty `idler+0x1440`. It calls `0x82adc0` to construct the in-game
manager and select a chapter through `0x140d000`.

1. `0x140c2a0` enumerates `tutorial/*.txt`. The chapter reader
   `0x140afc0` accepts a default `window` at chapter `+0x70`. The page
   reader `0x1409750` delegates `window` to `0x14067d0`, which stores the
   name at page `+0x18`. An `extra_window` has the same base reader and
   its own name. For example, `tutorial/chapter9.txt` uses `hints_window`
   by default and `dummy-ul` with an arrow sprite for an extra window.
   Both are top-level definitions.
2. `0x140ada0` fills missing names from the chapter default. It builds
   each extra window and page only if it has content (`sprite`, `object`
   or `text` at `+0x78`) or an `option` at `+0x90`. A name and title
   alone do not suffice. `0x1407220` calls GUI manager slot `+0x48` with
   the name at `0x1407251`, stores the root at `+0x10`, populates it,
   sizes it and hides it at `0x1407412`. This path assumes creation
   succeeded. `0x1407dd0` reads an option and `0x14078c0` either finds
   its existing button by `name` or uses its `button` template to create
   `button_<index>`. The recognized `action` values bind native
   listeners for `close`, `continue`, `skip` and `minimize`.
3. `0x140bdf0` selects a page by index, hides the previous page, runs
   the entry effect through `0x140a7c0` and calls page slot `+0x40`
   (`0x1408420`). It shows the prepared page root and dispatches show
   to extra windows (`0x1406e90`). The map manager updates the selected
   tutorial through `0x140cdc0` at `0x8156b1`.

The tutorial page clauses `open_window` and `close_window` have a different
argument. The page's effect reader `0x1403af0` and trigger reader
`0x1405380` pass both through `0x1401ad0`, which compares 20 fixed names
such as `courtview` and `macrobuild_units`, plus `all`. It logs an invalid
argument and returns zero on a miss. Only integer IDs survive. The
effect `0x1404310` requests a close or open through `0x80e690`. The
trigger `0x14058c0` tests state through `0x80f640`.

In the [ordinary script readers](../scripts/runtime.md) both token IDs
fall through the [built-in effect dispatch](../scripts/content-windows.md#ordinary-effects-and-window-names)
(`0x5dec50`) and return no built-in trigger from `0xb8ba90`. Neither appears among the 339
[command type tokens](../scripts/commands.md). A mod can still define
a scripted name. These checks found no general command or effect
that creates a window by an arbitrary definition name.

## Mechanism 2: merging definitions after parsing — feasible but fragile

All the structures it needs have been found (verified):

- A `windowType` prototype (0x508 bytes, vtable `0x1d94478`) has its own child element library at `+0xE8`, built the same way as the manager's type library.
- The prototype's token handler `vtbl[+0x20] = 0x155cb60(proto, lexer, tokenId)` creates a child prototype when it meets a child element token, then calls `0x155e3d0(proto, child, lexer, addToOrder)`: the child prototype reads itself in and is inserted into the child element library at `+0xE8`, and its name is added to the ordered name list at `+0x498`. Each type also has a name list of its own; for buttons, for example, it is at `+0x180`.

There are two ways to do it:

- after the guitypes of `unitpanel_main.gui` have been read, wrap our text in a lexer with the game's memory stream `0x171ebc0` and lexer `0x1709570`, and call `proto->vtbl[+0x20]` for each element;
- or move the child prototypes of a "placeholder window" that the mod ships into `single_unitpanel`.

Problems:

- it depends on the object layouts of the lexer and the memory stream (each token buffer is 0x200 bytes, the token number is at `lexer+0x30`, and so on), on the game's allocator, and on several name lists;
- prototypes are deleted and rebuilt on reload (when the override flag is on), so the change has to be applied again after every load or reload;
- it must be done before the panel is instantiated.

Its effect is the same as mechanism 1's, only with a much larger ABI surface. **Not recommended**; consider it only if the file-level hooks cannot be used for some reason.

## Mechanism 3: instantiating at run time — the factories exist, attaching is hard

Factories verified to exist, all on the GUI manager, whose singleton is `*0x23494f0`:

| vtable slot | Function | What it does |
|---|---|---|
| `+0x40` | `0x14e8fb0` | Clones any type by name: calls the prototype's `vtbl[+0x70]`, then registers the result |
| `+0x48` | `0x14e9030` | CreateWindow |
| `+0x58` | `0x14e9160` | Creates a `containerWindowType` (0x264) |
| `+0x60` | `0x14e93b0` | Creates a `gridBoxType` (0x275) |

A mod with an extension only has to ship a new `.gui` file defining a window with a unique name, and these factories can create it by name.

The hard part is "attaching it under the live panel":

- a live window (0xa80 bytes, constructor `0x1543f80`) keeps its child elements in internal vectors split by type (for example, pointers at `+0x738` and names at `+0x750`), which the constructor fills inline;
- a child element also needs its parent set through `child->vtbl[+0xe8]`, and then registering through the manager's `vtbl[+0x98]`;
- no separate AddChild function was found. `0x1546e70`, which the constructor calls after building each child element, is only the out-of-bounds check for `fixedwindow` (`Illegal object boundaries…`).

So attaching means writing the live window's internal vectors directly, and taking on unknown risks in rendering, input traversal and ownership at destruction. **Not recommended for injecting child elements.**

A variant: CreateWindow can create a top-level floating window of the framework's own, positioned every frame to follow the army panel, and destroyed the way the panel's destructor does it (`0x6ecc80(mgr, root)`, then `root->vtbl[+0x130]`; see [interface-bindings.md](interface-bindings.md)). This suits a separate small window "stuck beside the panel"; it is not real injection.


## Other recorded addresses

Recorded sites and partially understood addresses; a listing is not a complete function account.

| RVA | Kind | Known role or scope |
| --- | --- | --- |
| `0x19f66c0` | function | Referenced while examining hooking option a (recommended): hook the physfs exports; complete role not established |
| `0x19f6e40` | function | Referenced while examining hooking option a (recommended): hook the physfs exports; complete role not established |
| `0x19f7cb0` | function | Referenced while examining hooking option a (recommended): hook the physfs exports; complete role not established |
| `0x19f8160` | code | Referenced while examining hooking option a (recommended): hook the physfs exports; complete role not established |
| `0x19f8310` | function | Referenced while examining hooking option a (recommended): hook the physfs exports; complete role not established |
| `0x19f8c20` | function | Referenced while examining hooking option a (recommended): hook the physfs exports; complete role not established |
