# Siege view

EU4 1.37.5. See [sieges and forts](sieges.md) for the combat object and
[unit commands](units.md) for merge eligibility and serialization.

## Choosing the illustration

`0x13acae0` stores the combat and its province at view offsets +0x40 and
+0x48. The province **owner** (+0x468) determines both the background and
the graphical culture. The owner's background is `siege_bg`. Other viewers
see `siege_attacker_bg`. The country supplies the culture at +0x1890.
`0x7dc280` constructs graphical cultures with vtable `0x1cb4928`. Its
validity method at +0x48 returns true and its key is a string at +0x18.

The view hides the art windows and selects one at +0x58. North and South
American cultures share `siege_native`. The remaining special keys are
`muslimgfx`, `asiangfx`, `indiangfx`, `polynesiangfx` and `africangfx`.
An absent regional child or an unrecognized key selects `siege_default`.
The installed vanilla layout omits `siege_african`.

During refresh, `0x13ad9c0` shows `siege_town_no_walls` for a nonpositive
province fort level (+0x2de0). Otherwise `siege_town` gets the frame
`min(progress / 1000 + 1, 8) / 2` with signed integer division and progress
from province +0x404. The refresh calls `0x13afda0`, which shows
`has_assault` for a set combat byte +0x74 and `has_breach` for a positive
combat count +0x60 in that same child.

## Buttons

`0x13ac580` binds eight native listeners before binding scripted controls.
They remain attached when disabled. The click dispatcher at `0x1593260`
can still deliver a signal when a window is changing selections.

- `0x13af1d0` clears the map manager's +0x368 flag and opens the province.
  The province's return button at `0x139c130` closes the province and trade
  windows and sets the flag again before opening the siege.
- `0x13af360` walks the attacking side's +0xe8 unit list. For the first
  unit matching the acting tag index it closes the map panels and clears
  +0x368. This prevents the selection update from reopening the siege for
  a single army. It selects the actor's units in list order.
- The tooltip at `0x13b09e0` uses `0x21aa60` to test the actor against the
  side's participant vector at +0x100. A nonparticipant sees the defender
  explanation. A participant with fewer than two owned armies sees the
  already merged explanation. With two or more, `0x13b1603` calls
  `0x342f60` with the filtered list and an output string for the refusal.
  The click handler `0x13af550` rechecks combat displayability, posts
  `merge_units` (token `0x29cf`) in list order and plays `mergearmynavy`.
