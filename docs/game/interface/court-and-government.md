# Court and government page refresh

The country page factory at `0x81ecf0` puts the court in slot 2 and
government in slot 3 of the map manager's page vector at `+0x1110`. It
sets the initial selection at `+0x1108` to 2. The court constructor
`0xed0a10` names its window `countrycourtview` and installs vtable
`0x1d3a168`. The [government constructor](government-cultures.md)
installs `0x1d41a48`. Both pages own a window at `+0xa0`.

## Content and navigation

On both pages slot `+0x18` (`0x1054840`) calls page slots `+0x48` and
`+0x50` in order **before** calling the window's `+0x40`. This is a
native route for preparing the controls while the page is hidden.
Neither content slot tests the page root's open byte.

The [map manager's opening path](message-pop-up-actions.md) at
`0x820990` uses page slot `+0x20`. Its court and government implementations
(`0xed17a0` and `0xf34890`) call the window's slide show first, then
the same two content methods. Finally the court hides `court_select`.
Government hides `modifier_view` and calls `0xf39590(page, 0)` to
restore the ordinary background and culture lists. Slide show can
[propagate to children](window-visibility.md). Calling the two content
slots alone leaves navigation and dismissal to the game.

## Court

The control binding at `0xed1090` registers button handlers and hides
the advisor selector. Refresh `0xed2be0` (slot `+0x48`) resolves the
player or observed country, copies the tag to page `+0xf0`, and caches
the country's ruler, heir and consort pointers at `+0x5c0`, `+0x5c8`
and `+0x5d0`. It updates their names, ages, skills and personality
lists (`0xed26c0`), election information and national focus.

A [focus click](../countries/power-spending.md#national-focus) has to
check the live cooldown again when the world becomes available. The
court handler calls `0x3db490` before posting. The command's own check
does not enforce the cooldown. Clicking the active focus clears it.
Replaying a raw button index after a country or focus change could
therefore apply the opposite intent. Check the player and prior focus
again and keep the native eligibility check. The page refresh does not
submit these commands.

Update `0xed1ad0` (slot `+0x50`) refreshes ability rows, checks the
cached people and country and may repeat slot `+0x48`. It updates the
availability of actions including abdication and disinheritance. If
`court_select` is open it also walks advisor candidates, writes resolved
object pointers back to their list nodes and can rebuild the selector.

For assigning an heir, `0x30c790(country, null)` tests eligibility. With
an output string it writes the reasons and can return success even if
assignment is blocked. Pending royal actions also disable the buttons
that open confirmations. Support for an elective heir has its own
check `0x3d95c0`. The country's candidate found by `0x3d92e0` can differ
from the leading heir on display. Click handler `0xed64e0` posts
`support_own_heir` immediately with the country's tag.

## Government

The binding at `0xf33860` closes the modifier window and the separate
reform chooser. The latter's window is at `[[page + 0x500] + 0x10]`.
Refresh `0xf37b30` (slot `+0x48`) sets the tag and primary culture label.
Update `0xf35910` (slot `+0x50`) reads that tag before its later check
against the current country. It updates rank, government and revolution
controls, modifier entries, government name and description, and the
[culture lists](government-cultures.md). Both routes can rebuild
government mechanics through `0x13b54a0`. The chooser and modifier
window change which lists receive updates.

The modifier boxes receive the Golden Era and coastal non-core penalty
first. The update follows two linked lists, triggered modifiers at
country `+0x220` and named modifiers at `+0x1f0`. Each node holds an item
pointer and the next node at `+0x10`. A nonzero byte at named item
`+0x4b` hides it. Trading bonuses follow in goods index order starting
at 1, using the flag vector at country `+0xb0`. Hover `0xf2c700` reads
the definition, expiry, ruler death flag and disaster from the entry
at `+0x50`, `+0x58`, `+0x5c` and `+0x60`. Trading hover `0xf2cd00` only
needs the goods definition at `+0x50` from its entry.

The Revolution manager at world `+0x7470` starts with the target's tag.
Its byte at `+0x28` indicates active spread. Tooltip dispatch `0xf3a8a0`
uses `0x13a2130` for both the embrace button and its alternate icon,
including the effects of `on_embrace_revolution`. The two progress bars
share `0x13a1ea0`.

### States General

The mechanics refresh appends the States General row through `0x13b5270`
after the ordinary reform mechanics. Eligibility at `0x3d84e0` requires
Res Publica or Dharma and the active reform stack's two sides from
`0x7b3870`. Each side supplies its sprite key at `+0x10` and modifier at
`+0x30`. Hover `0xf3d6f0` uses the first modifier at zero balance.
The delayed names come from `0x7ae440` and `0x7ae530`.

The list uses the content height measured at `0x13b3850` and the named
`specific_governments_list_position` anchor. The gauge at `0xf3dc90`
uses the placed side icons and the signed value at country `+0x2278`.
It truncates each final coordinate separately. Rounding the balance to
the displayed percentage before positioning moves both controls.

## Ownership

Both updates finish with `0x149bd50`. It evaluates scripted conditions,
updates buttons, text and icons, and recurses into subwindows, including
changing their visibility. A shield can gain or lose a click subscription.
The subscription changes do not dispatch a click. No command submission
was identified in these refresh routines. Individual mod conditions and
indirect calls from changed controls were not exhaustively traced.

One case to verify is a change between ordinary and assimilated culture
lists while government is closed. The ordinary path at `0xf399e0` changes
child visibility when needed. [Window show](window-visibility.md)
at `0x1547d90` can notify the hints manager on a local closed-to-open
transition. Hide at `0x1547b00` notifies close listeners. Both can play
audio if the child's GUI byte at `+0x8b` and the corresponding sound are
set. Keeping the root hidden does not suppress these calls. Whether the
stock children configure sounds or produce visible hints is unverified.

These calls require the main thread to own the world and the interface.
The game retains live pointers on the pages. Only the already prepared
display is available while the simulation runs. Reading the cached people,
running tooltips or dispatching native actions then would need separate
access to the world.
