# Publish game data for interface reads

**Accepted for single player.** It supersedes the L2 world-loan parts of
[ADR simulation-runs-off-the-main-thread](2026-12-01-simulation-runs-off-the-main-thread.md)
(cooperative yield of the world at `0x769ea0` for live interface interaction)
and of [ADR schedule-world-work-and-presentation-independently](2026-12-16-schedule-world-work-and-presentation-independently.md)
(the L2 checkpoint loans and the proposed thread for interface calculations). It keeps the three owners in [ADR record-device-commands-for-the-drawing-thread](2026-12-16-record-device-commands-for-the-drawing-thread.md),
except that no world loans remain. The change concerns who supplies the inputs to
the interface. The sections below keep the design's reasoning and its
description of the code before the change ("At `4fcd922a`", "Today").

**Implemented boundary.** During single-player ordered play the simulation
thread publishes immutable world and map data. The OS main thread uses
these publications and local input to prepare 3D map layers, borders,
units, trade routes, modal windows, panels, tooltips and camera updates.
Bounded queues carry ordered inputs to the simulation thread and owned
results back to the interface. The drawing thread executes recorded device
commands. Ordinary interface and map updates require no world loan,
presentation lock or synchronous handoff to a normal frame.

At `4fcd922a`, the [refresh scope](../game/interface/frame-lifecycle.md#page-values-during-a-native-refresh)
in `core/render/src/drawing/ui/refresh.rs` checks exclusive access so page
reads in `ui/data.rs` can borrow native indexes. [The scheduler](../../core/render/src/drawing/schedule.rs)
still takes a world loan for a native pass during a day. Ordinary paused
frames run inline. A [prepared frame](../../core/render/src/drawing/staged/publication.rs)
can serve many camera positions, but contains live bindings. None of
these mechanisms lets an arbitrary control read a changing world.

## One publication for the interface and map

The simulation thread owns the mutable C++ world, session, scripts and
game rules. Its native parallel work inherits access and joins before
publication. The OS main thread owns the GUI tree, layout, input, selection,
camera, drawing preparation and recording. It may sort, filter and format
owned values locally. The drawing thread executes sealed device commands
in order, including Present. Device creation, Reset and final release
stay on the OS main thread. These activities have independent rates.

Give the [executor](../../core/render/src/drawing/world.rs) one interface
shared by every host. Use distinct Rust types for the following values.

| Operation | Contract |
| --- | --- |
| `acquire()` | Pin one immutable publication for a GUI pass. Its root identifies the session, world incarnation, viewer (including observe mode and country in view) and completed revision. |
| `request(demand)` | Replace the desired set of pure reads by scope and operation. Include the intent serial and binding lifetime. Return pending or an explicit capacity failure on a miss. |
| `submit(input)` | Admit one ordered input or refuse it explicitly. A ticket tracks delivery and outcome separately. |
| `take_events()` | Consume FIFO notifications and receipts once. Take any result that requires a publication together with its root. Acknowledge consumption to release capacity. |

Publish small shared fields in full by domain, including active country
order separately from tag lookup, province ownership and visibility,
time and player state. Gather relations for selected targets and combine
equal requests for expensive pure rules. Return resolved values, owned
game text, content keys and stable object identities. Exclude native
pointers, scopes, control handles and closures. A [copy of the world](../game/program/world-interface-coupling.md)
would retain links in both directions. Per-page or per-mod copies duplicate
[shared reads](../game/interface/gui-world-reads.md) and can disagree.
The [size estimates and measurements](../research/interface-publication-cost.md)
motivate measuring capture separately from submissions. The synthetic
copy times exclude actual game queries.

1. Publish initially after world and viewer installation, then after a
   complete session batch (including orders while paused) or another
   known write group, including console commands, extension handlers
   and script effects. Finish nested writes first. Capture under simulation
   ownership before releasing the world. During migration, hand back
   exclusive main-thread writes for capture before the next batch.
   [`world_state_seq`](../../core/native/src/speed_up.rs) can change
   several times per command. Treat it as invalidation evidence only.
2. Keep at most one publication in use, one awaiting pickup and one
   being built. Bound variable data and demand counts. With no space,
   merge uncaptured pure demand and remember the latest dirty revision.
   Wake on release. Never overwrite a reader or wait with a game lock.
   A request alone can complete a new publication at the same revision.
3. [Seal](../../core/render/src/drawing/staged.rs) the interface with map,
   flags, icons and placements from that root. Reuse an older layer only
   with proof that all its inputs and resource lifetimes still match.
   Preserve its provenance. A changed owner, for example, must reach
   colors, flags and text together. Today [map capture](../../core/render/src/drawing/snapshot.rs)
   follows live renderer objects. Keep exclusive preparation until
   simulation supplies their world inputs by value and the GUI owns
   resource binding, updates and retirement. If a later handler changes
   inputs, rebuild affected layers or retain the last complete frame.
4. On world reset even within a session, load, idler replacement or
   shutdown, revoke readers, presses and pending demands, quiesce producers,
   settle tickets and release storage. Advance the incarnation even on
   address reuse. Include a viewer serial so a switch invalidates visibility,
   bindings and unposted orders even after switching back. Require fresh
   data before exposing controls or map on entry. A separate device
   generation revokes graphics resources on Reset. Drain sealed device
   work and rebuild against valid values, preserving same-world session
   completion, accepted commands and any save exactly once.

## Wake the simulation without advancing time

Today [`poll`](../../core/render/src/drawing/world.rs) leaves
`Ready(None)` both while idle and while `Access::Normal` owns the world.
Make normal ownership explicit. Require release or handoff under the
mailbox lock on every exit, including cancellation. Only then may
`receive` take pending work. A loan still requires its matching return.

Extend `Executor::receive` to wait under the mailbox lock for demand,
ordered input, save, a due time step or retirement. Notify on enqueue
even when paused. Under the same
lock keep unread results and publication readiness signaled through the
message-aware display wait until consumed. Today's `pending_progress_event`
omits `Ready(None)`. Recheck predicates after waking and pace missed
displays interruptibly. Separate the pending session completion from
busy state so demand cannot overwrite `Ready(Some(session))`.
Consume that completion exactly once at the matching normal session
call during migration. Input with a completion
pending still belongs to the next batch.

Reserve space for ordered output and any required root **before**
dispatch. On shortage leave work pending outside `Queued` and `Running`
so `drain` can proceed. Give retirement priority. Reset preserves
undispatched same-world work. Load revokes it. Once running, never
wait for GUI consumption. The GUI may itself be waiting for the
simulation thread during Reset.

Serve pure demand after the current batch joins, before starting another,
or immediately while idle. This work never transfers native commands,
posts a day or manufactures a session completion. Keep the
[normal order](../game/scripts/commands.md#local-command-order-across-days)
for actual inputs. Finish the previous session update, process input,
check autosave and pause, then run the [time step](../game/day/time.md)
once if eligible. Preserve post-step page work and save before executing
the queued day. Only the next normal update transfers incoming commands,
including replies. Move scheduling from `Scheduler::normal` and
`next_unpaused_day_due` to the simulation owner as those reads migrate.
Keep speed commands, player pause and window holds distinct. Reserve a
sequenced hold when a window must pause play, before GUI construction.
Release by identity. Resume clears both player pause and holds. Pause
prevents new days and preserves already queued commands, including a tick.

## Resolve a real hover

Confirm [the precise hit](../game/interface/panel-entry-text.md#final-tooltip-content)
after [candidate selection](../../core/interface/src/tooltips/hover.rs).
A disabled button can supply text. Capture kind, name, scope arguments,
modifiers and binding. Missions tries the matching mission entry, then
the window's script. The `country_view` route ends there even on an
empty answer. Only other routes can reach the general player fallback.
The window provider requires a live window and the fallback requires
an element and lacks province scope. Split lookup from
[script evaluation](../game/scripts/scripted-gui.md#text-and-hover).
Resolve the definition and construct fresh scopes on the simulation
thread. Return handled status, both game strings and presentation flags.
Append the shortcut on the GUI before [the jump to `COMMIT`](../../core/render/src/drawing/tooltip/published.rs)
which bypasses that step. Keep placement, timing and fade on the GUI.
Both strings can be due on first presentation. If [readiness](../../core/render/src/drawing/tooltip/readiness.rs)
returns `Native`, prepare missing glyphs, flags and line layout locally
from the same result without calling the provider again.

Only proven pure work is replaceable. A description can rewrite shared
`trigger_switch` state and manipulate temporary event targets. Submit
such invocations once at the actual native evaluation point in the
ordered input stream, preserving traversal, random state and cleanup.
An unchanged hit can still invoke a provider on another native update.
Never prefetch, retry or drop admitted effects on a stale hit. Discard only
the obsolete display result. Keep any operation whose ordering or side
effects remain unknown under exclusive access until resolved.

At the first eligible point after a batch, take a finite prefix in hit
order before starting another day. A blocked prefix holds back dependent
work without taking the world. Publish active answers with their world.
An ordered result pins its matching root in
the pickup slot until the GUI consumes both or explicitly invalidates
the target. A later day cannot evict that root or leave text alone in
the event queue. Merge only uncaptured pure requests.

Accept the pinned root even if simulation has advanced, provided the
session, incarnation, viewer, intent and binding still match and the
GUI has not displayed a newer revision. Keep the previous complete
presentation for an unchanged target until switching roots atomically.
Rebinding or leaving dismisses old text immediately and releases the pin.
Input and camera continue while waiting. A stopped simulation cannot
answer a previously unevaluated script. First hover can incur latency.

## Preserve native effects and order

[Button dispatch](../../core/interface/src/window_ordering/interaction/buttons.rs)
captures the displayed object, host, binding lifetime, scope and intended
change on press. Check identity, visibility and eligibility again on
release, including shortcuts and deferred dispatch. Cancel a rebind
even at the same address. Once admitted, never redirect through the
current selection. The simulation checks session, viewer, full target
identity and binding preconditions, then lets the native session check
and execute.

Replace [queue](../../core/render/src/drawing/actions/queue.rs) tail and
head inference with [per-command tracking](../game/scripts/commands.md#following-a-local-command-through-the-queue).
Associate the ticket with the original sender invocation, the successful
push of its incoming object to the intended handler, then its execution
clone. Keep these associations private to native execution and remove
each on destruction. Report posted only after push. Track postponement,
failed check, discard and successful execution through removal and
destruction. Return one terminal outcome per ticket. Batch completion,
a TBB reservation or an execution entry alone proves none of these.
Verify instruction bytes and calling conventions before installing
dependency points at observed transitions.

Reserve bounded FIFO space for inputs, notifications and receipts.
Reject full or duplicate submissions explicitly before consumption.
Deduplicate a retried input by serial while preserving distinct native
repeats. Drain a fixed prefix without holding locks across game calls.
Nested sends get their own association and never replay the active item.
Never evict an unread result. Keep a producer under exclusive ownership
until the receiver can absorb its full output without blocking.

The [reverse dependency](../game/day/simulation-interface.md) requires
two more kinds of ordered work.

- **Preview and commit.** Send page selection, open state and slider
  values at native pricing points before input and after the time step.
  Seed from country settings on each open, including a post-step reopen.
  Preserve the row refresh's temporary prices, the nested update guard
  and the balance update's skip if any of ten control slots is empty.
  Simulation retains the four latest [native prices](../game/day/simulation-interface.md#when-the-four-amounts-change)
  for colonies, missionaries, armies and fleets. When any page is open
  and economy is selected, substitute them even for foreign countries.
  Otherwise use the queried country's settings. Cover the authorized
  local simulation and its joined workers. Require initialized inputs
  before entry. Never recover a missing price by reading the GUI.
  Separately [commit](../game/countries/power-spending.md#when-a-slider-posts)
  on step, track, release and page exit even when unchanged. Post for
  existing controls in order of colonies, corruption, missionaries,
  then armies and fleets together when both exist.
- **Write back and navigate.** Split before the first GUI lookup. Send
  the original slider values even when country settings clamp them.
  Preserve notification order without reposting. Apply dirty flags,
  list changes and graphical invalidations with their data. Deliver
  selection, window changes, questions and sounds once in order.
  Keep Win32 and SDL focus, window, cursor and input work on the OS main
  thread. Audit [setters](../game/interface/gui-drawing.md#masked-shields),
  providers, subscribers, graphics and destruction through their callees.
  A copied argument alone cannot make a native setter safe.

## First implementation

Migrate war taxes and mission preview buttons through this interface together.

- Replace the [war taxes binding](../../core/render/src/drawing/panels/scene/bindings.rs)
  and [live toggle](../../core/render/src/drawing/actions/taxes.rs) with
  the displayed country and setting, frame, eligibility and cost text.
  Replace the country read before setting the frame, the cached inverse
  and the balance update's refresh test together. The country in view can be the actor
  in observe mode. Keep the actor distinct from the session sender.
  Send the explicit opposite value only for that initial setting. Preserve
  the [sound conditions](../game/countries/power-spending.md#war-taxes-and-other-economy-buttons)
  once on the GUI.
- Resolve [mission previews](../game/scripts/scripted-gui.md#a-mission-preview-from-refresh-to-execution)
  through the effective GUI tree and `common/custom_gui`. Take over
  the [whole window traversal](../game/scripts/scripted-gui.md#values-and-writes-during-refresh)
  before the first potential. Its controls share scopes. Preserve skipped
  subtrees, untouched missing definitions, hide on failure and show
  before trigger on success. Move evaluation past a setter only after
  ruling out effects on subsequent reads. Send `click_custom_button` with
  `FROM`, exact name, target tag and province ID. Use `FROM` as target
  only when both targets are absent. Let the game reconstruct `ROOT`,
  recheck and run the effect.

Use `interface → render → world → native`. Move the [war taxes writer](../../core/capabilities/src/game/economy.rs)
into `world` for both callers. Reuse [scope ownership](../../core/world/src/conditions.rs),
adding province `ROOT` with country `FROM`. Keep formatted game text and
all trigger lines in mode zero. The capability helper strips formatting
and uses mode two for failures. Expose the [command factory](../../core/world/src/commands.rs)
through a narrow entry requiring exclusive ownership and scoped memory
access. Keep [`game()`](../../core/world/src/lib.rs) main-thread only.
Use `read` and `came_back` for the round trip. Skip `refused`, which
would run an extra command check before the session's own. Transfer
ownership to the native raw session post on admission. Destroy a refused
object locally. The scripted constructor consumes its game string.
`Commands::post` executes immediately and `with_command` destroys its
object on return. Neither supplies that ownership transfer.

### Stage one. Preserve behavior under exclusive ownership

Switch refresh, hover and listener dispatch before each original call
for migrated bindings across normal, paused, borrowed and display passes.
Replace only the intended receiver at its original position. Preserve
every other receiver and its order, including the separate country and
right-click receivers on shields. Never call both producers or fall
through on a miss. Exclude these
paths from [hidden preparation](../../core/render/src/drawing/panels/economy.rs).
Preparing a hidden page must neither activate the AI expense substitution
nor repeat evaluation. The exclusive owner posts synchronously at the
original listener position. Hand off any earlier queued prefix before
the native suffix so later maintenance commands and the time step
cannot overtake war taxes. Never run the session to force delivery.

Compare the instrumented native path (`game-paths = ["drawing-thread"]`)
under the same save, seed, settings, inputs and session batch boundaries.
Apply the same switch to every new replacement of native behavior,
including those in `core/world` and `core/interface`, whose hooks remain
installed. Assert that the reference run records zero replacements
while the observation points continue to log the native calls.
Require both checks before removing the original producers.

1. Match visibility, eligibility, frames, both tooltip strings, first
   expansion, targets, command payloads, execution order, effects and AI
   expense amounts. Extend [gui-tour](../../xtask/src/scenario/gui_tour.rs)
   to check four maintenance commands, one tax command, then four more.
   Trace the unfiltered stream including ticks, sender, actor and the
   ticket's incoming and execution objects through destruction.
   Test one mod button name under player, target country and province
   hosts, including nested visibility and rebinding between press and release.
2. Add GUI input to [paused commands](../../xtask/src/scenario/paused_commands.rs).
   Cross a day, save, reset the device, switch viewer, load and reuse
   addresses. Require no added tick, duplicate save, lost receipt, stale
   binding or mixed root. Check queued replies in
   [simulation order](../../xtask/src/scenario/simulation_order.rs).

### Stage two. Remove exclusive handoff for both paths

Once the entire sequence uses ordered input, only simulation posts.
Repeat stage one and require both additional checks.

1. Saturate queues and hold each consumer through Reset and load.
   Verify storage bounds, explicit refusals and eventual ordered drain.
   Measure completed days,
   capture time and bytes, interface age, submissions and first-hit to
   correct text separately. Fail on starvation of a stable hit during
   continuous days or a stalled GUI while simulation is held.
2. Trace both controls through update, hover, dispatch, execution,
   writeback and drawing. Require zero world loans, live reads across
   owners, old listener calls or hidden refreshes attributable to
   those paths. Remove their native replay and live reads. Keep
   crossings, deferred work
   and loans only for identified remaining users. Remove each after
   producers, readers and retirement pass the same checks. These two
   controls cannot establish isolation of the rest of the game.

At final acceptance also compare visible behavior in an isolated
unhooked game. This needs independent isolation and input capture.
Today's `xtask` test games require the core and its pipe even with
the native drawing path selected.
