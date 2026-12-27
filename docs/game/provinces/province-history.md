# Province history

The [province view](province-view.md) binds `top_section_window/history` at
`0x13450d2` and finds the sibling `history_window` at `0x1345223`. The
controller at province view `+0x2e8` holds the window at `+8`. Its back
button hides the window through `0x10d1e00`. The history toggle
(`0x134ad00`) ignores an empty selection, hides an open history, or fills
and shows it. A different province selected while history is open triggers
another fill at `0x1347bf4`. The normal province close path also calls the
toggle at `0x1346054` if history was open.

## Events

The fill routine `0x133a060` starts at province `+0x50` and follows each
node's `+0x10` link. It passes the event at node `+0` to `0x13397a0` with
two initially empty vectors of dates and game strings. This formatter
visits children at event `+0x20` first, including those of compound blocks,
then dispatches on the token returned through event vtable `+0x80`.
Each accepted change supplies its own date at `+0x10` and localized text.

| Token | Displayed change |
| --- | --- |
| `0x1b`, `0x284e` | Province or city renamed |
| `0x2723`, `0x2724` | Core added or removed |
| `0x2749` | Joined or left the empire |
| `0x283a`, `0x283e` | Culture or religion changed |
| `0x2841`, `0x2842` | Owner or controller changed |
| `0x2848` | Trade goods changed |
| `0x2852` | Building constructed or demolished |
| `0x286a` | Discovery |
| `0x28d9` | Advisor |
| `0x2b92`, `0x2b93` | Population increased in whole units or settlement became a city |
| `0x3866` | Charter company |

The formatter reads live country names, definitions and province state.
For example, `0x1338ae0` compares the controller with the province owner
to distinguish occupation from liberation. The caller retains both vectors
until it has filled the list, then destroys each string and frees both
buffers. The formatter takes no window or list argument.

## Rows and scrolling

At `0x133a246` years through 1 are skipped. The list uses
`province_history_entry` from `provincehistory.gui`. Only the first row
of each run of equal years gets the decimal year. The date combines the
short localized month (`0x14c75a0`, last argument 1), a space and the
one-based day (`0x14c8120` plus one). The native caller supplies a whole
description to the text box. Splitting embedded newlines into separate
rows is a framework display choice.

The final `history_list` call at `0x133a5ed` uses slot `+0xa0`. On a
standard list this is `0x15315e0`, which shows the list and calls layout
(`0x1531850`). It does not explicitly seek the last row. The layout uses
the slider's current value and sets its range from row count and capacity.
The framework requests the end after establishing that range on opening
or changing province. The slider setter `0x15554b0` applies the clamped
value without notifying listeners when its fourth argument is zero.
