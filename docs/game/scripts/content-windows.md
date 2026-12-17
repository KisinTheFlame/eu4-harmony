# How content scripts drive native windows

In 1.37.5 a mod can give the player new choices without adding a single
`.gui` element. A question, decision, mission or diplomatic action can
have its own conditions, text and effects. The game supplies the controls
and decides how to interpret the click. [Scripted GUI](scripted-gui.md)
has a separate way of binding script to elements by name.

## Ordinary effects and window names

The presence of a name in the token table says little about where it
works. For example, `open_window` and `close_window` in
[tutorial chapters](../interface/gui-loading.md#tutorial-pages-and-extra-windows)
have tokens `0x2c6e` and `0x2c53`. In the [ordinary effect reader](runtime.md)
`0x5dec50`, the comparisons starting at `0x5e0a65` recognize only
`0x2b17`, `0x2c04`, `0x2cc9`, `0x2cf4` and `0x2e09` in that branch.
Both window tokens fall through to name lookup at `0x5e4b04`. This path
tries content names, including a scripted effect in the
[scripted effects database](../program/startup.md) at `0x5e4e02`.
If all lookups fail it reports "Unknown effect type" at `0x5e4ed2`.
Neither token gives an ordinary effect a built-in way to open or close
a named window.

## Questions and navigation

For a two-step example, `common/on_actions/00_on_actions.txt` lists
`flavor_got.1` under `on_startup`. In `events/flavorGOT.txt`, Gotland
with Lions of the North and the required flags clear can choose monarchy
missions or proceed to `flavor_got.38` for a choice of republican or
pirate missions. The branches set country flags and use
`swap_non_generic_missions`. The on-action supplies the occasion, and
the [questions](../diplomacy/questions-and-offers.md#questions) supply
the player interaction. The event window builder loads the literal
`EventWindow` at `0x10ba20a` and uses `event_option_entry` for visible
options at `0x10bb5e1`. Vanilla defines both in `interface/eventwindow.gui`.

An option can give the player two different clicks. In `events/Colonial.txt`,
`colonial.1` saves an empty neighboring province as an event target.
The first option has `goto = empty_neighbor_target` and effects there.
The second has a trigger and `goto = root`.

- The option reader `0x6f6b40` stores `highlight` at `+0x120` and the
  `goto` token and text at `+0x124` and `+0x128`. It forwards effect keys
  to the block at `+0x50`. The builder tests the highlight byte at
  `0x10bb65d` and uses the fixed sprite `GFX_event_button_547_green` when set.
- The builder looks up `event_option_button` and `event_option_goto_button`
  at `0x10bb631` and `0x10bb650`. They share the event number, original
  option number and the event's script scope. The answer uses the receiver
  at window `+0x128`. For navigation, `0x10b9a30` first checks that
  `0x6f6d00(option, scope)` resolves a nonzero province. Only then does
  the builder subscribe the receiver at `+0x308` (`0x10bb80c`).
- That receiver calls `0x10c0210`. It splits the name, resolves the event
  by number and resolves the option's province again. The event's own
  `event_goto_province` uses the same receiver with suffix `_-1` and a
  separate resolver `0x6effd0`. Both call `0x6ebc90`, which uses
  [map manager slot `+0x278`](../interface/message-pop-up-actions.md#2-go-to)
  and updates map state. Neither submits an answer. The navigation tooltip
  for an option also resolves the province for `GOTO_PROVINCE` (`0x10bfe40`).

## New diplomatic actions

`common/new_diplomatic_actions/00_diplomatic_actions.txt` contains both
`static_actions` and new keys. The reader `0x5b72e0` handles the former
separately. For each new key it makes a 0x260-byte definition with
vtable `0x1ce1f70`. Its reader `0xac6ab0` takes the following fields.
The offsets here are object starts, before the
[trigger reader adjustment](triggers.md#the-trigger-object).

| Definition | Fields |
| --- | --- |
| Presentation | `category` at `+0x30`, `alert_index` at `+0x34`, `alert_tooltip` at `+0x38` |
| Response | `require_acceptance` at `+0x58`, initially zero |
| AI | `ai_acceptance` at `+0x60`, `ai_will_do` at `+0x88` |
| Conditions | `is_visible` at `+0x100`, `is_allowed` at `+0x178` |
| Effects | `on_accept` at `+0x1f0`, `on_decline` at `+0x228` |

The [diplomacy panel](../diplomacy/diplomacy.md#the-diplomacy-panel)
lists these under one type, `0x3662`. Its visibility path through
`0x35a8f0` calls `0xac95a0` on the definition. Action slot `+0x80`
(`0xac6750`) calls `0xac8f10` for the allowed conditions and their
failure text. Both evaluate with the actor and recipient in scope.
The [panel's click](../diplomacy/diplomacy.md#the-windows-the-panel-opens)
uses `DefaultDiplomacyDialog` for this type.

The type alone cannot identify the choice. The action writer `0xac6540`
writes `action_type` (token `0x3668`) with the definition key, then the
base fields. The reader `0xac65a0` looks up that key and stores the
definition at action `+0x40`. Execution at `0xac6390` runs `on_accept`
through `0xac8690` for state 2, or state 0 when slot `+0xd0` (`0xac6980`)
says no acceptance is required. State 1 runs `on_decline` through
`0xac8ad0`. For example, `demand_sacrifices` needs no answer and
`reign_in_eyalet` requires one. Both use that same native action class.

## Other inputs to native controls

| Input | What the game takes from it |
| --- | --- |
| `decisions/`, `missions/` | [Entries, prerequisites, checks, tooltips and effects](triggers.md#the-content-where-its-triggers-are-and-where-the-interface-shows-them). The [mission preview buttons](scripted-gui.md#a-mission-preview-from-refresh-to-execution) have a separate binding. |
| `common/diplomatic_actions/`, `common/on_actions/` | Existing [calls to arms](../diplomacy/diplomacy.md#executing-a-declaration-of-war-and-joining-participants) can test extra conditions and run effects or events. |
| `common/scripted_triggers/`, `common/scripted_effects/` | [Reusable script](parameterized-script.md) evaluated where content invokes it. |
| `common/scripted_functions/` | [Named checks](../countries/power-spending.md#commonscripted_functions) such as `can_reduce_war_exhaustion` at game-defined call sites. |
| `customizable_localization/` | [Text chosen in scope](scripted-gui.md#text-and-hover), potentially reading live countries, provinces or event targets. |
| `common/defines.lua`, `common/alerts.txt` | Values such as the [time to answer a question](../diplomacy/questions-and-offers.md#the-pending-events), and categories, sounds and icons for [built-in alerts](../interface/alerts.md). |

These findings come from the shipped data and static code. The readers
above expose no way to supply an arbitrary window template and bind a
chosen control to an effect. This does not rule out other specialized
readers. AI initiation of new diplomatic actions and the handling of
unknown alert names were not checked.
