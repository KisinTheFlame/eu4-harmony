# How the simulation reads and changes the interface

The in-game idler at `[world+0x1e00]` gives the simulation access to the session, the map, selections and windows. Its [vtable](../interface/window-construction.md) is `0x1cb8460`. The GUI manager at `[0x23494f0]` is a separate object. A call through the idler can obtain the session to post an order, refresh a control, or supply a number used in an AI decision. The last case occurs in the calculation of expenses.

The **local tag** in the comparisons below is the player's tag at `world+0x1e60` unless the player is observing (`world+0x1e66 == 7`) and the country in view is valid (`world+0x1e6f != 0`). In that case the game uses the tag at `world+0x1e68`. The offer check at `0x59efe4` and all four spending commands compare the country index in bits 32–47 of the chosen tag.

## Which callers use the economy page

`0x36a540(country, expenses)` fills 21 signed integers. After calculating advisor salaries it tests idler slot `+0x58` (false in game). At `0x36a63c` it asks `0x8208a0` whether **any** country page reports open through slot `+0x40`. When one does and the selected index at `idler+0x1108` is zero, it takes expenses 1, 2, 4 and 5 from **page zero**. The [four fields and visibility checks](../interface/frame-lifecycle.md#panel-reads-before-a-crossing) belong to the live page. No comparison ties the country argument to the player in this branch. The other expenses still come from the country argument.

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
| Maintenance or corruption spending | `change_maintenance` (`0x5d9880`) copies `command+0x58/+0x5c` to `country+0xe0c/+0xe10`. Colonial maintenance (`0x5d9d50`), missionary maintenance (`0x5da120`) and rooting out corruption (`0x5dbfd0`) clamp `command+0x58` to 0–1000 before writing `country+0xe14`, `+0xedc` and `+0xed4` respectively. All four inspect page zero if present, without checking the selected index or open state. When the country at `command+0x50` matches the local tag, they call existing controls at page offsets `+0x6b0/+0x6a0`, `+0x680`, `+0x690` and `+0x6c0` respectively. Each call uses slot `+0x38` of the control's `+0xc8` subobject. Its argument is the **original command value** divided by 1000. The three clamping paths reload it from the command at `0x5d9dfb`, `0x5da1cb` and `0x5dc07b`. Which page values this dispatch changes remains open. |
| A subject action | After applying the action, `0xaf3af0` tests for selected page 12 and checks its open state. The [page factory](../interface/window-construction.md#country-pages-and-their-shared-window) installs `0xf4edd0`'s `countrysubjectview` there. The tail call at `0xaf3b58` goes through vtable `0x1d440b8` slot `+0x70` to `0xeb0fa0`, which just sets `page+0xb8` to one. The [daily refresh](../interface/frame-lifecycle.md) at `0x8339f0` also uses slot `+0x70` for the selected open page. Economy and subjects share this implementation. |
| Send or cancel a merchant | `0x274180` and `0x274870` compare the command country to the local tag, get the trade view via idler slot `+0x170` (`0x802590`, field `+0x1228`) and test its root's `+0xf5`. When open, `0x2743b4` and `0x2749cd` call `0x13d6120`, which looks up `envoy_list`, constructs entries and refreshes the list. |
| Load or unload a unit, detach mercenaries or a subunit | `0xd699a0`, `0xd69660`, `0xd62ad0` and `0xd64280` can use idler slots `+0x258` and `+0x230`. `0x818080` clears the selection and [closes views over the map](../interface/extension-windows.md). `0x8181d0` can add the new selection at `[idler+0x1b80]+0x28` and calls `0x116cbe0`. Loading a selected army brackets boarding with these calls and passes the fleet to the second call. |
| Enact an edict | For the local country, `0x2bd1c0` obtains the province interface through idler slot `+0xf8` (`0x8025a0`, field `+0x1220`). When its view at `+0x10` reports open, it passes the **currently displayed province** at `view+0x958` to `0x1347a50`. It separately requests a map color refresh for mode `0x24`. |
| Rename a province by command or script | The command `0x2a6440` and effect `0x66a620` clear `+0x704` in the graphical map entry for an in-range index before the [name mesh rebuild](../interface/font-textures.md) at `0x2a64c6` and `0x66a99a`. On a local owner match, idler slot `+0x340` (`0x817e30`) checks a window at `+0x1418` and can call `0x12905f0`. The effect also reaches the [visible province check](../interface/frame-lifecycle.md#panel-reads-before-a-crossing) through `0x139bff0`. |
| Rename a country | `set_country_name` (`0x2aff50`) marks the graphical map at `+0x25a0` if present, requests color refreshes for modes 0 and 1 via `0x6ea0b0`, and directly stores one at `GUI manager+0x518` at `0x2b016e`. `0x10b4f00` clears this byte after input dispatch. Its full meaning remains open. |

The [daily and monthly calls](../interface/frame-lifecycle.md) use idler slots `+0x2a8` and `+0x2b0`. A [ledger refresh](../interface/frame-lifecycle.md#ledger-refresh-from-commands) uses `+0x2d8`. These calls can return without the caller consulting any page result. The expense calculation uses the open test immediately. Even a call that only updates the interface can have earlier reads and stores in its caller.

## What the static counts cover

- `disasm chain:0x233fe78:0x1e00:99999` finds 1,369 pairs in the executable. The search takes the first matching memory use within six instructions after a global load, subject to the register overwrite check in [disasm](../../../xtask/src/disasm.rs). The scope includes the interface itself, menus and multiplayer. Of these, 455 load the idler into `rcx`, immediately load a vtable register from `[rcx]` and immediately call through that register plus a slot offset. Of those, 234 use `+0x80`. In game this is `0x811aa0`, which returns the session via `[idler+0x330]+0x370`.
- For [command classes](../scripts/commands.md#the-factory-and-the-registry), `disasm callers:0x14c64d0:fff` finds 340 tables with that pointer at `+0x90`. Check `+0x08/+0x18/+0x38/+0x98` against `0xd2f410/0x17068b0/0x1707670/0x14c64e0`. Excluding base `0x1c3a710` leaves 339 classes. Disassemble each execute entry at `+0x48` once per class. Use only the printed instruction range for entries with function bounds (261 classes), omitting the 78 marked `leaf`. Do not follow jumps, calls or other fragments.
- Matching the address of each pair's **field access** against those ranges yields 90 sites in 59 classes. Of these, 33 sites in 21 classes have the consecutive virtual call pattern above, including eight calls to `+0x80`. Searching those same 261 bodies for direct references to `0x23494f0` finds only the country rename. There is no direct call or jump to the [edit box focus function](../interface/text-input.md) `0x1535250` in these bodies. The keyboard listener at `GUI manager+0x210` is distinct from the byte at `+0x518`. Indirect focus changes remain unclassified.
- The counts measure search matches. For example, three of the four economy commands above are leaves, and the government reform execute entry `0xc5c70` jumps to `0x2c0800`, which can [refresh the tabs](../interface/frame-lifecycle.md#commands-that-change-the-country-view). All four escape this range filter. A matching session lookup can also occur without any window access.

These paths establish static dependencies. How often the conditions coincide in play, whether a different page value changes a final order in a given save, and whether two accesses overlap on different threads require separate evidence.
