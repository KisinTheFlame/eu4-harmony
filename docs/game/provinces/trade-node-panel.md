# Trade node links and shields

The trade panel has two layouts in `tradeinterface.gui`. Both use the
same [trade node](trade.md), selected at controller +0xf8.

## Incoming links

The opening path at `0x13cd6a6` calls `0x13d5560`. It builds
`incoming_nodes_listbox` in definition order, including links with no
current flow. Definition +0x80 and +0x88 bound a vector of definition
pointers. Each target's index at +0xd8 resolves through the world's
node array. Both link boxes use the `TradeNodeLink` template.

The row constructor `0x13cc740` labels the button with the localized
name at definition +0x30 when `0x3755e0` finds **any** discovered member
province. Otherwise the label is five question marks. Only discovery of
the location province at definition +0xdc controls click availability.
The hover at `0x13ccc70` checks knowledge of the node first, then its
location. The click at `0x13cce80` enters `0x831790`, which also handles
assigning a fleet mission. The GUI can navigate using a published node
index and province number without entering that mission path.

## Piracy and fleets

The refresh at `0x13cfb60` finds the PIR tag and shows the negation of
node +0xc4 with the percentage formatter `0x14bbe90` at two decimals.
Both the shield and the number reach `0x13d34ba` in the hover dispatcher
`0x13d1d90`. The world's privateer and hunter gun arrays at +0x21e0 and
+0x21f8 hold integers indexed by node +0x120. The game abbreviates both
with `0x14bf160`. The first substitution in `PIRATE_HUNT_TOOLTIP` is
`HUNT` at `0x13d35bb`. The template supplies the percent sign after the
colored penalty.

The ship label and hover use `0xb5b890` to count ships with positive
trade power in fleets protecting this node. The hover reads ship power
through `0xb5b5a0` with a null breakdown. This returns the entry's
+0x1c field. The delayed text appears only for positive privateer power
at entry +0x20, with the ship count from `0xb5b7a0`. Both counters resolve
the fleet mission's node through `0x9101b0`. The formatting helpers
`0x13dc1c0` and `0x13dc2e0` pass the counts as text and power as fixed
point values to localisation.

## Temporary trade power

The daily refresh and the panel update can both reach `0x13d80a0`.
It walks each country's modifier chain at entry +0x90, following
+0x10 from each link. Each pointed-to modifier with nonzero +0x34 or
+0x38 gets a separate `trade_node_modifer` row. The shield
`trade_node_trader_shield` is an icon. The controller's merchant picker
flag at +0x489 hides the box at `0x13d0893`. The ordinary mission choices
also use `envoy_list`, so the list can be visible in either mode.

The hover dispatcher calls `0x13cd790` with a row and a destination
string. The only row inputs are the tag at +0x50, modifier at +0x58
and node at +0x60. It searches that country's chain for the exact
modifier, formats flat and percentage contributions separately, and
appends an expiration date for a nonnegative remaining day count at
modifier +0x30. The formatter reads the world date and multiplies
remaining days by 24. It has no dependency on a live GUI element.
