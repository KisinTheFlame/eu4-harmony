# Search and filter boxes

Baseline 1.37.5 (`9ad3efe1…`). All addresses are RVAs. The game paths below come from static decompilation and disassembly of `eu4.exe`. Search dependency points live in `core/text/src/unicode/search.rs` and the corresponding page adapters under `core/panels/src/`.

## 1. Shared text helpers

The game's search boxes normalize text with ASCII lowercasing `0x15503f0(buf, len)` and optional accent folding `0x1704d70(std::string*)` (replaced by Harmony in `core/text/src/unicode/strings.rs` to fold both Windows-1252 and UTF-8 Latin-1 accents while keeping other UTF-8 intact), then test byte substrings with `0x17061a0(haystack, haystack_len, pos, needle, needle_len) -> usize` (returns `usize::MAX` / `-1` on miss).

## 2. The Find / Goto box (`CGotoBox`)

Window `"goto_box"` in `interface/goto.gui` (`"goto_edit"`, listbox `"provinces"`, `"exact_checkbox"`). The same class (`0x508` bytes, vtable `0x1d5ff00`, ctor `0x11427b0`) is used in three places:

- **In-game (`CInGameIdler`)**: constructed at `0x803270` (`+0x1428`), toggled via `0x80ddd0`.
- **Lobby / Game Setup**: constructed at `0x1108700` (`+0x2cb8`), toggled via `0x11388f0`.
- **Nudge editor**: constructed at `0x1256720` (`+0x2340`), toggled via `0x1259990`.

### Candidate gathering and execution

On each edit change (`0x1144190`), the main thread first tries `atol(input)` for a direct numeric province ID shortcut (checked against visibility `0x1143890`). Otherwise `StartSearch` (`0x1143940`) clears the embedded `CGotoBoxSearchList` at `CGotoBox + 0x4e8`, populates a vector of `0x90`-byte candidates, and dispatches `CGotoBoxSearchList::Search` (`0x1141e00`) on the worker thread pool (`0x1713df0`, handle at `CGotoBox + 0x4d8`; re-search pending flag at `+0x4e0`).

`CGotoBoxSearchList` layout (at `CGotoBox + 0x4e8`):

| Offset | Type | Meaning |
|---|---|---|
| `+0x00` | `GotoEntry*` | `begin` |
| `+0x08` | `GotoEntry*` | `end` |
| `+0x10` | `GotoEntry*` | `cap` |
| `+0x18` | `u8` | `has_exact_match` (`CGotoBox + 0x500`) |

One `GotoEntry` (`0x90` bytes):

| Offset | Type | Meaning |
|---|---|---|
| `+0x00` | `i32` | `score` (sorted ascending) |
| `+0x04` | `i32` | `province_id` (`> 0` for province; `0` for country/area) |
| `+0x08` | `CCountryTag` | country tag (`byte 7 != 0` for country) |
| `+0x10` | `std::string` | `area_key` (non-empty for land area) |
| `+0x30` | `std::string` | `display_name` (raw game text) |
| `+0x50` | `std::string` | `normalized_name` (`fold(tolower(display_name))`) |
| `+0x70` | `std::string` | `normalized_dynamic_name` (provinces only; empty if none) |

Candidates are appended in stable order:

1. **Provinces** (`0x1141380`, `type = 0`): all IDs `1..num_provinces` passing `0x1143890` (includes land, sea zones, lakes, wastelands; hides Terra Incognita in-game, not Fog of War). `display_name` comes from `[prov+0x28]+0x10` (already overwritten with dynamic province names by `0xa263d0` when enabled). `normalized_dynamic_name` unconditionally queries `0x47f380` (dynamic name by owner tag / owner culture / culture group from `common/province_names/*.txt`, `0x47dfb0`), which equals `normalized_name` whenever dynamic province names are enabled and the province was not manually renamed.
2. **Countries** (`0x1141780`, `type = 1`): existing countries with a visible capital; name from `0x2892a0`.
3. **Land areas** (`0x1141ab0`, `type = 2`): non-empty land areas whose first province passes `0x1143890`; name from `area + 0x68`. Regions, superregions, trade nodes and sea areas are not included.

### Vanilla matching and Harmony's replacement

In vanilla `0x1141e00(list, raw_query, exact)`:

- Empty query clears the list (`0x1144d50`).
- **Fuzzy mode (`exact == 0`, default)**: keeps every candidate, scoring `-3` (case-sensitive exact `display_name`), `-2` (normalized exact when `len > 2`), `-1` (normalized substring when `len > 2`), or byte-level Levenshtein distance `0x171f880` (`>= 0`, also checking `normalized_dynamic_name` with `+1` penalty).
- **Exact mode (`exact != 0`, `"exact_checkbox"` checked)**: keeps entries matching `normalized_name == norm_query` or `0x17061a0(normalized_name, raw_query) != -1` (comparing folded lowercase `normalized_name` against unfolded `raw_query`), erasing misses via `0x1145070` and `0x95660`, without writing `entry.score`. Because `0x1141380`, `0x1141780`, and `0x1141ab0` leave `entry.score` (`+0x00`) uninitialized on the stack, vanilla's subsequent sort orders exact-mode ties by residual stack bytes.
- Stable-sorts by `score` (`0x11456e0` / `0x1145e40`). `CGotoBox::Update` (`0x1142fb0`) reads only the sorted order (capping display at `50` / `0x32` rows) and `has_exact_match`.

**What Harmony does** (`core/text/src/unicode/search.rs`): replaces `0x1141e00` (and shares `GotoMatcher` with in-game snapshot search in `core/world/src/domain/dialogs/finder.rs`). On empty queries it delegates straight to vanilla (`0x1144d50`). Otherwise it deterministically scores literal exact (`-6` raw / `-5` accent-folded), accent-folded substring (`-4`), Simplified Chinese pinyin tiers (`-3` exact / `-2` prefix / `-1` substring, active only when the player language is Simplified Chinese), and vanilla byte Levenshtein `>= 0` in fuzzy mode. In exact mode it keeps only literal and (in Simplified Chinese) pinyin hits, destroys dropped entries' four `std::string` fields via `0x95660`, compacts in place, and stable-sorts by `score`.

## 3. Other single-player text filter boxes

None of the other UIs share `CGotoBoxSearchList`; each calls `0x17061a0` directly on lowercased text:

- **Diplomacy country list** (`countrydiplomacyview.gui` `"sort_search_edit"`): `0xf160d0` stores `fold(tolower(input))` at `view + 0xa78`; `0xefc090` filters discovered countries via `call 0x17061a0` at `0xefc38f` (checks `eax != -1` at `0xefc394`).
- **Ledger country filter** (`ledger.gui` `"ledger_text_filter"`): `CLedger::IsCountryFiltered` (`0x11985a0`, shared by [seven row builders](#4-ledger-country-filter)) filters countries via `call 0x17061a0` at `0x11989ba` (checks bit 31 of `eax` at `0x11989bf`).
- **Message settings search** (`menubar.gui` `"menu_message_settings"` `"search_edit"`): `0x8254f0` splits the query on spaces and lowercases each token; `0x8259b0` requires every token to match via `call 0x17061a0` at `0x825aa2` (checks `eax != -1` at `0x825aa7`).

**What Harmony does**: jumps out of the three `call 0x17061a0` sites (`0xefc38f`, `0x11989ba`, `0x825aa2`) to a shared helper that runs the exact same byte substring search first and, in Simplified Chinese only, falls back to pinyin substring matching (ignoring query spaces in diplomacy/ledger; preserving split-token matching in message settings).

## 4. Ledger country filter

The constructor (`0x117be40`) has 18 registrations of the seven functions that call `0x11985a0`. The page descriptor constructor (`0x117aed0`) stores the row builder at `+0x18`. The current page refresh (`0x118c190`) rebuilds the list of filter controls if its size changed and manages visibility before page-specific work. Registrations can be conditional. A position in the constructor does not establish the page number in a session.

| Row builder | Registrations | What the game does around the filter |
|---|---:|---|
| `0x1198a90` | 11 | Walk active countries, skip three special indices, check capital discovery and append countries. |
| `0x119ad20` | 2 | Score pages walk the full country table, including some landless countries with scores. |
| `0x119cbd0` | 1 | Technology walks active countries and checks capital discovery. |
| `0x11956c0` | 1 | Global province overview checks owners, applies further restrictions, sorts provinces and emits at most 100. |
| `0x119d050` | 1 | Advisors resolve and update references in the viewer's pool first, then test up to three positions per included country. |
| `0x119d7a0` | 1 | Leaders filter before checking capital discovery, then test individual leaders. |
| `0x11af130` | 1 | Centers of trade check province discovery and filter by owner. |

The predicate returns true to omit a candidate. It resolves the player or [country in view](../countries/countries.md) through the country manager and always keeps that object by pointer equality. For every other candidate it reads the entries of the ledger's list box at `0x1198614` (`+0xe0`, virtual method `+0x58`). The expected count is six plus one if the check at `0x1198627` calls `0x6eaa10` on the ledger's idler (`+0x28`) and gets true. A count mismatch at `0x1198640` ignores the boxes. Each row's method at `+0x30` reads the checked byte. Checked boxes form a union in this order:

1. The viewer's allies (`+0x19b8`), rivals (`+0x2248`), war enemies (`+0x1b88` at `0x1198701`) and war allies (`+0x1bc0` at `0x1198755`), compared by tag index. Rival nodes hold the tag at `+0x10` and next at `+0x28`. The other lists have the tag at zero and next at `+0x10`. The filter controls themselves also link at `+0x10` (`0x11986e5`).
2. Nonnegative and negative [opinion](../diplomacy/diplomacy.md) of the candidate toward the viewer. Read the signed 16-bit cached value (`+0x2380`) at the viewer's tag index or zero beyond the end.
3. Human players, when the seventh row is present. A nonzero entry by candidate index in the world's vector at `+0x1d48` qualifies. An empty vector admits everyone.

With no boxes checked, every candidate passes the group test. Otherwise at least one checked group must match. At `0x119888f` the game finds `ledger_text_filter` in the window at ledger `+0x38`. It copies the edit text up to its first NUL and lowercases it. A nonempty query searches the lowercased country name from `0x2892a0` with all three flags clear. Neither string undergoes accent folding.

The [ledger reader](../../../core/world/src/domain/builders/ledger.rs) publishes country names and group membership with the rows. During the [interface pass](frame-lifecycle.md#page-values-during-a-native-refresh), the [ledger window](../../../core/panels/src/builders/ledger.rs) applies the selected groups and search text to those values. The viewer always passes. Other countries must match at least one selected group when any are selected, and must match the search when it is active. Simplified Chinese enables pinyin matching.
