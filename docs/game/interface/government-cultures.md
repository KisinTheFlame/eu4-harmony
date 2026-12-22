# Government culture lists

In EU4 1.37.5 the country page factory at `0x81ecf0` puts the result of
`0xf32d60` (`countrygovernmentview`, object size `0x970`) in slot 3.
Its vtable `0x1d41a48` has two routes to the culture refresh at `0xf39980`.

- Slot `+0x50`, `0xf35910`, updates the government controls. The country
  resolved at entry may differ from the one used at `0xf37292`. Just
  before that call the page reconciles its tag at `+0x6d8` with the
  current view.
- Slot `+0x48`, `0xf37b30`, resolves the current country, updates the
  primary culture label and calls the same refresh at `0xf37e04` only if
  the competing panels are hidden.

The refresh indexes the country manager's table with the signed 16-bit
index in the page tag. If the country has a government at `+0x1420` and
`0x7b30d0(government + 0x38)` returns an array with nonzero count at
`+0x14`, it tail-calls `0xf3a140`. Otherwise it tail-calls `0xf399e0`.
Both paths look up `cultures_window` and `assimilated_cultures_window`
through the current page window's `+0x180` method. They hide the other
child and show the selected one only when its visibility needs changing.

## Ordinary view

The function at `0xf399e0` resolves the country again after switching
children. Its two lists have different membership tests.

- **Other cultures** come from `0x2fc470`. Walk the country's core list
  at `+0x1378` in node order (province ID at zero, next at `+0x10`).
  Compare the index of the province owner at `+0x468` with the country's
  tag index at `+0x20`. Keep only owned cores. Skip the primary culture
  (`country + 0x1228`), promoted cultures (list at `+0x1230`), duplicates
  and cultures whose group pointer at `+0x88` equals the country's
  effective group. Keep first occurrence order.
- **Accepted cultures** start with the effective group's entire list
  (head at `+0x10`) when its virtual method `+0x40` returns true. Copy
  the group verbatim, even if it is empty. Otherwise start with just the
  primary culture. Append each promoted culture absent so far.

The effective group getter `0x2fc810` takes account of government rules,
expansion availability, reforms and rank or development. It can return
the sentinel at `[0x233d8c8]`. The other-cultures filter compares pointers
even in this case. See [culture spending](../countries/power-spending.md)
for the actions on individual cultures.

At `0xf39f13` the page passes the accepted list at page `+0x6e8`, then
the other list at `+0x778`, to `0xf39fe0`. Each list compares the ordered
culture pointers to its cache. Only changed lists save the scroll
position, clear the control, create rows with `0xf2e010`, apply the current
sort through `0xf3e530`, restore scrolling and copy the new cache.

## Ordinary row development

The government update at `0xf35910` walks the existing accepted and other
rows **before** reconciling the page tag. The loops at `0xf35c60` and
`0xf35c90` call slot `+0x40` of each row (vtable `0x1d419c0`), returning to
`0xf35c69` and `0xf35c99`. A rebuild can later create rows for a different
country. The constructor calls the same update directly at `0xf2e864` and
resumes at `0xf2e869`.

That row update, `0xf2eb00`, resolves the player, or the valid country in
view while observing. At `0xf2eb51` it indexes the country table and keeps
the result in RSI. At `0xf2eb6b` it takes two output addresses in the row
(RDI). At `0xf2eb73` it loads the row's culture pointer
from `+0x58`. The call at `0xf2eb7a` passes the country, the culture, the
whole development slot at `+0x60` and the share slot at `+0x64` to `0x2fcfa0`.
The row resumes at `0xf2eb7f` with the `dev` text
lookup. It formats the share as an integer percentage and refreshes the
three buttons. The sort and the controls keep using the original row.

The calculation at `0x2fcfa0` clears both outputs and at `0x2fcfc7`
reads the country's **owned province IDs** at `+0x1338` (count `+0x1344`).
At `0x2fcfe2` each ID indexes the world's province array at `+0x1ca8`
with stride `0x2e10`. A province contributes only when its
[state pointer](../provinces/provinces.md#state-or-territory-area-and-state-edict)
at `+0x2e0` is non-null. At `0x2fd020` the game starts the three calls for
base tax (`0xa0d6b0`), production (`0xa0dff0`) and manpower (`0xa0db50`).
Each receives the province, an output pointer, 1 and a null explanation.
This path reads the province's owner and includes that owner's tribal
development in its capital, truncating each bonus toward zero to whole
points before addition. It writes the result in thousandths through the
output pointer and returns that pointer.

At `0x2fd0a4` the three-part sum goes into the country total and, when
the province culture at `+0x440` matches, into the share slot. All additions
wrap at 32 bits. If the total is zero, the whole slot stays zero and the
share slot retains the matching sum. Otherwise the whole value is the
signed matching sum divided by 1000. The share is that sum multiplied by
1000 in signed 64 bits and divided by the signed country total, truncated
toward zero and stored as the low 32 bits.

With ordered input the [simulation](../../../core/world/src/domain/governance/cultures.rs)
supplies the government page with published culture data.

The former native refresh path (removed in `9ced902b`) samples these three getters once per contributing province on the first
row of each walk. The two existing lists share a walk. Construction gets
a fresh walk after the ordinary list inputs have been installed. Either
walk can be empty. The row calculation
uses copied values and dense culture ordinals. The address lookup lasts
only for the scheduled page update. An unexpected caller, a changed
country, a nested page update or an expired refresh discards the walk.
Developer builds compare both outputs with the original for every row
before writing them.

This covers the row's own calculation. Other calls to `0x2fcfa0` still
run, including the primary culture check at `0x2fa425` and the government
tooltip at `0xf3ba40`. The promote check at `0x2fae60` has its own province
walk. The select, promote and demote clicks at `0xf2fcf0`, `0xf30020` and
`0xf30350` still build their [confirmation dialogs](../countries/power-spending.md#cultures).

## Assimilation view

The interface build at `0x81af10` calls the page factory at `0x81bc9d`.
The constructor zeroes page `+0x928` at `0xf33409`, then calls `0xf33860`
at `0xf3344a` to bind the controls. After binding both list boxes, that
function tail-jumps through slot `+0x48` at `0xf3467a`. The refresh therefore
returns to `0xf3344f` in the constructor. It can populate both lists before
the first scheduled game frame. Opening the page later need not collect
anything, even when both headings and rows are visible.

The function at `0xf3a140` resolves the country before switching children.
At `0xf3a352` it returns if the 32-bit value at country `+0x1358` equals
page `+0x928`. Otherwise it saves that value before collecting either
list. The precise meaning of this value is unverified.

At `0xf3a194` the native dispatch has selected assimilation and resolved
the country in R14 and the page in R15. A changed country with the same
value still follows the game's early return. Harmony waits until after
this gate to collect the lists. Outside scheduled frames it handles only
the constructor's first refresh of that page on the main thread, with
the drawing speed-up active, simulation idle and no intervening world
reset.

The collector at `0x2fc600` walks the owned province ID array at country
`+0x1338` (count `+0x1344`). It skips provinces whose colonial region at
`+0x8a0` answers true to virtual method `+0x40`, then keeps each culture
at province `+0x440` once. The caller takes the distinct groups of those
cultures, again in first occurrence order. The culture control at page
`+0x808` rebuilds only for a changed ordered list. The group control at
`+0x898` rebuilds on every pass through the gate. Their row constructors
are `0xf307f0` and `0xf31540`. Both retain native sort and scroll state.

## Ownership at the two list consumers

Each temporary array occupies `0x78` bytes, with its vtable at zero,
data at `+8`, signed capacity and count at `+0x10` and `+0x14`, and
twelve inline pointers at `+0x18`. Growth doubles capacity and allocates
through `0x1a33310`, a jump to the game's operator new. Cache assignment
at `0xf347b0` copies the live range through `0x1cf210` and also copies all
twelve inline slots. The original epilogues release non-null data outside
the inline storage through `0x17394f0`.

- At `0xf39bee` the empty other-cultures array is at `rbp-0x20`. The
  accepted array belongs at `rsp+0x20`. Both use the culture vtable
  `0x1c3a580`. The consumer needs the original list controls saved at
  `rbp+0xc0` and `rbp+0xc8`, with the page in R12.
- At `0xf3a3b3` both arrays are initialized. Cultures use `rbp-0x20`,
  groups use `rsp+0x60` and vtable `0x1c3a568`. The continuation at
  `0xf3a4e6` reloads count, data and page before comparing the lists.

Native object identity matters only through equality during collection.
In the former native refresh path, the main thread at either consumer
assigns ordinals to cultures and groups in the current capture. It
computes both ordered lists from these ordinals and eligibility flags,
reusing the last pair for equal input. Even on a cache hit it resolves
the ordinals through the current capture. This lets native addresses
change without retaining stale pointers. If the inputs or temporary
arrays cannot be acquired, the native collectors still run. The game
retains page dispatch, visibility checks and all control updates.

The two [closed-page updates](court-and-government.md) reach these same
consumers through the calls at `0xf37e04` and `0xf37292`. A developer
build reports a government list hit only after installing both arrays.
The comparison against the game's collector on a separate temporary is
independent of a fallback to the original collector on the game's own
stack. The ordinary list during construction still takes that fallback.
