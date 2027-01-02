# How country mechanics choose windows and bind actions

In 1.37.5 a mod can supply new `windowType` definitions and new actions
without [scripted GUI](../scripts/scripted-gui.md). Each path below has a
native owner. It decides when to construct the window, which children to
bind and what a click means. The faction view can replace a whole panel.
The other examples change entries inside one. None of these paths registers
an additional independently opened panel. Evidence comes from the shipped
files and static analysis of `eu4.exe`. All addresses are RVAs.

## Opening the ages pop-up

The check at `0x1437e9b` runs only after the search for an existing pop-up.
It accepts Mandate of Heaven when `[0x233ff2c]` is set and `[0x233fed6]` is
clear. Otherwise the calling thread's byte at TLS offset `+0x10` decides.
The equivalent getter at `0xcfc70` takes the address of the DLC switch.
The simulation thread publishes its result because loading a save can
leave the two threads with different values.

The top bar method at `0x1437e20` first checks the idler's pop-ups. It can dismiss an existing one and return. On creation, the calls at `0x1437edb` and immediately after it close map views and big panels through `0x818080` and `0x80c6e0`. The allocation path at `0x1437eec` constructs the pop-up and queues it through `0x6ecae0`. In ordered mode the GUI closes conflicting windows itself and skips both native calls. The constructor normally binds the live age at `0xdeaf8c` before building rows at `0xdeb070`.

## Closing blessings and religious reforms

The shared panel close reads the world at `0x80c747` to remove the
blessings owner from a list through `0x1aa090`. The separate close at
`0xe1a170` does the same. The remaining work at `0x80c770` hides the
window at owner `+0x28` and clears byte `+0x30`. Religious reforms close
at `0x139e050` by clearing byte `+0x1a0` and hiding the window at `+0x190`.

## Government powers and interactions

In `common/government_reforms/01_government_reforms_monarchies.txt`,
`arabic_plutocracy_reform` grants `arabic_trade_influence` through
`government_abilities` with Winds of Change. In
`common/government_mechanics/22_arabic_trade_influence.txt` the power's
`gui` names `arabic_trade_influence_gov_mech`. The first interaction,
`propogate_religion_interaction` (game spelling), names
`arabic_trade_influence_interaction_left_button`. Both are windows in
`interface/government_mechanics/arabic_trade_influence.gui`. The interaction
costs 35 of the power, has a 15-year cooldown and defines an effect that
sets a country flag and creates an advisor. Across the shipped
`common/government_mechanics` files, 31 uncommented `gui` assignments name
22 distinct window definitions.

1. The [government view](../interface/court-and-government.md) refresh
   at `0x13b54a0` reconciles entries in `specific_governments_list` with
   the government's [mechanic states](government.md#government-mechanics)
   by pointer. It removes stale entries, calls slot `+0x40` on retained
   interactions and powers, and calls `0x13b5b60` for new states.
2. That constructor groups interactions in threes in
   `government_mechanic_interactions` windows, each with a
   `government_interaction_list`. For each interaction `0x13b3e90`
   passes its `gui` at `+0x70` to the window builder `0x1582ae0`, using
   `government_interaction_type` when empty. It sets the icon and binds
   `government_interaction_button` to `0x13b4a40`. The row keeps the
   state at `+0x150` and the interaction definition at `+0x158`.
3. Before and after the interaction groups, `0x13b62a0` visits the state's
   powers according to `show_before_interactions` (definition `+0x112`).
   If exactly one interaction uses the power as its `cost_type`, the
   interaction supplies the bar. Otherwise `0x13b4be0` uses the power's
   own `gui` at `+0x30`, defaulting to `government_shared_power`.
   `0x13b50c0` updates its `government_power_bar`. The count is over the
   definitions, before filtering by `potential`.
4. Interaction refresh `0x13b4870` builds a country scope with `0x7bbfe0`,
   hides the row when `potential` fails and otherwise sets the button's
   enabled state from `0x7b6ab0` and updates the cost power's bar if present.
   Tooltip dispatch `0x13b4380` distinguishes the button and bar by name.
5. A click opens `DefaultConfirm` (`0x13b3950`, queued by `0x6ecae0`).
   The confirmation holds the state and definition pointers and a pointer
   to the row's open flag. Slot `+0x60` (`0x13b3df0`) checks continued
   eligibility. Agree (`+0x50`, `0x13b3ca0`) takes the country from the
   manager and posts `government_interaction_command` with the mechanic
   and interaction tokens. The command's check `0x2bfd80` resolves them
   again against the country. Execute `0x2bfa70` calls `0x7bc160` to
   apply cooldown and cost and run the interaction's `effect`.

The row and confirmation therefore depend on live objects even though
the resulting command carries identifiers. The template alone cannot
provide the eligibility check, scope or effect.

## Electors, reforms and succession

The election picker at `0x11637f0` belongs to the object at the Empire
view's `+0x498`. Its window is at that object's `+0x178`. The Empire
itself starts at `world+0x15d0`. Hereditary succession (byte `+0x502`,
tested at `0x1168af0`) prevents a change even when the cooldown has
expired. The tooltip at `0x115efe0` identifies the elector's current
choice at `country+0x1880`. The next change date is the last vote at
`country+0xd04` plus the interval at `0x233e084` multiplied by 24.

The picker excludes that choice, checks eligibility at `0x705790` and
requires a discovered capital. The relation column reads signed 16-bit
opinions through the elector's `+0x2380` array. The shield changes the
elector's candidate. The separate reform vote at `0x1166420` uses a
reform index. Withdrawing support can select its prerequisite or clear
the vote with -1. The row at `0x1164790` binds both enactment and
revocation to the same reform button. Only the last passed reform can
offer the right-click confirmation.

## The Council of Trent and Parliament

The Council's two concession lists read the Papacy's definition pointer
at `+0x48` and count at `+0x54` (`0x12ce81d`, `0x12ce2cf`). The shipped
definitions give four slots. Side 1 is conciliatory and side 2 is harsh.
The position check at `0x40f450` takes the country and side. A concession
also needs the definition index. The tooltip writer at `0x12c8af0`
still describes concessions when the Council has finished.

Parliament's issue check at `0x12c47cb` follows the issue's script at
`+0xe0` to its condition at `+0x2f8`. The picker describes the result
with `0x967420`. At `0x12c1d25` the chance to end stays at zero through
the minimum debate period, then uses the probability from `0x968800`.
The reset handler at `0x12c0850` offers confirmation before `0x12c4b00`.
The description and delayed help use `on_parliament_debate_reset`.

## Other choices the native views make

- **Faction panel.** `0x10c2b70` starts with the player's tag (or the
  country in view) plus `_faction_view`. Government checks can replace
  that candidate with `merchant_republic_faction_view` or
  `revolutionary_republic_faction_view` before lookup. A miss selects
  `default_faction_view`. The view stores one window at `+0xa0`, binds
  `close_button` and finds `factions_listbox`. Separately it binds scripted
  controls. `0x10c3670` walks the country's factions at `+0x2198` and
  creates `faction_entry` rows. `0x10c3a70` binds `faction_boost` to
  [the usual monarch point spending](power-spending.md) at `0x10c42e0`.
  At `0x10c3ed2` the alternative key at definition `+0x3b0` needs both
  a nonzero length at `+0x3c0` and a passing trigger at `+0x338`. It
  replaces the name and description keys only. The tooltip at
  `0x10c4780` distinguishes the row's arrow, icon, value and boost button.
- **Technology rows.** `0x10149d0` iterates the tables from `0x9b240()`
  (`+0x18..+0x20`) and appends each table's name (`+0x10`) to
  `countrytechnologyview_table_`. Only a successful lookup adds a row
  to `tables`. `0x10080a0` keeps the table at `+0x140` and binds
  `tech_research` to `0x1011f90`. `0x10161a0` calls `0x1009b10` for each
  [row refresh](../interface/gui-world-reads.md). The suffixes in
  `countrytechnologyview.gui` match `common/technology.txt` table keys
  (`adm_tech`, `dip_tech`, `mil_tech`). Technology groups such as
  `western` are separate. This does not establish that research or
  simulation supports a fourth table.
- **Church aspects.** `0xff8730` filters the church's
  [aspects](../provinces/religion.md#church-aspects-and-blessings)
  from `0x7f8270`. `0xfdcbe0` appends the state religion's string at
  `+0x90` to `countryreligionview_aspectitem_`. Shipped suffixes are
  `protestant`, `hussite`, `jewish` and `anglican`. The row binds
  `pick_aspect`, with eligibility at `0xfdd320`, click at `0xfdcf90`
  and confirmation at `0xfdb620`. Agree calls `0xfdc0f0`. A matching
  row does not establish a new religion-specific panel.
- **Imperial reforms.** In the [Empire's view](empires.md),
  `0x115cbb0` appends each distinct `gui_container` from `0x702140` to
  `reform_container_` and looks up that container. It passes one of
  two fixed row names, `hre_reform_entry` and `hre_reform_entry_emperor`,
  to `0x1164790`.
- **Estates.** `0xf286e0` fills `crown_land_interactions` from the
  [interaction database](government.md) at `0x728430()`. Each definition
  gets the same `crown_land_interaction_item` template (`0xf26c50`) with
  `interaction_button` bound to `0xf27270`. Similarly `0xf259c0` uses
  `estate_privilege_item` and looks up `privilege_button`. Content can
  change the operations offered without changing these template names.
