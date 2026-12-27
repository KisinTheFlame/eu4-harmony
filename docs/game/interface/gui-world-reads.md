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
- The loop computes both scores inline. It increments rank only for a
  strictly higher candidate score (`0x1432987` through `0x143298c`).
  After the walk, `0x14329e7` calls `0x2c6430(country, out)` for the viewer.
  The function sums signed 32-bit thousandths between the begin and end
  pointers at country `+0xbe8/+0xbf0`. If the integer at
  `[world+0x2150]+0x70` is zero, it adds the integer at country `+0xbdc`.
  Otherwise it adds the sum between the pointers at `+0xc00/+0xc08`.
  It writes the 32-bit total to `out` and returns that pointer. Only a
  positive total gets a formatted rank for `text_score_rank` (`0x1432b6c`).

This walk needs neither an open ledger nor a tooltip. The same top bar
update can ask for [liberty desire](../countries/subjects.md) with the
viewer's modifiers from `0x93d750(country+0x28c0)` and a null explanation
(`topbar_liberty_value`, call to `0x3ca1a0` at `0x1433045`).

### Time controls

The date load at `0x1432203` and store to the stack at `0x1432209` precede
the comparison above. On equality `0x1432212` skips the lookup of
`DateText` at `0x14322a0` (slot `+0x98` on the window at top bar `+0x680`).
The speed indicator at `0x1432351` uses frames 1–5 while running and
6–10 while paused. Harmony projects the formatted date with the
[text box setter](interface-bindings.md) on date changes and rebinding,
sets the frame from the same publication and resumes at `0x1432377`.
Formatted top bar strings stop at the last whole game character
within 64 KiB.

The tablet path at `0x1432c43` continues at `0x1432c4a`. It shows one
button at `0x1432c99` and hides its counterpart at `0x1432cd3`. The
indicator enable call at `0x1432d55` and the faster button use separate
[delay limits](../day/time.md#speed-controls-and-shortcuts). The
ordered path resumes at `0x1432d93`. Rebuilding the GUI at `0x82b470`
or the top bar at `0x1436e40` retires button bindings. The session flags
or policy at `0x143746b` determine whether registration reaches
`0x14374c9` and continues at `0x14374d0`. The faster, slower and pause
receivers are `0x1437690`, `0x14376a0` and `0x14376b0`.

The banner update `0x14340b0` checks world `+0x74e1` at `0x1434111`.
Harmony mirrors initialization (`0x74c11c`, `0x74c125` through `0x74c12c`)
and the game console write (`0xe55992`, `0xe55998` through `0xe5599f`).
The displaced loads refer to `0x1c3a638` and `0x1d2bcc8` respectively.
At `0x1434123` the ordinary and automatic banners are at top bar
`+0x698/+0x6a0`. The show and hide calls are at `0x1434152` and
`0x143417a`. A player pause takes precedence over a window pause.

### Display values and envoy cycling

- When the date changes, `0x1432256` calls `0x14c7890(date, out, format)` with
  `d w mw w y`. A change of viewer also invalidates Harmony's saved display
  string. The nation label uses `0x2892a0`. In observe mode `0x1435603`
  reads the player chain at world `+0xa50`. A matching tag at player
  `+0x24` (`0x1435610`) supplies the name at `+0x38` (`0x143573a`).
  The link is `+0x60` (`0x1435621`). The shield glows when `0x1295e0`
  and `0x7cf050(tag)` succeed at `0x1435661` and `0x1435672`, and the
  byte at country `+0x288f` is set (`0x143567f`).
- The gold icon uses frame 2 for a negative balance and 1 otherwise.
  `0x1435bec` calls `0x36a280` into 17 signed integers. Add items 0, 2,
  4, 6, 7 and 9 through 16, then subtract the expense total from
  `0x36a4a0` at `0x1435c3d`. `0x1436aa1` calls `0x37f280` for power
  indices 0 through 2. At `0x1432fd1`, a true result from `0x14353c0`
  selects power projection. Otherwise the liberty value above is bounded
  by `[0x233dda4]` and `[0x233dbcc]` (`0x1433022`, `0x1433016`).
- For legitimacy, `0x1432de0` tests horde unity and meritocracy first.
  At `0x14334dd` it calls `0x7ac600` and only on success calls
  `0x7ac710` again at `0x14334e9`. Devotion requires that second test
  to fail. This inlines the predicate in `0x7ac6e0`. Republican tradition
  and legitimacy are the [last two choices](../countries/countries.md).
- The age at world `+0x2420` supplies a localisation key at `+0x10`
  (`0x1435f43`) and a zero-based icon index at `+0x30` (`0x1435faa`).
  The golden age test starts at `0x1432e13` with country `+0x2788`.
  A start after the sentinel (43808760) gains `[0x233e2d0] * 8760` hours
  (`0x1432e2c`) and the extra months at `+0x278c` (`0x1432e3f`,
  `0x1432e4c` calls `0x14c8030`). The end date is exclusive.
  The [ages view](../provinces/institutions-ages-monuments.md) reads
  the same years at `0x3f9f3d` and multiplies them by 8760.
- Score text truncates thousandths. At `0x1432470` the three ranks
  at country `+0xc5c/+0xc60/+0xc64` must each be at most `[0x233e2b8]`
  for green. Rank text ends with the localized ordinal suffix from
  `0x1432a22` (`0x171f690`) and a trailing space.
- `0x1437a20` keeps a cursor per envoy kind at top bar `+0x518`.
  The loop walks the full pool in vector order. Only envoys whose
  `+0x40` method succeeds at `0x1437bee` count toward the cursor.
  At `0x1437bf5` through `0x1437c03`, a locatable envoy matches
  either by that count or by occupying the final physical position.
  An unlocatable last entry cannot supply a fallback.
- On a match, `0x1437c16` reads the assignment at envoy `+0x10`.
  Only an idle envoy uses the capital (`0x1437c3f`). Otherwise
  `0x1437c1f` reads assignment `+0x38`. A null province at
  `0x1437c46` skips both the [camera call to `0x80fe20`](camera.md) at `0x1437c5a`
  and the province number write. Even without a move, `0x1437c7f`
  through `0x1437ca3` increment the cursor and wrap at the full pool
  size. The publication keeps one `EnvoySlotTarget` per position,
  distinguishing an unlocatable envoy, an idle envoy with an optional
  capital, an assignment without a usable province and a province.

### Shared values for the interface

The top bar reads sailors at country `+0xdc0` (`0x1435e8f`) and formats
thousandths with scale one, while manpower uses scale 1,000. At `0x2e7cc0`
the game copies maximum sailors (`+0xdc4`) to the current value. The save
writer at `0x2e0117` uses token 0x33ac for the maximum. The power projection
text calls `0x1434650` at `0x143334e`. With no explanation, `0x3cf480`
returns the thousandths at country `+0x227c` directly at `0x3d0051`.
The top bar uses the [envoy pools](../diplomacy/envoys.md) through country
`+0x1480`, at offsets zero for colonists (`0x1436520`), eight for merchants
(`0x143661e`), 16 for missionaries and 24 for diplomats (`0x1436a1a`).

The recruitment check tests the port pointer at province `+0x550`
(`0x346632`) and siege pointer at `+0x388` (`0x34688b`). The Empire
membership check at `0x36f63b` tests mask 0x20 at the capital province's
`+0x958` before the already-member explanation. For diplomatic relations,
the viewer selected at `0xefc182` must have discovered an owned province of
the other country, regardless of its relations with the target. With no
country in view, observe mode includes the full active list except the target.
The target determines both opinion directions and the relation flags.

## Country pages

### What the two refresh slots read

The [factory](window-construction.md#country-pages-and-their-shared-window)
at `0x81ecf0` fills fourteen entries. The frame tests each page's open
state at `0x814133` before calling slot `+0x50` at `0x814148`. Another
path calls `+0x48` then `+0x50` on the selected open page at
`0x814e8a` and `0x814ea2` when page `+0xb8` is set and world `+0x1e18`
is clear. Neither call supplies a list of requested properties.

**At least 25 of the 28 distinct functions read world data directly.**
Twelve functions in each slot read a country field beyond its own tag.
Economy's `+0x48` is the 25th. It reads a diplomatic record returned by
a query. Every page has at least one such reader. This lower bound
measures entry coverage alone. It says nothing about the fraction of
instructions, time or work needed to change the readers.

The table follows factory order. Each cell gives the function and one
example from its own instructions. To reproduce it, take the primary
vtable stored at offset zero by each constructor after `0x1054610`, then
use `cargo xtask disasm slots:<vtable>:48:50`. Unless marked otherwise,
the offsets start at the country pointer loaded from
`[manager+0x118][signed tag index]`. The tag can come from the page
itself, as in diplomacy (`+0x138`). The count excludes country identity
checks, viewer and manager lookups, address calculations and passing
pointers.

| Page | Slot `+0x48` | Slot `+0x50` |
| --- | --- | --- |
| Economy | `0xeb7cb0` diplomatic record, below | `0xeb4280` treasury `+0xbb0` |
| Technology | `0x10161a0` delegates to rows | `0x1015e50` innovativeness `+0x2438` |
| Court | `0xed2be0` ruler `+0x1280` | `0xed1ad0` heir `+0x1298` |
| Government | `0xf37b30` primary culture `+0x1228` | `0xf35910` owned province IDs `+0x1338` |
| Diplomacy | `0xefd450` target prestige `+0xcf8` | `0xefa000` target province count `+0x1344` |
| Trade | `0x10230f0` embargoes via both countries' `+0x1510` | `0x10215a0` mercantilism `+0x1098` |
| Religion | `0xfec140` state religion `+0xf30` for the tolerance icon | `0xfe8190` state religion `+0xf30` for the curia |
| Missions | `0xfc4690` target list size `+0x99fc` | `0xfc4650` forwards to `+0x48` and helpers |
| Decisions | `0xfcb190` [trigger scope seed](../scripts/triggers.md) `+0x20fc` | `0xfcadf0` tests row conditions and dispatches `+0x48` |
| Ideas | `0xfa8060` idea groups `+0x1438..+0x1440` | `0xfa6b90` monarch points `+0x260..+0x268` |
| Stability | `0xf87e80` saves stability `+0xbd8` at page `+0x470` | `0xf871a0` compares `+0xbd8` with that copy |
| Military | `0xfb2d90` byte `+0x10a8` selects the slacken button frame | `0xfafb40` military points `+0x268` |
| Subjects | `0xf52d10` subject tags `+0x1a18..+0x1a20` | `0xf50d20` overlord `+0x18f0` |
| Estates | `0xf295f0` estate count from `+0x21b0..+0x21b8` | `0xf28e00` subtracts each estate's land share (estate `+0x20`) from 100,000 |

The three other entries also have paths to country fields. Technology
calls `0x1009b10` for each row. The row stores the viewer's technology
pointer (`+0x2440`) at row `+0x150` and reads the category's level
through the pointer's `+0x128` at `0x1009b98..0x1009bb7`. Missions
calls `+0x48` at `0xfc465c`. That method compares the page's nested
lists with the target's at `+0x99f0`, down to individual eight-byte
entries. Decisions tests potential and allow through slot `+0x30`
before a tail jump to `+0x48` at `0xfcb0ff`.

### Subject page and interaction rows

The page constructor at `0xf4edd0` selects descending name order.
The sort handler at `0xf5adf0` flips the direction only on a second
click in the same column. The page stores the viewer at `+0xc0` and
the selected subject at `+0xc8`. The scripted tooltip lookup at
`0xf53210` uses the viewer as the source and the empty tag as the
target. The five lists use the smooth list lookup at window slot
`+0x1a0`. Show and hide at `0x1583a60` and `0x1583b30` change both
the embedded element and the scrollbar at list `+0x230`.

The colony and vassal income breakdowns at `0xf55ad0` and `0xf56030`
read the viewer tag from the page. The subject payment method at
`0xf60370` uses the entry's tag at `+0x68`, its subject type pointer at
`+0x98` and the efficiency method at slot `+0x90` (`0xf60fd0`).
The payment method fills both strings of the tooltip. The page sums
payments in thousandths before dropping the last decimal digit.
The selected subject update at `0xf58b10` uses the same thirteen
income categories as the top bar and computes the balance before
formatting either total.

The interaction list builder at `0xf57560` groups interactions that
can stay active ahead of one-time actions. The row at `0xf5c060`
uses the command's current cancellation state for the title and
passes the command to interaction slot `+0x18` for the description.
The group focus handler at `0xf4f9e0` checks the subject type's
`+0x14f` flag before issuing an order for each eligible subject.
These reads do not describe the lifetime of a button across a
change of subjects.

[Trade company rows](../countries/subjects.md#trade-companies-on-the-subjects-page)
in the same list publish the first province in the region for camera and
investment actions.

The subject choice window at `0x13bf0d0` builds different rows for
colonial wars (`0x13bfa70`), colonial types (`0x13bfd90`) and upgrades
(`0x13bffa0`). The writer at `0xaf3bc0` sends the target and casus
belli index for a war, a definition key for a type change and an
additional rescind flag for an upgrade. Country customization opens
an [editor](../day/simulation-interface.md) instead.

### Country page state and row order

Adding an entry to an overlapping box at `0x163d9e0` positions it.
Showing the box at `0x163cf20` also shows each entry root. Formatting
alone leaves newly created controls hidden. The distinction matters
when a picker covers the missionary controls.

The mission builder at `0xfc3c90` advances a row cursor independently
for each column. Every skipped row gets an entry, even away from the
arrows. The empty entry at `0xfbf4a0` hides its title and leaves the
template string intact. The decisions page at `0xfcb190` opens both
lists. The policy picker at `0xfcdb80` covers the decisions list and
hides the country tabs while leaving the policies window open.

The military page at `0xfbc0a0` tracks the drilling layout in byte
`+0xaf8`. A change moves the page and the doctrine picker by the height
of the professionalism window (slot `+0x158`). The title, its scrollbar,
the close button and the alternate background compensate for that
movement. The leader summary at `0xfb2010` substitutes `CURR`, `FREE`
and `MISSION` in each service's label.

The stability list at `0xf8d940` appends factions from direct subjects
whose relation type allows revolts at `+0x157`. The exclusion test at
`0xf8d650` reads the idler for the viewer. A dormant faction needs
positive unrest from its own provinces, positive progress or the flag
at `+0x113`. An active one needs a live army or an occupied province of
the viewer or a subject. The comparison at `0xf8d8c0` uses the right
owner's subject flag for different owners and unsigned faction numbers
within one owner.

### Shared queries and their limits

For the six queries below, counting direct call instructions in the 28
bodies gives 133 sites in **15 distinct functions**. All 15 also read
fields directly. These are both slots of economy, court, diplomacy,
religion and military, `+0x48` of ideas and stability, and `+0x50` of
government, trade and subjects. A site in a loop counts once. Other
queries and indirect calls remain outside this count.

| Query | Sites | Functions |
| --- | ---: | ---: |
| Country modifiers `0x93d750` | 69 | 11 |
| One modifier `0x8e6bd0` | 40 | 10 |
| Reforms `0x40a6d0` | 13 | 4 |
| Subject type `0x3d79f0` | 7 | 3 |
| Bankruptcy check `0x33b600` | 2 | 2 |
| Ideas taken in groups without the `free` flag `0x332750` | 2 | 2 |

- **A pointer still needs interpretation.** At `0xeb86fc` economy calls
  `0x28bcd0` on the viewer's diplomacy at `+0x14f8`. It returns the first
  record pointer at entry `+8` from the array at diplomacy `+0x2d8` or,
  if empty, `+0x2c0`, or null. The page reads the viewer's own tag at
  country `+0x20` (`0xeb8706`, excluded) and compares its index with
  the tag at record `+0x10`. On a match it tests record `+0x40` at
  `0xeb8723` to choose which list gets the tag at `+0x18`. The exact
  meaning of that byte is unknown.
- **A value query coexists with direct reads.** Trade loads
  mercantilism at `0x10221c4` and compares it with page `+0x328` before
  asking for [modifiers](../countries/modifiers.md) at `0x1022238`.
  `0x93d750(country+0x28c0)` normally returns a pointer into the country
  at `+0x28c8` (`0x93d77f`, `0x93d9cb`). A calculation conflict can
  return the fallback object at `0x245bb20`. Trade passes the set at
  result `+8` to `0x8e6bd0` with kind `0xb7`. That function writes a
  value and returns the output address. Trade compares the value with
  page `+0x32c`. Military asks `0x951980` for the cost of
  recruiting a general at `0xfafff3`, then compares it directly with
  country `+0x268` at `0xfb0006`.
- **The shared name lookup covers scripted controls.** All
  fourteen `+0x50` methods reach [scripted refresh](../scripts/scripted-gui.md)
  at `0x149bd50` directly (ten calls, four tail jumps). It looks up
  custom definitions by name. Trade has already read mercantilism before
  that call at `0x1022dd3`. Economy can still read treasury after it.

### Further reads by page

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

The two slots read the same war taxes byte differently. At `0xec06cb`
the first calls `0x33ce40`, a load and return. At `0xeb476b` the second
tests the byte in place.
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
relation list refresh (`0xf01fb0`) clears country `+0x2884` and page `+0xde8` at
`0xf01e09`, while the [rival picker](../diplomacy/diplomacy.md#rival-selection)
at `0xf14f10` walks `country+0x698` and `country+0x2218..+0x2220` and calls
`0x3d1c30` with both permissive flags set. Hovering over an opinion column can [post a cache correction](../diplomacy/diplomacy.md)
through `0xef4560` and `0x383860`.

### Outgoing choices and trade navigation

The treasury and scornful choices (`0xeea7f0`, `0xee9690`) use the
window's checkbox lookup at virtual offset `+0x120`. They test for
state 1. The toggle handler at `0x152cf00` checks bytes `+0x211` and
`+0x212`. A mouse press or matching shortcut can reach `0x152d010`,
which changes state and broadcasts the change. At `0x152cbe0` the
zero-based state at `+0x100` maps to a one-based sprite frame. Setting
the frame through `0x152d670` only updates the graphic. Its first load reads
the sprite node at `+0x110`. That node supplies the displayed hit rectangle
independently of the selection at `+0x100`.

The insult refresh at `0xee99d0` checks Dharma. The scornful variant
at `0xee9cd0` shows the recipient's rivals except the sender. Enforce
Peace (`0xeed1b0`) displays the opponent selected in the war list.
Intervention (`0xf16b80`) uses an overlapping box for the candidate
wars. An invalid entry can still show its details. Eligibility at
`+0x80` controls agreement separately. Detail refresh `0xf176c0` uses
the war leaders for score and goal progress.

The country trade view can list a node with existing power even when
the player cannot navigate to it. Both `0x101e2b0` and `0x101e400`
check discovery and [trade range](../provinces/trade-range-and-naval-supply.md)
before centering. The left click follows the application at idler
`+0x330` to its graphical map at `+0x360` and writes the province ID at
map `+0x28` (`0x101e3d4`). The right click opens the node view.

Trade refresh `0x10230f0` walks active countries in world order.
The embargo bit belongs to the imposing country's directed relation.
The two embargo hovers (`0x101a6e0`, `0x101aed0`) calculate losses
through `0x382b40`. Transfer hover `0x101bcb0` uses `0x5af710` to
obtain the viewer's receipts from the other country's node rows. It
orders them by decreasing amount then node name, keeping up to 14.
All three native hover paths can change map highlights through
`0xe1acc0`. Only the underlying queries run during publication.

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

### State recruitment and great projects

The state controls at `0x1350400`, `0x1350db0` and `0x134e9d0` check
banners, Cawa and Janissaries against the selected province. Banners
and Cawa use the state's first suitable province for the order. Banner
confirmation at `0x133aba0` issues the cavalry share rounded up first,
then the remaining infantry. Either order can have zero regiments and
is then omitted.

The project list at `0x139b1d0` includes construction, existing projects
and unbuilt sites. The refresh at `0x1399a20` tests virtual offset
`+0x58`. The canal branch uses `0x7d49d0` with the definition, country
and province. It has no tier, movement or acceleration controls. Build
at `0x1396f30` and cancel at `0x1398460` are separate actions. The
boost handler at `0x1397940` distinguishes money (1) from manpower
(0). The Shift branch at `0x1397a97` requests five boosts.

### Fleet destinations and recruitment

The mission picker at `0x1418b70` builds a separate list for privateers.
The route checks at `0x1419f3a` and `0x1419f41` depend on fleet access
to the node's provinces. The search switches at 55 destinations. The
tooltip writer at `0x141a740` separately estimates income on hover.
Presence in the country's trade list alone cannot establish fleet eligibility.

The land builder at `0x121fb80` walks categories 0 through 22. It tests
unlocks at `0x3ffbd0` and unit type at `0x3fc260`. Province selection
at `0x122bf20` checks ordinary recruitment and the category restriction
at `0x401960`. The special order at `0x11c1d80` keeps the category,
unit kind, province and count separate.

The province and naval builder handlers (`0xe21670`, `0x11c7ae0`)
both reach `0x80de50`. The flagship designer at idler `+0x1430` owns
the window at `+0x570`. The hull selectors bound at `0x10fa400` are
ordinary buttons. The three slots display selected modifications.
The list at `0x10fba80` uses checkboxes and `0x10fc560` adds or removes
the selected definition. Refresh at `0x10f9280` supplies a generated
name. Build at `0x10fa120` reads the editor's current text before
passing the flagship data to `0x741570`.

### Diplomat automation

The builder at `0x1178fb0` reads the rule array at database `+0x28`.
The availability query at `0x1177740` requires an idle diplomat and
calls the rule at virtual offset `+0x10` with two single-target buffers.
Success or a nonempty fallback buffer enables the button. Assignment at
`0x1178370` requests an available envoy with index -1. Right click at
`0x1178e90` cancels automation for a specific envoy. Left click at
`0x1178d20` can also recall that envoy when its state is 2 and the
mission at virtual offset `+0x70` returns 1.

## Ledger rows before and after filtering

The ledger toggle at `0x828ab0` checks the save dialog, session, menu and
modal window. It passes the owner at idler `+0x1678` and the inverse of the
root's open flag to `0x118b8b0`. Opening adds a window pause, shows the
root at owner `+0x38`, marks `+0x4c` dirty and refreshes the page. The caller
then closes conflicting panels and raises the ledger through root slot
`+0x60`. Closing hides the root and removes the pause. The GUI can change
visibility and order locally while the simulation owns the pause list.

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

## World access in scripted GUI hosts

The [29 host paths](../scripts/scripted-gui.md#where-the-scope-comes-from)
have 108 distinct entry functions across the four columns below.
**84 reference the world or country manager directly.** To reproduce
the count, take the distinct RVAs in each column and run
`cargo xtask decompile` on them. Count each function body containing
`DAT_0x233fe78` or `DAT_0x233d8d0` once, excluding the address notes
after the body. The top bar has no window tooltip entry in that table.
The state window's two tooltip lookups count as one function.

| Host function | Distinct functions | World | Country manager | Either |
| --- | ---: | ---: | ---: | ---: |
| Bind | 29 | 21 | 7 | 21 |
| Refresh | 29 | 27 | 25 | 27 |
| Tooltip | 28 | 27 | 27 | 28 |
| Click | 22 | 8 | 1 | 8 |

The count includes other work in the same function, even branches
that a given control never takes. It excludes callees and reads through
stored pointers. For example, the two refreshes with neither global
(missions and decisions) both reach [country page code](#what-the-two-refresh-slots-read)
that reads the world. Even the missions click, which only forwards
two stored tags and the button, jumps to a helper that needs the
world to post the command.

### What each click reads before posting

The 22 [click functions](../scripts/scripted-gui.md#what-a-click-sends)
fall into four groups by the source of the scope arguments. The same
`click_custom_button` command can come from any of them.

- **Twelve read only tags on the host.** Ten read a single `FROM` tag,
  for example economy at `+0x57c` and government at `+0x6d8`.
  Diplomacy and missions also read the target tag.
- **Six dereference a province.** Five read the viewer from the world.
  The trade node path among those five takes the location at node
  `+0xdc`, indexes the province array at world `+0x1ca8` with stride
  `0x2e10`, then reads the province's ID at `+0x20`. The state window
  takes `FROM` from the host at `+0x9a0` and reads the ID through the
  pointer at `+0x958` without either global.
- **Three read the viewer from the world without a province.** Technology
  also uses the signed viewer index to fetch the country's own tag at
  `+0x20` through the manager. The other two functions (papacy and the
  shared player handler) serve nine hosts and construct the command
  directly.
- **Parliament calls a getter.** It calls slot `+0xa0` on the object at
  host `+0x28` and takes `FROM` from the returned address.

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
