# What the game's message window does with its Go to button and its shields: a static study

Date 2026-11-09. Subject: vanilla 1.37.5 `eu4.exe`, image base `0x140000000`. All addresses below are **RVAs**.

Method: static analysis only; the game was not started and no process was attached. Disassembly with capstone, `.pdata` function bounds, RIP-relative references, `E8`/`E9` calls and vtable slots scanned with scripts written for this study. What is marked **verified** was seen in the bytes; what is marked **inferred** is a judgment drawn from structure. All prototypes are tentative. The map manager (`campaign::world::MAP_MANAGER`, `[0x233fe78] + 0x1e00`, class `0x1cb8460`) is the object [extension-windows.md](extension-windows.md) and [notice-window.md](window-construction.md) call the idler.

It is the research for [extension windows](../../../cli/skills/ui/windows.md): a Go to that glides as the game's does, and shields that open the country's diplomacy view.

## Conclusion

- **Go to** (verified): the message window's left button runs the action supplied by the sender; for the messages that name a place it is the map manager's method at vtable `+0x3c8`, `0x830150(map manager, message*)`. For a province it closes the views over the map (`0x818080`), may select the province (below), and calls **`0x80fe20(map manager, province)`** and nothing after it: the camera glides, as [camera.md](camera.md) says of the game's own moves. The framework's camera moves at once only because it calls `0x109cd80` after `0x80fe20`; leaving that out is the game's Go to.
- **A shield's click** (verified): the game's shields are wired by a helper the map manager keeps at `+0x58`, whose click handler `0x10b4720(helper, widget)` reads the country index from the widget (vtable `+0x1c0`) and calls **`0x821420(map manager, tag)`**, which opens the diplomacy view on that country.
- **A framework shield can take the same click** (verified for the slots, inferred for the whole): the slots the helper uses, `+0x218` (country), `+0x1b0`/`+0x1c0` (index), `+0x170` (clickable) and the click signal at `+0xc8`, are those of the game's button class `0x1d58218`, which the framework's window shields (`guiButtonType`, `standarddialogshield`) already are; the framework's flags set `+0x218` and `+0x1b0` themselves. So either `0x10b4100(helper, widget, index, 1, 1, 1)` wires the framework's shield as the game wires its own, or the framework's own click handler calls `0x821420(map manager, tag)`.

## Message ownership and timing

The dispatcher at `0x8c07b0` copies the message at `0x598d90` before
the window factory consumes it. For an icon the dispatcher constructs
the window first. The icon constructor at `0x123f800` receives the
window and another copy of the message. Opening the icon at `0x123ffb0`
shows the stored window at `+0x130`, queues it and clears that pointer.

The log entry with a bound action goes through `0x8d4660`, which reads
the current date and can supply the sender's capital. The idler takes
ownership through slot `+0x228`. The log at `0x1241af0` can keep a line
in history even when the filter at `0x1240e50` hides it. A participant
matching the viewer can also match the interesting country filter.
The other countries filter tests only whether both participants fall
outside the interesting group.

### Message actions in ordered single-player sessions

At `0xe428b0` the country window constructor copies the agreement action
into the window. In ordered play the simulation thread keeps a nonempty
copy in stable storage. The GUI constructs the window with both actions
empty. Agreement at `0x8cc310` consumes the binding only for the country
window table `0x1d2aba8`. Destruction at `0x838b50` retires an unused binding.

For `0x8c07b0` the simulation thread owns the action and a separate copy
of its message. Windows and icons receive only display data. The branch
at `0x8c5a0f` uses the captured presence of an action to wire Go to.
At `0x8c0fa5` a clickable log entry (table `0x1cc1ca0`) gives up its
action at `+0x90` before transfer. The simulation thread destroys that
original and keeps its copy. Both `0x8cc340` and `0x8d2df0` submit ordered
inputs. A false return closes only the originating message window.
The window and row retain their bindings until `0x8cc269` and
`0x8d2d80` respectively. An admitted click retains its identity through
execution. The last release queues the identity for simulation cleanup.
A world reset clears the table after simulation work stops.

The 17 panel action tables select country pages or toggle the papacy
and empire windows. Both religion actions use `0x42f2e0`. The simulation
thread resolves other actions against the current world. It updates
the temporary selection list and each selected byte immediately.
For example, `0xa180b8` tests the province again after `0xa1809f`
clears selection. The GUI replays selection, view closures, window
dismissal and camera moves in call order with a publication pinned.
The trade action at `0xd81b00` sets map mode `0x1c` through `0x821ff0`
before aiming at the node. The simulation drains this change during
map production.

### Log audience and message settings

The simulation tests each country against the viewer's interest list
at `+0x70` with `0x84c080`. The GUI uses published interest and viewer
indices in the predicate at `0x1240e50`, insertion at `0x1241af0` and
rebuilding at `0x1241cf0`. Opening settings from a window at `0x1243500`
or a row at `0x821db0` selects the definition's primary, secondary,
interesting or other slot in that order (`+0x88`, `+0x90`, `+0x98`, `+0xa0`).
These GUI paths require neither the world nor the country manager.
Confirmation at `0x1243190` submits the five button states. The simulation
writes map text, log, window, pause and icon flags at `+0x10` through
`+0x14` and saves with `0x8bfd50` on the settings from `0x8bf160`.
Only then does the GUI refresh at `0x8239f0`.

### Heir names

Opening the window consumes no random draws. A click at `0x8d1b80`
submits the displayed bytes of `Line3`. The simulation resolves the
current heir and steps the world generator at `+0x80` with `0x14c71b0`
once per attempt. It passes that seed and the heir's sex to `0x3146f0`.
The comparison at `0x8d1d0f` checks length and bytes. The first different
name wins, or the fiftieth draw if all match (`0x8d1d24`). The GUI applies
the returned game text only to the live editor in the original context.

## 1. How the window is built and where its buttons lead

- **The factory** `0x8c1430` builds the window for a message by its kind (`[[message + 8] + 0x58]`); kinds 0 and 7 get `DefaultPopup` (string `0x1cc0a68`, `interface/eu3dialog.gui`), the others the land and naval combat windows, the colony windows, the heir naming and the new subject windows. The message handler `0x8c07b0` (`messagehandler.cpp`) calls it and posts the window (`0x6ecae0`). The handler's third argument is a `std::function` (MSVC layout: 0x38 bytes of storage, the implementation pointer at `+0x38`; `+0x00` copy, `+0x10` call, `+0x20` delete), the action the message carries (verified).
- **The constructor** `0x8c1f80(window, handler, message, std::function*, …)` (first bytes `4c 8b dc 4d 89 4b 20 49 89 4b 08 53 55 56 57 41 54 41 55 41`) calls the base window constructor `0x10a03f0` with empty agree and decline actions, sets the vtable `0x1cc1df8`, keeps the handler at `+0x1b8`, copies the message to `+0x1c0`, and copies the action into its own `std::function` at `+0x2c8` (implementation pointer at `+0x300`). Three member actions (vtable `0x1cb80c8`: `+0x08` object, `+0x10` function) are kept at `+0x250` (`0x8cc340`, the action), `+0x4b8` (`0x8cc390`, the Settings button: the `MessageSettingWindow` through `0x1243500`) and `+0x530` (`0x8d1b80`, used by kind 6). Then the kind's filler runs; for `DefaultPopup` `0x8c4370` (verified).
- **The filler** `0x8c4370` writes `Header`, `Line1`..`Line6`, places the buttons, and decides them by the message's settings at `[window + 0x1c8]` (verified). The 2026-11-15 follow-up below distinguishes the chosen button group from an explicit show call:
  - byte `+0x60` clear: `AgreeButton` and `DeclineButton` hidden, `CenterOK` selected to close the window through the base's handler at `+0x90`, its text the settings' key (`+0x38`) with `_BTN1` (`0x8c5a6c`–`0x8c5b5a`). This branch does not explicitly show `CenterOK`.
  - byte `+0x60` set: `CenterOK` hidden, the two buttons' texts the key with `_BTN2` (agree, `0x10a29e0`) and `_BTN3` (decline, `0x10a2a80`); when the window has an action (`+0x300` not null), `DeclineButton`'s click signal (`+0xc8`) loses the base's close (`+0x90`, signal vtable `+0x10`) and takes the action handler `+0x250` (`+0x08`) (`0x8c5a0f`–`0x8c5a64`). So the game's Go to is the **left** button, `DeclineButton` (z, Esc in `eu3dialog.gui`), and the agreeing button on the right closes.
- **The action handler** `0x8cc340(window)` (`40 53 48 83 ec 20 48 8b d9 48 8b 89 00 03 00 00 48 85 c9 74`) calls the `std::function` with the message (`+0x1c0`); if it answers false it closes the window (`[+0x1b0]`'s vtable `+0x10`) and marks it closing (`+0x114` = 1) (verified). See the return conditions below.

## 2. Go to

- **The action.** Message senders such as `0x1af280`(handler, message, object, member function pointer) wrap a member function pointer into the action (`std::function` vtable `0x1c426b0`, call `0x1af4d0`: `this + adjustment`, then the function). The function the callers looked at give (`0x1adbbe`, `0x306fdd`, `0x703a8c`, and 26 RIP references in all) is **`0x1af510`** (`48 8b 01 ff a0 c8 03 00 00`: `jmp [vtable + 0x3c8]`), the object the map manager (verified for these three; that every place-naming message goes this way is inferred).
- **The map manager's `+0x3c8`** is **`0x830150(map manager, message*)`**. It closes the views over the map through `0x818080`, then walks the idler's list at `+0x78` and calls virtual `+0x28` on the first entry answering true at `+0x30`. The settings key is a string at `[message + 8] + 0x38`. The separate detail string is at `message + 0x60`.
  1. `STOPIMPROVERELATIONSMAXOPINIONUS` posts command type `0x2f57` at `0x83024b` and returns **false**. This is the only false result. The caller tests it at `0x8cc362` and closes on false. The sender at `0xa6dbb9` uses `0x8d4660` with the player tag in the seventh argument. The command takes that tag from message `+0x30` into command `+0x50` and the other country from message `+0x28` into command `+0x58`. Writer `0x2b1330` and reader `0x2b14b0` use tag fields `0x289d` and `0x6b` respectively. The validity check at `0x2b1640` requires an active entry for this pair. Execution at `0x2b1260` removes it.
  2. `MERCHANT_ARRIVED` calls `0x831790` at `0x83028a` with the trade node at `[message + 0x48] + 0xe8`, then continues with the detail checks. See [alerts.md](alerts.md) for the fleet mission branch.
  3. The detail keys `land_tech` and `naval_tech` open country page 11 through `0x820990`, `production_tech` and `trade_tech` page 0, and `government_tech` page 1. Next the settings key `STABDROP` opens page 10. `EMPEROR` checks the emperor and discovery of its capital before `0x80c610`. `CURIACONTROLLER`, `CURIACONTROLLEROTHER`, `CARDINALDEATH`, `NEWACTIVECARDINAL`, `FUTURECARDINALDEAD` and `FUTURECARDINALLOYALTYSTOP` check the viewer's religion at `+0x110` and `+0x578` before `0x80c670`. Otherwise the detail keys `view_court` and `view_government` open pages 2 and 3. The settings keys `LEADERDIED` and `LEADER_ARRIVED` open page 11.
  4. Only `BUILDING_DONE` reaches the province lookup at `0x8305cf`. It uses the province at message `+0x48` or, when null, the capital of the tag at `+0x28` if valid and `+0x30` otherwise. If the selected flag at province `+0x18` is zero at `0x83061f` it calls virtual `+0x258` and selects `province + 0x10` through virtual `+0x230`. It calls `0x80fe20` at `0x83065d` to aim at the signed pair at `[province + 0x28] + 0x7c`. Other unmatched keys skip camera movement. All these paths return **true**.
- Nothing in this path calls `0x109cd80`, so the camera glides (verified), and the zoom with a panel open, `0x139c6a0`, is not used (verified: its four callers are the province view's and three others, none in this path).
- `0x80fd30(map manager, province ID)` is the map manager's `+0x278`: the province from the world's array (`+0x1ca8`, stride `0x2e10`), then `jmp 0x80fe20` (verified).

## 3. The shields and the diplomacy view

- **Setting a shield.** The filler calls `0x10a21e0(window, tag, faction or null, star, clickable)` for `LeftShield` and `0x10a24d0` (same first bytes, `48 89 5c 24 18 48 89 54 24 10 55 57 41 54 41 55 41 56 48 83`) for `RightShield`, the tags read from the message at `+0x210`/`+0x1e8` and `+0x218`/`+0x1f0`, the fifth argument 1 (`0x8c5b67`–`0x8c5c87`). Each finds its element by name in the window's table (`+0xa98`), then calls `0x10b44b0(helper, widget, tag, clickable, clickable, clickable, 1, 0)` with the helper `[map manager + 0x58]`; `LeftStar`/`RightStar` are shown when `star` is set (verified).
- **`0x10b44b0(helper, widget, tag, a, b, c, d, e)`** (`48 89 5c 24 08 48 89 74 24 10 4c 89 44 24 18 57 48 83 ec 40`): the widget's vtable `+0x218` with `{tag, d, e}` (the framework's `SET_COUNTRY`, `0x10b56b0`, which it calls with `{tag, 1}`), then `0x10b4100(helper, widget, tag's index, a, b, c)` (verified).
- **`0x10b4100(helper, widget, index, clickable, right click, tooltip)`** (`48 85 d2 0f 84 da 01 00 00 48 89 5c 24 08 48 89 74 24 10 48`): the widget's `+0x1b0` with the index (the button class's `0xfaab90`, `mov [rcx+0x138], edx`); when clickable, the helper's handler at `+0x278` subscribed to the widget's click signal `+0xc8` (signal vtable `+0x08`; `+0x10` unsubscribes when not); with a right click, the handler at `+0x358` and the widget's `+0x170` with 1 (the button class's `0x1593860`, `mov [rcx+0x161], dl`); with a tooltip, `DefaultShieldTooltip` (verified). The helper's constructor sets the handler at `+0x278` (vtable `0x1cb8150`, object `+0x280`) to **`0x10b4720`** at `0x10b3c31`, and the one at `+0x358` to `0x10b4970` (verified).
- **The click** `0x10b4720(helper, widget)` (`48 85 d2 0f 84 3e 02 00 00 53 48 83 ec 30 48 8b 02 48 8b ca`): the index from the widget's `+0x1c0` (the button class's `0xfaab80`, `mov eax, [rcx+0x138]`), the country's tag `[country + 0x20]` from the country manager (`0x233d8d0`, array `+0x118`); then, with the map manager and in a game (`[0x233fe78] + 0x7484`) and the map manager's `+0x388` answering yes (for the map manager's class it is `0x8f440`, always yes): for a valid tag of a kind other than rebels whose index is none of `campaign::globals::SPECIAL_COUNTRIES`, **`0x821420(map manager, tag)`**; for the rebels and an index of 0 or less, `0x8214e0` (the rebels' list, `revolters_listbox`). Out of a game it calls the map manager's `+0x280` with the country's capital (verified).
- **`0x821420(map manager, tag)`** (`48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 20 48 8b 81 10 11`): the diplomacy view `[[map manager + 0x1110] + 0x20]`; `0xf15c30(view, 0)` (its `select_rivals_window` and `countryview_tabs`), `0x820990(map manager, 4)`, which closes the other panels and shows that one (inferred from its other uses: `0x830150` passes 0 to 3, 10 and 11), then `jmp 0xf01870(view, tag)` (`48 89 54 24 10 53 57 48 83 ec 58 48 8b f9 48 8b da 48 8b 0d`), which sets the country shown, next to the player's tag at `+0x148`, among the functions that fill `diplomatic_listbox`, `show_diploactions` and the trust and favors bars (verified that it is the diplomacy view's code; that the view then shows that country is inferred). It has nine call sites and is the map manager's way to open the diplomacy view for anyone.

- **`0x820990(map manager, view)`** (`40 53 55 57 48 83 ec 20 4c 89 7c 24 58 48 8b d9 44 8b fa e8`): first `0x818080`, then the view number kept at `+0x1108`, and, when the view is to show, each view of the vector `+0x1110`..`+0x1118` that answers open (vtable `+0x40`) hidden (`+0x38`, `+0x28`). It does not call `0x80c6e0`, so an observer on that function does not hear a view opened this way (verified in the game: the diplomacy view opened from a framework shield left an extension window that is a big panel open, until the framework observed this function too).

## 2026-11-15 follow-up: action selection and actual display

The original study described the button selected by the filler as "shown". Reading the complete filler, its action-label helpers and the base initialization distinguishes the calls more precisely:

- Base initialization `0x10a06c0` creates the root and calls its GUI show slot at `0x10a0779`, before the message-specific filler. Window GUI show `0x1547d90` invokes `0x154e500` with a show-element operation (`0x1d92c28`, method `0x15f5e60`), which visits the button group and calls each button's show slot. [message-button-drawing.md](message-button-drawing.md) records the complete propagation.
- Filler `0x8c4370` computes line heights, stretches the background and repositions the three action buttons before selecting a group. In single-button mode it hides both side buttons and sets `CenterOK`'s label and close handler. In two-button mode it hides `CenterOK` and sets the side labels through `0x10a29e0` and `0x10a2a80`. Neither label helper, nor the single-button branch, explicitly shows the chosen group. The preceding base show supplies its initial visibility.
- The filler's final ordinary root GUI slot `+0x108` (`0x15466d0`), and the special root slot `+0x60` (`0x1546560`), detach and reinsert the root's graphics node through node slots `+0xe0` and `+0xc8`/`+0xd0`, using the graphics context's first GUI root. These are graphics-tree ordering operations, not the first show of the action buttons.
- The buttons' `largefloaterbutton` is a text sprite. Visibility, graphics-node activity, cached texture retention, a nonempty mesh, draw-list membership, clipping and drawing color must be examined separately from the final picture. The [drawing study](message-button-drawing.md) records the checked fields and call chain.

These are static facts, not a diagnosis of the reported missing buttons. The [annexation-result run](../../research/interface-evidence.md) and the [drawing follow-up](../../research/interface-evidence.md) record runtime observations and their limits separately.

## Dependency points this suggests

| What | RVA | First bytes |
| --- | --- | --- |
| Open the diplomacy view on a country, `(map manager, tag)` | `0x821420` | `48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 20 48 8b 81 10 11` |
| Wire a shield's click, `(helper, widget, index, clickable, right click, tooltip)` | `0x10b4100` | `48 85 d2 0f 84 da 01 00 00 48 89 5c 24 08 48 89 74 24 10 48` |
| The shield click handler | `0x10b4720` | `48 85 d2 0f 84 3e 02 00 00 53 48 83 ec 30 48 8b 02 48 8b ca` |
| The shield helper, `[map manager + 0x58]` | field | read at `0x10a2361` (`48 8b 49 58`) |
| The game's Go to, `(map manager, message*)` | `0x830150` | `48 89 5c 24 18 56 57 41 56 48 83 ec 20 4c 8b f2 48 8b f1 e8` |
| Close the views over the map, `(map manager)` | `0x818080` | `48 89 5c 24 10 57 48 83 ec 20 48 8b 99 80 1b 00 00 48 8b f9` |
| Select a province, `(map manager, province + 0x10)` | `0x8181d0` | `48 85 d2 74 49 53 48 83 ec 20 48 89 74 24 30 48 8b da 48 89` |

## Not verified

- Nothing here was run. That `0x821420` from a framework shield's click opens the diplomacy view, that a framework shield wired by `0x10b4100` behaves as the game's, and that `0x8181d0` opens the province view were not tried in the game.
- The country page numbers passed to `0x820990` were traced at the call sites. Only page 4 was independently identified as the diplomacy view.
- Whether the helper's subscription is removed when a framework window is killed (the signal owning its subscriptions) was not looked at; a framework that subscribes its own click handler and calls `0x821420` does not depend on it.
