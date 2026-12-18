# Interface publication frequency and data volume

The game measurements cover existing frame preparation and mesh capture.
The field sizes and memory timings below come from a separate synthetic
example. **No in-game capture time was measured for that example.**

## Preparation and submission in the game

The final [full-map experiment](performance-evidence.md#publishing-a-scene-for-any-camera)
used EU4 1.37.5, a release build with developer tools (core DLL SHA-256
prefix `1A390703`), seed 111444, 3840×2160, 144 Hz VSync and a fixed view
over Paris at height 120. Each role ran in a fresh hidden test game.
Take the unpaused speed 5 segment of each performance window, about ten
seconds after resuming in observe mode or 100 days after choosing France's
first opening event option. Each segment included one local save, with no
dropped events or interface updates inside a day.

| Role | Seconds | Completed days | Interface updates (per second) | Successful submissions (per second) | Interface update age P99 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Observe mode | 10.06293 | 103 | 104 (10.33) | 821 (81.59) | 334.287 ms |
| France | 6.92072 | 100 | 102 (14.74) | 799 (115.45) | 280.146 ms |

The [performance account](../../core/dev/src/performance/account.rs) tracks
the age of the update represented by the last successful submission. This
does not measure input latency or the freshness of individual fields.

For each game, take `mesh projection frame` numbers 4, 8, 16, 32 and 64
from `core.log`. The [timer](../../core/render/src/drawing/meshes.rs)
includes capture and binding and stops before developer validation.
[Binding and value bytes](../../core/render/src/drawing/meshes/records.rs)
count used array data, excluding spare capacity, lookup tables and native
resources. These five samples per role cover only part of frame preparation.

| Role | Placements | Binding and value bytes | Capture range | Median |
| --- | ---: | ---: | ---: | ---: |
| Observe mode | 28,117–28,518 | 15,221,848–15,471,712 | 17.039–17.575 ms | 17.323 ms |
| France | 10,899–10,920 | 5,861,784–5,875,440 | 5.680–7.474 ms | 6.281 ms |

## Changes between updates

At `4fcd922a`, the [scheduler](../../core/render/src/drawing/schedule.rs)
can prepare a frame during exclusive access inside a day. Ordinary paused
frames draw inline. A [staged frame](../../core/render/src/drawing/staged.rs)
captures the map before full-frame handlers and finishes the interface
afterward. A GUI refresh can retain the same map. The
[world change counter](../../core/native/src/speed_up.rs) advances both
before and after [command execution](../../core/world/src/commands.rs),
at [day completion](../../core/session/src/day.rs), and on paths for
[script effects](../../core/capabilities/src/game/script.rs),
[console commands](../../core/capabilities/src/game/console.rs) and
[observer changes](../../core/world/src/player.rs).

Two separate English developer test games started on 1444.11.11 with
seed 111444 and multithreaded AI. During a one-day `time.advance` at speed
5, the first hidden [opinion list](../game/interface/diplomatic-opinions.md)
refresh before the held simulation batch logged `opinion selection applied`
with filter 0 and no search. France showed 185 rows and the Ottomans 339,
both from 668 candidates. In France a war taxes order was queued during
the hold. Grouping logged `command #` entries by `tickstamp` gave one
daily tick at 427 and 1,323 commands at 428 ending with `raise_war_taxes`.
The hold and command logging preclude ordinary timing comparisons.

## Synthetic field sample

This calculation combines the [1780 census](../game/program/world-interface-coupling.md)
of 4,942 provinces (`P`) and 1,380 country tags (`T`) with the earlier
start's 668 active slots (`A`). It describes a hypothetical buffer.
No single save supplied all three counts.

| Array | Fields counted per slot | Bytes |
| --- | --- | ---: |
| [Province](../../core/native/src/objects/province.rs) | Owner and controller tags, three raw base values, culture key, state and fog bytes, padding | 40P = 197,680 |
| [Country](../../core/native/src/objects/country.rs) | Tag, overlord, capital ID, owned count, prestige, treasury, three powers, war taxes byte, padding | 48T = 66,240 |
| Active order | One 32-bit index | 4A = 2,672 |
| One target | Two signed 16-bit opinions and four bytes reserved for relation flags | 8T = 11,040 |

Total storage is 277,632 bytes (271.125 KiB). A dense
[opinion table](../game/program/world-storage.md#tables-for-pairs-of-countries)
alone would hold `2T²` bytes (3,808,800). Names, variable-length lists and
rule evaluation are excluded. For example, the [access filter](../../core/render/src/drawing/ui/opinions/capture.rs)
can call the game for each visible candidate. [Culture development](../../core/render/src/drawing/ui/culture/development.rs)
uses three getters per contributing province to include tribal development.

### Memory timing outside the game

An optimized C# probe on Windows x64, .NET 11.0.0 and a Ryzen 7 9700X
used prefilled byte arrays at the [native strides](../game/program/world-storage.md#countries-and-provinces)
of `0x2e10` and `0x9b78`. It copied the fields above at their native offsets
through a non-inlined `Span.CopyTo` helper. Culture and capital used four
bytes each and state used one, standing in for resolved values. A separate
array supplied country offsets. The probe read one row and one column at
index 123 of a dense opinion array. Padding and relation flags stayed
untouched. Both gathers wrote 238,320 bytes and produced identical buffers.

| Operation | Copy calls per iteration | Range of three medians |
| --- | ---: | ---: |
| Individual fields | 8P + 10T + A + 2T = 56,764 | 560.8–565.6 µs |
| Group adjacent tags in each province, its three base values and each country's three powers | 5P + 8T + A + 2T = 39,178 | 387.5–396.3 µs |
| Copy the already packed buffer including padding | 1 | 4.0–4.7 µs |

Each series rotated the three operations through ten warm-up rounds and
31 timed rounds, using `Stopwatch.GetTimestamp` around each operation.
The probe omitted pointer resolution, visibility checks, the
[native guarded reads](../../core/native/src/memory.rs), game calls and
concurrent simulation. Its timings cannot predict publication time in EU4.
