# World data read by the GUI

The top bar can visit every country to display one rank. A province window
can depend on other provinces, a sea zone and its fleets. Even drawing text
can resolve a country. The examples below follow the native paths in EU4
1.37.5. Loop bounds describe one execution of the indicated code. They do
not give the number of calls per frame or the cost of a refresh.

## Top bar and score rank

The [in-game frame](frame-lifecycle.md) loads the [top bar](window-construction.md)
from `idler+0x12d8` at `0x815745` and calls `0x1435530` at `0x81574c`.
With a root at `+0x658`, it resolves the viewer and passes the country
pointer to `0x14321d0` at `0x14355be`. Here and in several pages the viewer
is the player at `world+0x1e60`, or the country in view at `+0x1e68` when
`+0x1e66` is 7 and `+0x1e6f` is set. The world comes from `[0x233fe78]`.
The signed tag index selects a country in the [country manager's array](../countries/countries.md)
at `[manager+0x118]`, where the manager comes from `[0x233d8d0]`.

- At `0x143220c` the date at `world+0x1dd0` is compared with `topbar+0x690`.
  Equality skips the date text and resumes at `0x1432315` with the speed.
  Both paths continue to `text_score` and the rank calculation.
- Rank starts at one. The loop at `0x1432810` through `0x143299b` reads
  every pointer in the manager array up to the count from `+0x100`
  (`0x14327db`). This is the [full tag count after construction](../program/world-storage.md#countries-and-provinces).
  Each country's tag at `+0x20` is checked against the viewer, validity,
  kind 7 and the three special indices. The tag indexes the array again.
  A country without provinces (`+0x1344`) can still count if it has a score.
- The score is the sum of the signed 32-bit entries at country
  `+0xbe8..+0xbf0` plus either `+0xbdc` or the sum at `+0xc00..+0xc08`
  when `[world+0x2150]+0x70` is nonzero. The loop sums the candidate's and
  the viewer's entries and increments rank only for a strictly higher
  score (`0x1432987` through `0x143298c`). After the walk, `0x2c6430`
  computes the viewer's score again. Only a positive score gets a
  formatted rank for `text_score_rank` (`0x1432b6c`).

This walk needs neither an open ledger nor a tooltip. The same top bar
update can ask for [liberty desire](../countries/subjects.md) with the
viewer's modifiers from `0x93d750(country+0x28c0)` and a null explanation
(`topbar_liberty_value`, call to `0x3ca1a0` at `0x1433045`).

## Country pages

**Economy.** [Opening the page](../countries/power-spending.md#the-economy)
at `0xeb3d00` seeds costs and calls slots `+0x48` and `+0x50` before showing
the window. The former (`0xeb7cb0`) builds missing lists. The latter
(`0xeb4280`) prices the current slider settings and compares the following
inputs with the page's previous values at `0xeb4715` through `0xeb479d`.

| Input | Country | Page |
|---|---|---|
| Loan count | `+0xdf8` | `+0x5ec` |
| Treasury | `+0xbb0` | `+0x5f0` |
| War taxes | `+0xd08` | inverse at `+0x5f4` |
| Inflation | `+0xbd4` | `+0x5d8` |
| May declare bankruptcy | `0x33b600(country, null)` | `+0x5f5` |

Scripted controls run at `0xeb4752` before the first comparison. A loan
count or treasury change branches to the loan display. A difference in
any of the last three tests can call `+0x48` again at `0xeb47a9`.
The top bar's `icon_gold` path calls `0x36a4a0` at `0x1435c3d`. Its
[expense calculation](../day/simulation-interface.md#which-callers-use-the-economy-page)
can read four stored amounts from the economy page.

**Government.** The page's tag at `+0x6d8` and the viewer can differ.
The [culture row update](government-cultures.md) resolves the viewer again.
Both new and existing ordinary rows can reach `0xf2eb7a`, which calls
`0x2fcfa0` for one culture. It walks the viewer's owned province IDs
(`+0x1338`, count `+0x1344`) and uses state membership, culture and
development including tribal bonuses. This is one walk per such call.

There is also a separate walk in `0xf35910`. From `0xf368de` it reads
the capital's byte at `+0x958`, then walks the country's owned IDs.
When mask `0x20` is set on both the capital and the candidate, it
searches the candidate's core tags (`+0x490..+0x498`). An owned province
without the country's core increments the count. A changed count goes to
page `+0x520` at `0xf369e6` and leads to the static modifiers database.
The page reconciles its tag later, at `0xf37281`.

**Diplomacy.** Both the [opinion list](diplomatic-opinions.md) update and
the search edit can reach `0xefc090`. The loop at `0xefc209` takes the
active country pointers from `world+0x1d08` (count `+0x1d14`). For each
candidate it can search all owned provinces for the first one discovered
by the viewer, even with a narrow text query. Name matching follows at
`0xefc38f`. Further filters can consult the selected country's neighbor
bits, hostility records, relations or the world's players. The separate
relation list refresh clears country `+0x2884` and page `+0xde8` at
`0xf01e09`. Hovering over an opinion column can [post a cache correction](../diplomacy/diplomacy.md)
through `0xef4560` and `0x383860`.

## Province and unit windows

The [province view](../provinces/province-view.md) update `0x13468d0`
checks its province pointer at `view+0x958`. Two controls show how far
a query starting there can reach.

- **Make state.** `0x1349f40` calls `0x3f34f0` at `0x134a01e` with the
  viewer, the province and a null explanation. After preliminary tests
  the check takes the area at `[province+0x28]+0x40`, walks its province
  IDs (`+0x88..+0x90`) and indexes `[world+0x1ca8]` with stride `0x2e10`
  at `0x3f3894`. It tests settlement fields, owner and core tags. The
  [scripted rule](../countries/power-spending.md) pointer at `0x2458e68`
  can be filled on this path. On a miss, `0x3f3a7c` stores the
  `can_make_state` entry from `[0x242bdd8]+0x128`, constructing the rule
  database if necessary. A non-null entry goes to `0xacccf0` at
  `0x3f3a93`. The shipped `common/scripted_functions/00_scripted_functions.txt`
  leaves this rule empty.
- **Strait indicator.** At `0x1346e5a` the view passes its province to
  `0x134a450`. With the indicator's `+0xc5` set, it walks the connections
  at province `+0x1a0` (next at `+0x10`) and calls `0x96f650` with the
  viewer's tag for each at `0x134a4e2`. The [blockade query](../provinces/provinces.md#straits)
  checks controllers and can resolve a sea zone directly through the map.
  At `0x96f69d` it loads `[0x233fed8]` and passes the map and the ID at
  connection `+8` to `0x9aa80`. For an in-range ID the lookup uses
  `[map+0x6f0] + ID * 0x2e10`, bypassing the world's province pointers.
  From the sea zone's unit list at `+0x350` (`0x96f6ac`) it checks fleets,
  their owners, hostility and retreat. The final test at `0x96f793`
  through `0x96f7a1` only checks for a positive ship count from the
  vector bounds at fleet `+0x30..+0x38`. It reads no ship object.
  The query stops at the first blocking fleet. The indicator still counts the other
  connections to distinguish none, some and all blockaded.

The [single unit panel](interface-bindings.md) takes its unit directly
from `panel+0x40`. The frame can reach `0x14741c0` at `0x814d69`. For
a panel at `+0x18` with its root at `panel+0x38` visible, `0x1474209`
calls `0x1450660`. It compares the size of the unit's subunit vector
(`+0x30..+0x38`) with the list row count at `0x14506fc`. The army branch
walks the vector twice at `0x1452471` and `0x14524a4`, summing strength
(`+0x28`) separately for type categories 0 and 1 (`[subunit+0x20]+0x10`).
The fleet control `detach_obsolete_ships` resolves the unit owner
(`+0xd0`) through the country manager at `0x1451e72` before `0x3458a0`.
The [morale tooltip](../military/units.md) separately asks for the maximum
and current morale at `0x146c7aa` and `0x146c7b9`. The weighted call
to `0xd4c060` reads both subunit morale (`+0x2c`) and strength.

## Ledger rows before and after filtering

The [visible ledger refresh](frame-lifecycle.md#ledger-refresh-from-commands)
can run from a frame or a command. The current page and dirty state in
`0x118c190` control rebuilding. Three [row builders](search.md#4-ledger-country-filter)
illustrate different bounds.

- **Score** (`0x119ad20`) walks the world's full country vector
  (`+0x1ce8..+0x1cf0`). The score test for landless countries precedes
  the call to the shared filter at `0x119ae2f`.
- **Global province overview** (`0x11956c0`) uses a world pointer stored
  directly in `ledger+0x80` from `[0x233fe78]` at `0x117bf15` and
  `0x117bf1c`. At `0x119571c` it derives N from the length of the pointer
  vector at `world+0x1c90..+0x1c98`. It visits IDs 1 through N−1 in
  the contiguous array at `[world+0x1ca8]`. A test of mask 8 at
  `[province+0x28]+0x228` and a valid owner at `+0x468` lead to a lookup
  through the global country manager at `0x1195790`. The discovery
  check uses the **owner's capital** (`country+0x14b0` at `0x11957aa`).
  Its `+0x959` and discovery words at `+0x5e0` are tested with the
  viewer's tag before the owner filter at `0x1195807`.
  Even after that filter, viewer kind 7 or nonzero `[world+0x2150]+0x5c`
  leads to a further test of the owner and its overlords. This follows
  `country+0x18f0`, continuing through `0x3d7b60` at `0x11958f7` for
  longer chains. The game sorts the surviving pointers (`0x11b6f30`
  or `0x11b71a0`) before limiting output to 100 at `0x1195a34`.
  The small-range sort calls the tax, production and manpower queries
  with tribal development included.
- **Advisors** (`0x119d050`) starts with the viewer's [advisor pool](../countries/advisors.md)
  in the world array at `+0x1c30`. The first node is at pool `+0x10`,
  the next at node `+0x18`. For each node `0x119d0b4` calls `0x14cf730`
  on the ID at `+8`. **The game writes the resulting pointer back into
  the pool node** at `0x119d0b9` before testing it for null. Only then
  does the active country walk begin at `0x119d116`, with discovery and
  country filtering before checking the three positions at country
  `+0x14e0`, `+0x14e8` and `+0x14f0`.

## Scope of scripted conditions

A scripted window can use the game's ordinary [trigger objects](../scripts/triggers.md).
The [two trigger blocks of a custom button](../scripts/scripted-gui.md#refresh-and-hover)
have readers at button definition `+0x68` and `+0x138`. Their key method
(`0x1c37fd0` slot `+0x20`, `0xb8b6e0`) reaches `0xb89f60`, which calls
the trigger factory `0xb8ba90` at `0xb89fa8`. The control refresh
`0x149bd50` evaluates the two child lists at `0x149bfff` and `0x149c05d`
through slot `+0x30`, with early exits. Choosing a sprite frame at
`0x149c096` can evaluate conditions through `0xdc78c0` and `0xb98200`.
The alternative variable lookup in `0xdc78c0` calls `0xd7c3b0` at
`0xdc7975` on the [variables](../scripts/scripts.md) at country
`+0x330` or province `+0x238` and divides the result by 1,000.

**An example in the shipped GUI.** The 33 custom buttons in
`common/custom_gui/mission_previews.txt` are mission previews and branch
choices. The button `preview_branch_batch_1_missions_1` in
`interface/countrymissionsview.gui` uses `can_select_branch` with value 1.
In `common/scripted_triggers/02_scripted_triggers_preview_missions.txt`
the corresponding `can_select_branch_1` can test `hre_size` for the
HAB mission key. Token `0x2a79` at `0x20bc270` leads to `0xb9ec30`,
vtable `0x1d043e0`. Evaluation at `0xbbef90` compares the integer at
`world+0x162c` directly with the threshold at trigger `+0x68`. No member
enumeration is needed for that test.

**Country and province searches.** Neither the mission preview buttons nor
their scripted trigger file uses `any_country` or `any_province` directly.
A shipped example of both is
the decision in `decisions/YuanNation.txt` (lines 69–119). The
[decision list](../scripts/triggers.md#the-content-where-its-triggers-are-and-where-the-interface-shows-them)
at `0xfcb190` evaluates potential and then allow children at `0xfcb324`
and `0xfcb366`. The allow block contains four negated province searches
for cultures and control, and a conditional country search for the
Emperor of China. Earlier conditions can prevent these calls.

- `any_country` (token `0x2a0e` at `0x20ae918`, constructor path
  `0xbaa7b0`, vtable `0x1cfa210`) evaluates at `0xc611e0`. It walks
  the active countries, skipping invalid tags, kind 7, the three
  special indices and the current scope's country. It sets a nested
  country scope and tests child conditions for each candidate.
- `any_province` (token `0x2b7c` at `0x210da80`, constructor path
  `0xba6c10`, vtable `0x1cfda80`) evaluates at `0xc1f860`. It walks
  the [province pointer array](../program/world-storage.md#countries-and-provinces)
  at `world+0x1cd8` (count `+0x1ce4`). It requires mask 8 set at map
  entry `+0x228` and clear at `+0x229`. It sets the scope's province
  from `province+0x20`, clears the country and evaluates child conditions
  at `0xc1f8fe`.

Both return on the first matching candidate. A miss can exhaust the
respective array. Neither loop checks map visibility. The contents of
the child conditions determine further reads.

## Drawing an existing control

A redraw need not repeat a page's row calculations. It can still reach
world data. For example, the [inline flag](gui-drawing.md#inline-country-flags)
path for bitmap text resolves a tag through the manager at `0x109a3b7`.
During graphics setup a positive test at `0x109aa13` can lead from the
original country's capital to its colonial region (`province+0x8a0`)
and a color at `[region+0x10]+0x38` (`0x109aa2c` through `0x109aa3e`).
That path depends on the font, text and country. These examples do not
establish a complete field list for every control or script.
