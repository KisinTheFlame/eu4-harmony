# World objects and their lifetimes

EU4 1.37.5. Addresses are RVAs in `eu4.exe`. The code paths below explain how
the [game state](architecture.md#the-game-state), the country manager, the
map and the interface reach the same objects. The [heap census](world-interface-coupling.md)
records observations from a running game separately.

## What an in-game load replaces

An [in-game load](saves.md#cached-data-rebuilt-after-reading) calls
`0x210000` with history reading disabled. The calls below are in execution order.

1. At `0x21031b` the application calls the world's deleting destructor
   (`0x74bf70`, first slot of `0x1cb00c8`). Its base destructor `0x74dd50`
   calls `0x286250` on the country manager at `0x74ddc3`. This walks the
   manager's contiguous block at `+0x108`, calling `0x2cbf20` once per
   country, then frees the block at `0x2862c7`. The base destructor frees
   the manager and clears `[0x233d8d0]` at `0x74ddd7`. The deleting
   destructor frees the `0x7518`-byte world at `0x74c006`.
2. The application clears `[0x233fe78]` at `0x21031d` and calls `0x74c080`
   at `0x210324`. This creates the world when that global is empty.
3. At `0x2103d3`, [country setup](load-preparation.md#country-setup-contains-map-and-graphics-work)
   (`0x207310`) builds the countries and replaces the runtime provinces.
4. Only then, at `0x210401`, does `0x749020` bind the world to those
   objects and clear their state in place. An address reused across the
   load can therefore refer to a newly constructed object.

## Countries and provinces

**Countries.** In `0x2830a0` the number of countries is the initial
`[manager+0x100]` plus seven counts at `0x233fcb8` through `0x233fcd0`.
The manager allocates that many `0x9b78`-byte objects in one block.
`0x2c9960` constructs them in place. For the additional tags `0x286850`
iterates over the sum of the same seven counts, incrementing
`[manager+0x100]` once per tag. Call the final count **T**.

`0x2830a0` also appends each object's address to the
[country pointer array](../countries/countries.md#the-country-array).
Growth allocates eight bytes per entry for the greater of twice the capacity
(`+0x120`) and the required count. It copies the pointers, leaving the
country objects in place. The populated count at `+0x124` is T.
`0x74e8e0` copies these pointers from `[manager+0x118]` into the world's
vector at `+0x1ce8` and calls `0x2e1a30` on each country. The active
countries at `[world+0x1d08]` form another array of pointers rebuilt by
`0x75ab30`. Its count at `+0x1d14` can be much smaller than T.

**Provinces.** The map at `[0x233fed8]` owns two vectors indexed by province ID.
Their elements point to each other.

| Vector | Bytes per element | Link to the other vector |
| --- | ---: | --- |
| Map entries at `map+0x6c0` | `0x230` | `+0x38` points to the runtime province, written at `0x87d240` |
| Runtime provinces at `map+0x6f0` | `0x2e10` | `+0x28` points to the map entry, written at `0x9d5a77` |

The [map reset](load-preparation.md#map-pixels-and-retained-province-shapes)
at `0x87d140` destroys the runtime objects through `0x88b4b0`.
It reuses the space if the vector has enough capacity. Otherwise
`0x88b730` allocates the requested count times `0x2e10` bytes.
`0x9d5a20` constructs each replacement. Even a retained map entry gets
a new link to the runtime province.

At `0x7491dd`, the world passes the runtime vector to `0x74e660`. This
stores its begin and end at `world+0x1ca8` and `+0x1cb0`, appends each province's
address to the vector at `world+0x1c90` and calls `0x9dcc10` on it.
The pointer array at `[world+0x1cd8]` includes only positive IDs with
bit `0x80` of map entry `+0x229` set. All three paths reach the same objects.

## Tables for pairs of countries

After publishing the countries, `0x2830a0` calls `0x2e3ac0` for each of
the T countries. This calls `0x28a670` with the country's diplomacy object
at `country+0x14f8`, the country itself and T. The diplomacy object keeps
a pointer back to the country at `+0x10`. Its three tables each have T
entries indexed by the other country's tag index, including the country's own.

| Data pointer relative to diplomacy | Bytes per entry | Contents |
| --- | ---: | --- |
| `+0x18` | `0x48` | Relation. Its first pointer leads back to this diplomacy object. The two tags are at `+8` and `+0x10`. |
| `+0x38` | `0x18` | Array header. During the country's clear, `0x28a9d0` calls `0xa65720`, which follows the relation's first pointer and the other tag to reach this array. |
| `+0x308` | `0x18` | Array header for [opinion modifier pointers](../diplomacy/diplomacy.md#opinion). |

`0x28dae0` reserves space for the relations. For the two arrays of headers,
`0x28a670` and `0x28dc90` reuse sufficient capacity or allocate space for
the greater of T and twice the old capacity. Both initialize all T headers.
Each starts with vtable `0x1c38348`, a null data pointer and zero capacity
and count. Only the lists inside the headers start empty. `0x2768b0`
copies eight-byte entries when appending one such list to another.

The cached opinion values at `[country+0x2380]` through the end pointer
at `+0x2388` are a separate vector of signed 16-bit numbers. Copying its
elements preserves the cached numbers. Copying the relation records or
list headers alone still leaves pointers into the original objects.

### Size of these allocations

For P runtime provinces and T country tags, counting the world object,
the two blocks of runtime objects and the three tables above once gives
the following lower bound in bytes for those parts of the native layout.

`0x7518 + P × 0x2e10 + T × 0x9b78 + T² × (0x48 + 2 × 0x18)`

With [4,942 provinces and 1,380 countries](world-interface-coupling.md)
this comes to 341,758,040 bytes (325.93 MiB). The [118 active countries](../day/monthly-update.md)
in the sampled late game do not determine the table sizes. This calculation
excludes spare capacity, allocator overhead, map entries, pointer arrays,
list contents, opinion caches, units and other allocations. It gives
neither a measured working set nor a size requirement for an interface snapshot.

## Units and references held by the interface

The country reader `0x2d2fc0` allocates armies (`0x268` bytes, constructor
`0x1a20a0`) and fleets (`0x288`, `0x9095f0`) individually. It registers
the object at `unit+0x10` through `0x14cf190`. The
[unit ID](../military/armies.md#identity) at `+0x20` contains a type and
a sequence number. The counters belong to the world, but `0x14cf730`
looks up the registered pointer in process-wide tables. Saved IDs carry
no indication of which load created the object.

The unit reader `0xd3c640` allocates each regiment (`0x90` bytes) or ship
(`0x98`) separately. `0xd3f570` appends its pointer to the vector at
`unit+0x30`, writes the unit pointer at `subunit+0x40` and copies the
owner tag to `subunit+0x50`. When full, `0xcc220` grows the vector to
at least the required length, normally by half the capacity, and moves
the pointers to a new allocation.

The [army panel](../interface/interface-bindings.md#the-army-panel)
keeps the unit pointer at `panel+0x40`. The update at `0x14506e3` through
`0x14506ef` reads that pointer and calculates the number of subunits as
`([unit+0x38] - [unit+0x30]) / 8`. This read bypasses both the world
global and the ID lookup. Changing either would leave the panel reading
the same unit.

The unit manager at `[world+0x25b8]` holds a queue of IDs to delete.
`0xdb2370` resolves each ID and calls `0x768e20` for a unit it finds.
This removes the unit from the
country (`0x33f410`, list at `+0xd18`) and province (`0xa17870`, list
at `+0x350`) before invoking its deleting destructor. Both lists hold
the unit pointer at the start of each node and the next node at `+0x10`.
The army and fleet destructors (`0x1a2160` and `0x2dc520`) call
`0xd3b130`, which destroys
the subunits and calls `0x14cf540` to remove the unit's ID registration.
The unit allocation itself is then freed.

## Limits

The [process heap](allocation.md) also holds interface and database
allocations. The [save readers](load-preparation.md) examined here
register objects in shared tables, and [writing a save](saves.md#what-writing-the-game-state-writes)
also uses shared mutable objects. None of these paths establishes a
separate world that existing windows can read independently. The paths
above cover specific object types and readers. They do not enumerate
every reference into a world or rule out other copying mechanisms.
See also [how the GUI reads world objects](../interface/gui-world-reads.md)
and [the simulation and the interface](../day/simulation-interface.md).
