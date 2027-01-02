# Trade companies in a node

The [node panel](trade.md) refresh at `0x13cfb60` calls `0x13cee20` at
`0x13d0865`. The node byte at `+0x130` chooses the company window.
The label uses the first valid region in the definition's province vector
(`+0x68..+0x70`). A province's region is at `+0x8a8`, validity is virtual
slot `+8`, and its definition at `+8` holds the localized name at `+0x70`.
The label precedes the Wealth of Nations or Dharma gate at `0x974d60`.

With that gate open, node `+0x58..+0x60` supplies company pointers in
display order. The row constructor at `0x13ce040` uses the owner tag at
company `+0x1c0` and the region at `+0x10`. The row's hover at `0x13ce230`
formats `WHO_HAS_TRADE_COMPANY_IN` with the owner's name and this region.
The node production bonus uses `0xb60340` to weight each company's power
share by its owner's last embraced institution, then multiplies the sum by
modifier `0x15` from static set `+0x920`. Given an output string, the same
function writes the contributions for `GOODS_PRODUCED_BONUS`.

## Bulk assignment

The refresh tracks the actor's owned provinces in this node with valid
regions. With none, it hides the button. Any nonmember selects frame 3,
even if every nonmember fails the eligibility test. Only a nonempty set
of members with no nonmember selects frame 4. The hover at `0x13d1d90`
tests the same frame and availability. The region investment warning at
`0xb41840` gathers distinct areas and calls `0xb413f0` for the actor's
investments. The removal hover uses it directly. The confirmation includes
it when Dharma is active.

The click at `0x13d7020` scans the definition in order, checking the same
rules as the [province button](../diplomacy/envoys.md) at `0x3ba790`
and `0x3ba280`. These include statehood, HRE membership, the removal
penalty unless bypassed, the optional religion group restriction and the
capital's superregion. If no additions qualify the click scans again for
members. A disabled frame 3 must never enter this fallback.

The confirmation at `0x13ce370` copies the IDs and uses the first target's
region to choose the new or existing company text. The removal text uses
the region name as `COMPANY` and shows the date advanced by the months at
`0x233f244`. On acceptance `0x13cec60` posts one command, token `0x2fa9`
or `0x2faa`. The shared writer at `0x5dac50` and reader at `0x5dace0` use
`country` and a list of bare province IDs under `province_list` (token
`0x2fc1`). The single province field stays zero. The validity slot at
`0x5dae80` only checks the DLC gate. The bulk add loop at `0x5daa40` passes
each province directly to the region, whereas bulk removal at `0x5daf70`
checks ownership before removing each member. Revalidate the full ordered
list before posting.
