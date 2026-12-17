# Diplomatic opinions

EU4 1.37.5. Addresses are RVAs. The country diplomacy view owns a selected
tag at `+0x138`. Its opinions tab is `+0x9b8 == 1`. Two paths refresh
`diploopinion_list` in the view's window at `+0xa0`.

- `0xf0bdc0` dispatches to `0xefc090` at `0xf0be63`. View updates at
  `0xefa000` and `0xefd450` reach it. The sort and filter handler
  `0xf0e2a0` changes the selection and tail-calls the same dispatcher.
- The edit handler `0xf160d0` copies and normalizes `sort_search_edit`
  into the view's string at `+0xa78` and calls the refresh directly at
  `0xf16166`. See [Search and filter boxes](search.md) for byte matching,
  accent folding and Simplified Chinese pinyin.

## Candidate order and filters

`0xefc090` walks the world's active countries (`+0x1d08`, count
`+0x1d14`). It first looks for **any** owned province (IDs at country
`+0x1338`, count `+0x1344`) that passes discovery. The viewer is the
player at world `+0x1e60`, replaced by the valid country in view at
`+0x1e68` in observe mode. A province passes if bit 4 of its byte at
`+0x959` is clear, the viewer is invalid or of kind 7, or the viewer's bit
in the words at province `+0x5e0` is set. A landless country never passes.

The selected tag index is excluded. With a nonempty search, a candidate's
current display name from `0x2892a0` is lowercased, folded and matched at
`0xefc38f`. Remaining candidates are tested against the view's `+0x9ac`.

| Value | Condition for inclusion |
|---|---|
| 1 | `0x1292e0` tests the candidate index in the selected country's neighbor bitset. Words start at `+0x1af0` and the logical bit count is at `+0x1b08`. |
| 2 | The index occurs in the selected country's 16-byte hostile records (`+0x1548`, count `+0x1554`), either index is a special country, or the candidate occurs in the tag vector at `+0x2218` through `+0x2220`. |
| 3 | `0x368560(selected, candidate, 1, 0, null)` grants military access, or a 16-byte record in the relation's list (`+0x80`, count `+0x8c`) matches the relation's other tag index. The relation slot is at `selected->relations + index * 0x48`. |
| 4 | A player in the chain starting at world `+0xa50` has that country index (tag at `+0x24`, next at `+0x60`). |
| Other | No further test. |

The exact meanings of the additional hostile tags and the fallback access
records remain open. Their membership tests above are visible in the code.

## Rows, sort and interaction

The list method at slot `+0x58` supplies rows to reuse in candidate order.
On exhaustion the game constructs another `countryactionentry` with
`0xef1af0`. It calls `0xef3d70` for both reused and new rows. A change
of country index updates the country name, flag and button bindings.
Both full tags are written every time. The selected tag goes to row
`+0x140` and the candidate to `+0x148`.

| Control | Cached signed value | Source |
|---|---|---|
| `country_opinion` | row `+0x150` | candidate's opinion of selected |
| `country_opinion_2` | row `+0x154` | selected's opinion of candidate |

Each direction reads a signed 16-bit value from the owning country's
vector at `+0x2380` through `+0x2388`, indexed by the other tag, with
zero past the end. Only changed values trigger text box writes at
`0x152ae10`. The decimal digits come from `0x1706270`. Positive numbers
start with bytes `a7 47 2b`, all others with `a7 52`. The game then
refreshes the flag and action buttons, removes excess rows and sorts
the list starting at list box `+0xe0`. Nodes here refer to the row's
interface at `+0x38`.

| Sort at view `+0x9a8` | Reverse byte `+0x9b5` clear | Reverse byte set |
|---|---|---|
| 0 | `0xf1bbc0` by ascending name | `0xf1bb20` by descending name |
| 1 | `0xf1bd80` by descending first column | `0xf1bc60` by ascending first column |

The merges `0xf1d450` and `0xf1d350` compare original display bytes with
`0x85f660`. The numeric merges `0xf1d610` and `0xf1d550` compare just
the first column. All take the left node on equality. The order for
ties is therefore the **incoming sort chain**, even when a different
order supplied the rows for reuse. After sorting, `0xefc826` repairs
the previous links and tail with `0x42a2e0`. The refresh restores the
scroll position and invokes native list layout and window updates.

Clicking a row reaches `0xef4550`, which reads the candidate and jumps
to `0xf01870`. Selection checks the viewer's relationship and discovery
of the capital. It can switch tabs, play a sound and change the map.
Hover at `0xef4560` calls `0xe1acc0` for highlighting before testing
which column was hit. Even the name gets this effect. The two opinion
columns call `0x383860` in opposite directions. A fresh breakdown can
[post a command to correct the cache](../diplomacy/diplomacy.md).
These paths stay with native input processing.

## Opening the page and changing countries

The constructor `0xef7b20` sets the tab to 0 (actions). Its initializer
`0xef8bb0` seeds the target from the player or observed country. Opening
through slots `+0x18` and `+0x20` of `0x1d3ac40` (`0xf002c0`, `0xf004a0`)
refreshes the page through `+0x48` and `+0x50`, then selects the stored
target. Closing (`0xf006e0`, `0xf00840`) leaves that target in place.
Opening on a particular country through `0x821420` selects the requested
tag after opening page 4.

Selection writes the viewer at `+0x148`. It switches from actions to
opinions for the viewer and from opinions to actions for another country.
Changing countries refreshes rival and enemy shields. In map modes 5,
8 and 9, selection can also register the capital with the map manager.
The layout update `0xf0dcb0` shows the opinion controls through
`0xf00980`. Tab 2 can switch to the diplomacy feedback map (mode 51)
and another tab can switch back.

### Preparing a closed page

The [page preparation](../../../core/render/src/drawing/panels/diplomacy.rs)
runs while the main thread owns both the interface and the world. It
requires a live player and matching full target tag, a closed root, the
ordinary layout and no feedback tab or feedback map. It temporarily sets
the viewer and opinions tab without calling selection.

- `0xefd450` fills country details and refreshes the selected tab.
  Its map invalidation through `0x6ea0b0` only affects mode 51.
  The relation list refresh `0xf01dc0` clears two bytes at `0xf01e09`,
  country `+0x2884` and page `+0xde8`. Preparation preserves pending
  updates including the [trade scan's third state](../day/country-daily-update.md).
- `0xefa000` updates rivals, force limits, manpower, corruption, spy
  information and scripted controls. A different viewer, invalid or
  special target, or eliminated country can reach selection at `0xefc048`.
  Preparation checks these conditions again before entering this update.
  It preserves the tab refresh byte at `+0x8b0` and skips pages with a
  valid tag at `+0x9c0`. The create-vassal tooltip tests that tag for
  `VASSALPENDING2`. The update can consume it once the country exists.
  The row update `0xf15e00` normally walks both lists through slot `+0x40`
  on each entry. At `0xf15ed0` the prepared page takes the empty action
  list branch to `0xf15ef5`, keeping the opinion walk. This avoids
  evaluating hidden actions from a previous target.
- `0xefc88d` hides the refreshed list if the root is closed. Layout runs
  last to show it. Preparation restores the viewer, tab and pending flags
  even on a failed native call. A nested frame hook can invalidate the
  walk while leaving those temporary writes in place. Restoration checks
  the original draft, world, idler and live window again, and resolves
  the original country before restoring its dirty byte. It cannot start
  another walk. A reset revokes restoration too.

A closed page targeting another country awaits native navigation.
The action path through `0xf0bdc0` can rebuild the actions and write its
group selection back to the world at `+0x2468` through `0xf0c8f2`.
The consequences of each scripted condition and indirect control
update in modded windows have not been established. The opinion list
can hide and show its row windows during preparation. Check for
[hints and sounds](window-visibility.md) when testing repeated refreshes.

## Ownership in Harmony

At each [scheduled refresh](frame-lifecycle.md#page-values-during-a-native-refresh)
the OS main thread reads the target, normalized query and filter. It
samples discovery, localized names, filter records and both opinion
values again, even within the same frame. The selected country's
opinion vector supplies one whole column. Only filter 3 requires a
separate military access check for each eligible country.

The [main thread](../../../core/render/src/drawing/ui/opinions/native.rs)
reuses the last [country table](../../../core/render/src/drawing/ui/opinions/rows.rs)
only when the fresh country data matches. The table holds search keys,
filter membership, formatted columns and sort ranks. An edit or filter
change can reuse the table while computing a new selection, including
row numbers in candidate order and the ranges of tied rows for both sorts.
The last selection also remains valid if the table, normalized query,
filter and any access results match in the current generation. A nested
refresh retires the outer row cursor and takes the native path.

The [row cursor](../../../core/render/src/drawing/ui/opinions/native.rs) at
`0xefc230` checks the viewer (`0xefc182`), target and remaining span
(`0xefc209`, cursor at `[rbp-0x79]`, end at `[rbp-0x11]`). It skips to
the next selected ordinal and puts its full tag in native scratch storage
(`[rbp-0x19]`, also used at `0xefc4f8`). Reuse at `0xefc5e1` and creation
at `0xefc745` both take that tag by value. The native increment at
`0xefc767` still advances from the selected row. Exhaustion goes to
`0xefc78a` to remove surplus rows. A failed check resumes the original
walk at `0xefc23a` after loading the current country and its provinces.

When the country index changes, `0xef3dd3` can copy the sampled display
name through `0x152ad90`, bypassing the second lookup at `0xef3dd9`.
The copy uses the original bytes before search normalization. Native flag
and button binding resumes at `0xef3df5`.

The stores at `0xef3ed7` update both tags on every bind. The first
lookup at `0xef3f0d` reads the candidate's opinion vector bounds
(`+0x2380/+0x2388`) to test the selected country's index. At `0xef41da`
the game caches the first changed value from R12D, reloads both row
tags and looks up the second value. If the first text setter interrupts
the refresh, Harmony resumes at that store with RBX set to the native
string scan's initial -1. This keeps the first text and cache together
and leaves the second lookup to the game. The last changed column always
resumes at the game's store from R14D at `0xef44ba`. Both button updates
still run at `0xef44c1`.

The main thread binds the controls, picks the live sort and direction
and fills each tie range in incoming chain order. It checks the entire
chain before changing any forward links. A mismatch leaves the chain
for the native merge. Layout, scrolling and input remain native.

The closed page and the selected page both enter this walk at `0xefc090`.
An unselected opinions tab returns immediately at the check at `0xefc0b4`
and has no list to sample. A developer build counts an installation only
after validating and linking the whole chain. A rejected capture or
interrupted row walk hands the remaining work back to the game. Native
scroll restoration, layout and hiding on a closed page still run after
a successful installation.
