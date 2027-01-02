# Army orders: from a right click to the route

Baseline 1.37.5. All addresses are RVAs. Read from `eu4.exe` with `core/examples/disasm.rs`, checked again on 2026-11-03. What was checked in the running game is marked "tested", from [Army orders that change nothing](../../research/mechanics-evidence.md) (2026-10-31). What was seen in the running game on 2026-10-26, while regional-combat was developed and before the framework existed, is marked "seen 2026-10-26"; it is not in that log. Everything else was read from the code only. The route query, the route install and the stop themselves are in [routes.md](routes.md).

## From the map input to the army's action

Before adding an object to the selection, `0xad0a90` checks its
`CSelectable` removal byte at `+0x08` (`0xad0a9a`). A nonzero byte
rejects it before the virtual eligibility test at `+0x10`. Harmony
also excludes armies without regiments and fleets without ships
from the [unit publication](../interface/camera.md#units-available-for-selection).

- **The map manager's frame** `0x8137c0` handles input through `0x830fd0` (called at `0x815028`) and `0x816ad0` (at `0x831132`). That code goes on in an entry of its own in the exception directory, at `0x8171e0`, which begins inside a loop and so is no function to observe on its own; it calls the map input `0x116d6c0` at `0x81724f`.
- **The map input** `0x116d6c0` goes through the frame's input list. For a right click (an input whose `+0x18` is 2) it turns the screen position into a province (`0x10a3dd0`), checks that the selection can act there (`0x1170b00`), and calls the selection's action `0xad0ba0`(selection, province, modifiers) at `0x116e3ea`.
- **The selection's action** `0xad0ba0` goes through the selected objects (a list whose node holds the object at `+0` and the next node at `+0x10`). For each it asks the object's method `+0x38`(object, confirmations, province, modifiers); when that says yes it calls the object's action, its method `+0x30`(object, province, modifiers), at `0xad0c29`. Otherwise it may ask the player to confirm cancelling a mission (`CANCEL_DRILLING_MOVE_CONFIRM`, `CANCEL_REBEL_HUNT_MOVE_CONFIRM`, `CANCEL_CARPET_SIEGE_MOVE_CONFIRM` and others for several armies); the answer is acted on later, from the window that asks (its callback class `0x1ce2a28`), not inside this call. Several selected armies get one action each. `0xad0ba0` has a second caller, at `0x116cd81`, in another part of the input handling, not worked out.
- **The land army's action**, method `+0x30` of class `0x1c42540`, is `0xd423a0`: `mov r9b, 1; jmp 0xd429e0`. The army's action proper is shared: it is called with a last argument of 0 too, by the retreat after a lost battle (`0x21eb30` at `0x21edba`, [defeat.md](../countries/defeat.md)). That argument says only that the caller is the interface: with it, the action reads the keyboard modifiers (`0xcfc70`) and may ask the player about access or transport (`MOVE_AUTO_TRANSPORT_DIALOG`). Neither the action nor that argument marks the player's order.
- Seen 2026-10-26: in a paused game, a right click on a map province with an own army selected (in province 149, the click on 159) called the army's action from `0xad0c2c` with queue 0 and the last argument 1, through `0x116e3ef`, `0x817254`, `0x831137` and `0x81502d`. It posted a move command for that army's ID at `0xd43a50`; the post and the action both returned 1. Not seen: a Shift right click (queue), a right click on the army's own province, a retreat from a battle, several armies selected, a mission confirmation, the stop button or a key.

## Confirming a mission cancellation before movement

For armies (`0x1c42540`) and fleets (`0x1cca7e0`), the selection loop
at `0xad0ba0` calls method `+0x38` (`0xd423b0`) before `+0x30`
(`0xd423a0` → `0xd429e0`). For a unit of the acting country a zero
answer defers movement and appends a confirmation record. A non-null
army task at `+0x1f8` supplies its kind through method `+0x50` at `0xd4246b`.

- Drilling (15) requires a positive answer from `0xd40ce0(army, 0, 0)`
  at `0xd4249b`. Both optional outputs are null.
- Rebel hunting (13) requires the setting at `0x233ff98`. The test
  inlined at `0xd42556` has the same global and thread-local conditions
  as `0xcfc70`. The kind comparison is at `0xd425a6`.
- Carpet siege (14) needs only the kind comparison at `0xd42673`.

For a fleet, `0xd42744` calls `0xd42090` with its province, the fleet
and a temporary army array. Positive total ship capacity (`0xae1a40`)
enables a walk of the province list at `+0x350`. Eligible armies have
the attachment byte at `+0x20d` set, are unlocked, have no fleet at
`+0x218`, pass `0xd4a0e0`, fail the retreat test and pass the fleet's
boarding test `0x90ab20`. They must also be drilling and still able to
drill. The array initialized at `0xd42442` has vtable `0x1c38348`,
data at `+8`, capacity at `+0x10` and count at `+0x14` (`0xd421b6`,
`0xd42210`). Harmony copies the identities in list order and releases
the buffer through `0x17394f0` even when reading an entry fails.

On acceptance, `0xad1a70` walks the records in strides of 0x40.
For each, `0xd5a520` loads the acting country's unit list at `+0xd18`
(`0xd5a581`). It follows the links at `+0x10` until it finds the army
pointer and only then reads the army's current task. Each command
has its type at `+0x44`, army pointer at `+0x50` and identity at `+0x58`.

| Mission | Allocation and initialization | Bytes | Type | Vtable | Deleting destructor | Check at +0x40 | Payload |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Drilling | `0xd5a5be`, `0xd5a60c` | 0x68 | 0x370a | `0x1d1c780` | `0x99880` | `0xd674b0` | 0x35 at +0x60 |
| Rebel hunting | `0xd5a6ce`, `0xd5a71c` | 0x80 | 0x2aa1 | `0x1d1ccc0` | `0xd661d0` | `0xd66bd0` | Empty array at +0x60 with vtable `0x1c3a638`, 0x35 at +0x78 |
| Carpet siege | `0xd5a801`, `0xd5a854` | 0x70 | 0x3bd7 | `0x1d1bda8` | `0x1c5640` | `0xd6cec0` | 0x35 at +0x60, eight zero bytes at +0x64 |

The [drilling command toggles the mission](units.md) and type 0x3bd7
stops a unit mission. A stale drilling cancellation could start drilling
again, so the task check must precede posting. The drilling command's
check at `0xd674b0` resolves the army by identity and calls
`0xd40ce0(army, 0, 0)` again.

The native mission confirmation at `0xd5a520` then posts
`perform_action`. At `0xd5a9d0` it loads vtable `0x1d1c588`.
At `0xd5aa06` the bytes `c7 43 44 53 37 00 00` set the token at
`+0x44` to 0x3753. The store at `0xd5aa31` copies the complete unit
identity, with the number at `+0x58` and the kind at `+0x5c` (4713 for
an army, 4714 for a navy). The stores at `0xd5aa35` and `0xd5aa39`
write the destination province at `+0x60` and Shift at `+0x64`.
Its execute method `0xd67580` calls the unit's interface entry `0xd423a0`
during the session update.

With ordered inputs active, Harmony observes the return from
`0xd423b0(unit, confirmations, province, shift)`. A zero low byte means
the function appended a record. While the world is still accessible,
Harmony reads the last record at `data + (count - 1) * 0x40`. The array
stores data at `+8` and the count at `+0x14` (`0xd427ac`). It captures the
moving unit's kind and ID, each army's ID and mission kind, and the
destination province ID. Both unit and province IDs are at `+0x20`.

The records are staged only within one selection action at `0xad0ba0`.
Each record holds the actor at +8 (`0xd5a567`), the moving unit address at +0x10
(`0xd5a986`), the army addresses from the array at +0x20 with count
at +0x2c (`0xd5a548`), and the destination address and Shift flag at
+0x30 and +0x38 (`0xd5a9b7`).

The selection action allocates a 0x20-byte function object for
`CMultiStopMissionAndPerformAction`. At `0xad0d77` it loads vtable
`0x1ce2a28` and passes the embedded array at +8 to `0xad1770` with
the source array. Harmony verifies the vtable and record count and binds
the staged values and full world context to this function object's address.
The copy method at slot +0 (`0xad1ab0`) copies the binding to the new
object. The destructor at +0x20 (`0xad1a20`) removes it before releasing
the array on acceptance, cancellation or close. At 256 live bindings
Harmony refuses new objects and copies without evicting live entries.
World and viewer changes clear the table.

With ordered inputs active, Harmony replaces the invocation at +0x10
(`0xad1a70`). It consumes the binding once, only if session, incarnation,
viewer and viewer serial still match, and submits all records
as one batch. Returning to a previous viewer cannot revive an old
confirmation. The individual handler at `0xd5a520` does nothing on this
path. Only domain values enter the ordered queue. The simulation looks up the
province by ID and requires exact unit identities in the acting country's
list at +0xd18. Address reuse cannot redirect a command. A changed
mission invalidates the confirmation before any cancellation posts.

The simulation posts each still-needed cancellation once and immediately
runs the movement checks of `0xd429e0`, including individual landings
from a fleet's cargo. Queued cancellations cover the mission until
execution, so the old task cannot trigger the same question again.
One confirmation ticket waits for all its native command tickets.
The batch reserves room for both a posted receipt and a transport prompt
per confirmation. Repeated requests to hide the same panel coalesce.
A successful rebel hunt or carpet siege post requests a GUI writeback.
The GUI checks the open window at +8 of the entry in the idler's +0x5ba0
panel, at +0x228 (`0xd5a7db`) or +0x230 (`0xd5a907`), and hides it.

At [local post entry](../scripts/commands.md#following-a-local-command-through-the-queue)
Harmony destroys any remaining `perform_action` with that vtable and
token before admission or deferral. This check includes simulation and
session execution. Multiplayer and drawing fallback keep native behavior.

Harmony checks an army's mission before its route. For a fleet, it
first distinguishes a fleet move, retreat or cancellation from a cargo
landing. Only an army ticket can request the landing. A fleet can have
drilling armies waiting to board as well as armies already aboard.
Within one submission, the first eligible unload returns one prompt
with the cancellations and the eligible armies for the same country,
fleet, destination and Shift state, in submission order. Harmony refuses
further moves matching that prompt before posting. A separate submission
can produce its own prompt even in the same dispatch. If the cancellations
and moves together exceed the queue limit of 256, Harmony refuses the
input without offering confirmation.

Accepting a Harmony prompt submits the cancellations followed by one direct move or a
move for each eligible cargo army. The dispatcher keeps the entire
submission together, including any other inputs, with one ticket per
command. It checks the current mission again before each move. The
[local handler](../scripts/commands.md#following-a-local-command-through-the-queue)
must already have queued every required cancellation for the same
country, army and mission. While paused, the world can still show the
old task across several submissions. An unsettled cancellation covers
later moves too. Harmony refuses a duplicate before constructing another
toggle. A changed mission or a failed post can require another confirmation.

## The army's action `0xd429e0`

`0xd429e0`(army, province, queue, from the interface), with u8 flags, returns a u8. It does nothing for an army with no manager at `+0x140`. A rejected order plays `illegal_moveorder`. It checks the following branches in sequence. A transport prompt can defer posting, and unloading can produce several commands.

- **Retreat**: for an army in a battle (`+0xc0` not null) whose method `+0xb0` says yes, a retreat command (class `0x1d1c438`, type `0x2b34`; check `0xd6bb30`, carried out by `0xd6b910`). This is the player retreating, not a defeat.
- **Cancel**: for the army's own province (`+0xe8`), when the order is not queued or the route is empty (its count at `+0x110`) and the army's method `+0x118` says no, a cancel command (class `0x1d1da88`, type `0x28b2`; check `0xd5e450`, carried out by `0xd5e1a0`) with `+0x60` set to `0x0101`. `0xd5e1a0` finds the army by its ID (`+0x58`) and goes on to the stop `0xd4fcb0`(army, byte `+0x61`, byte `+0x60`).
- **Move**: for another province, after querying the route (`0x96c520`), a move command made by `0xd5cd20`(command, army, province ID, replace, …), where replace is the queue flag inverted. The move command, class `0x1d1d3f8`, type `0x28a5` at `+0x44`: the army at `+0x50`, its ID at `+0x58`, the destinations (a vector of province IDs) at `+0x60`, a route list at `+0x78`, replace at `+0x90`, flags at `+0x91`, `+0x98` and `+0x99`, and the province the army is in at `+0x94`. Its method `+0x40` is the check `0xd5dee0`, `+0x48` carries it out, `0xd5cf10`. `0xd5ce40` makes one from a route list instead.

Each command is checked (its method `+0x40`) and then posted through `0x14ca2d0`(session, command), which returns 1 when it posted the command.

## Rechecking the destination and transport

For an ordered move, resolve the full unit identity at `+0x20` again
through `0x14cf730`, subtract the holder offset `0x10` and check the
class at `+0` and owner at `+0xd0`. The unit needs a manager at `+0x140`
(`0xd42a23`). The first call at `0xd42a3c` tests the clicked province
with `0xd42850`, including both retreat bytes `+0x203/+0x204` at
`0xd4287d`. A blocked unit cannot retreat, cancel or move.

- At `0xd42c11` a battle at `+0xc0` leads to method `+0xb0`
  (`0xd4cbc0` for an army). On success, `0xd42c32` allocates 0x60
  bytes. The inline constructor at `0xd42c46` writes type `0x2b34`
  at `+0x44`. At `0xd42c88` it installs vtable `0x1d1c438` (deleting
  destructor `0x98940`), the unit at `+0x50` and identity at `+0x58`.
  The check at `0xd42c9e` calls `0xd6bb30`, which resolves the unit
  again and tests `+0x203`. Both verdicts join the post at `0xd42d86`
  through `0xd42da2`, before considering a same-province cancellation.
- At `0xd42cc2` the current province cancels movement if Shift is
  clear or the path is empty, provided the unit's `+0x118` returns zero.
  The allocation at `0xd42cf5` is 0x68 bytes. Initialization at
  `0xd42d09` sets the empty string capacity to 15, type `+0x44` to
  `0x28b2` and `+0x48` to `0xffff`. The code at `0xd42d4b` installs
  the vtable `0x1d1da88` (deleting destructor `0x99880`), unit pointer
  at `+0x50`, both identity words at `+0x58` and flags 1 and 1 at
  `+0x60`. The check sequence at `0xd42d67` calls `0xd5e450` before
  the post at `0xd42da2`.
- After cancellation falls through, `0xd42dac` tests for combat and
  `0xd42db9` for a fleet. The previous province at unit `+0xf0`
  (`0xd42dc9`) must exist and have the land bit. The sequence at
  `0xd42df7` loads method `+0x120` (`0x909c00`) and checks port
  access at `0xd42e2b`. Success replaces the
  destination through `0xd42e38`. The original click remains available
  for the later discovery and transport checks.
- For a non-rebel owner (`0xd42e47`) and an undiscovered target,
  `0xd42e9c` tests the exception at `0xa0a0f0`. Without it,
  method `+0x108` (`0x9126b0` on fleets) must allow exploration.
  A separate rule at `0xd437ad` (`0x748fb0`) can prevent a fleet
  from moving directly to an undiscovered click. The exploration
  branch takes the address of the target at `0xd4387f` and calls
  `0xd41e80(unit, origin, &target)` at `0xd4388a`.
  It searches backward along a route and rewrites the target on
  a successful route query. The neighbor test, movement check and
  command constructor use the resulting province.
- At `0xd437d0`, returning to the current province (`+0xe8`) checks
  for locked movement via `+0x118`. A locked return preserves the
  first hop. Appending starts from the path end (`0xd511a0` at
  `0xd43823`), replacing a locked route from the next step
  (`0xd51170` at `0xd43847`), with the current location as fallback.
  The query at `0xd4392b` calls `0x96c520` with option bytes 8 and 9
  set (`0xd438a8`). Harmony protects nodes in the unit's path before
  and after the query. If the second walk fails, it frees no nodes.
- If the route search fails, `0xd439ce` calls `0xa1d2d0` to look up
  the destination number in the current province's neighbor table. Either
  success still requires `0xd446c0` at `0xd439e1` and a zero force flag in BL.
  Only then does `0xd439ee` allocate `0xa0` bytes. `0xd43a07` inverts
  the queue flag before the call at `0xd43a23`.
- The army route search step `0x96f860` calls `0x9dd6a0` at `0x96fc92`
  to find a fleet with room in the destination province. Movement cost
  calculation during execution (`0xd4f570`) also calls it at `0xd4f959`.
  The receiver `0xd429e0` never calls it directly. An adjacent sea zone
  can therefore pass the neighbor and movement checks without a fleet.
  The receiver still checks and posts the command. The session can
  reject it, leaving the route [unchanged](#orders-that-change-nothing-tested).
  `0x90acf0` sums ship capacity from `0xae1a40` and accounts for
  regiments aboard via `0xd721c0`. For both remaining room and unload
  orders, Harmony counts only live, nonempty armies whose `+0x218`
  points back to the fleet. Hidden armies still occupy room. Harmony
  publishes only visible cargo and checks the current province's
  visibility again when resolving a unit for movement.
- The fleet first attempts its own
  move. Only after that fails and automatic transport does not apply
  can `0xd44322` reach the fleet's cargo. Unloading tests `0x90aee0` at
  `0xd44355`, walks the fleet list at `+0x218` and checks each army's
  landing with `0xd45910` at `0xd44394`. The stores at `0xd443bb` and
  `0xd443c0` clear both stack flags. The game loads the destination ID
  at +0x20 and calls `0xd5cd20` at `0xd443cf` for each army.
- BL starts at zero at `0xd43963`. For interface input with automatic
  transport enabled (`0xcfc70` on `0x233ff94` at `0xd4396d`), an army
  ashore (null `+0x218` at `0xd43996`) reads the force modifier through
  the manager's `+0x68` object, method `+0x48` (`0xd439a0` to `0xd439ae`).
  A nonzero BL at `0xd439ea` jumps to `0xd43a64`, as does a failed
  direct move test. At `0xd43a74`, `0xd45a70(unit, destination, from, 0)`
  tests transport eligibility from the movement origin in RDI, the
  path end when Shift appends to an existing path. The branch also
  checks for battle at `+0xc0`. It posts no move.
  For the local player, `0xd43adf` requires world `+0x7483` to be
  clear. The interface skips selected armies with `+0x202` set at
  `0xd43b32`. The calls to `0x342170` at `0xd43bc9` and `0xd43bf8`
  both pass the army that triggered the move in R8 (RSI). Its location
  orders the search and its regiment count determines when the first
  pass stops gathering fleets.
  Both groups must be nonempty. `0xd59fd0` tests exploration at `0xd43c2c`. Without an
  explorer, `0xd43cfd` loads the first selected army's current province
  (`+0xe8`) into R8. The call to `0x96c520` at `0xd43d09` queries a
  sea route from that province with bytes 4, 5 and 9 set
  (`0xd43cd7`, `0xd43c7f`). `0xd43d57` checks the discovery bit at
  province `+0x959` before consulting the bitmap at `+0x5e0`.
  At `0xd43e4c` the same modifier is read again for the force byte
  stored at `0xd43ff9`. Harmony takes it from the ordered input.
- Accepting transport at `0xe15030` allocates `0x88` bytes (`0xe15042`).
  `0xe15076` calls `0xd6c1a0` with army and fleet vectors from the window at
  `+0x1b8/+0x1d0`, destination at `+0x1e8` and flag at `+0x1ec`.
  The constructor copies pointer and identity pairs into vectors at command
  `+0x50/+0x68` and stores destination and force at `+0x80/+0x84`.
  The [command check](units.md) at `0xd6cc40` resolves every unit by identity.
  Neither construction nor that check compares capacity with demand.
  Execution at `0xd6c540` passes both groups to the planner `0x1d0e20`.
  The planner searches from the army's current province (`+0xe8`) and
  calls `0xd5cd20` with `!append = 1` for the embarkation move, replacing
  any existing path.
  At `0x1d1a9a` through `0x1d1aa9` the count tested against one
  is the fleet count. For one fleet, `0x1d1ae0` through `0x1d1cca`
  visit every army. The planner sums ship capacity for each, checks
  `0xd63fc0` at `0x1d1bc0` and can split an army larger than the
  positive capacity at `0x1d1c2f`.
- Each direct ordered input identifies one unit. Within one submission,
  armies sharing actor, destination, Shift and force receive one
  `AutoTransportPrompt` for `MOVE_AUTO_TRANSPORT_DIALOG`. The simulation
  evaluates each move at its place in the input queue. An unlocked army
  ashore joins the group if it needs transport and its mission requires
  no further confirmation. A cancellation posted between two moves
  can therefore qualify the second army. At the end of the submission,
  the first eligible ticket carries the prompt for up to 256 distinct
  armies in input order. Failure to build it refuses that ticket.
  Other transport tickets in
  that group are refused before posting. Separate submissions keep
  separate prompts even when dispatched together.
  The GUI owns the window. Acceptance submits a confirmed group on a
  new ticket. Both passes require automatic transport to be enabled
  and use the first eligible army for fleet selection and, without an
  explorer, sea route discovery from its current province (`+0xe8`).
  Each army's movement eligibility still uses its own path end when
  Shift appends. Confirmation rejects empty or repeated selections,
  rechecks every army and verifies fleet eligibility against the same
  search. With one fleet it checks
  each oversized army separately. With several fleets it counts each
  fleet's remaining room once against the total regiment count.

The route query reads byte 8 at `0x96c58d`. Transport uses bytes 4
and 5 for edge eligibility and cost (`0x96fc7c`, `0x96c21b`).
The edge check reads byte 9 at `0x96fd09`, the limit at `0x96fc88`
and the country tag at `0x96fcdc`.

The move and unload calls at `0xd43a31` and `0xd443dd` use
`0xd5dee0` at vtable offset `+0x40`. Both save the result and post
even on zero (`0xd43a50`, `0xd443fc`). Cancellation and combat retreat do the same.
Each original gets its own ticket. A successful push to the local queue
establishes posting. The execution copy's destruction settles the
outcome after the session has performed its own check.

## Taken, then carried out

- **Movement** passes the chosen command to `0x14ca2d0` after its initial check. The receiver keeps the check result for its caller.
- **The session takes every command** in a single player game ([recruiting.md](recruiting.md)), so taking one says nothing about what it will do.
- **The session carries the command out** in a later map manager frame. The move command's method `+0x48`, `0xd5cf10`, finds the army by its ID and calls the shared movement `0xd5cf90`, which sets the route through `0xd5d680` and the route install `0xd50340` (called at `0xd5d973`); the cancel command's `0xd5e1a0` ends in the stop `0xd4fcb0`. Tested: each right click that made a route was posted, the framework's safe point came 7 to 19 ms later, and the route was installed 2 to 12 ms after that, in the next frame; the install was called once or twice for one order.

## Not only the player's

Nothing after the map input belongs to the player's orders alone:

- `0xd5cf10` is called by the army's daily update `0xd3e110` too, which makes a move command (`0xd5cd20` at `0xd3e5f0`) and carries it out at once (`0xd3e5fa`); the missions in `0x1d0e20` make move commands of their own. The movement `0xd5cf90`, `0xd5d680` and the install `0xd50340` are shared by all of them.
- Neither way to make a move command is the player's: `0xd5ce40` is called by the AI's army routines `0xec760`, `0xf2e90` and `0x109ee0`, which post through `0xbfe50` (as does `0xeab50`, which names `ai_army.cpp`), and `0xe4f80` makes a move command inline and posts it the same way. `0xd5cd20` is called by the daily update, the AI, the retreat and others.
- The army's action itself is called by the retreat after a battle.

The input path above, with the action called at `0xad0c29` from `0xad0ba0` called at `0x116e3ea`, is the narrow way to tell a right click on the map from the rest, but it covers only that one way of giving an order. Harmony observes the selection action to bind mission confirmations and hears the order where it is carried out.

## Orders that change nothing (tested)

- **A move onto the sea**: a right click on the sea zone next to a coastal army, with no fleet there, posted a move command, and the route stayed as it was; the install was not called. This was so for an army with no route and for a movement-locked one with two provinces still to go, whose route was not cut either.
- **Clicks that make no order**: a right click on a sea zone away from the army (the Gulf of Valencia, from Toledo) or on an island it cannot reach (Mallorca) posted nothing.

## A movement-locked army (tested)

- `army+0x202` was set four or five days into a step to a neighbor. An order then keeps that step and puts the new route after it: from Asturias on the way to `4554` with `206` next, a right click on León made the route `[4554, 208]`; from Toledo on the way to `2754`, one on Albacete `[2754, 4547]` and one on Toledo itself `[2754, 219]`.
- **The same order again** left the same provinces, set again through the install: the framework found the route's nodes changed.

## What the framework hears

`game::events` observes the install `0xd50340` and the stop `0xd4fcb0` (`game::orders::MOVE` and `STOP`). For an own army, unless the framework itself is moving it, it reads the route before the call and after it, and hears an order when they differ, in their provinces or in their nodes. A posted command is not heard: until 2026-10-31 every posted movement command for an own land army was, and so was a move onto the sea that changed nothing (seen on 2026-10-30, for the Ottomans' army and the Sea of Marmara). An order is so heard once it is carried out, at the safe point after the frame that carried it out, not at the one between taking and carrying out. The install and the stop are shared, so a call of theirs that changes an own army's route for another reason is heard as an order all the same: the retreat after a lost battle, for one, stops the army (`0xd4fcb0` at `0x21ed6f`) and orders it away through the army's action. Read from the code; not checked in the running game.

## The framework's orders as commands

Read from the code on 2026-11-03, and tried in the game the same day ([Commands C1 to C3](../../research/mechanics-evidence.md)). Since then `army.move` and `army.stop` have the game execute the commands the army's action makes for a right click, through the command layer, at once (ADR commands-run-at-once); the route changes they make are the framework's own, as its direct calls' were, so the observer above does not hear them as orders.

- **The move command's written form** (its write `0xd5d9e0`; type `move_order`, `0x28a5`): `unit` (the army's ID, `{ id=… type=… }`, from `+0x58`: the u64 at `unit+0x20` holds the type in its low half and the number in its high half, as `0xce610` writes them), `province` (the destinations at `+0x60`, `{ 183 }`, written only when there are some), `path` (the route list at `+0x78`, only when it is not empty), `location` (`+0x94`), then `clear` (`+0x90`), `safe` (`+0x91`), `cancel_autofleet` (`+0x98`) and `clear_all_but_next` (`+0x99`), each only when set, and the base fields last.
- **Direct movement**. At `0xd43a15`, BL must be zero because the force branch has already left. The call to `0xd5cd20` at `0xd43a23` therefore passes `safe=0`, the inverted queue flag for `clear`, 1 for `cancel_autofleet` and R12B for `clear_all_but_next`. The destination includes any combat or exploration redirection and `location` is the current province. Ordered moves preserve the locked first step on a return. The written `army.move` command sets only `clear` and `cancel_autofleet` among these flags.
- **Execution**. `0xd5cf10` calls `0xd5cf90`. A supplied route goes to `0xd50340(army, list, clear, 0x18)`. Otherwise each destination goes to `0xd5d680(army, province, clear, safe)`, with clearing allowed only for the first. It queries `0x96c520` with policy `0x1c3af98` for direct moves, starting at the army's province when clearing or at the route end when appending. It installs the result with `0x18` and silently skips unreachable destinations. The written `army.move` command checks the route before submission.
- **Cancellation** (`0x1d1da88`, type `cancel_movement`, `0x28b2`). The writer `0xd5e1f0` emits the base fields, `unit`, `cancel_autofleet` (`+0x60`, yes or no) and `reason` (`+0x61`, a number). Both flags are 1 for a click on the army's province. Execution at `0xd5e1a0` ends in `0xd4fcb0`(army, reason, cancel_autofleet). The check at `0xd5e450` resolves the unit again and refuses a missing or retreating unit (`+0x203`). For a fleet whose next step resolves to land, it also requires the entry test at `+0x120` to succeed.
