# Settlement growth in the province view

The province window binds `settlement_growth_checkbox` at `0x136d313`.
The refresh at `0x1373bf0` compares the province owner's tag index with
the acting country's index, checks Dharma (`0x233ff98` with the thread-local
override), and excludes countries with a native tribe at `+0x9a78`.
The toggle has a separate hidden flag at `+0x230`. Show (`0x152d460`)
honors that flag. Hide (`0x152d480`) leaves it unchanged.

The hover branch at `0x137a024` looks for construction kind `0x38a2`
with `0xa1ba90`. The refresh and click paths inline the same list walk.
When absent, `0x262060` checks the acting country and province, accepting
an optional output string for the refusal. The delayed text appends
`SETTLEMENT_GROWTH_DESC` even when the button is disabled. Its chance
comes from `0x261e50(out, province)`, formatted by `0x14bc620` as a
one-decimal colored percentage. Its increase is the integer at `0x233da18`.

A running assignment makes the toggle checked and enabled even without a
spare colonist. Its description subobject at `+0x10` has vtable
`0x1c4bad0` (installed at `0x445e21`). Slot `+0x18` calls `0x261640`,
which constructs a tooltip aggregate with both strings and flags. The
province view wraps only the first string in newlines. That string describes
travel until arrival and then the colonist's work and chance of success.

The click at `0x136e7e0` opens a confirmation using the province name.
The send and cancel callbacks at `0x13860d0` and `0x1386260` set
`settlement_growth_construction=yes` on their respective colonist commands.
The send reader `0x446140` stores this at `+0x60`, leaving the expulsion
province empty. The cancel reader `0x4466b0` stores it at `+0x5c`.
The [colonist command checks](../diplomacy/envoys.md) differ in an important
way. Sending checks eligibility again. Cancellation with the flag set
accepts a nonnegative location without verifying that the original
assignment is still running.
