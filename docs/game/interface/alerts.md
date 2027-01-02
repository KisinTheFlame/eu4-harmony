# Top-bar alerts (`CAlertManager`)

The top-bar alert banners (up to 114 built-in alert types, indices `0x00..0x71`) and diplomatic offer icons are managed by `CAlertManager` (`eu4\source\graphics\alertmanager.cpp`), held at `[idler + 0x1400]`.

## Lifetime and layout

- **Constructor** `0xdf20f0(mgr, idler, gui)` (called only from `0x81af10` at `0x81d562`): constructs `0x72` alert slots (`0xa8` bytes each) starting at `mgr + 0x28`, populates their base localisation keys and default tooltips via `0xdf5500`, reads the alert definitions file, and initializes the round-robin cursor at `mgr + 0x4af8` to `0`.
- **Destructor** `0xdf5180(mgr)` (called only from `0x81e8f0` at `0x81ec4d`); `0xdffca0` and top-bar teardown `0x14318c0` (at `0x143190b`) clear active alert windows via `0xe0d650`.
- **Alert slot layout** (`entry = mgr + 0x28 + i * 0xa8`, equivalently `base = mgr + i * 0xa8`):
  - `base + 0x3c` (`entry + 0x14`): slot display position index (`-1` when inactive).
  - `base + 0x40` (`entry + 0x18`): session-dismissed flag (`u8`, set by right-click).
  - `base + 0x41` (`entry + 0x19`): permanently disabled flag (`u8`, set by Shift+right-click).
  - `base + 0x48` (`entry + 0x20`): live `alerticon_window` GUI pointer (`NULL` when inactive).
  - `base + 0x58` (`entry + 0x30`): `instant_text` (`std::string`, 32 bytes, populated by `0xdf5500` at `0xdf5666`).
  - `base + 0x78` (`entry + 0x50`): `delayed_text` (`std::string`, 32 bytes, populated by `0xdf5500` at `0xdf56c1` and rebuilt by `0xe02260`).
  - `base + 0xc8` (`entry + 0xa0`): priority (`i32`; `3` hides/suppresses the alert).
- **Show / hide / interaction**:
  - `0xe0cf40(mgr, idx)` creates `alerticon_window` via `0xe06fb0` when inactive and not dismissed/disabled, returning `1` on creation and `0` when already active.
  - `0xe0cf80(mgr, idx)` removes an active alert window via `0xe0d650` and clears its session-dismissed flag (`base + 0x40`).
  - `0xe01070(mgr, button)` handles left-clicks on `alerticon_banner`; `0xe02120(mgr, button)` handles right-clicks (session dismiss, or Shift+right-click permanent disable).
  - `0xe02260(mgr, idx)` rebuilds an alert's `delayed_text` tooltip (including `ALERT_RIGHTCLICK`) and banner icon overlays (`0xe0cfb0`, `0xe0d180`).

## Banner tooltips

The [tooltip provider](panel-entry-text.md#final-tooltip-content) reaches `0x81f020` → `0xb81870`. Tutorial mode (`0xb818c0`, `world+0x7483`) and the open [ledger](frame-lifecycle.md#ledger-refresh-from-commands) (`0xb81978`) take precedence. For `alert_scope` (`0xb83a21`), `0xb86b81` loads `idler+0x1400` and calls `0xdffe50` at `0xb86b88`.

- `0xdffeb4` checks the hit's scope at `+0x38`. From `0xdffed5` through `0xdfff00` the game walks the 114 windows. At `0xdffeeb` it compares the hit with each window's `alerticon_banner` (slot `+0x68`).
- At `0xdfffa3` slot `0x4b` alone runs `0xe0ab40` before the copy. A diplomatic offer instead takes a separate path at `0xdfff46` through `0x5b7c60`.
- `0xdfffb5` selects `base+0x58` for `0xe00090`. It copies the main and delayed strings up to their first NUL (`0xe000ea` for delayed), then four flags at `+0x40` and a position at `+0x44` (`0xe00121`).

[Harmony](../../../core/render/src/drawing/alerts.rs) copies ordinary visible banners with the scene when the map's tooltip switch (`+0x530`) is on. It requires a live, open window (`0x1d926b0`) and a visible button (`0x1d58218`) with the expected scope. It uses `0x154f650` to search the same name and element arrays as `0x1548720` (`0x154873d`, `0x1548761`, `0x1548785`), stopping on a miss before the error path at `0x15487a9`. Each button address identifies a hit only in that scene. Dynamic slot `0x4b`, offers, explicit positions and the two overrides above require the game state.

## Per-frame update (`0xdf5860`)

`CInGameIdler::Update` (`0x8137c0`) calls `0xdf5860(mgr)` at `0x8153c9` on every in-game frame — both normal (`is_normal == 1`) and frames inside a day (`is_normal == 0`, while `[world + 0x1e10] != 0`) — unless `[idler + 0x12e0]+0xbd != 0`. Its single caller is `0x8153c9`, and no simulation, AI, RNG, save, or checksum path reads `CAlertManager`.

1. **Player / country-in-view resolution (`0xdf58ee..0xdf5961`)**: resolves `country_tag` (`[world + 0x1e68]` when observing with a country in view, else `[world + 0x1e60]`, stored at `[rsp + 0x68]` at `0xdf5918`) and `CCountry*` into `r13` (at `0xdf5936`). When no country is active, clears all `0x72` alerts via `0xe0cf80` and jumps to the epilogue `0xdf6e9b`.
2. **Part 1 — Alert icon slide animation (`0xdf5966..0xdf5ba7`)**: integrates drop-in (`base + 0x2c`, velocity `base + 0x34` clamped to `[-30.0, 30.0]` via `0x1dc1a70` / `0x1dc1860`, single bounce flagged by `base + 0x54`) and horizontal slide physics (`base + 0x30`, velocity `base + 0x38`) for every active alert window (`base + 0x48`) toward grid target `x = (idx % [mgr + 0x10]) * [mgr + 0x0c] + [mgr + 0x00]`, `y = (idx / [mgr + 0x10]) * 0x33 + [mgr + 0x04]` (`idx = [base + 0x3c]`) using `dt = [idler + 0x310]`. Horizontal velocity accelerates at `140.0` (`0x1dc18d8`) up to `170.0` px/s (`0x1dc18e0`) outside `25.0` px (`0x1dc184c`), and decelerates at `120.0` (`0x1dc18d0`) down to a `20.0` px/s floor (`0x1dc1844`, `50` ms/px) within `25.0` px until snapping to `target_x` with zeroed velocity (`0xdf5b52..0xdf5b5c`).
3. **Part 2 — Diplomatic offer icons (`0xdf5bad..0xdf5e6b`)**: animates offer icons (`0x160` bytes each, `y` at `+0x04`, `x` at `+0x08`, `vel_y` at `+0x0c`, `vel_x` at `+0x10`, `diplomessageicon_entry_window` at `+0x18`, `done` at `+0x140`) in the doubly-linked list at `mgr + 0x4c78` starting at grid index `[mgr + 0x08]` (active alert count) with the same `25.0` px / `20.0` px/s horizontal deceleration curve (`0xdf5c9d..0xdf5daa`), and calls `0x10805f0` for their expiring-offer alpha pulse (`+0x154` at `0x1080683`) and auto-decline timers.
4. **Part 3 — 114-alert condition & tooltip loop (`0xdf5e6b..0xdf6e9b`)**:
   - At `0xdf5e6b`, initializes the loop (`ebx = 0..0x72`) and at `0xdf5e7a` loads float constants.
   - Inside the loop (`0xdf5ec8`), each iteration constructs a target-list count guard (`0xdf57a0`, snapshotting the three target-list counts at `mgr + 0x4ca0/0x5750/0x61f0 + i * 0x18`) and destroys it after the iteration (`0xdf5800`, clearing `base + 0x40` to `0` if any count changed so session-dismissed alerts resurface on the next wrap). It evaluates alert `ebx` if `ebx == [mgr + 0x4af8]` (one round-robin inactive alert per frame) **or** `alert[ebx].window != NULL` (every currently active alert on every frame); otherwise skips to `0xdf5ee1` (`0xdf5800` guard).
   - Evaluates `switch (ebx)` via jump table `0xdff7b4` (`0xdf5ef2` onward), calling `0xe0cf40` and `0xe02260` on active alerts.
   - At `0xdf6e7d` (`0xdf6e85` wrap), increments `[mgr + 0x4af8] = ([mgr + 0x4af8] + 1) % 0x72`, then exits through `0xdf6e9b`.

### Measured hotspots (1780 Ottomans, 17 active alerts)

Because every active alert re-evaluates on every frame regardless of whether game state changed, late-game paused frames spend ~23% of main-thread wall time in `0xdf5860` (and speed-5 day-boundary frames spend ~1.5 ms/day, ~3% of total wall time):

- `alert_reinforcing_units` (`0x1b`): calls `0x34db90` twice, `0x34a9c0`, and `0x34d990`.
- `alert_build_province_improvement` (`0x0a`): checks every building across every owned province via `0x32acb0` and `0x32a420`.
- `alert_can_call_allies` (`0x39`) / `alert_condottieri_ai_hire` (`0x47`): evaluates full AI acceptance (`0x4ea1e0` → `0x59ef70` → `0x36a540`).
- `0xe02260`: rebuilds all active tooltips every frame, led by `alert_trade_company_investment` (`0xe0cc30`).
- `alert_uncontested_claims` (`0x1d`): scans province history trees (`0xa07290` → `0x9fa090`).
- `alert_national_decisions` (`0x0d`): calls `0xe075b0` → `0xe0fe50`, launching a TBB `parallel_for` over the entire decisions database (`0x488160`) and waking all worker threads every frame.

## Dynamic banner destinations

The left-click receiver at `0xe01070` advances each slot's cursor modulo its own target count. The targets belong to the manager that evaluated the conditions.

- Slot `0x14` calls `0xe00420`. It takes the country in view when observing one, otherwise the player's country, and follows the list at country `+0x1348`. Each node stores a province number and the next link at `+0x10`. Only provinces with bit `0x40` at `+0x958` participate. The receiver centers the camera without selecting the province.
- Slots `0x1e` and `0x38` both open page 10. The follow-up at `0xf8f1b0` builds `manage_overext_window`.
- Slot `0x57` calls `0xe00900`. The country stores an array of pointers at `+0x23f0` and its count at `+0x23fc`. An entry qualifies when its signed value at `+0x54` is below `+0x50` and the ratio of `+0x58` to `+0x5c` in thousandths is at most the global at `0x233ef7c`. A zero denominator gives -1. The lookup at `0x14cf730` takes the reference at entry `+0x40` and returns the registered object at unit `+0x10`, or null. The click also writes a cache at entry `+0x38` and clears map views at `0x818080`. The simulation can publish unit identities without either side effect.
- Slot `0x37` at `0xe01888` walks explorer names from manager `+0x6da0` (next at `+0x28`). For the chosen name it searches the slot's province list at `+0x5c68`. The lookup at `0x9dd840` compares the leader's name and returns the matching fleet for selection and camera centering.
- Slots `0x4f` and `0x5d` at `0xe01aae` and `0xe01e18` index separate arrays of trade node pointers at `+0x6d78` and `+0x6d90`, each with its count twelve bytes after the data pointer. Both pass the node to `0x831790`. The receiver can assign a fleet mission in place of opening the trade panel.

## Input event queueing (`0x836f10`)

`CInGameIdler` vtable `+0x18` (`0x81f9c0`) tail-calls `0x836f10(list, event)` to enqueue a `0x58`-byte `CInputEvent` (`device` at `+0x50`, `kind` at `+0x14`; `device == 0 && kind == 1` is bare mouse motion set at `0x156a3a3` in `0x1569c70`).

## Unknowns

- The remaining non-`alert_`-prefixed names in `0xdf20f0` and the exact condition logic of all 114 switch cases beyond the six measured hotspots were not individually audited.
- Whether any UI-only state outside commands (`0x14cea10`), game console runs (`0x1721320`), non-motion input (`0x836f10`), and script mutations alters an alert's text while paused is verified empirically by `alert-refresh` checked mode.
