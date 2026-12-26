# Scripted GUI hosts, scopes and button commands

A host window supplies the live elements and the selection. A definition in
`common/custom_gui` supplies the script. For example, vanilla
`interface/countrymissionsview.gui` puts a `guiButtonType` named
`select_current_branch_batch_1_missions` with `scripted = yes` inside
`countrymissionsview`. The matching `custom_button` in
`common/custom_gui/mission_previews.txt` supplies its `potential`, `trigger`,
`effect` and `tooltip`. A mod can add descendants, including windows inside
ordinary windows. The paths below start at existing hosts. They provide no
way to create an independently opened top-level window from a `custom_window`.

## What gets bound

The database loader `0x208620` gets the scripted GUI database
(`0xdc6890`, pointer at `0x242bee0`) and passes the `/custom_gui` path to
`0xdc6aa0` at `0x20e747`. Its file reader calls `0xdc70d0`, which stores
definitions by kind. The window instance points at its GUI definition
at `+0xe0`. The two sets meet by name during refresh. `0xdc6890`
initializes the database on first use. All four lookups read the global
pointer and compare the name in `rdx` with each definition's string at
`+0x10` by length and bytes. The first match wins. A miss logs the
undefined name and returns null. The lookup takes no host identifier.
The simulation thread uses the same lookups for
the names the interface found in each live window.

| Script kind | Names in the GUI definition | Window lookup slot | Script lookup | Pointer array in the database |
| --- | --- | --- | --- | --- |
| `custom_button`, `custom_shield` | `+0x2a0` | `+0x70` | `0xdc5e30` | `+0x08` |
| `custom_text_box` | `+0x2b8` | `+0xa0` | `0xdc60b0` | `+0x20` |
| `custom_icon` | `+0x2d0` | `+0xd0` | `0xdc6330` | `+0x38` |
| `custom_window` | Child list at `+0x240` | `+0x180` | `0xdc65b0` | `+0x50` |

The first three name arrays have data at array `+8`, count at `+0x14`
and 0x20-byte entries. Child links advance through `+0x28`.

`0xdecf00(window, receiver)` visits each scripted button and recurses
into child windows with the same receiver. Binding stores no selected
country or province in the button.

| Site in `0xdecf00` | Binding and resumption |
| --- | --- |
| `0xdecf55` | After window slot `+0x70` returns a non-null button in `rax`, the framework records it with the current window in `rsi`, even before the first refresh. It reproduces the load of `[rax+0xd0]` into `rcx`. |
| `0xdecf5c` | Test the list head in `rcx`. Follow links at `+0x10`, comparing each node's first pointer with the receiver in `rdi`. Only a miss adds it through slot `+8` on `button+0xc8`. |
| `0xdecf7f` | Advance the name in `rbx` by 0x20 and compare with the end in `rbp`. The framework resumes here if it cannot record the button, skipping installation of a receiver it could not identify. |

**Button lifetime.** The deleting destructor `0x10b5670` calls
`0x15ae130(button)` before optionally freeing the allocation. The same
base destructor is called by `0x15ad910`, `0x15f28f0` and `0x15fabd0`.
It replaces the virtual tables, retires the nodes at `+0x290` and
(if present) `+0x188` through `0x14db6a0`, clears both pointers, destroys
owned strings and continues at `0x15938f0`. At both destructor entries
the framework observes `rcx` before teardown. It drops retained tooltip
state and, for scripted controls, removes the registration and expires
the host's bindings. This must tolerate both observations of one button.
Reuse of the same address and name cannot preserve a press or hover.

## Where the scope comes from

The host passes a player tag (`FROM`), an optional country tag and a
province ID separately to refresh (`0x149bd50`) and to the window tooltip
helper (`0x149af80`). Each builds fresh [scopes](triggers.md#the-scope).
A country with its valid byte set wins as `ROOT`, then a nonnegative
province ID, then `FROM`. The usual empty pair is the invalid `---` tag
and `-1`. Some hosts keep a player tag on the panel. Others read it from
the game at the point of use, as in `0x763810`, which chooses the country
in view at `+0x1e68` when `+0x1e66 == 7` and `+0x1e6f != 0`, otherwise
the tag at `+0x1e60`.

The table counts native host paths, grouping faction variants together.
`common/custom_gui/example.txt` lists 26 groups. In 1.37.5 the binding
and refresh calls also cover `topbar`, `colonisationpanel` and `siege`,
giving 21 player, two target country and six province paths. Names follow
the shipped `.gui` files. Bind, refresh and tooltip are the calling
functions. Click is the function the host registers. Many small click
functions end in a jump to the shared helper and can be missed by a
direct caller search.

In the executable, `0x149bd50` has 26 calls and four jumps, including one
recursive call. Of the 30 calls to `0x149af80`, one is recursive and two
are in the state window, leaving 28 distinct hosts. These are supported
paths. In the shipped files, all 33 `scripted = yes` declarations found
under `interface/*.gui` are buttons in the missions view. Their 33 distinct
names match the 33 definitions in `mission_previews.txt`. The examples of
the other kinds in `example.txt` are comments.

| Host window | ROOT | Bind | Refresh | Tooltip | Click |
| --- | --- | --- | --- | --- | --- |
| `ages_view` | Player | `0xdeb070` | `0xdeb980` | `0xdec390` | `0xdeade0` |
| `celestial_window` | Player | `0xe25f30` | `0xe27b60` | `0xe27c90` | `0xdeade0` |
| `countryeconomyview` | Player | `0xeb3500` | `0xeb4280` | `0xec1aa0` | `0xeb7800` |
| `countrycourtview` | Player | `0xed1090` | `0xed1ad0` | `0xed6d90` | `0xed6d50` |
| `countryestatesview` | Player | `0xf27850` | `0xf28e00` | `0xf29710` | `0xf24ae0` |
| `countrygovernmentview` | Player | `0xf33860` | `0xf35910` | `0xf3a8a0` | `0xf34850` |
| `natives_window` | Player | `0xf49fd0` | `0xf4a4f0` | `0xf4bba0` | `0xdeade0` |
| `countrysubjectview` | Player | `0xf4fc10` | `0xf50d20` | `0xf53210` | `0xf4f770` |
| `countrystabilityview` | Player | `0xf85130` | `0xf871a0` | `0xf8a4d0` | `0xf84820` |
| `countryideasview` | Player | `0xfa65d0` | `0xfa6b90` | `0xfa8b40` | `0xdeade0` |
| `countrymilitaryview` | Player | `0xfaedc0` | `0xfafb40` | `0xfb4d30` | `0xdeade0` |
| `countrydecisionsview` | Player | `0xfcaa70` | `0xfcadf0` | `0xfce800` | `0xfcaa30` |
| `countryreligionview` | Player | `0xfe5850` | `0xfe8190` | `0xfee1d0` | `0xfe55d0` |
| `countrytechnologyview` | Player | `0x10149d0` | `0x1015e50` | `0x1016390` | `0x1014970` |
| `countrytradeview` | Player | `0x101f7a0` | `0x10215a0` | `0x1024c40` | `0x1026f40` |
| `*_faction_view` | Player | `0x10c2b70` | `0x10c35e0` | `0x10c3380` | `0xdeade0` |
| `hre_window` | Player | `0x115ad20` | `0x115b7e0` | `0x115efe0` | `0xdeade0` |
| `parliament_window` | Player | `0x12bf3a0` | `0x12c1520` | `0x12bfa40` | `0x12bf6c0` |
| `papacy_window` | Player | `0x12c9cb0` | `0x12d30e0` | `0x12d0ae0` | `0x12c9b70` |
| `reforms_window` | Player | `0x139dda0` | `0x139e0a0` | `0x139ef00` | `0x139fc00` |
| `topbar` | Player | `0x1431a80` | `0x1435530` | See below | `0xdeade0` |
| `countrydiplomacyview` | Target | `0xef8bb0` | `0xefa000` | `0xf0eef0` | `0xf0eed0` |
| `countrymissionsview` | Target | `0xfc2a80` | `0xfc4650` | `0xfc4fc0` | `0xfc2a60` |
| `colonisationpanel` | Province | `0xe30460` | `0xe31a50` | `0xe340d0` | `0xe395a0` |
| `state_window` | Province | `0x1344680` | `0x13468d0` | `0x134b230` | `0x1343c10` |
| `province_window` | Province | `0x136c0d0` | `0x1373fd0` | `0x1379580` | `0x136d620` |
| `buildings_window` | Province | `0x138dc80` | `0x1390880` | `0x1393710` | `0x138dc30` |
| `siege` | Province | `0x13ac580` | `0x13ad9c0` | `0x13b09e0` | `0x13ac970` |
| `TradeNodeInterface` | Province | `0x13d1720` | `0x13cfb60` | `0x13d1d90` | `0x13d1a10` |

- **Target country.** Diplomacy reads the target at panel `+0x138` and
  `FROM` at `+0x148`. Missions reads them at `+0x1d0` and `+0x1d8`.
  For example, the missions refresh, tooltip and click paths read this
  pair independently at `0xfc4669`, `0xfc5075` and `0xfc2a60`.
- **Province.** The province pointers are at host `+0x560` for colonization,
  `+0x958` for the state window, `+0x20` for the province window, `+0x58`
  for buildings and `+0x48` for a siege. The ID is at province `+0x20`.
  Colonization and siege clicks return when the pointer is null.
  The trade node view follows `+0xf8` then `+0xa8` and uses the
  [node's location province](../provinces/trade.md) at node `+0xdc`.
- **State window.** Binding and refresh use the `state_window` child found
  by `0x1353790`. The tooltip starts at the enclosing window at `+0xa0`.
  It tries the province if present (`0x134b328`) and, if absent or
  unhandled, tries the player (`0x134b3d7`).
- **Top bar.** The [constructor](../interface/window-construction.md)
  stores `0xdeade0` at `+0x480` (`0x1431448`–`0x143144f`). Binding passes
  the receiver at `+0x440` and the window at `+0x658`. No top bar call to
  `0x149af80` was found. The general tooltip dispatcher `0xb7caf0` has
  a separate fallback after the registered windows decline the element.
  It checks the scripted flag through `0xb89190` and calls `0x149b6d0` at
  `0xb7f54d` with player scope. This helper tries button, text box and icon
  definitions by name. Which individual top bar elements reach this path
  has not been verified in play.

### Changing the country in the missions view

Binding ends with a call at `0xfc319d` to `0xfc31f0`. It puts the player
or country in view into **both** fields at `0xfc3222` and `0xfc3229`.
The country list builder `0xfc47c0` finds `country_mission_button` in
each entry, adds the receiver at page `+0x260` and writes the country
index to button `+0x10` at `0xfc4e6e`. The constructor `0xfc2620` installs
`0xfc5640` on this receiver at `0xfc2895`. That function follows the
index through the country manager and copies the tag at country `+0x20`
to page `+0x1d0` at `0xfc5688`, leaving `FROM` alone. It copies the
selected mission data, calls `0xfc4530` and `0xfc3c90`, then jumps to
`0xfc47c0(page, 1)`. This is a local selection, separate from a scripted
button click.

The [page refresh](../interface/gui-world-reads.md#country-pages)
`0xfc4650` calls slot `+0x48` (`0xfc4690`) before `0xfc47c0(page, 0)`
and `0x149bd50`. A changed player index or a difference between the
page's copy and the target's mission lists (counts and pointer entries)
calls `0xfc31f0` at `0xfc477a`, resetting the selection before scripted
controls read it. The country button and the scripted controls use
different receivers even when both refer to the same country.

## Refresh and hover

The button constructor `0xdc5cd0` calls `0xdc5b80` and through it
`0xdc5a70`, then takes the address of `trigger` at `0xdc5cf2`.
A button contains two [trigger blocks](triggers.md#the-trigger-object).
Each has a child array at block `+8` and a reader interface at block
`+0x38`. These offsets all refer to the same button definition.

| Clause | Block | Child pointers | Count | Reader |
| --- | --- | --- | --- | --- |
| `potential` | `+0x30` | `+0x38` | `+0x44` | `+0x68` |
| `trigger` | `+0x100` | `+0x108` | `+0x114` | `+0x138` |

`0xdc74e0` reads `trigger` and the effect block at `+0x178` and delegates
the common fields including `potential` to `0xdc7560`. Refresh evaluates
each child through slot `+0x30` until one fails. A failed `potential`
hides the button and skips the rest of its update. Otherwise `trigger`
sets whether the button is enabled. The two inlined loops at
`0x149bfff` and `0x149c05d` use the same child order, scope and early
exit rule as `0xb98200(block, scope)` on the respective blocks.
See [what scripted conditions can
read](../interface/gui-world-reads.md#scope-of-scripted-conditions).

### Values and writes during refresh

The host arguments determine the initial scopes. The definition kind
and name select the script. Refresh returns no collection of results.
It reuses one pair of scopes for the controls of a window, writing to
each live element as it goes. A missing element or definition leaves
that element untouched. A failed condition can actively hide it.

At `0x149bd50` the framework reads the window, `FROM`, target and province
from `rcx`, `rdx`, `r8` and `r9d`. A null window returns immediately.
The OS main thread collects live names and child windows in the game's
order. The simulation thread evaluates
their definitions with one scope pair per visited window. The interface
looks up the live elements again and checks the names in order before
applying each result from the publication.

| Element | Lookup in `0x149bd50` | What refresh does with it |
| --- | --- | --- |
| Button or shield | Window definition and button array at `0x149bf64`, live lookup at `0x149bfa0`, script lookup from `0x149bfb8` | On failure of `potential`, slot `+0x2f8` hides and sets button byte `+0x100`. On success (`0x149c012`), `+0x300` (`0x15938a0`) clears it and `+0x88` shows the button **before** the trigger result goes to `+0x80`. Definition slot `+0x40` at `0x149c076` selects shield or ordinary frame. |
| Text box | Name array at `0x149c1f0`, live lookup at `0x149c210` | Failure at `0x149c791` calls `+0x90` and sets byte `+0x19c`. Success at `0x149c271` clears it, calls `+0x88` and moves the expanded game text into element `+0x170` through `0x152ae10`, which updates the renderer and scrollbar. |
| Icon | Name array at `0x149c2f3`, live lookup at `0x149c329`, name in `rdx` for script lookup at `0x149c340` | Failed `potential` calls `+0x2f8` at `0x149c7aa`. Success at `0x149c383` clears the prohibition and shows the icon before setting its frame. |
| Child window | List head at `0x149c3d9`, lookup with third argument 1 at `0x149c3f0`, test of definition byte `+0xd8` at `0x149c40f` | For a scripted child, compare visibility at `+0xf5` with the result of `potential`. Show at `0x149c461` or hide at `0x149c7bb` through the interface at `+0x30` only on a change. Failure or a missing script skips the entire subtree. |

An ordinary child or a passing scripted child gets a fresh recursive
call at `0x149c488` with the same host arguments. The loop advances at
`0x149c48d`. Thus the result of a child's own conditions alone does
not say whether refresh visited it.

The icon lookup saves its result in `r14` at `0x149c32f`. In the child
loop, `0x149c41f` calls the window database lookup, `0x149c42f` skips a
missing script, and `0x149c494` tests the next link in `rax`.

**Frames.** After the visibility calls, ordinary buttons and icons pass
the signed result of `0xdc78c0(definition, scope)` to slot `+0xa8`. The
button method stores all 32 bits and passes the signed low 16 bits to
the sprite. A nonempty `frame_variable` at definition `+0xe0` takes
precedence for a country or nonzero province scope. The
[variable lookup](../interface/gui-world-reads.md#scope-of-scripted-conditions)
returns zero for a missing key. The game divides by 1,000 with truncation
toward zero and returns immediately, even for a miss. Without that path,
it walks the 0x90-byte clauses at `+0xd0` (count `+0xdc`). It returns
the first nonnegative number with no conditions or passing conditions,
defaulting to zero.

**Shields.** The shield reader `0xdc7ab0` stores the flag ID for
`global_event_target` at definition `+0x1b8` and `open_country` at
`+0x1b0` (default true). Slot `+0x48` (`0xdc7bf0`) takes no host scope.
It calls `0x76f3e0`, which searches the world's 0x28-byte records at
`+0x23d0` by 16-bit ID at record `+0x24`. A miss logs an undefined event
target and returns a fallback record. The getter copies the tag at
record `+0x14` to the caller's output, using `---` for a null pointer.

In `0x149bd50`, `0x149c0ca` saves the helper from `+0x58` of the in-game
idler at `world+0x1e00`. At `0x149c0d3` the game reads `open_country`
into `r14b` and calls the tag getter. At `0x149c0fc` it passes the tag
followed by bytes 1 and 0 to the [shield setter](../interface/gui-drawing.md#masked-shields)
at button slot `+0x218`. Slot `+0x1b0` receives the original signed index
even if another country supplies the design.

The framework uses the GUI's idler for the same receiver changes on
`button+0xc8`. At `0x149c120` the game adds or removes the
[country click receiver](../interface/message-pop-up-actions.md) at
`helper+0x278` according to `open_country`. At `0x149c17f` it checks
`helper+0x358`. Only when adding that receiver does it enable right clicks
through slot `+0x170` at `0x149c1aa`. Both paths repeat the clear and
show calls at `0x149c1b8`–`0x149c1ca`. Neither receiver replaces the
host's scripted button receiver.

### Text and hover

Text boxes use the element name as the localisation key. Hover uses the
definition's key at `+0xa8`. Both pass the lookup result from `0x14b34a0`
to `0xb78d50` with a formatter built by `0x1face0` and linked to the
current scope. The expanded game text survives the scope. Inside
brackets the formatter follows dotted names through `0x1fbab0`, which can resolve live countries,
provinces and event targets. In `0x1fb2f0` a matching customizable
localisation definition can call `0x46f740` to test conditions, take
the first match or choose by weights using scope `+0x38`, then look up
and expand the selected text recursively.

**Scope and string lifetime.** Refresh and hover initialize the three
random words of each scope to zero, as in `0x94590(scope, tag, province, 0)`.
They link the root's `+0x18` to a separate player scope. The formatter
constructor `0x1face0` sets kind `+0x28` to `0x11` at `0x1fad09` and
calls `0x1fcd00`, which clears the current object at `+0x30` at
`0x1fcd02`. Refresh and hover set the kind to zero and point `+0x30`
and `+0x338` at the root (`0x149bf05`–`0x149bf5d`, `0x149b15e`–`0x149b1b5`).
The simulation thread sets these fields on first use of the formatter
and copies out the expanded bytes before releasing the strings.
`0xb78d50(formatter, out, input)` takes ownership of the input string
through formatter `+8`. The callers destroy that field when done.
Formatter slots `+0x10` and `+0x18` (`0x1fcf70`, `0x1fd040`) save and
restore its current kind and object pointers across bracket expressions.
In a nonzero kind, `0x1fb715` uses the linked scope if present. Only a
missing link takes the seed switch or clock path at `0x1fb743`. Weighted
selection at `0x46f9f1` passes the word from scope `+0x38` to
`0x17129b0`. This selector uses its arguments alone. It does not draw
from the [global generator](../day/random.md). That finding does not
cover arbitrary trigger or effect methods.

`0x149af80(window, out, hit, FROM, country, province)` tries the hovered
name against the window's button, text box and icon arrays in that order,
then searches children if unhandled. The text box and icon paths share
the load of the tooltip key at `0x149b3d9` from `[rax+0xa8]`. The search
does not repeat the ancestor visibility tests. The caller gets a handled
flag and game text at output `+0`. Only buttons (including shields)
also write the delayed string at `+0x20`. Both this helper and the
name-only fallback build that string from trigger lines, a paragraph
break after nonempty lines and the effect description. Unlike refresh,
`0xb97cd0` here tests each direct trigger child and asks for its text
even after an earlier failure.

**The first hover in the missions view.** At `0xfc2f5c` binding assigns
`country_view` through window GUI slot `+0x118` (`0x154a7f0`). The
[visitor](../interface/window-visibility.md) `0x154e500` applies
`0x15f5e70`, which forwards the same slot to elements. The button method
`0x1552930` writes the string at button `+0x38`. On the manager path
`0x81f020` → `0xb81870` → `0xb7caf0`, the test at `0xb7d23b` sends
`country_view` to `0x81f620`. When a country page is open, `0x81f65c`
calls the selected page's slot `+0x60`. Missions (`0xfc4fc0`) first
offers the hit to a matching mission entry, then calls `0x149af80` if
unhandled. Scripted buttons on this path use the page's current target.

For a button, `0x149b248` expands the main text. The same call to
`0x149af80` builds the delayed part with `0xb97cd0(definition + 0x100, out,
scope, 0, 0, 0)` at `0x149b2a2`. At `0x149b31a`, `0x1705610` completes
two trailing line feeds on nonempty text in `r13`. At `0x149b31f` the
game takes effect block `+0x178` and its slot `+0x58`. The call at
`0x149b376` passes the same scope, zero indent, an empty prefix and two
zero arguments. The callee consumes the prefix.

Even if the page returns empty text, `country_view` bypasses the player
fallback at `0xb7f54d`. The unconditional jumps at `0xb7d260` and
`0xb7f28a` take the result through the string move and on to trimming
the main and delayed strings at `0xb81422` and `0xb81444`.
[Tooltip presentation](../interface/panel-entry-text.md#final-tooltip-content)
trims the main text again at `0x1415c2f` and decides whether to extend it.
When the delay has elapsed or the other camera is on, a nonempty
delayed string makes the game append the separator at `0x1415cb0`
and the trimmed delayed text at `0x1415cdc`. An unchanged hit skips
the timer reset in `0x1415390`, but still runs provider selection.

**Temporary event targets.** Descriptions share a vector on the world
at `+0x23e8` (begin), `+0x23f0` (end) and `+0x23f8` (capacity end),
separate from the global event targets used by shields. For example,
the description method `0x690330` for `SAVE_EVENT_TARGET_EFFECT` calls
`0x76fc70` to update or append a 0x28-byte country or province record.
The scope resolver `0x6fde10` can look it up through `0x76f9b0`.

The button's effect description (slot `+0x58`, `0x5ede10`) increments
the global depth at `0x233fe40` and decrements it on return. At depth
zero the scripted GUI's separate `FROM` leads to `0x6fb0e0`. It follows
`+0x18` to the self-linked scope, stopping without cleanup if the depth
argument exceeds 100. `0x6fb0f9` and `0x6fb100` copy scope `+0x98` to
`+0xa0`. `0x6fb10e` starts the same reset of world `+0x23f0` to
`+0x23e8`. The simulation thread also resets both ends on exit from
button description, including failure. These shared writes give no evidence
that hovering changes the outcome of play.

**A description can rewrite a trigger.** The shipped effect
`mal_mansa_musa_visit_effect` in
`common/scripted_effects/03_scripted_effects_for_mission_rewards.txt`
uses a [trigger switch](triggers.md#scope-names-and-trigger-switches)
with `on_trigger = has_country_flag`. This is an example of an effect
available to scripts, not one of the mission preview buttons. Its
description calls the shared trigger's token reader at `0x69f0a8` and
tests it at `0x69f0b5` for each case up to the first match. Token
`0x29cb` at `0x20a6100` leads through factory case `0xb8c7df` and
`0xba8570` to vtable `0x1cfbd00`. For a plain flag name, slot `+0x38`
(`0xc49520`) clears the string at trigger `+0x70`, calls the
[flag ID lookup](scripts.md) at `0xc496df` and stores the ID at
`+0x68` at `0xc496e4` before slot `+0x30` (`0xc49dc0`) tests it.
The same object is used during execution (`0x69ef60`). The lookup
can register a missing name, but the file reader `0x69edf0` already
calls the token reader for each case. No new registration on hover
has been demonstrated.

## What a click sends

Of the 22 distinct click functions in the table, 19 end in jumps to
`0x149ae80` and parliament calls it. The helper reads the button name
through element slot `+0xa0`. With neither a valid target country nor
a nonnegative province ID, it copies
`FROM` into the target tag. The shared player handler `0xdeade0` and the
papacy handler `0x12c9b70` go directly to the same command constructor
`0x998d0` with both tags equal and province `-1`. All three post through
`0x14ca2d0`.

The framework takes the button in `rdx` at host receivers that would
construct the command or read simulation state, and in `rcx` at
`0x149ae80`. The latter takes `FROM`, target and province
in `rdx`, `r8` and `r9d`. A null button returns immediately.

| Host receiver | Native selection before posting |
| --- | --- |
| `0xdeade0`, `0x12c9b70` | Both read the viewer directly from the world at `+0x1e60` or `+0x1e68`. |
| `0x1014970`, `0x12bf6c0` | Technology follows the viewer index through the country array to the tag at `+0x20`. Parliament asks the object at `+0x28` through slot `+0xa0`. Both pass an invalid target and province −1. |
| `0x1343c10` | State uses `FROM` at `+0x9a0` and the selected province. |
| `0xe395a0`, `0x136d620`, `0x138dc30`, `0x13ac970`, `0x13d1a10` | Player or country in view and the [host's province](#where-the-scope-comes-from). Trade node uses the location to index the province array and reads the ID at province `+0x20`. |

Missions (`0xfc2a60`) forwards its two page tags and province −1 to
the shared helper. The framework uses those same page fields for the
binding. It submits the bound name and scope as ordered input, preserving
the selection admitted for the press. Without an admitted press it checks
visibility, eligibility and the live name for a bound button. A registered
button without a binding needs a current window scope. Colonization and
siege retain their null checks without following the province pointer.

The command is `click_custom_button` (token `0x3eaf` at `0x231c218`,
vtable `0x1c397d0`, size 0x88). `0xc6a70` copies the payload. The
[written form](commands.md) contains these four values in order
(`0xc34d0` → `0xc7c40` to write, `0xc3480` → `0xc7a40` to read).

| Command offset | Value |
| --- | --- |
| `+0x80` | `FROM` country tag, separate from the command sender at `+0x38` |
| `+0x60` | Button name as a game string |
| `+0x54` | Target country tag |
| `+0x50` | Province ID |

The [command check](command-lifecycle.md) (slot `+0x40`, `0xc3580` →
`0x2c4550`) requires a valid `FROM` tag and a button definition found by
name. It reconstructs `ROOT` from a valid target tag or, failing that,
a nonnegative province ID. It rejects a missing target and evaluates
the button's own `potential` and `trigger` again. It does not walk the
windows containing the button or check their visibility. In this
method the country tests inspect the tags' valid bytes. There is no
separate array bounds check, comparison of sender to `FROM`, or check
of a shield's displayed tag. Script conditions can impose further tests.

Execution (slot `+0x48`, `0xc3590` → `0x2c3fe0`) rebuilds the scopes from
the command, looks up the definition again and calls the effect block's
slot `+0x78`. A selection change after posting cannot redirect the
command through the panel. The host, element pointer and earlier
condition results are absent from the payload.

### A mission preview from refresh to execution

`preview_branch_batch_1_missions_1` and its `_highlighted` counterpart
occupy the same position with different sprites. Their potentials test
`currently_selected_branch` with opposite signs. Both use the same title,
trigger and effect. With mission key `HAB` active for batch 1, the
[branch trigger](../interface/gui-world-reads.md#scope-of-scripted-conditions)
tests `hre_size = 1`. The selected branch test for that key reads
`hab_hre_branch`. The key test itself reads the country flag
`can_choose_HAB_1_branching_missions`.

The click carries the particular button name and the missions view's
two tags. If the ordinary button's potential now fails because the branch
was selected in the meantime, the check drops the command even if the
highlighted button would pass. On success, `preview_mission_branch` in
`common/scripted_effects/02_scripted_effects_preview_missions.txt` clears
the batch's branching flags, runs the branch 1 effect (for this key it
sets `HAB_loc_preview_1_for_1` and `hab_hre_branch`) and runs a hidden
`swap_non_generic_missions`. The next refresh tests both names again.
