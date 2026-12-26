# Commands as data: the factory, their written form, where they run

## Every command is written out and read back, in single player too

- **The local handler's post** `0x1580370(handler, command)` (slot `+0x30` of the local handler, vtable `0x1d96178`; the host's is `0x15774f0`, the client's `0x157c6e0`), which both posts (`0x14ca2d0`, `0x14ca210`) reach:
  1. stamps the command (`+0x48`) and, unless `+0x4a` is set, gives it the next ID (`+0x4c`);
  2. makes a memory stream over a byte vector (vtable `0x1dc0358`) and a writer over it (vtable `0x1dbf7d8`) in binary (the writer's `+0x18` set);
  3. writes the command's type token as a key (`0x1709280`) and the command as a block (its `+0x08`, `0xd2f410` for all of them, which calls its `+0x10`);
  4. for each entry of the vector at `0x23587e8` (one in single player; inferred), makes a binary tokenizer (vtable `0x1dbf988`) and a reader (`0x17096f0`) over the bytes, reads the first token (`0x170ada0`), has the factory make a command of that type (`0x14c6500`), reads it (its `+0x18`, `0x17068b0` for all of them, which calls `+0x20` for each key), and queues it (`0x1580ff0`);
  5. destroys the posted command (`[rsp+0xbf8]`, its `+0` with flag 1).
- So **what the game runs is only what the written form carries.** Whatever a command's caller set and did not write is lost on the way, in single player as in multiplayer. Every command that works in the game round-trips through its writer and reader.
- **Admission.** Both posts require a handler at `session+0x58`, a command and at least one of `session+0x55` (local), `session+0x80d`, command slot `+0x80` or command slot `+0x58`. They stamp the sender and tick and return 1 once they have handed the command to the handler. The command can still fail its check later. Neither post frees a refused command. `0x14ca2d0` takes a raw pointer and `0x14ca210` clears the caller's `std::unique_ptr` before the checks.

## The factory and the registry

- **The registry** is a vector of prototypes at `0x23587b0` (begin), `0x23587b8` (end), indexed by type token. `0x14c6930(prototype)` stores one at the index its `+0x50` answers, growing the vector.
- **The factory** `0x14c6500(_, reader, token)` takes the prototype at the token's index and clones it (its `+0x60`, given the string at `reader + 0x648`). Out of bounds it logs "Command type out of bounds", for an empty slot "Couldn't find command, token: " with the token's name (`0x14c6f00`), and returns null.
- **The command classes.** `.rdata` holds 340 vtables with the command layout: `+0x08` = `0xd2f410`, `+0x18` = `0x17068b0`, `+0x38` = `0x1707670`, `+0x90` = `0x14c64d0`, `+0x98` = `0x14c64e0`. One is the base `0x1c3a710`; the other 339 each answer a type token from `+0x50` (`mov eax, imm32; ret`), and each token is a name in the token table (`0x1fd8660`): `buildunit`, `move_order`, `diplomaticactioncommand`, `select_event_option`, `daily_tick` and so on. `0x249120` calls `0x14c6930` at 336 places; where the other classes are registered was not followed.
- So **a command type is a name**, the same name in its written form, and the factory makes an empty one from it.

## The written form

- **The writer writes text or binary with the same code.** `0x1709280(writer, token)` writes the token's id when the writer's `+0x18` is set and its name otherwise; the saves' writer (`0x14e3f00`) is the same class. A command's `+0x10` writes through that interface only.
- **The base fields** (`0x14c6290`, called first by both commands' `+0x10` read here): `tickstamp` (`0xc7`), `istargetasynchronous` (`0xcc`), `identity` (`0xdb`), `sender` (`0x240`).
- **The recruit command** (`buildunit`, vtable `0x1c4dff8`; write `0x26d880`, read one key `0x26dba0`) writes `country` (the tag as a string), `province` (`%d`), `unit` (the unit type's key, when there is one), a mercenary company (`0x2660e0`) when there is one, `category`, `trade_mission`, `node` (each `%d`), `update_macro`, `update_map`, `flagship` (a block, through the object's own `+0x08`) and `refresh_modifier`, the yes-or-no ones only when they are not the default. Numbers are written as text (`0x15c230` with `"%d"`) and read back from the token's text (`reader + 0x444`, `"%i"`), so a value reads the same from a text tokenizer as from a binary one (inferred).
- **A command that carries an object of a kind of its own** writes that object's type token as the key: the diplomatic action command (vtable `0x1c814b0`, write `0x4e8440`) writes the action under its type (`+0x98`) as a block (`+0x08`); reading (`0x4e8490`) makes the action by that token (`0x35d210`) when the slot is empty and has it read itself (`+0x18`). So nested objects of any kind come back as the right class.
- **Which country.** 124 of the 339 writers write `country` (`0x289d`) themselves (counted by the instructions that carry the token; others may write it through a helper or under another key, as the diplomatic actions do inside the action). Nothing in the session's post or its execution compares the country a command names with the sender (inferred from `0x14ca2d0`, `0x1580370` and `0x14ca870`); whether each command's check does is per command.

## Where commands run

- **`CSession::Update`'s execution** `0x14ca870` takes both handler lists (slots `+0x48`, then `+0x88`) into the session's vector (`+0x140`). After the [setup and hot-join tests](#following-a-local-command-through-the-queue) it asks each remaining command's check (`+0x40`, at `0x14cab30`) and logs and drops a command that fails it ("Discarding invalid command! ID: %u, Type: %s"). Execution starts at `0x14caed8` for a command that passes.
  1. The session calls before (`+0x68`) only when the session's mode (`+0x50`) is 4, 6 or 7 (`lea eax, [rcx-4]` and `test eax, ~3` exclude modes outside 4 to 7, `cmp ecx, 5` excludes 5).
  2. It sets the session's `+0x7d4` (executing) to 1 and the random-forbidden flag `0x1fd10c4` to the command's `+0x4a`.
  3. It runs a lambda (vtable `0x1d8c8b0`, holding the command at `+8`) through `0x14d4e70`.
  4. It restores both flags. In modes 4, 6 and 7 it calls after (`+0x70`) and, unless `+0x4a` is set, calls `0x157b1a0(handler, command)`. This writes the command in binary again and passes the bytes to slot `+0x48` of the object at `handler+0x68` if present. Whether this sends or records them is unknown.
  5. It appends the ID to the list at `session+0x7b8`. If the count (`+0x7c8`) exceeds `+0x7d0`, it removes the head or marks it when `+0x7cc` is set. For a command answering yes at `+0x58` with both `+0x4a` and `+0x10` clear, it sets `+0x10` and keeps a separate clone (`+0x60`) at `session+0x158`. It then removes and destroys the execution object before calling the session function at `+0x838` with `+0x830` if set.
- **The lambda's call** `0x14cea10` (its vtable's `+0x10`; the vtable is referenced only at `0x14caf25`) logs "Executing command! ID: %u, Type: %s" when a log category's bit is set and both the command's `+0x78` answer and its `+0x4a` are zero, then jumps to the command's execute (`+0x48`). `0x14d4e70` reaches it through `0x14d4e30` and `0x10a0f20`, which jumps to the function object's `+0x10` too, so an execute returns to `0x14d4e62`: the call trace of recruiting saw the recruit command's execute called from there ([recruiting.md](../military/recruiting.md)). The command log observes `0x14cea10` just before execution. This covers checked commands from the player, the AI (`0xbfe50`) and the game (`daily_tick`). The session stamps the same sender for local player and AI orders.
- **What it does not hear**: what the game does without a command (the game console's handlers, the pause key in single player; [architecture.md](../program/architecture.md#commands-and-multiplayer)), and commands the game executes by calling their execute directly (the diplomatic action command's `0x4e7c50` is called so for actions the game sends itself; [diplomacy.md](../diplomacy/diplomacy.md)).

## When the update runs the queue

- **The local handler's queue.** The queue object starts at `handler+0x110`. Its pointer at `handler+0x118` addresses the queue state. The post (slot `+0x30`, `0x1580370`) pushes each read-back command with `0x1580ff0`. Slot `+0x38` (`0x15801c0`, called with the handler and zero) [transfers the commands](#following-a-local-command-through-the-queue) to the execution list. Slot `+0x48` (`0x8b0e0`) returns that list at `+0xc8`. Slot `+0x88` (`0x1574f30`) returns the one at `+0x98`.
- **`CSession::Update`** `0x14ca360` reads the session's state, a u32 at `+0x48` (`0x14ca572`):
  - in the states whose bits `0xc014` holds (2, 4, 14, 15) it sets `+0x814`, and, unless a command is executing (`+0x7d4`) or commands are held back (`+0x841`), calls the handler's `+0x38` with 0 and runs the queue with `0x14ca870`; then clears `+0x814` (`0x14ca5de`–`0x14ca621`);
  - in state 13 it calls the handler's `+0x38` only. States 3, 7 and 16 skip transfer and execution. States 3 and 7 call slot `+8` on the entries in the list at `session+8` with 7 and 2 respectively.
  - in any other state it calls the handler's `+0x38`, and, in state 6 alone and under the same two conditions, first handles `+0x840` when it is set (clears it, tells the session's listeners with 3, calls `0x14cd8b0`), then runs the queue (`0x14ca651`–`0x14ca6b7`).
- Vanilla requires the main thread ("CSession::Update called from other than main thread"). Harmony [registers its simulation thread](../day/frame-scheduling.md#off-main-thread-single-player-simulation) to run the complete single-player update. [Commands::post](../../../core/world/src/commands.rs) executes a single checked command through the same lambda at a main-thread safe point. It leaves the session queue intact (ADR commands-run-at-once).
- The day is posted in the map manager's frame ([time.md](../day/time.md)), so at the framework's safe point after that frame a day posted then is still queued: running the queue there runs it. Tested: a build that ran the queue at its safe point hung the game at speed 5, at the first command it posted while time ran. The main thread's stack showed why: the day the queue held ran there, past its budget it ran a whole application frame ([architecture.md](../program/architecture.md), frames inside a day), whose Present came back into the framework's safe point, which waited on a lock its outer call held.
- **Not known**: which state a single player game is in while it is played (it is one the update executes commands in: every command the layer executed was taken); what `+0x840`'s step does.

### Local command order across days

The [in-game frame](../interface/frame-lifecycle.md) sets `session+0x80d` at `0x813f8e`. At `0x813f95` it tests `is_normal`. Only a normal frame loads the application from `idler+0x330` at `0x813fae` and calls `0x20f810` at `0x813fb5`, returning to `0x813fba`. The clear at `0x814012` requires `world+0x1e66 == 7`. The frame restores the saved byte at `0x816607`. The input dispatch (`0x815028`) comes later. Input taken inside a day can post a command without starting another session update.

With a session present, `0x20f810` installs the world and `0x74c170` at `session+0x830/+0x838` (both null without a world), loads the session from `application+0x370` at `0x20f86b` and calls `0x14ca360` at `0x20f872`. At `0x20f877` it checks for a world before clearing the callback. The callback reaches the [frame checkpoint](../day/frame-scheduling.md#frames-inside-a-day) at `0x769ea0` only with `world+0x7484` set. Other callers also update the session independently, including `0x80fd16`.

The local handler transfers the current commands at `0x15801c0` **before** `0x14ca870` runs them. Commands posted during execution go back to the incoming queue. They need a later transfer to reach the execution list. The normal frame checks for an autosave at `0x8152e5`, then checks for a pause at `0x8152fd`. If time is running it calls the [time step](../day/time-architecture.md) at `0x815312`. Pausing can prevent another day from being posted while allowing pending commands to execute.

This order matters when a day posts orders that in turn produce replies. If the time step posts the next `daily_tick` in the same frame, the incoming queue already contains those orders. The next update takes the orders and the tick together. Replies generated while executing the orders therefore run **after** the tick. If an intervening frame processes the orders before another tick is due, the replies can run **before** that tick. The same seed alone does not guarantee the same day when comparing continuous play against a stop between days.

Harmony defers both synchronous and handed-off session updates while
the normal frame has ordered work. If the local handler already holds A,
an ordered input posts B and a later native post waits as C, the handler
receives A, B, C before the next transfer. A deferred time step can then
append a daily tick. Simulation checks the actual incoming queue and,
when paused, the local session's eligibility. Only an update that ran
leaves a receipt for the next normal frame.

### Following a local command through the queue

An ordered input can post several commands. Each tracked command has its
own ticket across the original, the incoming copy and the execution clone.
The registers below are for this baseline. After destruction the framework
uses the saved pointer only to retire the association.

1. **Original.** Before [raw admission](command-lifecycle.md) at
   `0x14ca2d0` the framework reads the intended handler at `session+0x58`.
   For a written command it verifies the round trip and leaves the check
   to the batch. Only the simulation thread executes `OrderedInputs`.
   A live hover script waits for a matching publication. Output capacity
   can also block dispatch. A change of target or binding lets simulation
   run an obsolete script for its side effects without a publication.
   Native replies during session execution belong to the current batch
   and precede inputs admitted for the next batch. This also holds when
   the main thread runs the session update synchronously. The native
   time step waits for both queues and any in-flight prefix to drain.

   `CLocalCommandHandler::Post` (`0x1580370`) returns void and takes sole
   ownership of a non-null original. It saves that pointer at
   `[rsp+0xbf8]` relative to the completed frame. At `0x1580395` the
   framework matches `rcx` (handler) and `rdx` (original) to the current
   admission. Before deferral, the offloaded single-player path intercepts
   the [mission confirmation command](../military/army-orders.md) identified
   by vtable `0x1d1c588` and the token written at `0xd5aa06`.
   The original never enters the deferred queue or the session batch.
   When earlier work blocks an untracked main-thread post,
   a `DeferredNativePost` takes ownership before any command number or
   handler frame is assigned. The hook returns through `0x1580c9b`.
   This FIFO holds up to 256 original commands without tickets or event
   slots. Only overflow or an unavailable executor causes immediate
   destruction and a diagnostic.

   The mailbox assigns a common monotonic `admission_order` under its
   lock to every admitted input and deferred post. Input serials identify
   duplicates and receipts. Simulation merges each prefix by admission order
   with native posts preceding the next queued input. If `session+0x58`
   still names the same local handler, simulation transfers the original
   back to `0x1580370` for normal serialization and queue insertion.
   A stale handler, viewer change or world teardown releases unconsumed
   commands through their deleting destructor outside the mailbox lock.
   A cleanup guard blocks new world owners and lifecycle transitions
   until those destructors return.

   Speed buttons and shortcuts submit `OrderedCommand::ChangeSpeed`.
   The session executes `increase_game_speed={ }` (`0x28db`) and
   `decrease_game_speed={ }` (`0x28dc`) in the same FIFO as other
   commands. See [speed controls](../day/time.md#speed-controls-and-shortcuts).

   Bound event answers and decisions enter this same FIFO as
   `OrderedCommand::SelectEventOption` and `OrderedCommand::ExecuteDecision`.
   The interface queue keeps only navigation. The simulation constructs
   the command and tracks its actual session post on the input ticket.

   Each admitted nested post has its own frame, even when untracked.
   The framework puts the original in `rbx`,
   the handler in `r15` and zero in `esi`, resuming at `0x158039d` to store
   that zero at `[rsp+0xc08]`. Unless `command+0x4a` is set (one machine
   only), `0x15803cf` atomically increments the counter pointed to by
   `handler+0x128` and `0x15803d3` stores the old value at `command+0x4c`.

2. **Incoming copy.** For each receiving handler (`r13` at `0x15806d4`),
   `rbx` holds the factory result. A null result skips the read at
   `0x15809ef` but still reaches the store at `0x15809f3` to `[rsp+0x130]`.
   The atomic increment at `0x1580a0c` reserves a position at
   `[r13+0x118]+0x80` before `0x1580a33` calls
   `0x1580ff0(lane, &pointer, position, queue)` with `queue = r13+0x110`.
   The host and client posts also call this push. At `0x1581102` it calls
   `0x1580e60` to copy the pointer, stores the occupied bit at `0x158110f`
   and advances the lane's counter by eight at `0x1581118`.

   **A change to the queue tail alone identifies neither the command nor
   push completion.** The framework pairs entry at `0x1580395` with normal
   return at `0x1580a38`. It counts each non-null push for the receiving
   handler. Only the first non-null `rbx` under the matching post with
   `r13` equal to the intended handler becomes the ticket's incoming object.
   The framework reproduces the load at `0x1580a39` of the reader stream's
   base vtable `0x1dbf7d0` into `rax`. At `0x1580a40` the game stores it at
   `[rsp+0x500]` for reader cleanup.

   After the original's deleting destructor at `0x1580c5a`, the framework
   uses the saved pointer at `0x1580c5c` to retire the association and
   close this post. It reloads `rcx` from `[rsp+0x138]` for the buffer
   null test at `0x1580c65`. An admitted command without a matching push
   is `Unqueued`. A matching push is irrevocable. A later error during
   cleanup is logged and the ticket remains `Posted`.

3. **Transfer.** In `0x15801c0`, `rbp` holds the handler. At `0x1580214`
   the framework retires any incoming pointer destroyed on the preceding
   iteration and reloads `rbx` from `[rbp+0x118]`. At `0x158021b` the game
   zeros the destination at `[rsp+0x60]` from `r14`. It reserves the head
   at `0x1580247` before attempting the take at `0x1580273`.
   Only a successful take supplies the incoming object in `rdi`.

   The call at `0x15802e0` clones it (slot `+0x60`). At `0x15802eb` the
   framework matches `rbp` and `rdi` to the observed push and associates
   the clone in `rbx` with the same ticket. The game has copied the ID
   from `[rdi+0x4c]`. The framework restores the node size `ecx = 0x20`
   and resumes at `0x15802f0`, which loads the tail at `handler+0xd0`.
   The node holds the clone at `+0` (`0x15802fc`), the preceding node at
   `+8` and the next at `+0x10`. The game updates the count at `handler+0xd8`
   and destroys the incoming object at `0x1580334` (append) or `0x158034d`
   (first node). Transfer return retires the last incoming association
   and clears the handler's count of observed pushes.

4. **Batch.** `CSession::Update` calls `0x14ca870` at `0x14ca615` or
   `0x14ca6b2`. The session appends the execution pointers
   (`0x14ca8c0` through `0x14ca8f5`) to its vector (begin `+0x140`, end
   `+0x148`, capacity end `+0x150`) and frees the list nodes. The same
   clone survives the move and any postponement. In the loop `rdi` is
   the session, `rsi` the command, `r12d` the index and `r13d` the count.
   The framework records the outcome by command pointer and settles the
   ticket with one receipt on return from the command's destructor.

   | Path in `0x14ca870` | Game state and framework observation |
   | --- | --- |
   | Postpone | Only a command answering yes at `+0x58` with `+0x4a` clear reaches `0x14caa20`. The framework reads the setup gate byte at `session+0x7d6`. Zero takes the branch at `0x14caa27` to `0x14cb158`, counting a postponement and leaving the object and ticket pending. A nonzero byte leads to `0x14caa2d`. |
   | Hot join | At `0x14caa2d` the game asks `+0x58` again. If both `+0x58` and `+0x78` answer no and `session+0x7d7` is set, it logs a discard. At `0x14caae9` the framework marks `Discarded` and reloads `rax` from `[rdi+0x140]`. At `0x14caaf0` the game sign-extends the index and addresses the vector entry. |
   | Check | Otherwise `0x14cab2a` prepares the check at `0x14cab30`. The framework tests `al` at `0x14cab33`. Nonzero leads to [execution](#where-commands-run) at `0x14caed8`. Zero marks `Rejected` and resumes at `0x14cab3b` to fetch the type for the log. This path computes the entry separately and jumps to `0x14caaf7`. |
   | Drop | Both failures converge at `0x14caaf7`. The game shifts the following pointers left, shortens the vector by eight bytes and destroys the command at `0x14cab1d`. At `0x14cab1f` the framework settles the recorded outcome, decrements both index and count and follows the jump at `0x14cab25` to `0x14cb158`. |
   | Execute | On return from `0x14d4e70` at `0x14caf49` the framework marks `Executed` and loads `rcx` from `[rbp-0x78]`. The null branch at `0x14caf51` skips to flag restoration at `0x14caf65`. Otherwise `0x14caf53` starts destruction of the lambda through its `+0x20` before the same restoration. |
   | Finish | The game records the ID starting at `0x14caf9b`, removes the entry at `0x14cb107` and destroys the command at `0x14cb13b`. At `0x14cb13d` the framework settles the ticket and decrements index and count before `0x14cb143` loads the function pointer at `session+0x838` for a null test. Only this path can call it with `session+0x830`. |
   | Advance | `0x14cb158` increments the index and compares it with the count. After removal this revisits the shifted entry. After postponement it skips the retained entry. A set `session+0x841` stops the next iteration. Batch return alone gives no verdict for a particular command. |

**Teardown.** Each owner can lose a command outside the batch loop.
The framework revokes only still-pending tickets.

- Local handler slot `+0x58`, `0x1580cd0`, walks the list from
  `handler+0xc8`, destroys non-null commands and frees nodes, then zeros
  head, tail and count. The framework collects tracked pointers before
  the walk and revokes their tickets on return. The indirect callers are unknown.
- In the local handler's deleting destructor (`0x15800d0`, slot `+0`),
  `0x1580176` forms `rcx = handler+0x110` for `0x1580e70` at `0x1580188`.
  This drains pointers through `0x1580f40` and frees queue storage.
  On return the framework subtracts `0x110` from the queue argument and
  revokes incoming tickets for that handler. The drain shows no command
  destructor. Whether another path frees any commands left in the queue is unknown.
- The session's deleting destructor `0x14c88f0` calls `0x14c99c0` with the session.
  The framework revokes outstanding tickets for that session on entry.
  The game destroys the handler at `+0x58`, then calls `0x2761b0` on
  `+0x140` to destroy remaining batch objects, including postponed commands
  that have already left the handler's list.

## Kinds of command

From the vtables' slots (a slot that is not the base's answer, `0x8f450`, is the class's own):

- `+0x58`, a command that may be posted outside the frame (lobby and setup): 61 classes, the custom nations, teams, the lobby (`startgame`, `selectbookmark`, `setdifficulty`, `quit`, `load_file` and so on).
- `+0x80`, the other answer the post asks: `daily_tick`, `client_ping`, `increase_game_speed`, `decrease_game_speed`, `doautosave`, `savegamecommand`. The two speed commands carry nothing of their own: `increase_game_speed`'s execute `0xb79970` calls the speed setter `0x7579f0` with the speed's index plus one, `decrease_game_speed`'s `0xb79ab0` with it minus one, unless an answer of the interface's (`[world+0x1e00]`'s `+0x3f8`) says so and the speed is already the slowest ([time.md](../day/time.md)).
- `+0x78`, not logged by the lambda: the chat commands, `set_DLCs` and `increase_game_speed`.
- The rest are the game's actions: building, recruiting, armies, diplomacy, estates, reforms, events' options, decisions, trade, religion. `console_command` is one of them: its execute was not read.


## Other recorded addresses

Recorded sites and partially understood addresses; a listing is not a complete function account.

| RVA | Kind | Known role or scope |
| --- | --- | --- |
| `0x8ded9` | code | the text tokenizer |
| `0x14ca274` | code | Referenced while examining tried in the game: the command log; complete role not established |
| `0x14ca318` | code | a posted command stamped |
| `0x15803d6` | code | Referenced while examining tried in the game: the command log; complete role not established |
| `0x158053d` | code | a posted command written |
| `0x15806fc` | code | Referenced while examining tried in the game: reading text back; complete role not established |
| `0x15807fe` | code | Referenced while examining tried in the game: reading text back; complete role not established |
| `0x15809af` | code | Referenced while examining tried in the game: reading text back; complete role not established |
| `0x1709950` | function | end a reader |
| `0x171ed90` | leaf | memory stream mode |
| `0x1c448b8` | data | Referenced while examining tried in the game: reading text back; complete role not established |
