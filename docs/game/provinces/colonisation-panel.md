# Colony controls and tribal land

The refresh at `0xe31a50` resolves two independent pairs of subwindows in
`colonisationpanel.gui`. The selected province is at controller `+0x560`.
The hover dispatcher is `0xe340d0`.

## Settlement and envoys

- `0xa103a0` tests for positive settler count at province `+0x3f8` with
  bit `0x10` clear at `+0x958`. When true, the refresh shows
  `colonist_window` and `controller_window`. Otherwise it shows
  `no_colonist_window`. The controller shield takes the **owner** tag.
- A construction from `0xa1ba30` selects `present_envoy_window` even
  for a foreign colonist. The assignment at construction `+0x48` holds
  the name at `+0x20`. Vtable slots `+0xb8` and `+0xc0` give progress
  and travel status. While traveling, `0x25ba00` gives days remaining.
  After arrival, `0x2c6600` returns the home pointer at province `+0x970`
  for an unfinished colony. A non-null pointer supplies the province name
  for `MINORITY_EXPULSION_WORKING` and reveals `goto_home_province`.
  Its click at `0xe396b0` selects through `0x810010`. The GUI can use the
  published home ID to select and center, keeping both live pointers on
  the simulation thread.
- In `present_envoy_window`, the name and icon share the tooltip at
  `0xe364f0`. The construction's country at `+0x40` supplies the country
  name. The formatter at `0xe3ad50` fills `NAME`, `COUNTRY` and `PROVINCE`
  in `COLONIST_TRAVELING` or, after arrival, `COLONIST_WORKINGNAME`.
  Progress at `0xe35a1e` calls slot `+0x18` on the description at
  construction `+0x10` with the selected province and a two-part tooltip.
- Recall at `0xe35832` calls construction slot `+0xe0`. The ordinary
  method `0x255d20` supplies `CANCEL_COLONIST_DESC`. During expulsion,
  `0x264cf0` supplies `EXPEL_MINORITIES_NO_CANCEL` when the assignment
  byte at `+0x18` is 2 and `EXPEL_MINORITIES_CANCEL` with the colonist's
  name otherwise.
- Without a construction, `send_envoy_window` contains `abandon_colony`.
  The test at `0xe33138` requires a valid owner matching the actor by tag
  index. `ABANDONCOLONY` uses the owner's country name. The click at
  `0xe37e20` posts token `0x2f28` immediately. Its reader `0x445bb0`
  accepts `country` and `location`.

## Native actions

The refresh at `0xe32845` looks for the tribal controls in the active
subwindow. Vanilla defines three overlapping buttons only in
`no_colonist_window`. The land holder at province `+0x488` supplies the
name and flag when valid and the colony is absent.

- `0x7ad370` tests the reforms returned by `0x40a6d0` for migration.
  `0x2ea490(country, province, 0, 0, 0, reasons)` checks eligibility.
  For a country with a native object at `+0x9a78`, `0x2eab40` supplies
  the three power costs. Otherwise `MIGRATE_TO_DESC` uses the capital,
  destination, power reward and cooldown. The confirmation at
  `0xe38480` also checks the country's states for ship construction
  (construction slot `+0x70` returns 3). Acceptance at `0xe3c4c0`
  posts `migrate` (token `0x2eff`). The command's `members` reader
  `0xc0c30` calls `0xc8f90`, which consumes province ID **before** tag
  even though the tag occupies the lower address in the command.
- A native object is required for both other buttons and `0x3c51e0`
  excludes migratory tribes. If the holder's index matches the actor,
  settlement uses `0x916b20` for eligibility and reasons, `0x9170b0`
  for development and `0x917210` for costs. The confirmation at
  `0xe38e50` posts token `0x3b0c` through `0xe3c3c0`.
- A different holder index selects the add-land button. `0x9163f0`
  checks the province and available power. The confirmation at
  `0xe39280` calls `0x916090` to choose the warning about abandoning
  disconnected land. `0xe3c210` posts power spending token `0x2ab3`
  with category 41, skill 0 and the destination province ID as data.

These paths establish how the interface builds the requests. Session
acceptance and execution remain separate from confirmation.
