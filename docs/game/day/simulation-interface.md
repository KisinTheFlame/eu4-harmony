# How the simulation reads and changes the interface

The in-game idler at `[world+0x1e00]` gives the simulation access to the session, the map, selections and windows. Its [vtable](../interface/window-construction.md) is `0x1cb8460`. The GUI manager at `[0x23494f0]` is a separate object. A call through the idler can obtain the session to post an order, refresh a control, or supply a number used in an AI decision. The last case occurs in the calculation of expenses.

The **local tag** in the comparisons below is the player's tag at `world+0x1e60` unless the player is observing (`world+0x1e66 == 7`) and the country in view is valid (`world+0x1e6f != 0`). In that case the game uses the tag at `world+0x1e68`. `0x811b20` writes that tag to the output in `rdx` and returns its address. The offer check at `0x59efe4` and all four spending commands compare the country index in bits 32–47 of the chosen tag.

## Which callers use the economy page

`0x36a540(country, expenses)` fills 21 signed integers. After calculating advisor salaries it tests idler slot `+0x58` (false in game). A true result skips all four maintenance amounts, leaving them zero. At `0x36a63c` it asks `0x8208a0` whether **any** country page reports open through slot `+0x40`. When one does and the selected index at `idler+0x1108` is zero, it takes expenses 1, 2, 4 and 5 from **page zero**. The [four fields and visibility checks](../interface/frame-lifecycle.md#panel-reads-before-a-crossing) belong to the live page. No comparison ties the country argument to the player in this branch. The other expenses still come from the country argument.

The open test and the index are separate reads. In `0x8208a0`,
`0x8208e0` loads each non-null page's vtable from `[rcx]` and the call
at `0x8208e3` tests slot `+0x40` until one returns true in `al`.
In the map manager frame `0x8137c0`, `0x814e40` reads the index into
`ecx` from `[r13+0x1108]` to test the **selected** page. Harmony uses
these field and slot locations on the OS main thread to sample the
initial selection. It scans at most 14 pointers between `idler+0x1110`
and `+0x1118`. Only an open page and index zero together enable
substitution.

`disasm callers:0x36a540` finds seven direct calls. The table follows the returned values, using zero-based indices.

| Call site | Caller | Use of the result |
| --- | --- | --- |
| `0x11f167` | `0x11f0e0`, called at `0x12230b` | Subtracts only 6, 9 and 11 and clamps the result to at least zero. |
| `0x1228ae` | [Monthly AI budget](monthly-update.md) `0x122790` | Also subtracts only 6, 9 and 11. Both paths can read the page without using the four substituted amounts. |
| `0xf899b` | `0xf8820` | Subtracts all 21 expenses from selected income components in a test used by the [army search](../ai/ai.md). |
| `0x919676` | `0x919630` | Uses expense 5 and the sum of all 21 for a naval doctrine score under the conditions below. |
| `0x36a4b1` | `0x36a4a0` | Sums all 21. Its four direct callers include two AI paths and two display paths. |
| `0x333831` | `0x333750` | Formats a cash tooltip (`CASH_IRO`) with the monthly balance. |
| `0xe486d0` | `0xe48290` | Reports economy statistics through the game console. |

### When the four amounts change

The four integers are the last prices calculated by the
[economy page](../countries/power-spending.md#the-economy). Moving a slider,
pricing it, [posting the settings](../countries/power-spending.md#when-a-slider-posts)
and executing a command are separate operations.

After the last advisor, `0x36a605` loads the world from `[0x233fe78]`.
Harmony preserves the country in `rsi` and the output in `rdi`. It
resumes inside `0x36a540` at one of three sites.

| Resume at | State and next operation |
| --- | --- |
| `0x36a60c` | With the world in `rax`, load the idler at `+0x1e00` and run the game's tests. |
| `0x36a681` | Read the country's colonial setting. The missionary, army and fleet reads follow at `0x36a6e9`, `0x36a718` and `0x36a788`. |
| `0x36a79f` | Load the loan list at `country+0xde8` after maintenance. For substitution Harmony reproduces the four transfers at `0x36a658`–`0x36a679` to `rdi+4`, `+8`, `+0x10` and `+0x14` before resuming here. |

Both paths bypassing the idler must supply `rbp = 0x20c49ba5e353f7cf`.
The load at `0x36a619` supplies this reciprocal for signed division by
1000 in colonial upkeep (`0x36a6c7`) and loan interest (`0x36a7d8`).

Opening seeds the prices from the local country's settings in `0xeb7840`.
The two direct calls to `0xeb4aa0` (`0xeb4396` and `0xebfefd`) instead use
the current slider values, converted to thousandths. For nonnegative
values this conversion truncates `value * 1000.0f + 0.5f`. Both paths
use the following country functions. Here `c` is the local country and
`p` a separate signed integer for each setting. The country path at
`0x36a681` uses the same calculations with the country passed to
`0x36a540` and that country's own settings.

| Expense | Slider | Country setting | Price calculation | Store in `0xeb4aa0` when changed |
| --- | --- | --- | --- | --- |
| 1, colonies | `+0x680` | `+0xe14` | `0x34b7a0(c, &base, 0, &full, 0)` with `full = 1000`, then the signed 64-bit product `base * p` divided by 1000 | `0xeb4e43` |
| 2, missionaries | `+0x690` | `+0xedc` | `0x34c660(c, &out, &p)` sums upkeep via `0x34c730` and applies `p` only after converting the sum to a monthly amount | `0xeb5a08` |
| 4, armies | `+0x6b0` | `+0xe0c` | `0x34a7f0(c, &parts, &p, 0, 0)`, then the 32-bit sum of all 15 signed integers in `parts` | `0xeb6913` |
| 5, fleets | `+0x6a0` | `+0xe10` | `0x34b180(c, &out, &p)` replaces its input copy with `500 + p / 2` for slider values in 0–1000. It scales the base with its surcharge by this factor and adds half the separate amount from `0x34b2b0`. | `0xeb709f` |

The army calculation bypasses the cache flag at `country+0x990c` and
calls `0x34af20`. It scales only the first two of those five base terms
and computes five surcharge terms through `0x2c5810`. The other five come
from `0x34a9c0`, which checks `world+0x7484`, walks armies and evaluates
reinforcement costs per regiment through `0x3c6ee0`. The latter can
substitute 1000 for the setting and truncates intermediate products.
The caller also limits costs by available manpower. Scaling a single
full-maintenance total would lose these distinctions. Rooting out
corruption has its own price at page `+0x5e8` and does not enter these
four substitutions.

The row refresh writes temporary values before calling the pricing
function. At `0xebfe73`, `0xebfe93`, `0xebfeb3`, `0xebfed3` and
`0xebfef3` it stores −1000 in the five fields above (`0x954c0`
multiplies −1 by 1000). The comparison in `0xeb4aa0` then sees these
values in place of the previous prices. The balance update sets
`page+0x5f6` to one at `0xeb42c4` **before** checking its controls.
At `0xeb4307` through `0xeb438d` a null pointer in
any of the ten slots from page `+0x680` to `+0x6c8` skips its call
to `0xeb4aa0`.

The [in-game frame](../interface/frame-lifecycle.md) can reach several
pricing calls on either side of input.

1. After the normal session update at `0x813fb5`, the loop at
   `0x814120` calls slot `+0x50` at `0x814148` for each open page.
   For a selected open page with `+0xb8` set and `world+0x1e18` clear,
   `0x814e8a` and `0x814ea2` call `+0x48` and `+0x50`, then clear
   the dirty byte.
2. Input at `0x815028` can change the sliders or switch pages.
   The [time step](../scripts/commands.md#local-command-order-across-days)
   at `0x815312` can post a day. It does not execute it here.
3. When any page reports open at `0x8154af`, the selected page gets
   `+0x50` at `0x8154cd`. With `idler+0x1144` set, the frame calls
   `+0x38` at `0x8154ef`, `+0x28` at `0x815507` and `+0x18` at
   `0x81551f`, looking up the selected page each time. For economy,
   these post the settings, call slot `+0x48` of the root window
   (`0xed18a0`) and open the page again, including the seed at
   `0xeb3d09`. Thus the prices can change after a day is queued and
   before its AI runs. The economy methods at `0xeb42ae`
   and `0xeb7d05` skip their updates when both `world+0x1e18` and
   `page+0x5f6` are set. The opening seed has no such test.

Harmony seeds the four amounts from the local country at session
initialization and on a change of country in view. The interface sends
the selection and pricing data as ordered inputs after the opening
seed and row refresh and before the balance update. The simulation checks the
actor, applies the same frame and control tests and calls the four
country functions above. Recreating the page clears the balance guard.
A selection change alone retains the prices.

At `0x36a605` the simulation thread, its joined workers and the OS main
thread can read the substitution decision and all four prices together
without a lock. During pricing, a recursive expense read sees the last
complete set, never the temporary −1000 values. Once initialized and
authorized, these callers use the four prices when the selection test
passes and country settings otherwise. On the reference path or without
initialized, authorized prices, simulation work uses country settings
and other callers resume the game's idler check.
Whether a recursive read observes the temporary fields in vanilla play
is unknown.

### A foreign country's acceptance of an offer

The [foreign minister](../ai/ai.md) calls `0x138b40` at `0x13cfe2` in `0x13b810`. It constructs a [condottieri offer](../diplomacy/diplomacy.md) with the actor's tag at `action+0x10` and the other country's tag at `+0x20`. It tries prices from 3000 down by 500. The acceptance method at vtable `0x1c7b978` slot `+0x120` is `0x59ef70`. The direct call at `0x13960d` and the indirect call at `0x139614` are the two arms of the same dispatch.

1. The acceptance method looks up the **recipient** through `action+0x20`. There are early exits. For example, when `world+0x23a1` is set and the actor matches the local tag, it returns 99999. An offer at zero price skips the expense calculation.
2. On the paid path, after other checks including sufficient cash and positive income, `0x59feeb` calls `0x36a4a0` for the recipient. `0x59fef0` subtracts the result from income. The AI caller at `0x13960d` passes the thread's factors object. The ratio of surplus to income contributes to the acceptance score whether or not the caller requests an explanation. In the economy-page branch, four terms in that recipient's total come from the open interface.
3. At `0x139617` a score of at least one goes directly to further checks at `0x139693`. A lower score can instead reach a random draw at `0x13966e` for eligible recipients and prices of at least 1000. The exception requires a remainder of one modulo 2000. Failed attempts can proceed to the next price.
4. After the separate score and access checks at `0x1396a0` and `0x1396ba`, `0x1396f4` calls `0x129b60`. When the candidate qualifies and beats the current best, this stores the target, a copy of the action and its score at `+0xa60`, `+0xa68` and `+0xa70` of the foreign minister. The acceptance score controls the path to this comparison. It is distinct from the stored candidate score.

The same acceptance method is called at `0x1289ad8` from the offer window. That call alone would only establish a use in the interface.

### Other conditional decisions

- **Army search.** In `0xf8ea0`, after checks including whether the army may drill (`0xfa34e`), `0xfa364` calls `0xf8ba0`. Its call at `0xf8d06` tests `0xf8820`, which looks up the country by the first argument's tag at `+0x28`. The balance enters debt and upkeep comparisons. A false answer rules out this branch. A true answer still needs a threat check. When `0xf8ba0` succeeds, `0xfa378` divides a score component by the value from `0x233fc60` before the comparison at `0xfa385`.
- **Naval doctrine.** `0xa3620` calls `0x918e70` with the country's tag. After `can_select` succeeds, the entry with key `0x3b` can dispatch to `0x919630` at `0x919061`. Expenses are calculated before checking `country+0x752` and calling `0x181b50` with twice the doctrine cost plus 500000. With the byte clear and the test false, the score uses expense 5 as a share of all expenses. A zero total yields −3. Otherwise the share in thousandths is tripled and halved if the tripled value exceeds 750. The other branch returns zero.
- **AI plans.** At `0x16f494`, `0x16f200` uses the sum from `0x36a4a0` when earlier tests pass and the country has a loan with byte `+0x27` clear. Negative net income returns true. `0x16f4c0` supplies the country from its own tag at `+0x28` and propagates a true answer. One caller branches on it at `0x147348` in `0x146ee0`. The exact order affected by this test remains open.
- **Display.** The remaining two calls to `0x36a4a0` feed the selected subject's balance (`0xf58ed1`) and a top bar control (`0x1435c3d`).

## Commands and effects that change the interface

| Trigger | What the game does |
| --- | --- |
| [Maintenance or corruption spending](../countries/power-spending.md#when-a-slider-posts) | The four commands below update the country first. They inspect page zero if present, even when closed or another page is selected. Only a match with the local country index permits a scrollbar write. |
| A subject action | After applying the action, `0xaf3af0` tests for selected page 12 and checks its open state. The [page factory](../interface/window-construction.md#country-pages-and-their-shared-window) installs `0xf4edd0`'s `countrysubjectview` there. The tail call at `0xaf3b58` goes through vtable `0x1d440b8` slot `+0x70` to `0xeb0fa0`, which just sets `page+0xb8` to one. The [daily refresh](../interface/frame-lifecycle.md) at `0x8339f0` also uses slot `+0x70` for the selected open page. Economy and subjects share this implementation. |
| Send or cancel a merchant | `0x274180` and `0x274870` compare the command country to the local tag, get the trade view via idler slot `+0x170` (`0x802590`, field `+0x1228`) and test its root's `+0xf5`. When open, `0x2743b4` and `0x2749cd` call `0x13d6120`, which looks up `envoy_list`, constructs entries and refreshes the list. |
| Load or unload a unit, detach mercenaries or a subunit | `0xd699a0`, `0xd69660`, `0xd62ad0` and `0xd64280` can use idler slots `+0x258` and `+0x230`. `0x818080` clears the selection and [closes views over the map](../interface/extension-windows.md). `0x8181d0` can add the new selection at `[idler+0x1b80]+0x28` and calls `0x116cbe0`. Loading a selected army brackets boarding with these calls and passes the fleet to the second call. |
| Enact an edict | For the local country, `0x2bd1c0` obtains the province interface through idler slot `+0xf8` (`0x8025a0`, field `+0x1220`). When its view at `+0x10` reports open, it passes the **currently displayed province** at `view+0x958` to `0x1347a50`. It separately requests a map color refresh for mode `0x24`. |
| Rename a province by command or script | The command `0x2a6440` and effect `0x66a620` clear `+0x704` in the graphical map entry for an in-range index before the [name mesh rebuild](../interface/font-textures.md) at `0x2a64c6` and `0x66a99a`. On a local owner match, idler slot `+0x340` (`0x817e30`) checks a window at `+0x1418` and can call `0x12905f0`. The effect also reaches the [visible province check](../interface/frame-lifecycle.md#panel-reads-before-a-crossing) through `0x139bff0`. |
| Customize a country | Dynamic creation (`0x481f90`) checks the creator against the viewed country before opening `0xe2baa0` for kinds 2, 4 and 5. In ordered play the branch at `0x482bed` queues the new tag and resumes at `0x482d54` before the diplomatic cache refresh. Existing subject customization (`0xb0fa40`) uses the interaction's tag at `+0x58`. The GUI owns both editors and retains the initial flag across previews. Simulation checks the draft at `0x453550` and constructs the name and flag command at `0x2afdd0`. |
| Rename a country | `set_country_name` (`0x2aff50`) marks the graphical map at `+0x25a0` if present and requests color refreshes for modes 0 and 1 via `0x6ea0b0`. Ordered play makes those colors due on the next map capture even when paused. The GUI queue delivers the store to `GUI manager+0x518` from `0x2b016e`. `0x10b4f00` clears this byte after input dispatch. Its full meaning remains open. |

On the simulation thread with ordered input, the subject command skips
the page check at `0xaf3b0d` and returns through `0xaf3b5c`. Government reform
skips the country tab refresh at `0x2c09f2` but resumes scope destruction at
`0x2c0a0e`. Both pages consume the resulting publication. The merchant
commands skip the separate native trade view update at `0x274375` and `0x27498e`,
after checking the local tag, returning through `0x2743b9` and `0x2749d2`
respectively. The [map hooks](../../../core/render/src/drawing/map_dirty.rs)
leave the GUI to update the envoy list from the resulting publication.

The spending commands execute through slot `+0x48`. At `0x5d988a`
the army and fleet command reads the tag at `command+0x50`. The sequence
at `0x5d98a7` takes both settings from `+0x58/+0x5c` without clamping.
After storing them it calls `0x93e160`, `0x327dc0` and `0x34d160`.
The other three commands clamp `command+0x58` to 0–1000 for the country
store (`0x5dc007` for rooting out corruption).

| Command and execute entry | Country field | Page control | Idler load | Read page bounds | Skip controls |
| --- | --- | --- | --- | --- | --- |
| `change_maintenance` (army, fleet) `0x5d9880` | `+0xe0c/+0xe10` | `+0x6b0/+0x6a0` | `0x5d9920` | `0x5d9927` | `0x5d99e1` |
| Colonial maintenance `0x5d9d50` | `+0xe14` | `+0x680` | `0x5d9d94` | `0x5d9d9b` | `0x5d9e20` |
| Missionary maintenance `0x5da120` | `+0xedc` | `+0x690` | `0x5da164` | `0x5da16b` | `0x5da1f0` |
| Root out corruption `0x5dbfd0` | `+0xed4` | `+0x6c0` | `0x5dc014` | `0x5dc01b` | `0x5dc0a0` |

At each idler load `rcx` holds the world and the command is in `rdi`
for the pair or `r9` for the others. On the native path Harmony loads
`rax` from `[rcx+0x1e00]` and resumes at the page vector reads
(`+0x1110/+0x1118`). On the simulation thread it compares the indices,
records matching values if space is available and skips to the
epilogue for the pair or the return for the others. The OS main thread
applies the recorded values to existing controls in order.

The [scrollbar setter](../interface/window-input-refresh.md#scrolling)
at `0x15554b0` gets the **original command value** divided by 1000,
then flags 0 and 1. The sequence at `0x5d9994` calls slot `+0x38` of
the control's `+0xc8` subobject. The three clamping paths read the
original again at `0x5d9dfb`, `0x5da1cb` and `0x5dc07b`. The setter
updates the value and thumb with notifications enabled. These reach
the two empty economy bindings, so a write neither posts another
command nor prices the sliders. A later page update reads the values.

The [daily and monthly calls](../interface/frame-lifecycle.md) use idler slots `+0x2a8` and `+0x2b0`. A [ledger refresh](../interface/frame-lifecycle.md#ledger-refresh-from-commands) uses `+0x2d8`. These calls can return without the caller consulting any page result. The expense calculation uses the open test immediately. Even a call that only updates the interface can have earlier reads and stores in its caller.

## What the static counts cover

- `disasm chain:0x233fe78:0x1e00:99999` finds 1,369 pairs in the executable. The search takes the first matching memory use within six instructions after a global load, subject to the register overwrite check in [disasm](../../../xtask/src/disasm.rs). The scope includes the interface itself, menus and multiplayer. Of these, 455 load the idler into `rcx`, immediately load a vtable register from `[rcx]` and immediately call through that register plus a slot offset. Of those, 234 use `+0x80`. In game this is `0x811aa0`, which returns the session via `[idler+0x330]+0x370`.
- For [command classes](../scripts/commands.md#the-factory-and-the-registry), `disasm callers:0x14c64d0:fff` finds 340 tables with that pointer at `+0x90`. Check `+0x08/+0x18/+0x38/+0x98` against `0xd2f410/0x17068b0/0x1707670/0x14c64e0`. Excluding base `0x1c3a710` leaves 339 classes. Disassemble each execute entry at `+0x48` once per class. Use only the printed instruction range for entries with function bounds (261 classes), omitting the 78 marked `leaf`. Do not follow jumps, calls or other fragments.
- Matching the address of each pair's **field access** against those ranges yields 90 sites in 59 classes. Of these, 33 sites in 21 classes have the consecutive virtual call pattern above, including eight calls to `+0x80`. Searching those same 261 bodies for direct references to `0x23494f0` finds only the country rename. There is no direct call or jump to the [edit box focus function](../interface/text-input.md) `0x1535250` in these bodies. The keyboard listener at `GUI manager+0x210` is distinct from the byte at `+0x518`. Indirect focus changes remain unclassified.
- The counts measure search matches. For example, three of the four economy commands above are leaves, and the government reform execute entry `0xc5c70` jumps to `0x2c0800`, which can [refresh the tabs](../interface/frame-lifecycle.md#commands-that-change-the-country-view). All four escape this range filter. A matching session lookup can also occur without any window access.

These paths establish static dependencies. How often the conditions coincide in play, whether a different page value changes a final order in a given save, and whether two accesses overlap on different threads require separate evidence.
