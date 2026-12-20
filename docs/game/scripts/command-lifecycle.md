# Commands and multiplayer


**Commands.**

- **The player's interface and the AI change the game through commands**, with the few exceptions below.
- The base vtable is `0x1c3a710`, 21 slots:
  - `+0x08`–`+0x20` write and read, as a persistent object;
  - `+0x40` the check;
  - `+0x48` execute;
  - `+0x50` the type token;
  - `+0x60` clone;
  - `+0x68` and `+0x70` before and after executing;
  - `+0x58` lobby or setup commands, `+0x78` exempt from the hot-join discard and execution log, `+0x80` system commands allowed outside the frame ([kinds of command](commands.md#kinds-of-command)).
- Fields: `+0x38` the sender, `+0x44` the type, `+0x48` a stamp, `+0x4c` the ID, the command's own data from `+0x50`.
- There are **339 command classes**. `0x249120` registers 337 prototypes and `0x7422d0` one more, through `0x14c6930` into `0x23587b0`. The factory `0x14c6500(type)` clones a prototype.
- Examples:
  - `daily_tick` (`0x1cea280`);
  - `buildunit` (`0x1c4dff8`, [provinces.md](../provinces/provinces.md));
  - `diplomaticactioncommand` (`0x1c814b0`; its execute `0x4e7c50` is the framework's "diplomatic action carried out");
  - `move_order` (`0x1d1d3f8`);
  - `select_event_option`.

**The life of a command:**

1. The interface, the AI (`0xbfe50`, 184 call sites) or the simulation itself makes the command.
   For `click_custom_button` the framework preserves the [host arguments](scripted-gui.md#where-the-scope-comes-from)
   used for scripted refresh (`0x149bd50`) and hover (`0x149af80`). Both choose
   a valid target country, then a nonnegative province ID, then `FROM` as `ROOT`.
   The [click helper](scripted-gui.md#what-a-click-sends) `0x149ae80` takes
   the button, `FROM`, target tag and province ID. It copies `FROM` to the target tag only
   when that tag is invalid and the province ID is negative (`-1` for absent).
   At `0x149aed9` the helper loads `ecx = 0x88` for the game heap allocation.
   The framework uses that size and calls `0x998d0` with the block, `FROM`,
   a temporary game string, the target tag and the province ID, in that order.
   The constructor copies the name into the command at `+0x60`, calls
   `0x95660` to destroy the temporary string and returns the block.
   The caller must not destroy the string again.
2. Both [session posts](commands.md#every-command-is-written-out-and-read-back-in-single-player-too)
   stamp an admitted command and hand it to the handler. The click helper calls
   `CSession::Post` at `0x14ca2d0` with the session and the raw command pointer.
   From `0x14ca318` it copies the sender from `session+0x8c` to `command+0x38`
   and the tick from `session+0x68`, capped at `0x7fff`, to `command+0x48`.
   `al = 1` signals the handoff. On `al = 0` the framework still owns the
   command and calls its deleting destructor (slot `+0`, flag 1).
   The other post (`0x14ca210`) takes a unique pointer.
3. Even in single player the local handler (`0x1580370`) writes the command out and reads it back.
   The [transfer](commands.md#following-a-local-command-through-the-queue) clones the read-back
   object, so the check runs on [a command object of its own](../military/recruiting.md).
4. At an [eligible update](commands.md#when-the-update-runs-the-queue), `CSession::Update`
   (`0x14ca360`) runs the batch (`0x14ca870`). Commands that reach the check must
   pass it even if checked before posting. A failure logs "Discarding invalid command!"
   and drops the command. On success the game calls execute, with before and
   after as the session mode requires. Harmony can run the [whole single-player batch](../day/frame-scheduling.md#off-main-thread-single-player-simulation) on the simulation thread.

Commands' written form, the factory and the one place every executed command passes: [commands.md](commands.md).

**What is not a command.** The game console's handlers change the state directly; the console is refused in multiplayer and ironman ([game-console.md](game-console.md)), and the checksum records whether it was used. In single player the pause key toggles the pause directly ([time.md](../day/time.md)).

**Session kinds** (`server.cpp`), by the session's configuration (`0x14c83e0`):

| Kind | Handler | Vtable | Notes |
| --- | --- | --- | --- |
| 0 client | `0x157b5b0` | `0x1d96268` | |
| 1 host | `0x15764d0` | `0x1d96088` | Sends commands in batches per tick |
| 2 local (single player) | `0x157ffe0` | `0x1d96178` | No network |

The transport is `pdx_net`, over Steam or Nakama.

**Lockstep and out-of-sync checks.**

- Every machine executes the same commands in the same order.
- The host posts the days and waits for the slowest player; `client_ping` can pause the game ("LAG_PAUSE").
- After a `daily_tick` executes, the host fills a checksum into it (`+0x70` → `0x743aa0`, `checksums.h`). It is a record of values, not a hash of memory: the random seed and draw count, whether the console was used, and many values per province, country and unit.
- Each client compares its own state with it (`0x742420`, `oos_handler.cpp`).
- `setrandom` reseeds the generator and advances it by a count, so the seed and the count reproduce its state; both are saved.
- A hot join sends a save and holds commands back until the joining player has it. The [batch](commands.md#following-a-local-command-through-the-queue) can also discard individual commands during a hot join.
