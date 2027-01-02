# Choosing a minority for a colony

EU4 1.37.5. The [colonist command and eligibility rules](../diplomacy/envoys.md#colonists)
also apply when the player selects a homeland through the colony panel.

## Opening and closing

The send receiver at `0xe39600` calls `0x264ec0` on the acting tag. This
checks the Golden Century switch, including the thread-local override, and
requires the capital's colonial region to fail its validity test. For an
unowned target with a valid colonial region the receiver shows
`select_minority_culture_window`, hides its child
`select_minority_province_window` and refreshes the groups. This branch
does not test whether any eligible groups exist. Other destinations take
the ordinary send path immediately.

The parent constructor at `0xe2df30` binds cancel to `0xe2e2a0` and
ordinary send to `0xe2e2e0`. The latter posts the ordinary order before
hiding both windows. A homeland row posts its province as the expulsion
source and hides both windows at `0xe3c870`.

## Group order and tooltip counts

`0xe2e7a0` scans the acting country's owned province IDs. A listed
province can contribute to both maps. Culture and religion each use
their localized name bytes as the ordered key. Matching the primary
culture excludes only the culture contribution. Matching the state
religion excludes only the religion contribution. A map entry tracks
the available count, the total listed count and acceptance. The first
province for a name supplies the definition and acceptance, through
`0x2fc3e0` for culture or `0x36e300` with a null third argument for religion.

The list traverses available cultures, available religions, unavailable
cultures and unavailable religions. At `0xe2f400` and `0xe2f670` the fifth
argument controls enablement. The sixth argument supplies the tooltip's
`NUM`, including unavailable provinces. The native localisation key for
an unavailable group ends in `UNVAILABLE`. The main and delayed strings
are copied separately at `0xe39ed0`.

## Homeland rows

`0xe2e320` and `0xe2e560` filter listed provinces by the chosen definition.
`0xe30270` compares total development in descending order. The list
builder at `0xe3a510` restores the scroll position across rebuilds.
`0xe3a090` sets enablement independently for each row. Its tooltip callback
at `0xe3a070` asks the same availability check for reasons.

Total development is the sum of tax, production and manpower in
thousandths, each read with the last arguments 1 and 0. Each bonus
multiplies this sum by a signed factor and divides by 1000, truncating
toward zero. Development uses the factor at `0x233da08` and truncates
again to whole points for `GREEN_TEXT`. Settler chance uses the factor
at `0x233da28` and the colored percentage formatter at `0x14bc620` with
two decimal places. The religion frame comes from the homeland even when
the chosen group is a culture. The caller uses the standard library sort at
`0xe2e4e4`. The comparator has no secondary key, so equal-development
provinces have no guaranteed relative order.
